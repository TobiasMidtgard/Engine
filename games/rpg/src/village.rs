//! The West End: the village's own lane, where its people live. Ten cottages either side of a
//! packed-earth lane on the flat green west of the market square (where the showcase's
//! animation paddock is when its demos run), the smithy at the lane's mouth by the road from
//! the square, the bakery across from it, a green in the middle with the well and the shrine,
//! kitchen gardens behind the rows, lanterns along the lane.
//!
//! Every cottage is a seamless interior (a `Room` with a hinged door and glazed windows, so
//! doors open with no loading), with a bed for each of its household, a hearth (the bakery an
//! oven), a table with a seat for each, a chest, and what its trade needs (a loom, the reeve's
//! desk, the healer's herb table). The NPC module's days use their spots ([`UseSpot`]): beds,
//! hearths and seats are the household's (`household.<house>`), a worker's own place is theirs
//! (`npc.<id>`), the green's benches, the well and the shrine are anyone's. The person records
//! (`assets/records/rpg/people.json`) name each house as `westend.<house>`, its household
//! `household.<house>`.
//!
//! The market square's five stalls (the showcase's plaza: cloth, potter, coppersmith,
//! greengrocer, baker) get their keepers' places here too; alone on the yard's grass (`--yard`)
//! the game puts up plain stand-in stalls at the same places.
//!
//! The lane is built in its own frame ([`LANE_YAW`]): +X runs up the lane to the road from the
//! square, the north row's fronts face +Z, the south row's −Z. Everything is in the farm's
//! frame and moved to the [`Site`].

use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::interior::PortalKind;
use engine::world::{Saved, SpotKind, UseSpot};
use engine_fire::rooms::{FireRoom, Lining};
use engine_rpg::ItemContainer;

use showcase::cottage::{self, Cottage, CottageLook, HouseMeshes, HouseSpec, Opening};
use showcase::furniture::Kind;

use crate::builder::{
    Builder, FurnitureLook, MATTRESS, boards, flags, plaster, roof_tiles, stone, timber,
};
use crate::lamps::{HOUSE_LANTERN_LM, Hook, LANE_LANTERN_LM, LitHours, lantern, votive};
use crate::stage::{Site, mat, prop, stage_id};

/// The lane's middle on the ground, in the farm's frame (world −75, 0, 70: the flat pad west of
/// the market square).
pub const WESTEND: DVec3 = DVec3::new(-200.0, 0.0, 105.0);
/// How far the lane's frame is turned about Y, degrees: its +X runs up the lane toward the road
/// from the square, which ends at the pad's north-east edge.
pub const LANE_YAW: f32 = 41.0;
/// The place's name (quests and places call it so).
pub const WESTEND_NAME: &str = "westend";
/// The market square's middle on the ground (the showcase's plaza, world 0, 0, 0), farm frame.
pub const MARKET: DVec3 = DVec3::new(-125.0, 0.0, 35.0);
/// Outdoor spots' areas (a block's `room` takes them as a prefix: "westend" is the whole lane).
pub const LANE: &str = "westend.lane";
pub const GREEN: &str = "westend.green";
pub const GARDENS: &str = "westend.gardens";
pub const SMITHY: &str = "westend.smithy";
pub const MARKET_STALLS: &str = "market.stalls";
/// The village watch, who keep the posts at the lane's mouth and on the square.
pub const WATCH: &str = "faction.village_watch";
/// A cottage's walls: to the eaves, and thick.
const EAVES: f64 = 2.6;
const WALL_T: f64 = 0.45;
/// Where the smithy, the green's well and the shrine stand (the lane's frame).
const SMITHY_AT: [f64; 2] = [21.0, -9.0];
const WELL_AT: [f64; 2] = [-2.5, 6.5];
const SHRINE_AT: [f64; 2] = [2.0, 13.0];
/// The lane: from its west end to where it meets the road, and its half width.
const LANE_X: (f64, f64) = (-28.0, 31.0);
const LANE_HALF: f64 = 2.2;
/// The stalls round the square: trade, angle (degrees, as the showcase lays them out: −90 is
/// north), and whose (the keeper's household or own id). They stand 19.5 m from the fountain,
/// their counters toward it.
pub const STALLS: [(&str, f64, &str); 5] = [
    ("cloth", -160.0, "household.penn"),
    ("potter", -113.0, "household.tull"),
    ("coppersmith", -67.0, "npc.corwen"),
    ("greengrocer", -20.0, "household.saddler"),
    ("baker", 160.0, "household.brisk"),
];
const STALL_R: f64 = 19.5;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Roof {
    Thatch,
    Tiles,
}

/// What a house holds besides beds, hearth and table.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Trade {
    Home,
    /// The bakery: an oven for a hearth, a kneading table.
    Oven,
    /// The carpenter's: a loom by the right wall (its seat `owner`'s) and a sawhorse in the
    /// front yard.
    Joinery(&'static str),
    /// A desk under the right window, its seat `owner`'s.
    Desk(&'static str),
    /// The healer's herb table.
    Herbs,
    /// A potter's wheel in the front yard, its seat `owner`'s.
    Wheel(&'static str),
    /// A wash copper in the front yard and a chopping block by the woodpile.
    Wash,
}

/// A cottage of the West End.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct House {
    /// Its room is `westend.<id>`, its household `household.<id>`.
    pub id: &'static str,
    /// For maps.
    pub name: &'static str,
    /// Its middle on the ground, the lane's frame (x, z).
    at: [f64; 2],
    /// Which way its front faces, degrees about Y in the lane's frame (0: +Z).
    yaw: f32,
    /// Inside width (along the front) and depth, m.
    inner: [f64; 2],
    /// Beds: one for each of the household.
    pub beds: usize,
    roof: Roof,
    trade: Trade,
}

impl House {
    pub fn room(&self) -> String {
        format!("{WESTEND_NAME}.{}", self.id)
    }

    pub fn household(&self) -> String {
        format!("household.{}", self.id)
    }

    pub fn half(&self) -> (f64, f64) {
        (self.inner[0] * 0.5, self.inner[1] * 0.5)
    }

    /// The door's middle along the front: in the shell's bay nearest 1.25 m in from the right.
    fn door_x(&self) -> f64 {
        f64::from(cottage::door_middle(&self.shell()))
    }

    /// The chimney's middle (x, z): over the hearth, or the bakery's oven.
    fn flue(&self) -> [f64; 2] {
        let (hx, hz) = self.half();
        if self.trade == Trade::Oven {
            [hx - 0.95, -hz + 0.2]
        } else {
            [hx - 0.675, -hz + 0.2]
        }
    }

    /// The showcase village's half-timbered house built round this cottage's room: a stone
    /// plinth, the oak frame with plaster panels, windows with casements and shutters, thatch
    /// or clay tiles, the chimney over the hearth; no window where the hearth and the shelf
    /// are. Its door and glass are the game's own (the room's hinged door and windows).
    pub fn shell(&self) -> HouseSpec {
        let (hx, hz) = self.half();
        let seed = self.id.bytes().fold(7_100u64, |a, b| {
            a.wrapping_mul(31).wrapping_add(u64::from(b))
        });
        let mut s = cottage::plan(
            seed,
            Vec2::new(self.inner[0] as f32, self.inner[1] as f32),
            WALL_T as f32,
            EAVES as f32,
            self.roof == Roof::Thatch,
        );
        s.door_at = Some((hx - 1.25) as f32);
        let [fx, fz] = self.flue();
        s.chimney_xz = Some(Vec2::new(fx as f32, fz as f32));
        let back = (-hz - WALL_T) as f32;
        s.no_window = vec![
            (Vec2::new(fx as f32, back), 1.1),
            (Vec2::new(-0.1, back), 0.8),
        ];
        s.door_leaf = false;
        s.glass = false;
        s
    }

    /// A point of the house (its own frame: front toward +Z) in the farm's frame.
    pub fn point(&self, x: f64, y: f64, z: f64) -> DVec3 {
        lane(self.at[0], self.at[1])
            + (Quat::from_rotation_y((LANE_YAW + self.yaw).to_radians())
                * Vec3::new(x as f32, y as f32, z as f32))
            .as_dvec3()
    }

    /// Outside its door, a step out (farm frame).
    pub fn doorstep(&self) -> DVec3 {
        let (_, hz) = self.half();
        self.point(self.door_x(), 0.0, hz + WALL_T + 1.0)
    }
}

/// The cottages: the north row (fronts toward the lane, +Z), the south row (−Z), the two at
/// the lane's west end (+X). The smithy stands at the north row's east end, the green between
/// the Saddlers' and the reeve's.
pub const HOUSES: [House; 10] = [
    House {
        id: "holm",
        name: "The smith's house",
        at: [11.5, -9.0],
        yaw: 0.0,
        inner: [6.4, 4.6],
        beds: 3,
        roof: Roof::Thatch,
        trade: Trade::Home,
    },
    House {
        id: "tull",
        name: "The potter's house",
        at: [1.5, -9.0],
        yaw: 0.0,
        inner: [5.8, 4.4],
        beds: 2,
        roof: Roof::Thatch,
        trade: Trade::Wheel("npc.brannoc"),
    },
    House {
        id: "wainer",
        name: "The carpenter's house",
        at: [-8.5, -9.0],
        yaw: 0.0,
        inner: [6.6, 4.8],
        beds: 3,
        roof: Roof::Tiles,
        trade: Trade::Joinery("npc.mira"),
    },
    House {
        id: "marsh",
        name: "The Marshes' house",
        at: [-18.5, -9.0],
        yaw: 0.0,
        inner: [6.4, 4.6],
        beds: 3,
        roof: Roof::Thatch,
        trade: Trade::Home,
    },
    House {
        id: "brisk",
        name: "The bakery",
        at: [21.0, 9.0],
        yaw: 180.0,
        inner: [6.8, 5.0],
        beds: 2,
        roof: Roof::Tiles,
        trade: Trade::Oven,
    },
    House {
        id: "saddler",
        name: "The Saddlers' house",
        at: [11.0, 9.0],
        yaw: 180.0,
        inner: [6.4, 4.6],
        beds: 3,
        roof: Roof::Thatch,
        trade: Trade::Home,
    },
    House {
        id: "penn",
        name: "The reeve's house",
        at: [-9.0, 9.0],
        yaw: 180.0,
        inner: [7.0, 5.0],
        beds: 3,
        roof: Roof::Tiles,
        trade: Trade::Desk("npc.aldous"),
    },
    House {
        id: "lowe",
        name: "The Lowes' house",
        at: [-19.5, 9.0],
        yaw: 180.0,
        inner: [7.4, 5.6],
        beds: 4,
        roof: Roof::Thatch,
        trade: Trade::Wash,
    },
    House {
        id: "vell",
        name: "The healer's house",
        at: [-31.0, -6.5],
        yaw: 90.0,
        inner: [6.0, 4.6],
        beds: 2,
        roof: Roof::Thatch,
        trade: Trade::Herbs,
    },
    House {
        id: "brand",
        name: "The watch house",
        at: [-31.0, 6.5],
        yaw: 90.0,
        inner: [6.4, 4.6],
        beds: 3,
        roof: Roof::Thatch,
        trade: Trade::Home,
    },
];

/// A point of the lane's frame in the farm's frame.
pub fn lane(x: f64, z: f64) -> DVec3 {
    WESTEND
        + (Quat::from_rotation_y(LANE_YAW.to_radians()) * Vec3::new(x as f32, 0.0, z as f32))
            .as_dvec3()
}

/// Where a West End place is, farm frame: a house (`westend.holm`: outside its door), the
/// smithy, the green, the gardens, or the lane (`westend`). `None` if `at` isn't the West End.
pub fn place(at: &str) -> Option<DVec3> {
    let rest = at.strip_prefix(WESTEND_NAME)?;
    if !(rest.is_empty() || rest.starts_with('.')) {
        return None;
    }
    let id = rest.trim_start_matches('.');
    if let Some(h) = HOUSES.iter().find(|h| h.id == id) {
        return Some(h.doorstep());
    }
    Some(match id {
        "smithy" => lane(SMITHY_AT[0], SMITHY_AT[1] + 4.0),
        "green" => lane(WELL_AT[0] + 2.0, WELL_AT[1]),
        "gardens" => lane(0.0, -15.0),
        _ => lane(0.0, 0.0),
    })
}

/// Where a stall's keeper stands, behind its counter facing the fountain (farm frame, on the
/// paving in the Valley), and the way out from the fountain.
pub fn stall_keeper(site: &Site, a_deg: f64) -> (DVec3, DVec3) {
    let a = a_deg.to_radians();
    let out = DVec3::new(a.cos(), 0.0, a.sin());
    let floor = if site.valley { 0.2 } else { 0.0 };
    (MARKET + out * (STALL_R + 0.35) + DVec3::Y * floor, out)
}

/// What the West End builds over, for the ground (no grass through floors) and maps: id, name,
/// kind, middle (x, z), half size (x, z) and yaw (radians, as `Quat::from_rotation_y`), farm
/// frame.
pub struct Over {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub center: [f64; 2],
    pub half: [f64; 2],
    pub yaw: f64,
}

/// Everything the West End stands on ([`Over`]).
pub fn built_over() -> Vec<Over> {
    let yaw = |extra: f32| f64::from((LANE_YAW + extra).to_radians());
    let at = |p: DVec3| [p.x, p.z];
    let mut out = vec![Over {
        id: "westend_lane".into(),
        name: "The West End".into(),
        kind: "path",
        center: at(lane((LANE_X.0 + LANE_X.1) * 0.5, 0.0)),
        half: [(LANE_X.1 - LANE_X.0) * 0.5, LANE_HALF],
        yaw: yaw(0.0),
    }];
    for h in &HOUSES {
        let (hx, hz) = h.half();
        out.push(Over {
            id: format!("westend_{}", h.id),
            name: h.name.into(),
            kind: "building",
            center: at(lane(h.at[0], h.at[1])),
            half: [hx + WALL_T + 0.3, hz + WALL_T + 0.3],
            yaw: yaw(h.yaw),
        });
    }
    out.push(Over {
        id: "westend_smithy".into(),
        name: "The smithy".into(),
        kind: "building",
        center: at(lane(SMITHY_AT[0], SMITHY_AT[1])),
        half: [3.9, 2.9],
        yaw: yaw(0.0),
    });
    out.push(Over {
        id: "westend_shrine".into(),
        name: "The shrine".into(),
        kind: "building",
        center: at(lane(SHRINE_AT[0], SHRINE_AT[1])),
        half: [1.8, 1.2],
        yaw: yaw(180.0),
    });
    out.push(Over {
        id: "westend_well".into(),
        name: "The West End well".into(),
        kind: "well",
        center: at(lane(WELL_AT[0], WELL_AT[1])),
        half: [1.0, 1.0],
        yaw: yaw(0.0),
    });
    for g in GARDEN_PLOTS {
        out.push(Over {
            id: format!("westend_garden_{}", g.0),
            name: format!("{} garden", g.1),
            kind: "field",
            center: at(lane(g.2[0], g.2[1])),
            half: g.3,
            yaw: yaw(0.0),
        });
    }
    out
}

/// The kitchen gardens behind the rows: whose (house id), a name, middle and half size (the
/// lane's frame), how many places to hoe and whose they are.
type Plot = (
    &'static str,
    &'static str,
    [f64; 2],
    [f64; 2],
    usize,
    &'static str,
);
const GARDEN_PLOTS: [Plot; 7] = [
    (
        "holm",
        "The smith's",
        [11.5, -16.5],
        [3.0, 2.2],
        1,
        "household.holm",
    ),
    (
        "tull",
        "The potter's",
        [1.5, -16.5],
        [2.6, 2.2],
        1,
        "household.tull",
    ),
    (
        "marsh",
        "The Marshes'",
        [-18.5, -17.0],
        [3.6, 3.0],
        3,
        "household.marsh",
    ),
    (
        "saddler",
        "The Saddlers'",
        [11.0, 16.5],
        [3.4, 2.8],
        3,
        "household.saddler",
    ),
    (
        "penn",
        "The reeve's",
        [-9.0, 16.5],
        [3.0, 2.0],
        1,
        "household.penn",
    ),
    (
        "lowe",
        "The Lowes'",
        [-19.5, 17.0],
        [3.2, 2.4],
        1,
        "household.lowe",
    ),
    (
        "vell",
        "The healer's herb",
        [-26.5, -13.5],
        [2.6, 1.8],
        2,
        "household.vell",
    ),
];

/// The West End and the stall keepers' places, in the world (after the farm has moved to its
/// [`Site`]).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        {
            let mut b = Builder {
                c: &mut commands,
                o: site.at(WESTEND),
                yaw: LANE_YAW,
            };
            lane_and_green(&mut b, !site.valley);
            gardens(&mut b);
        }
        let shells = cottage::build_all(&HOUSES.map(|h| h.shell()));
        for (k, (h, shell)) in HOUSES.iter().zip(shells).enumerate() {
            let mut b = Builder {
                c: &mut commands,
                o: site.at(lane(h.at[0], h.at[1])),
                yaw: LANE_YAW + h.yaw,
            };
            house(&mut b, h, k, shell);
        }
        smithy(&mut Builder {
            c: &mut commands,
            o: site.at(lane(SMITHY_AT[0], SMITHY_AT[1])),
            yaw: LANE_YAW,
        });
        shrine(&mut Builder {
            c: &mut commands,
            o: site.at(lane(SHRINE_AT[0], SHRINE_AT[1])),
            yaw: LANE_YAW + 180.0,
        });
        market(&mut commands, &site);
        commands.spawn((
            Name::new(WESTEND_NAME),
            Transform::from_translation(site.at(WESTEND)),
        ));
    }
    queue.apply(world);
}

/// An oak on the green and trees behind the gardens, from the foliage module (after its plugin
/// has started).
pub fn plant_trees(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    for (k, (x, z, species, size)) in [
        (-2.0, 12.0, "oak", 1.0),
        (-8.0, -22.0, "rowan", 0.8),
        (12.0, -21.5, "hazel", 0.85),
        (16.0, 21.5, "birch", 0.8),
        (-14.0, 22.0, "beech", 0.75),
        (-26.0, -19.0, "alder", 0.8),
    ]
    .into_iter()
    .enumerate()
    {
        let at = site.at(lane(x, z));
        let _ = engine::core::registry::call_api(
            world,
            "foliage.plant",
            serde_json::json!({"species": species, "at": [at.x, at.y, at.z], "size": size, "seed": 900 + k}),
        );
    }
}

fn earth() -> StandardMaterial {
    mat(MaterialPreset::ForestSoil, [0.62, 0.52, 0.42])
}

fn greens() -> StandardMaterial {
    mat(MaterialPreset::Grass, [0.45, 0.62, 0.3]).with_roughness(0.9)
}

fn iron() -> StandardMaterial {
    StandardMaterial::hex(0x2c2c2e)
        .with_metallic(0.85)
        .with_roughness(0.45)
}

fn copper() -> StandardMaterial {
    StandardMaterial::hex(0xc07a52)
        .with_metallic(0.9)
        .with_roughness(0.35)
}

fn embers() -> StandardMaterial {
    StandardMaterial::hex(0x2a1a10).with_emissive([1.0, 0.42, 0.12], 2.5)
}

/// Low and high corners of a box from two opposite corners in any order.
fn corners(a: [f64; 3], b: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    (
        [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])],
        [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])],
    )
}

/// A spot in a builder's frame.
#[allow(clippy::too_many_arguments)]
fn spot(
    b: &mut Builder,
    name: &str,
    at: [f64; 3],
    facing: Vec3,
    kind: SpotKind,
    owner: &str,
    action: &str,
    room: &str,
    hours: [f32; 2],
) {
    b.spot(
        name,
        at,
        facing,
        UseSpot {
            kind,
            owner: owner.into(),
            hours,
            action: action.into(),
            room: room.into(),
        },
    );
}

/// The West End's trodden ways, farm frame: (course, width). In the Valley they are laid
/// into the ground as worn dirt tracks (`showcase::Valley::roads`), grass up to their ragged
/// verges: the lane, a path from each door to it, and the green's paths to the well and on to
/// the shrine. Alone on the yard's grass they are earth slabs ([`lane_and_green`]).
pub fn worn_ways() -> Vec<(Vec<[f64; 2]>, f64)> {
    let at = |x: f64, z: f64| {
        let p = lane(x, z);
        [p.x, p.z]
    };
    let mut out = vec![(vec![at(LANE_X.0, 0.0), at(LANE_X.1, 0.0)], LANE_HALF * 2.0)];
    let local = |p: DVec3| {
        let v =
            (Quat::from_rotation_y(-LANE_YAW.to_radians()) * (p - WESTEND).as_vec3()).as_dvec3();
        [v.x, v.z]
    };
    for h in &HOUSES {
        let (_, hz) = h.half();
        let [x, z] = local(h.point(h.door_x(), 0.0, hz + WALL_T));
        // Into the lane a little, so the two tracks join.
        let end = if h.yaw == 90.0 {
            at(LANE_X.0 + 1.0, z)
        } else {
            at(x, (LANE_HALF - 0.8).copysign(z))
        };
        out.push((vec![at(x, z), end], 1.2));
    }
    let [wx, wz] = WELL_AT;
    let [sx, sz] = SHRINE_AT;
    out.push((vec![at(wx, LANE_HALF - 0.8), at(wx, wz - 1.0)], 1.4));
    out.push((vec![at(wx + 0.9, wz + 0.9), at(sx, sz - 0.9)], 1.0));
    out
}

/// The lane, the green's well, the lanterns, the watch's post at the lane's mouth. `slabs`:
/// the lane and the door paths as earth slabs (alone on the yard's grass; in the Valley they
/// are [`worn_ways`] in the ground).
fn lane_and_green(b: &mut Builder, slabs: bool) {
    if slabs {
        lane_slabs(b);
    }
    lane_furniture(b);
}

/// The lane and a path from each door to it, as earth slabs.
fn lane_slabs(b: &mut Builder) {
    b.deco(
        "westend lane",
        [LANE_X.0, 0.0, -LANE_HALF],
        [LANE_X.1, 0.025, LANE_HALF],
        earth(),
    );
    // A path from each door to the lane.
    for h in &HOUSES {
        let (_, hz) = h.half();
        let a = h.point(h.door_x(), 0.0, hz + WALL_T);
        let local = |p: DVec3| {
            let v = (Quat::from_rotation_y(-LANE_YAW.to_radians()) * (p - WESTEND).as_vec3())
                .as_dvec3();
            [v.x, v.z]
        };
        let [x, z] = local(a);
        if h.yaw == 90.0 {
            b.deco(
                "westend door path",
                [x, 0.0, z - 0.6],
                [LANE_X.0 + 0.5, 0.02, z + 0.6],
                earth(),
            );
        } else {
            let to = LANE_HALF.copysign(z);
            let (lo, hi) = corners([x - 0.6, 0.0, z], [x + 0.6, 0.02, to]);
            b.deco("westend door path", lo, hi, earth());
        }
    }
}

/// The well, the lanterns, the watch's post.
fn lane_furniture(b: &mut Builder) {
    // The well: a stone ring under a little roof on two posts, a windlass.
    let [wx, wz] = WELL_AT;
    b.bx(
        "westend well",
        [wx - 0.8, 0.0, wz - 0.8],
        [wx + 0.8, 0.8, wz + 0.8],
        stone(),
    );
    b.deco(
        "westend well water",
        [wx - 0.55, 0.62, wz - 0.55],
        [wx + 0.55, 0.64, wz + 0.55],
        StandardMaterial::hex(0x14232a).with_roughness(0.05),
    );
    for x in [wx - 0.85, wx + 0.85] {
        b.bx(
            "westend well post",
            [x - 0.07, 0.8, wz - 0.07],
            [x + 0.07, 2.4, wz + 0.07],
            timber(),
        );
    }
    b.deco(
        "westend well roof",
        [wx - 1.2, 2.4, wz - 1.1],
        [wx + 1.2, 2.5, wz + 1.1],
        roof_tiles(),
    );
    b.deco(
        "westend well windlass",
        [wx - 0.8, 1.8, wz - 0.05],
        [wx + 0.8, 1.9, wz + 0.05],
        timber(),
    );
    // Folk stand about the well and talk.
    for (k, (dx, dz)) in [(1.35, 0.0), (0.0, 1.35), (-1.35, 0.0)]
        .into_iter()
        .enumerate()
    {
        spot(
            b,
            &format!("westend well lean {}", k + 1),
            [wx + dx, 0.0, wz + dz],
            Vec3::new(-dx as f32, 0.0, -dz as f32),
            SpotKind::Lean,
            "",
            "lean",
            GREEN,
            [6.0, 22.0],
        );
    }
    // Lanterns on posts along the lane, each on an iron arm out over the lane's edge, lit one
    // after another from the lane's mouth as the lamplighter goes down it at dusk.
    for (k, (x, z)) in [(15.0, 2.9), (-3.0, -2.9), (-21.0, 2.9)]
        .into_iter()
        .enumerate()
    {
        b.bx(
            "westend lantern post",
            [x - 0.08, 0.0, z - 0.08],
            [x + 0.08, 2.6, z + 0.08],
            timber(),
        );
        let out = -z.signum();
        let lit = 17.0 + k as f64 * 0.1;
        b.hung_lantern(
            &format!("westend lantern {}", k + 1),
            [x, 2.42, z + out * 0.62],
            Hook::Arm([x, 2.42, z + out * 0.08]),
            lantern(LANE_LANTERN_LM),
            1.3,
            LitHours::between(lit, lit - 10.0),
        );
    }
    // The watch's post at the lane's mouth, looking down the road to the square.
    spot(
        b,
        "westend watch post",
        [28.5, 0.0, -3.0],
        Vec3::X,
        SpotKind::Post,
        WATCH,
        "watch",
        LANE,
        [0.0, 0.0],
    );
}

/// The kitchen gardens behind the rows: dark beds with rows of greens, places to hoe.
fn gardens(b: &mut Builder) {
    for (id, _, c, half, places, owner) in GARDEN_PLOTS {
        let [cx, cz] = c;
        let [hx, hz] = half;
        b.deco(
            &format!("westend garden {id}"),
            [cx - hx, 0.0, cz - hz],
            [cx + hx, 0.05, cz + hz],
            mat(MaterialPreset::ForestSoil, [0.42, 0.34, 0.28]),
        );
        // Rows across the plot, along X.
        let rows = ((hz * 2.0) / 0.9).floor().max(1.0) as usize;
        for r in 0..rows {
            let z = cz - hz + 0.45 + r as f64 * 0.9;
            b.deco(
                "westend garden row",
                [cx - hx + 0.3, 0.05, z - 0.14],
                [cx + hx - 0.3, 0.2, z + 0.14],
                greens(),
            );
        }
        for k in 0..places {
            // Along the plot's lane-side edge, hoeing along the rows.
            let x = cx - hx + 0.6 + (2.0 * hx - 1.2) * (k as f64 + 0.5) / places as f64;
            let z = cz - hz + 0.9 + 0.9 * (k % 2) as f64;
            spot(
                b,
                &format!("westend garden {id} {}", k + 1),
                [x, 0.0, z],
                Vec3::X,
                SpotKind::Field,
                owner,
                "hoe",
                GARDENS,
                [0.0, 0.0],
            );
        }
    }
}

/// A cottage in its own frame (front toward +Z): stone course and whitewashed walls under a
/// thatched or tiled roof, the door, windows front, back and right, the hearth (or oven) in
/// the back right corner, beds along the left wall, a table with its seats, a chest, and what
/// the house's trade needs.
/// A cottage: its room with the hinged door and glazed windows where its shell
/// ([`House::shell`], built in `shell`) has them, thick walls behind the shell's plaster, the
/// floor and ceiling, the hearth, beds, table and the household's things; the shell itself
/// drawn once the village's materials exist.
fn house(b: &mut Builder, h: &House, k: usize, shell: HouseMeshes) {
    let (hx, hz) = h.half();
    let t = WALL_T;
    let room = h.room();
    let r = room.as_str();
    let hh = h.household();
    let name = |what: &str| format!("westend {} {what}", h.id);
    b.room(
        r,
        &[([-hx, 0.0, -hz], [hx, EAVES, hz])],
        FireRoom {
            lining: Lining::Plaster,
            lining_kg_m2: 4.0,
            pace: 3.0,
        },
        -1.0,
    );
    let wx = -hx * 0.45;
    let course = 0.45;
    // The walls: a stone course, then plaster to the eaves, holed where the shell has its
    // door and windows. Each wall's openings along it (u: x on the front and back, z on the
    // sides) and their heights.
    let holes_of = |side: Vec3| -> Vec<[f64; 4]> {
        let mut v: Vec<[f64; 4]> = shell
            .openings
            .iter()
            .filter(|o| o.normal.dot(side) > 0.9)
            .map(|o| {
                let u = if side.x.abs() > 0.5 {
                    o.center.z
                } else {
                    o.center.x
                };
                [
                    f64::from(u - o.half.x),
                    f64::from(u + o.half.x),
                    f64::from(o.center.y - o.half.y),
                    f64::from(o.center.y + o.half.y),
                ]
            })
            .collect();
        v.sort_by(|a, b| a[0].total_cmp(&b[0]));
        v
    };
    let band = |holes: &[[f64; 4]], (y0, y1): (f64, f64)| -> Vec<[f64; 4]> {
        holes
            .iter()
            .filter(|o| o[2] < y1 && o[3] > y0)
            .map(|o| [o[0], o[1], o[2].max(y0), o[3].min(y1)])
            .collect()
    };
    for (side, axis, at, span) in [
        (Vec3::Z, 2, hz + t * 0.5, (-hx - t, hx + t)),
        (Vec3::NEG_Z, 2, -hz - t * 0.5, (-hx - t, hx + t)),
        (Vec3::X, 0, hx + t * 0.5, (-hz, hz)),
        (Vec3::NEG_X, 0, -hx - t * 0.5, (-hz, hz)),
    ] {
        let holes = holes_of(side);
        for (ys, m) in [((0.0, course), stone()), ((course, EAVES), plaster())] {
            b.wall(
                &name("wall"),
                axis,
                at,
                span,
                ys,
                t,
                &band(&holes, ys),
                m,
                None,
            );
        }
    }
    let on_wall = |o: &Opening| -> ([f64; 3], f32) {
        let (c, n) = (o.center, o.normal);
        if n.z > 0.9 {
            ([f64::from(c.x), f64::from(c.y), hz + t * 0.5], 0.0)
        } else if n.z < -0.9 {
            ([f64::from(c.x), f64::from(c.y), -hz - t * 0.5], 180.0)
        } else if n.x > 0.9 {
            ([hx + t * 0.5, f64::from(c.y), f64::from(c.z)], 90.0)
        } else {
            ([-hx - t * 0.5, f64::from(c.y), f64::from(c.z)], -90.0)
        }
    };
    for (i, o) in shell.openings.iter().filter(|o| !o.door).enumerate() {
        let (at, yaw) = on_wall(o);
        let which = match yaw {
            0.0 => "front",
            180.0 => "back",
            _ => "side",
        };
        b.window(
            &format!("westend {} {which} window {}", h.id, i + 1),
            at,
            yaw,
            [o.half.x - 0.02, o.half.y - 0.02],
            ("", r),
        );
    }
    if let Some(o) = shell.openings.iter().find(|o| o.door) {
        let (at, yaw) = on_wall(o);
        b.door(
            &name("door"),
            at,
            yaw,
            [o.half.x - 0.02, o.half.y - 0.01],
            100.0,
            false,
            ("", r),
        );
    }
    // Floor, ceiling, two beams.
    b.bx(&name("floor"), [-hx, -0.05, -hz], [hx, 0.06, hz], boards());
    b.deco(
        &name("ceiling"),
        [-hx, EAVES - 0.04, -hz],
        [hx, EAVES, hz],
        boards(),
    );
    for z in [-hz * 0.4, hz * 0.4] {
        b.deco(
            &name("beam"),
            [-hx, EAVES - 0.22, z - 0.09],
            [hx, EAVES - 0.04, z + 0.09],
            timber(),
        );
    }
    // The shell: plinth, frame, plaster, windows, roof and chimney, in the village's materials.
    let n = |v: usize| v.wrapping_mul(2_654_435_761) >> 7;
    b.c.spawn((
        Name::new(name("shell")),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        Cottage {
            parts: shell.parts,
            look: CottageLook {
                plaster: n(k + 1),
                timber: n(k + 7),
                roof: k,
                slate: false,
            },
        },
    ));
    let flue = shell.chimney_top;
    // The stack as a solid (the shell draws it): from the ceiling to the pots' tops.
    let stack = b.bx(
        &name("chimney"),
        [f64::from(flue.x) - 0.27, EAVES, f64::from(flue.z) - 0.33],
        [
            f64::from(flue.x) + 0.27,
            f64::from(flue.y),
            f64::from(flue.z) + 0.33,
        ],
        stone(),
    );
    b.c.entity(stack).remove::<MeshRenderer>();
    // The hearth (or the bakery's oven) in the back right corner, its chimney.
    if h.trade == Trade::Oven {
        // The oven's base, dome, loaves: drawn by `trade_dressing`.
        let oven_base = b.bx(
            &name("oven base"),
            [hx - 1.9, 0.0, -hz],
            [hx - 0.1, 0.75, -hz + 1.5],
            stone(),
        );
        let oven = prop(
            b.c,
            &name("oven"),
            Transform::from_translation(b.p(hx - 1.0, 0.75, -hz + 0.75))
                .with_rotation(b.turn())
                .with_scale(Vec3::new(1.0, 0.7, 0.85)),
            Shape::Sphere {
                radius: 0.85,
                segments: 0,
            },
            mat(MaterialPreset::Plaster, [0.78, 0.6, 0.48]),
        );
        for e in [oven_base, oven] {
            b.c.entity(e).remove::<MeshRenderer>();
        }
        b.deco(
            &name("oven mouth"),
            [hx - 1.3, 0.78, -hz + 1.38],
            [hx - 0.7, 1.08, -hz + 1.5],
            embers(),
        );
        b.light(
            &name("oven glow"),
            [hx - 1.0, 0.9, -hz + 1.9],
            1300.0,
            7.0,
            [1.0, 0.5, 0.22],
        );
        spot(
            b,
            &name("oven spot"),
            [hx - 1.0, 0.0, -hz + 2.1],
            Vec3::NEG_Z,
            SpotKind::Hearth,
            &hh,
            "cook",
            r,
            [0.0, 0.0],
        );
        // The kneading table along the right wall, loaves on it and on a shelf.
        b.furniture(
            &name("kneading table"),
            [hx - 0.75, 0.0, 0.1],
            [hx - 0.1, 0.85, 1.7],
            25.0,
            true,
        );
        spot(
            b,
            &name("kneading spot"),
            [hx - 1.15, 0.0, 0.9],
            Vec3::X,
            SpotKind::Workbench,
            &hh,
            "chop",
            r,
            [0.0, 0.0],
        );
        for (k, z) in [0.35, 0.75, 1.15, 1.5].into_iter().enumerate() {
            let loaf = prop(
                b.c,
                &name("loaf"),
                Transform::from_translation(b.p(hx - 0.42, 0.92, z)).with_scale(Vec3::new(
                    0.8,
                    0.5,
                    1.0 + 0.1 * k as f32,
                )),
                Shape::Sphere {
                    radius: 0.14,
                    segments: 0,
                },
                StandardMaterial::hex(0xa8642c).with_roughness(0.8),
            );
            b.c.entity(loaf).remove::<MeshRenderer>();
        }
    } else {
        // An open fireplace in the back wall, a kept fire in it, its smoke up the chimney.
        b.fireplace(
            &name("hearth"),
            [hx - 0.65, 0.0, -hz + 0.3],
            Vec3::Z,
            [0.9, 0.85, 0.6],
            0.2,
            EAVES,
            [f64::from(flue.x), f64::from(flue.y), f64::from(flue.z)],
        );
        spot(
            b,
            &name("hearth spot"),
            [hx - 0.65, 0.0, -hz + 1.3],
            Vec3::NEG_Z,
            SpotKind::Hearth,
            &hh,
            "",
            r,
            [0.0, 0.0],
        );
    }
    // Beds along the left wall, heads to it.
    for k in 0..h.beds {
        let z = -hz + 0.55 + k as f64 * 1.15;
        b.furniture(
            &name("bed"),
            [-hx, 0.0, z - 0.45],
            [-hx + 2.0, 0.3, z + 0.45],
            20.0,
            true,
        );
        // Drawn soft (`house_dressing`): a straw tick, bolster and draped blanket.
        let blanket = b.deco(
            &name("blanket"),
            [-hx + 0.35, 0.3, z - 0.43],
            [-hx + 1.98, MATTRESS, z + 0.43],
            StandardMaterial::hex([0x7a3b2e, 0x3e5a4a, 0x6a4a2a, 0x4a4a6a][k % 4])
                .with_roughness(0.95),
        );
        let bolster = b.deco(
            &name("bolster"),
            [-hx + 0.05, 0.3, z - 0.4],
            [-hx + 0.35, MATTRESS + 0.08, z + 0.4],
            StandardMaterial::hex(0xd8d0bc).with_roughness(0.95),
        );
        for e in [blanket, bolster] {
            b.c.entity(e).remove::<MeshRenderer>();
        }
        spot(
            b,
            &format!("westend {} bed {}", h.id, k + 1),
            [-hx + 1.0, 0.0, z],
            Vec3::X,
            SpotKind::Bed,
            &hh,
            "sleep",
            r,
            [0.0, 0.0],
        );
    }
    // The table, a stool and a place at it for each of the household.
    let (tx, tz) = (0.35, 0.0);
    b.furniture(
        &name("table"),
        [tx - 0.6, 0.0, tz - 0.42],
        [tx + 0.6, 0.76, tz + 0.42],
        20.0,
        true,
    );
    let seats = [(-0.3, -1.0), (-0.3, 1.0), (0.3, -1.0), (0.3, 1.0)];
    for (k, (along, side)) in seats.into_iter().take(h.beds.clamp(2, 4)).enumerate() {
        let (x, z) = (tx + along, tz + side * 0.72);
        let stool = prop(
            b.c,
            &name("stool"),
            Transform::from_translation(b.p(x, 0.225, z)),
            Shape::Cylinder {
                radius: 0.17,
                height: 0.45,
                segments: 0,
            },
            timber(),
        );
        // A three-legged stool's joinery in the cylinder's place.
        b.c.entity(stool).insert(FurnitureLook {
            kind: Kind::Stool,
            size: Vec3::new(0.36, 0.45, 0.36),
            seed: k as u64,
        });
        spot(
            b,
            &format!("westend {} seat {}", h.id, k + 1),
            [x, 0.0, tz + side * 0.34],
            Vec3::new(0.0, 0.0, -side as f32),
            SpotKind::Chair,
            &hh,
            "sit",
            r,
            [0.0, 0.0],
        );
    }
    // The household's lantern on the table, lit at dusk until bedtime.
    b.lamp(
        &name("lantern"),
        lantern(HOUSE_LANTERN_LM),
        [tx + 0.32, 0.76, tz + 0.12],
        1.0,
        LitHours::household(),
    );
    // A shelf with jars on the back wall, the chest in the front left corner.
    // Both drawn by `house_dressing`: a bracketed shelf and glazed crocks.
    let shelf = b.deco(
        &name("shelf"),
        [-0.7, 1.55, -hz],
        [0.5, 1.6, -hz + 0.28],
        boards(),
    );
    b.c.entity(shelf).remove::<MeshRenderer>();
    for (k, x) in [-0.5, -0.2, 0.15].into_iter().enumerate() {
        let jar = prop(
            b.c,
            &name("jar"),
            Transform::from_translation(b.p(x, 1.72, -hz + 0.14)),
            Shape::Cylinder {
                radius: 0.08,
                height: 0.22 + 0.04 * k as f32,
                segments: 0,
            },
            StandardMaterial::hex([0x8a4a2a, 0x5a6a4a, 0x9a7a4a][k]).with_roughness(0.6),
        );
        b.c.entity(jar).remove::<MeshRenderer>();
    }
    let chest = b.bx(
        &name("chest"),
        [-hx + 0.05, 0.0, hz - 0.6],
        [-hx + 0.95, 0.5, hz - 0.05],
        timber(),
    );
    b.c.entity(chest).insert((
        FurnitureLook {
            kind: Kind::Chest,
            size: Vec3::new(0.9, 0.5, 0.55),
            seed: k as u64,
        },
        ItemContainer::with_loot("Chest", "valley_farm_chest"),
        stage_id(&name("chest")),
        Saved,
    ));
    // A bench under the front window: the household sits out on summer evenings.
    let bench = b.deco(
        &name("bench"),
        [wx - 0.7, 0.0, hz + t + 0.12],
        [wx + 0.7, 0.45, hz + t + 0.5],
        timber(),
    );
    b.c.entity(bench).insert(FurnitureLook {
        kind: Kind::Bench,
        size: Vec3::new(1.4, 0.45, 0.38),
        seed: k as u64,
    });
    spot(
        b,
        &name("bench spot"),
        [wx, 0.0, hz + t + 0.7],
        Vec3::Z,
        SpotKind::Chair,
        &hh,
        "sit",
        LANE,
        [0.0, 0.0],
    );
    house_dressing(b, h, &holes_of(Vec3::NEG_X));
    trade(b, h);
}

/// A cottage room's lining and things, the same hand in every house of the West End: hewn
/// joists under the boards, a straw tick, bolster and wool blanket on every bed, a peg rail
/// over the beds with cloaks and a hat (clear of the left wall's windows), the back wall's
/// shelf of glazed crocks, bowls and a pewter plate, split logs and a bucket by the hearth,
/// herbs drying from the beam, bowls and tankards at the table's places and a loaf on a board,
/// and a braided rag rug under the table. `left` holds the left wall's openings (z from..to,
/// y from..to).
fn house_dressing(b: &mut Builder, h: &House, left: &[[f64; 4]]) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit::{self as rk, WOOLS};
    use std::f32::consts::FRAC_PI_2;
    let (hx, hz) = h.half();
    let (hx, hz) = (hx as f32, hz as f32);
    let seed = h.id.bytes().fold(0xe57e_0000u64, |a, c| {
        a.wrapping_mul(131).wrapping_add(u64::from(c))
    });
    let ceiling = EAVES as f32 - 0.04;
    let mut k = Kit::new();
    // Joists across the room, front to back, clear of the chimney breast in the back right.
    k.place(ob::at(Vec3::new(-hx, ceiling, -hz), 0.0), |k| {
        rk::joists(k, 2.0 * hx - 1.35, 2.0 * hz, 0.55, 0.12, seed ^ 1);
    });
    // The beds along the left wall, heads to it.
    let top = MATTRESS as f32;
    for i in 0..h.beds {
        let z = -hz + 0.55 + i as f32 * 1.15;
        let s = seed ^ (16 + i as u64);
        k.place(ob::at(Vec3::new(-hx + 0.04, 0.3, z), FRAC_PI_2), |k| {
            rk::straw_tick(k, 0.84, 1.92, top - 0.3, s);
        });
        k.place(
            ob::at(Vec3::new(-hx + 0.22, top - 0.03, z), FRAC_PI_2),
            |k| {
                rk::bolster(k, 0.74, 0.07);
            },
        );
        let wool = WOOLS[(i + h.beds + seed as usize) % WOOLS.len()];
        k.place(
            ob::at(Vec3::new(-hx + 0.4, top + 0.03, z), FRAC_PI_2),
            |k| {
                rk::blanket(k, 0.86, 1.56, 0.22, wool, s);
            },
        );
    }
    // Pegs over the beds toward the front, where no window is.
    let (rail0, rail1) = (hz - 0.3, hz - 1.9);
    let clear = |z: f32| {
        !left.iter().any(|o| {
            (o[0] as f32 - 0.15..=o[1] as f32 + 0.15).contains(&z) && o[2] < 1.95 && o[3] > 1.3
        })
    };
    if clear(rail0) && clear(rail1) && clear((rail0 + rail1) * 0.5) {
        k.place(ob::at(Vec3::new(-hx + 0.002, 0.0, rail0), FRAC_PI_2), |k| {
            let pegs = rk::peg_rail(k, rail0 - rail1, 1.62, 0.4);
            for (i, &px) in pegs.iter().enumerate() {
                let at = Vec3::new(px, 1.62, 0.12);
                match i % 3 {
                    0 => k.place(ob::at(at, 0.0), |k| {
                        rk::cloak(
                            k,
                            0.95,
                            0.45,
                            WOOLS[(i + seed as usize) % WOOLS.len()] * 0.85,
                            seed ^ (32 + i as u64),
                        );
                    }),
                    1 => k.place(ob::at(at + Vec3::Z * -0.02, 0.0), |k| {
                        rk::hat(k, 0.18, WOOLS[1] * 0.6);
                    }),
                    _ => {}
                }
            }
        });
    }
    // The back wall's shelf: crocks, bowls stacked, a plate leant at the end.
    let shelf_y = 1.6;
    k.place(ob::at(Vec3::new(-0.7, 0.0, -hz), 0.0), |k| {
        rk::shelf(k, 1.2, 0.28, shelf_y);
        let glazes = [
            Vec3::new(0.48, 0.24, 0.13),
            Vec3::new(0.3, 0.36, 0.26),
            Vec3::new(0.56, 0.45, 0.28),
        ];
        for (i, (x, r, hgt)) in [(0.18, 0.08, 0.24), (0.42, 0.07, 0.3), (0.66, 0.09, 0.2)]
            .into_iter()
            .enumerate()
        {
            k.place(ob::at(Vec3::new(x, shelf_y, 0.14), 0.0), |k| {
                rk::crock(k, r, hgt, glazes[(i + seed as usize) % 3])
            });
        }
        for j in 0..3 {
            k.place(
                ob::at(Vec3::new(0.88, shelf_y + j as f32 * 0.045, 0.15), j as f32),
                |k| rk::bowl(k, 0.08 - j as f32 * 0.006),
            );
        }
        k.place(ob::at(Vec3::new(1.08, shelf_y, 0.03), 0.0), |k| {
            rk::plate(k, 0.12)
        });
    });
    // By the hearth (or the oven): split logs against the back wall and a bucket.
    k.place(ob::at(Vec3::new(hx - 3.05, 0.0, -hz + 0.02), 0.0), |k| {
        rk::log_pile(k, 0.95, 0.62, 0.4, seed ^ 2)
    });
    k.place(ob::at(Vec3::new(hx - 1.55, 0.0, -hz + 0.75), 0.6), |k| {
        rk::bucket(k, 0.15, 0.3, seed ^ 3)
    });
    // Herbs drying from the back beam, toward the hearth.
    let beam_z = -hz * 0.4;
    for (i, x) in [hx - 2.6, hx - 2.25, hx - 1.95].into_iter().enumerate() {
        k.place(
            ob::at(Vec3::new(x, EAVES as f32 - 0.22, beam_z), i as f32),
            |k| rk::herbs(k, seed ^ (48 + i as u64)),
        );
    }
    // The table laid: a bowl and a tankard at each place, a loaf on its board.
    let (tx, ty) = (0.35f32, 0.76f32);
    let seats = [(-0.3f32, -1.0f32), (-0.3, 1.0), (0.3, -1.0), (0.3, 1.0)];
    for (i, (along, side)) in seats.into_iter().take(h.beds.clamp(2, 4)).enumerate() {
        k.place(ob::at(Vec3::new(tx + along, ty, side * 0.24), 0.0), |k| {
            rk::bowl(k, 0.075)
        });
        k.place(
            ob::at(
                Vec3::new(tx + along + 0.17, ty, side * 0.3),
                side + i as f32,
            ),
            rk::tankard,
        );
    }
    k.place(ob::at(Vec3::new(tx - 0.2, ty, 0.0), 0.3), |k| {
        rk::bread_board(k, seed ^ 4)
    });
    k.place(ob::at(Vec3::new(tx, 0.0, 0.0), 0.0), |k| {
        rk::rug(k, 1.7, 2.3, seed ^ 5)
    });
    b.c.spawn((
        Name::new(format!("westend {} dressing", h.id)),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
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

/// What a house's trade puts in it or in front of it.
fn trade(b: &mut Builder, h: &House) {
    let (hx, hz) = h.half();
    let t = WALL_T;
    let room = h.room();
    let r = room.as_str();
    let hh = h.household();
    let name = |what: &str| format!("westend {} {what}", h.id);
    let yard = hz + t;
    match h.trade {
        Trade::Home | Trade::Oven => {}
        Trade::Joinery(owner) => {
            // A loom by the right wall in front of the side window, a cloth on it.
            // All drawn by `trade_dressing` as a warp-weighted loom.
            for (z0, z1) in [(0.9, 1.0), (1.9, 2.0)] {
                let post = b.deco(
                    &name("loom post"),
                    [hx - 0.75, 0.0, z0],
                    [hx - 0.65, 1.7, z1],
                    timber(),
                );
                b.c.entity(post).remove::<MeshRenderer>();
            }
            let cloth = b.deco(
                &name("loom cloth"),
                [hx - 0.72, 0.7, 1.0],
                [hx - 0.68, 1.5, 1.9],
                StandardMaterial::hex(0x5a3a6a).with_roughness(0.95),
            );
            let beam = b.deco(
                &name("loom beam"),
                [hx - 0.75, 0.75, 0.95],
                [hx - 0.35, 0.82, 1.95],
                timber(),
            );
            for e in [cloth, beam] {
                b.c.entity(e).remove::<MeshRenderer>();
            }
            spot(
                b,
                &name("loom seat"),
                [hx - 1.1, 0.0, 1.45],
                Vec3::X,
                SpotKind::Chair,
                owner,
                "sit",
                r,
                [0.0, 0.0],
            );
            // A sawhorse and planks in the front yard.
            let (x, z) = (h.door_x() + 1.1, yard + 2.0);
            let horse = b.bx(
                &name("sawhorse"),
                [x - 0.6, 0.0, z - 0.2],
                [x + 0.6, 0.7, z + 0.2],
                boards(),
            );
            let planks = b.deco(
                &name("planks"),
                [x - 1.0, 0.7, z - 0.12],
                [x + 1.0, 0.76, z + 0.12],
                boards(),
            );
            for e in [horse, planks] {
                b.c.entity(e).remove::<MeshRenderer>();
            }
            spot(
                b,
                &name("sawhorse spot"),
                [x, 0.0, z + 0.75],
                Vec3::NEG_Z,
                SpotKind::Workbench,
                &hh,
                "chop",
                LANE,
                [0.0, 0.0],
            );
        }
        Trade::Desk(owner) => {
            b.furniture(
                &name("desk"),
                [hx - 0.7, 0.0, -0.2],
                [hx - 0.05, 0.78, 1.0],
                15.0,
                true,
            );
            let ledger = b.deco(
                &name("ledger"),
                [hx - 0.5, 0.78, 0.2],
                [hx - 0.2, 0.83, 0.6],
                StandardMaterial::hex(0x5a2a1a).with_roughness(0.7),
            );
            b.c.entity(ledger).remove::<MeshRenderer>();
            // The reeve keeps the Road's charter to hand.
            b.item(
                &name("charter"),
                "the_charter_of_the_road",
                1,
                [hx - 0.38, 0.81, 0.82],
                90.0,
            );
            spot(
                b,
                &name("desk seat"),
                [hx - 1.1, 0.0, 0.4],
                Vec3::X,
                SpotKind::Chair,
                owner,
                "sit",
                r,
                [0.0, 0.0],
            );
        }
        Trade::Herbs => {
            b.furniture(
                &name("herb table"),
                [hx - 0.7, 0.0, -0.2],
                [hx - 0.05, 0.85, 1.2],
                15.0,
                true,
            );
            for k in 0..5 {
                let x = -1.4 + 0.55 * k as f64;
                let bunch = b.deco(
                    &name("drying herbs"),
                    [x - 0.08, EAVES - 0.75, -hz * 0.4 - 0.08],
                    [x + 0.08, EAVES - 0.22, -hz * 0.4 + 0.08],
                    StandardMaterial::hex([0x5a6a3a, 0x7a6a3a, 0x4a5a2a][k % 3])
                        .with_roughness(1.0),
                );
                b.c.entity(bunch).remove::<MeshRenderer>();
            }
            // The plant book every healer keeps.
            b.item(
                &name("herbal"),
                "a_hedge_herbal",
                1,
                [hx - 0.38, 0.88, 0.95],
                80.0,
            );
            spot(
                b,
                &name("herb table spot"),
                [hx - 1.1, 0.0, 0.5],
                Vec3::X,
                SpotKind::Workbench,
                &hh,
                "chop",
                r,
                [0.0, 0.0],
            );
        }
        Trade::Wheel(owner) => {
            // The potter's wheel in the front yard, pots drying on a plank.
            let (x, z) = (-hx + 0.4, yard + 2.0);
            // Stand, wheel, clay, plank and pots drawn by `trade_dressing`.
            let stand = b.bx(
                &name("wheel stand"),
                [x - 0.3, 0.0, z - 0.3],
                [x + 0.3, 0.55, z + 0.3],
                boards(),
            );
            let wheel = prop(
                b.c,
                &name("wheel"),
                Transform::from_translation(b.p(x, 0.6, z)),
                Shape::Cylinder {
                    radius: 0.32,
                    height: 0.06,
                    segments: 0,
                },
                timber(),
            );
            let clay = prop(
                b.c,
                &name("clay"),
                Transform::from_translation(b.p(x, 0.72, z)),
                Shape::Cylinder {
                    radius: 0.12,
                    height: 0.18,
                    segments: 0,
                },
                StandardMaterial::hex(0x9a5a3a).with_roughness(0.7),
            );
            for e in [stand, wheel, clay] {
                b.c.entity(e).remove::<MeshRenderer>();
            }
            spot(
                b,
                &name("wheel seat"),
                [x, 0.0, z + 0.4],
                Vec3::NEG_Z,
                SpotKind::Chair,
                owner,
                "sit",
                LANE,
                [0.0, 0.0],
            );
            let plank = b.deco(
                &name("drying plank"),
                [x + 1.0, 0.5, z - 0.2],
                [x + 2.4, 0.55, z + 0.2],
                boards(),
            );
            b.c.entity(plank).remove::<MeshRenderer>();
            for k in 0..4 {
                let pot = prop(
                    b.c,
                    &name("drying pot"),
                    Transform::from_translation(b.p(x + 1.15 + 0.35 * k as f64, 0.67, z)),
                    Shape::Cylinder {
                        radius: 0.1,
                        height: 0.24,
                        segments: 0,
                    },
                    StandardMaterial::hex(0xa8704a).with_roughness(0.8),
                );
                b.c.entity(pot).remove::<MeshRenderer>();
            }
        }
        Trade::Wash => {
            // The wash copper on its fire in the front yard.
            let (x, z) = (-hx + 1.0, yard + 1.9);
            // The fire-house, copper, woodpile and block drawn by `trade_dressing`.
            let hearth = b.bx(
                &name("copper hearth"),
                [x - 0.55, 0.0, z - 0.55],
                [x + 0.55, 0.45, z + 0.55],
                stone(),
            );
            let copper_pan = prop(
                b.c,
                &name("wash copper"),
                Transform::from_translation(b.p(x, 0.72, z)),
                Shape::Cylinder {
                    radius: 0.45,
                    height: 0.55,
                    segments: 0,
                },
                copper(),
            );
            for e in [hearth, copper_pan] {
                b.c.entity(e).remove::<MeshRenderer>();
            }
            b.deco(
                &name("copper fire"),
                [x - 0.3, 0.2, z + 0.5],
                [x + 0.3, 0.42, z + 0.56],
                embers(),
            );
            spot(
                b,
                &name("copper spot"),
                [x, 0.0, z + 0.9],
                Vec3::NEG_Z,
                SpotKind::Hearth,
                &hh,
                "cook",
                LANE,
                [0.0, 0.0],
            );
            // The woodpile against the right wall outside, the chopping block in front of it.
            let pile = b.bx(
                &name("woodpile"),
                [hx + t + 0.05, 0.0, -hz],
                [hx + t + 0.95, 1.1, hz * 0.4],
                mat(MaterialPreset::Bark, [0.62, 0.5, 0.38]),
            );
            b.c.entity(pile).remove::<MeshRenderer>();
            let (cx, cz) = (hx + t + 0.55, hz * 0.4 + 1.0);
            let block = prop(
                b.c,
                &name("chopping block"),
                Transform::from_translation(b.p(cx, 0.28, cz)),
                Shape::Cylinder {
                    radius: 0.3,
                    height: 0.55,
                    segments: 0,
                },
                mat(MaterialPreset::Bark, [0.8, 0.7, 0.6]),
            );
            b.c.entity(block).remove::<MeshRenderer>();
            spot(
                b,
                &name("chopping spot"),
                [cx, 0.0, cz + 0.7],
                Vec3::NEG_Z,
                SpotKind::Workbench,
                &hh,
                "chop",
                LANE,
                [0.0, 0.0],
            );
        }
    }
    trade_dressing(b, h);
}

/// A trade's tools drawn properly over the game's stand-in boxes (which stay as solids): the
/// Lowes' wash copper on its stone fire-house with a washing line, their woodpile stacked and
/// the axe in the chopping block; the potter's kick wheel and pots drying on a plank; the
/// weaver's warp-weighted loom and the sawhorse under planks; the reeve's ledger open by a
/// candle; the healer's herbs drying from the beam and a mortar on the table; the baker's
/// domed oven, loaves, peel and flour.
fn trade_dressing(b: &mut Builder, h: &House) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit as rk;
    use showcase::tradekit as tk;
    use std::f32::consts::FRAC_PI_2;
    let (hx, hz) = h.half();
    let (hx, hz) = (hx as f32, hz as f32);
    let yard = hz + WALL_T as f32;
    let seed = h.id.bytes().fold(0x7ade_0000u64, |a, c| {
        a.wrapping_mul(131).wrapping_add(u64::from(c))
    });
    let mut k = Kit::new();
    match h.trade {
        Trade::Home => return,
        Trade::Wash => {
            let (x, z) = (-hx + 1.0, yard + 1.9);
            k.place(ob::at(Vec3::new(x, 0.0, z), 0.0), |k| {
                tk::wash_copper(k, 0.55, 0.62, 0.42, seed ^ 1)
            });
            k.place(ob::at(Vec3::new(-hx + 1.9, 0.0, yard + 2.75), 0.0), |k| {
                tk::washing_line(k, 2.6, 1.75, seed ^ 2)
            });
            let wt = WALL_T as f32;
            k.place(
                ob::at(Vec3::new(hx + wt + 0.1, 0.0, hz * 0.4), FRAC_PI_2),
                |k| rk::log_pile(k, hz * 1.4, 1.1, 0.8, seed ^ 3),
            );
            k.place(
                ob::at(Vec3::new(hx + wt + 0.55, 0.0, hz * 0.4 + 1.0), 0.4),
                |k| tk::chopping_block(k, seed ^ 4),
            );
        }
        Trade::Wheel(_) => {
            let (x, z) = (-hx + 0.4, yard + 2.0);
            k.place(ob::at(Vec3::new(x, 0.0, z + 0.1), 0.0), |k| {
                tk::potters_wheel(k, seed ^ 1)
            });
            k.place(ob::at(Vec3::new(x + 1.7, 0.0, z), 0.0), |k| {
                tk::drying_plank(k, 1.4, 0.55, 5, seed ^ 2)
            });
        }
        Trade::Joinery(_) => {
            k.place(ob::at(Vec3::new(hx - 0.6, 0.0, 0.9), -FRAC_PI_2), |k| {
                tk::loom(k, 1.1, 1.9, Vec3::new(0.35, 0.23, 0.42), seed ^ 1)
            });
            let (x, z) = (h.door_x() as f32 + 1.1, yard + 2.0);
            k.place(ob::at(Vec3::new(x, 0.0, z), 0.0), |k| {
                tk::sawhorse(k, 1.2, 0.7, seed ^ 2)
            });
        }
        Trade::Desk(_) => {
            k.place(ob::at(Vec3::new(hx - 0.36, 0.78, 0.4), 0.1), |k| {
                rk::ledger(k, seed ^ 1)
            });
            k.place(ob::at(Vec3::new(hx - 0.2, 0.78, -0.05), 0.0), |k| {
                rk::candlestick(k, seed ^ 2)
            });
        }
        Trade::Herbs => {
            for i in 0..5 {
                let x = -1.4 + 0.55 * i as f32;
                for (j, dz) in [-0.06f32, 0.0, 0.06].into_iter().enumerate() {
                    k.place(
                        ob::at(
                            Vec3::new(x + dz, EAVES as f32 - 0.22, -hz * 0.4 + dz),
                            i as f32 + j as f32,
                        ),
                        |k| rk::herbs(k, seed ^ (16 + (i * 3 + j) as u64)),
                    );
                }
            }
            k.place(ob::at(Vec3::new(hx - 0.35, 0.85, 0.05), 0.0), |k| {
                tk::mortar(k, seed ^ 1)
            });
            for (i, z) in [0.35f32, 0.6].into_iter().enumerate() {
                k.place(ob::at(Vec3::new(hx - 0.3, 0.85, z), 0.0), |k| {
                    rk::crock(k, 0.06, 0.14 + 0.04 * i as f32, Vec3::new(0.4, 0.42, 0.3))
                });
            }
        }
        Trade::Oven => {
            k.place(ob::at(Vec3::new(hx - 1.0, 0.0, -hz + 0.75), 0.0), |k| {
                tk::bread_oven(k, Vec2::new(0.9, 0.75), 0.75, 0.7, seed ^ 1)
            });
            for (i, z) in [0.35f32, 0.75, 1.15, 1.5].into_iter().enumerate() {
                k.place(
                    ob::at(Vec3::new(hx - 0.42, 0.85, z), FRAC_PI_2 + 0.1 * i as f32),
                    |k| tk::loaf(k, 0.26 + 0.02 * i as f32, seed ^ (8 + i as u64)),
                );
            }
            k.place(
                ob::at(Vec3::new(hx, 0.0, (1.7 + hz) * 0.5), -FRAC_PI_2),
                |k| tk::peel(k, 1.8, seed ^ 2),
            );
            k.place(ob::at(Vec3::new(hx - 2.3, 0.0, -hz + 0.45), 0.3), |k| {
                rk::sack(k, 0.45, 0.7, seed ^ 3)
            });
        }
    }
    b.c.spawn((
        Name::new(format!("westend {} trade dressing", h.id)),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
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

/// The smithy at the lane's mouth (its own frame, open front toward +Z): stone back wall,
/// plank sides, a tiled roof on posts, the forge with its hood and chimney, the anvil, the
/// quench trough, the grindstone, a bench along the right wall.
fn smithy(b: &mut Builder) {
    let (hx, hz) = (3.6, 2.6);
    let h = 2.8;
    // The roof's pitches (the ridge along x over z = 0, `rise` over the plate at the eaves).
    let (oz, rise) = (hz + 0.5, 1.3);
    // The room reaches up under the roof in two steps, each under the slopes where it ends, so
    // the inside probes see the roof's underside (else it is lit by the probes outside).
    let under = |z: f64| h + rise * (1.0 - z / oz) - 0.1;
    let (z1, z2) = (hz * 0.5, hz * 0.2);
    b.room(
        SMITHY,
        &[
            ([-hx + 0.25, 0.0, -hz + 0.5], [hx - 0.1, h, hz]),
            ([-hx + 0.25, h, -z1], [hx - 0.1, under(z1), z1]),
            ([-hx + 0.25, under(z1), -z2], [hx - 0.1, under(z2), z2]),
        ],
        FireRoom {
            lining: Lining::Stone,
            lining_kg_m2: 0.0,
            pace: 3.0,
        },
        -0.4,
    );
    b.portal(
        "westend smithy front",
        [0.0, h * 0.5, hz],
        0.0,
        false,
        [hx as f32 - 0.2, h as f32 * 0.5],
        PortalKind::Opening,
        1.0,
        ("", SMITHY),
    );
    b.deco(
        "westend smithy floor",
        [-hx, 0.0, -hz],
        [hx, 0.03, hz],
        mat(MaterialPreset::ForestSoil, [0.4, 0.36, 0.32]),
    );
    b.wall(
        "westend smithy wall",
        2,
        -hz + 0.25,
        (-hx, hx),
        (0.0, h),
        0.5,
        &[],
        stone(),
        None,
    );
    for (x, top) in [(-hx + 0.1, h), (hx - 0.1, 1.2)] {
        b.wall(
            "westend smithy side",
            0,
            x,
            (-hz + 0.5, hz - 0.2),
            (0.0, top),
            0.15,
            &[],
            boards(),
            None,
        );
    }
    // The posts keep their colliders; they, the plate, the roof and the gables are drawn by
    // [`smithy_dressing`], as is everything else here in stone, brick, timber and iron.
    for x in [-hx + 0.1, 0.0, hx - 0.1] {
        let post = b.bx(
            "westend smithy post",
            [x - 0.12, 0.0, hz - 0.32],
            [x + 0.12, h, hz - 0.08],
            timber(),
        );
        b.c.entity(post).remove::<MeshRenderer>();
    }
    // The forge in the back left corner: stone hearth, glowing coals, hood, chimney, bellows.
    b.bx(
        "westend forge",
        [-hx + 0.25, 0.0, -hz + 0.5],
        [-hx + 1.85, 0.85, -hz + 1.6],
        stone(),
    );
    b.forge_fire(
        "westend forge fire",
        [-hx + 1.05, 0.85, -hz + 1.05],
        Vec3::Z,
        [-hx + 1.05, h + rise + 1.4, -hz + 0.8],
    );
    b.bx(
        "westend forge chimney",
        [-hx + 0.7, 2.15, -hz + 0.5],
        [-hx + 1.4, h + rise + 1.4, -hz + 1.1],
        stone(),
    );
    // The anvil on its stump, the smith's place before it.
    let (ax, az) = (-1.0, 0.1);
    let anvil = b.bx(
        "westend anvil",
        [ax - 0.32, 0.5, az - 0.14],
        [ax + 0.22, 0.82, az + 0.14],
        iron(),
    );
    b.c.entity(anvil).remove::<MeshRenderer>();
    spot(
        b,
        "westend anvil spot",
        [ax, 0.0, az + 0.8],
        Vec3::NEG_Z,
        SpotKind::Anvil,
        "household.holm",
        "hammer",
        SMITHY,
        [0.0, 0.0],
    );
    // The quench trough and the grindstone.
    b.bx(
        "westend quench trough",
        [-0.2, 0.0, -hz + 0.55],
        [1.0, 0.6, -hz + 1.05],
        stone(),
    );
    b.deco(
        "westend quench water",
        [-0.1, 0.55, -hz + 0.62],
        [0.9, 0.57, -hz + 0.98],
        StandardMaterial::hex(0x101a1c).with_roughness(0.05),
    );
    let frame = b.bx(
        "westend grindstone frame",
        [1.5, 0.0, -1.45],
        [1.9, 0.4, -0.95],
        boards(),
    );
    b.c.entity(frame).remove::<MeshRenderer>();
    // The bench along the right wall, tools on it; the apprentice's place.
    b.furniture(
        "westend smithy bench",
        [hx - 0.75, 0.0, -1.6],
        [hx - 0.15, 0.85, 0.9],
        25.0,
        true,
    );
    // The smiths' own book, thumbed black, at the bench's end.
    b.item(
        "westend smithy book",
        "the_long_strike",
        1,
        [hx - 0.45, 0.88, 0.72],
        95.0,
    );
    spot(
        b,
        "westend smithy bench spot",
        [hx - 1.15, 0.0, -0.3],
        Vec3::X,
        SpotKind::Workbench,
        "household.holm",
        "hammer",
        SMITHY,
        [0.0, 0.0],
    );
    smithy_dressing(b, hx as f32, hz as f32, h as f32, oz as f32, rise as f32);
}

/// The smithy as it is drawn, in its frame: the back wall in coursed stone up under the roof,
/// boarded sides and gables, the tiled roof on its rafters over a braced front of posts, the
/// forge hearth under a brick hood narrowing into the chimney, the bellows on their trestle,
/// the anvil on its stump, the grindstone, the stone quench trough, tools on the bench and
/// horseshoes and tongs hung on the back wall.
fn smithy_dressing(b: &mut Builder, hx: f32, hz: f32, h: f32, oz: f32, rise: f32) {
    use showcase::outbuilding::{
        self as ob, BoardWall, Kit, LeanRoof, PostRow, RoofTop, RubbleWall,
    };
    use showcase::workshop as ws;
    use std::f32::consts::{FRAC_PI_2, PI};
    let roof_y = |z: f32| h + rise * (1.0 - z.abs() / oz);
    let mut k = Kit::new();
    // The back wall, its shell 2.5 cm outside the solid one, up under the roof.
    let mut w = RubbleWall::new(2.0 * hx + 0.05, 0.55, roof_y(hz) - 0.04, 0x5317_0001);
    w.ends = [true, true];
    w.bottom = -0.2;
    k.place(ob::at(Vec3::new(0.0, 0.0, -hz + 0.25), 0.0), |k| {
        ob::rubble_wall(k, &w);
    });
    // The sides: boards up to the roof on the left, a half wall and the gable on the right.
    // Each in two halves either side of the ridge, the battens outside.
    let (z0, z1) = (-hz + 0.5, hz - 0.2);
    for (x, yaw, full) in [(-hx + 0.1, -FRAC_PI_2, true), (hx - 0.1, FRAC_PI_2, false)] {
        for (za, zb, seed) in [(z0, 0.0f32, 2u64), (0.0, z1, 3)] {
            // Along the wall's own X, which runs toward +Z (left) or -Z (right).
            let (ya, yb) = (roof_y(za) - 0.03, roof_y(zb) - 0.03);
            let top = if yaw < 0.0 { (ya, yb) } else { (yb, ya) };
            let at = ob::at(Vec3::new(x, 0.0, (za + zb) * 0.5), yaw);
            let mut walls = vec![BoardWall {
                len: zb - za,
                t: 0.2,
                bottom: if full { 0.0 } else { h - 0.25 },
                top,
                faces: [true, true],
                seed: 0x5317_0010 + seed + if full { 0 } else { 8 },
            }];
            if !full {
                walls.push(BoardWall {
                    len: zb - za,
                    t: 0.2,
                    bottom: 0.0,
                    top: (1.2, 1.2),
                    faces: [true, true],
                    seed: 0x5317_0020 + seed,
                });
            }
            k.place(at, |k| {
                for w in &walls {
                    ob::board_wall(k, w);
                }
            });
        }
    }
    // The roof: both pitches on their rafters, the ridge along the front.
    let ox = hx + 0.4;
    k.place(ob::at(Vec3::ZERO, 0.0), |k| {
        for (eaves, edge, seed) in [(oz, RoofTop::Ridge, 0u64), (-oz, RoofTop::Open, 1)] {
            ob::lean_roof(
                k,
                &LeanRoof {
                    x: (-ox, ox),
                    eaves: Vec2::new(eaves, h),
                    top: Vec2::new(0.0, h + rise),
                    rafters: true,
                    top_edge: edge,
                    seed: 0x5317_0030 + seed,
                },
            );
        }
    });
    k.place(ob::at(Vec3::new(0.0, 0.0, hz - 0.2), 0.0), |k| {
        ob::post_row(
            k,
            &PostRow {
                xs: vec![-hx + 0.1, 0.0, hx - 0.1],
                y_top: roof_y(hz - 0.2) - 0.24,
                post: 0.22,
                plate: Vec2::new(0.2, 0.26),
                braces: true,
                seed: 0x5317_0040,
            },
        );
    });
    // The forge: the hearth, the hood over it narrowing into the chimney up through the back
    // pitch, the bellows blowing in from the right.
    let (fx, fz) = (-hx + 1.05, -hz + 1.05);
    k.place(ob::at(Vec3::new(fx, 0.0, fz), 0.0), |k| {
        ws::hearth(k, Vec2::new(0.825, 0.575), 0.85, 0x5317_0050);
    });
    let (cz, chz) = (-hz + 0.8, 0.325);
    k.place(ob::at(Vec3::new(fx, 0.0, -hz + 1.1), 0.0), |k| {
        ws::hood(
            k,
            1.85,
            Vec2::new(0.82, 0.6),
            2.4,
            Vec2::new(0.375, chz),
            Vec2::new(0.0, cz - (-hz + 1.1)),
        );
    });
    ws::chimney(
        &mut k,
        Vec2::new(fx, cz),
        Vec2::new(0.375, chz),
        2.4,
        h + rise + 1.4,
        0x5317_0051,
    );
    k.place(ob::at(Vec3::new(-hx + 2.7, 0.0, fz), PI), |k| {
        ws::bellows(k, 1.0, 0.62, 0.55, 0.28, 0x5317_0052);
    });
    k.place(ob::at(Vec3::new(-1.0, 0.0, 0.1), 0.0), |k| {
        ws::anvil(k, 0.5, 0x5317_0053);
    });
    k.place(ob::at(Vec3::new(0.4, 0.0, -hz + 0.8), 0.0), |k| {
        ws::stone_trough(k, 1.25, 0.55, 0.6, 0x5317_0054);
    });
    k.place(ob::at(Vec3::new(1.7, 0.0, -1.2), 0.0), |k| {
        ws::grindstone(k, 0.4, 0.75, 0x5317_0055);
    });
    // Tools on the bench, ware hung on the back wall.
    let top = 0.86;
    ws::hammer(
        &mut k,
        Vec3::new(hx - 0.45, top, -1.3),
        Vec3::new(-0.3, 0.0, 1.0),
        Vec3::Y,
        0.38,
        1,
    );
    ws::tongs(
        &mut k,
        Vec3::new(hx - 0.5, top, -0.75),
        Vec3::new(0.2, 0.0, 1.0),
        Vec3::Y,
        0.5,
    );
    ws::hammer(
        &mut k,
        Vec3::new(hx - 0.35, top, -0.1),
        Vec3::new(0.25, 0.0, 1.0),
        Vec3::Y,
        0.3,
        2,
    );
    let wall = -hz + 0.5 + 0.04;
    for i in 0..7 {
        let x = 0.1 + 0.38 * i as f32;
        if i % 3 == 1 {
            ws::tongs(&mut k, Vec3::new(x, 1.35, wall), Vec3::Y, Vec3::Z, 0.5);
        } else {
            ws::horseshoe(
                &mut k,
                Vec3::new(x, 1.62 + 0.08 * (i % 2) as f32, wall),
                Vec3::Z,
                0.065,
            );
        }
    }
    b.c.spawn((
        Name::new("westend smithy dressing"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        Cottage {
            parts: k.finish(),
            look: CottageLook {
                plaster: 0,
                timber: 0,
                roof: 5,
                slate: false,
            },
        },
    ));
}

/// The shrine on the green (its own frame, front toward +Z, toward the lane): a stone altar on
/// a plinth before a standing stone, candles, two benches before it.
fn shrine(b: &mut Builder) {
    let plinth = b.bx(
        "westend shrine plinth",
        [-1.6, 0.0, -1.0],
        [1.6, 0.18, 1.0],
        flags(),
    );
    let altar = b.bx(
        "westend shrine altar",
        [-0.7, 0.18, -0.5],
        [0.7, 1.0, 0.05],
        stone(),
    );
    for e in [plinth, altar] {
        b.c.entity(e).remove::<MeshRenderer>();
    }
    shrine_dressing(b);
    prop(
        b.c,
        "westend shrine stone",
        Transform::from_translation(b.p(0.0, 1.25, -0.75)).with_rotation(b.turn()),
        Shape::Rock {
            size: [0.85, 2.3, 0.45],
            seed: 77,
            detail: 0,
        },
        mat(MaterialPreset::Rock, [0.7, 0.68, 0.64]),
    );
    // Candles on the altar in tall glasses out of the wind, kept burning day and night: two
    // thick ones at the ends, a row of small ones people lit before them.
    for (x, z, scale, lm) in [
        (-0.5, -0.3, 1.5, 35.0),
        (0.5, -0.3, 1.5, 35.0),
        (-0.22, -0.12, 0.8, 18.0),
        (-0.06, -0.2, 0.7, 18.0),
        (0.1, -0.1, 0.9, 18.0),
        (0.26, -0.18, 0.75, 18.0),
    ] {
        b.lamp(
            "westend shrine candle",
            votive(lm),
            [x, 1.0, z],
            scale,
            LitHours::always(),
        );
    }
    for (k, x) in [-0.35, 0.35].into_iter().enumerate() {
        spot(
            b,
            &format!("westend shrine place {}", k + 1),
            [x, 0.18, 0.75],
            Vec3::NEG_Z,
            SpotKind::Altar,
            if k == 0 { "npc.agnet" } else { "" },
            "pray",
            GREEN,
            [0.0, 0.0],
        );
    }
    for (k, z) in [2.2, 3.3].into_iter().enumerate() {
        let bench = b.deco(
            "westend shrine bench",
            [-1.2, 0.0, z - 0.17],
            [1.2, 0.45, z + 0.17],
            timber(),
        );
        b.c.entity(bench).insert(crate::builder::FurnitureLook {
            kind: showcase::furniture::Kind::Bench,
            size: Vec3::new(2.4, 0.45, 0.34),
            seed: k as u64,
        });
        for (j, x) in [-0.6, 0.6].into_iter().enumerate() {
            spot(
                b,
                &format!("westend shrine bench {}", k * 2 + j + 1),
                [x, 0.0, z - 0.38],
                Vec3::NEG_Z,
                SpotKind::Chair,
                "",
                "sit",
                GREEN,
                [0.0, 0.0],
            );
        }
    }
}

/// The shrine's stonework and what people leave at it, in the village's materials: a flagged
/// platform with a kerb, an ashlar altar with a sun ring on its front and a linen runner over
/// it, and at its foot posies of field flowers, a loaf and a bowl of coins.
fn shrine_dressing(b: &mut Builder) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::{roomkit as rk, tradekit as tk, waykit as wk};
    let mut k = Kit::new();
    wk::flag_plinth(&mut k, Vec2::new(1.6, 1.0), 0.18, 0x5a1e_0001);
    k.place(ob::at(Vec3::new(0.0, 0.18, -0.225), 0.0), |k| {
        wk::altar(k, 1.4, 0.82, 0.55, 0x5a1e_0002)
    });
    for (i, (x, z, yaw)) in [
        (-0.5f32, 0.3f32, -1.9f32),
        (0.18, 0.36, -1.3),
        (-0.12, 0.42, -1.6),
    ]
    .into_iter()
    .enumerate()
    {
        k.place(ob::at(Vec3::new(x, 0.18, z), yaw), |k| {
            wk::posy(k, 0x5a1e_0010 + i as u64)
        });
    }
    k.place(ob::at(Vec3::new(0.52, 0.18, 0.28), 0.5), |k| {
        tk::loaf(k, 0.24, 0x5a1e_0020)
    });
    k.place(ob::at(Vec3::new(-0.78, 0.18, 0.25), 0.0), |k| {
        rk::bowl(k, 0.075)
    });
    b.c.spawn((
        Name::new("westend shrine dressing"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        Cottage {
            parts: k.finish(),
            look: CottageLook::default(),
        },
    ));
}

/// The stall keepers' places round the market square and the watch's post there; alone on the
/// yard's grass, plain stand-in stalls where the showcase's stand.
fn market(commands: &mut Commands, site: &Site) {
    for (trade, a, owner) in STALLS {
        let (at, out) = stall_keeper(site, a);
        let facing = -out.as_vec3();
        commands.spawn((
            Name::new(format!("market {trade} stall keeper")),
            Transform::from_translation(site.at(at))
                .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z))),
            UseSpot {
                kind: SpotKind::Stall,
                owner: owner.into(),
                hours: [0.0, 0.0],
                action: "sell".into(),
                room: MARKET_STALLS.into(),
            },
        ));
        if !site.valley {
            stand_in_stall(commands, site, trade, a);
        }
    }
    // The watch's post on the square's south side, looking down the road.
    let floor = if site.valley { 0.2 } else { 0.0 };
    commands.spawn((
        Name::new("market watch post"),
        Transform::from_translation(site.at(MARKET + DVec3::new(0.0, floor, 26.0)))
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
        UseSpot {
            kind: SpotKind::Post,
            owner: WATCH.into(),
            hours: [0.0, 0.0],
            action: "watch".into(),
            room: "market.watch".into(),
        },
    ));
}

/// A plain stall (posts, counter, awning) where the showcase's square has one.
fn stand_in_stall(commands: &mut Commands, site: &Site, trade: &str, a_deg: f64) {
    let a = a_deg.to_radians();
    let out = DVec3::new(a.cos(), 0.0, a.sin());
    let c = site.at(MARKET + out * STALL_R);
    // The stall's front (+Z) toward the fountain.
    let yaw = (-out.x).atan2(-out.z) as f32;
    let mut b = Builder {
        c: commands,
        o: c,
        yaw: yaw.to_degrees(),
    };
    for (x, z, h) in [
        (-1.75, 0.95, 2.3),
        (1.75, 0.95, 2.3),
        (-1.75, -0.95, 2.75),
        (1.75, -0.95, 2.75),
    ] {
        b.bx(
            &format!("market {trade} stall post"),
            [x - 0.06, 0.0, z - 0.06],
            [x + 0.06, h, z + 0.06],
            timber(),
        );
    }
    b.bx(
        &format!("market {trade} stall counter"),
        [-1.7, 0.0, 0.15],
        [1.7, 0.95, 0.95],
        boards(),
    );
    let color = match trade {
        "cloth" => 0x2b4f86,
        "potter" => 0x9c2a22,
        "coppersmith" => 0x2f5d3a,
        "greengrocer" => 0xc99a2e,
        _ => 0xb5562a,
    };
    let rise = 0.45_f64;
    let a = (rise / 2.1).atan() as f32;
    prop(
        b.c,
        &format!("market {trade} stall awning"),
        Transform::from_translation(b.p(0.0, 2.55, 0.0))
            .with_rotation(b.turn() * Quat::from_rotation_x(a)),
        Shape::Cuboid {
            size: [3.8, 0.05, 2.4],
        },
        StandardMaterial::hex(color).with_roughness(0.85),
    );
    for k in 0..5 {
        let x = -1.3 + 0.65 * k as f64;
        b.deco(
            &format!("market {trade} wares"),
            [x - 0.2, 0.95, 0.35],
            [x + 0.2, 1.15, 0.75],
            StandardMaterial::hex([color, 0xd8c8a8, 0x8a6a4a][k % 3]).with_roughness(0.8),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every hearth burns: a kept fire in the farmhouse, the tavern, Halfbell's common house,
    /// each cottage that has a hearth and the smithy's forge, each with its smoke going out at
    /// the top of a chimney straight over it (no smoke into a roof or a room), and its front
    /// turned away from the wall it stands against.
    /// Every flame lighting a room or the lane is a real one, lit by the hour: the lane's
    /// lanterns, one in every house, the shrine's candles, the tavern's, Halfbell's, the
    /// mill's and the farmhouse's; no stand-in light named for a lamp is left.
    #[test]
    fn every_lamp_is_a_real_flame() {
        use crate::lamps::LitHours;
        use engine_fire::lamps::{Lamp, LampKind};
        let mut app = valley(false);
        let mut q = app.world.query::<(&Name, &Lamp, Option<&LitHours>)>();
        let lamps: Vec<(String, LampKind, Option<LitHours>)> = q
            .iter(&app.world)
            .map(|(n, l, h)| (n.to_string(), l.kind, h.cloned()))
            .collect();
        let count = |k: &str| lamps.iter().filter(|l| l.0.contains(k)).count();
        assert_eq!(count("westend lantern"), 3, "{lamps:?}");
        for h in HOUSES {
            assert_eq!(count(&format!("westend {} lantern", h.id)), 1, "{}", h.id);
        }
        assert_eq!(count("westend shrine candle"), 6);
        assert_eq!(count("tavern lantern"), 3);
        assert_eq!(count("tavern table candle"), 3);
        assert_eq!(count("Cellar lantern"), 1);
        assert_eq!(count("halfbell gate lantern"), 2);
        assert_eq!(count("mill cellar"), 3);
        assert_eq!(count("farmhouse lantern"), 1);
        assert!(
            lamps.iter().all(|l| l.2.is_some()),
            "every lamp is lit by the hour"
        );
        assert!(lamps.iter().all(|l| l.1 != LampKind::Torch));
        let mut q = app.world.query_filtered::<&Name, With<PointLight>>();
        let stand_ins: Vec<String> = q
            .iter(&app.world)
            .map(|n| n.to_string())
            .filter(|n| {
                let n = n.to_lowercase();
                (n.contains("lantern") || n.contains("candle") || n.contains("lamp"))
                    && n != "lamp light"
            })
            .collect();
        assert!(stand_ins.is_empty(), "{stand_ins:?}");
    }

    #[test]
    fn every_hearth_burns_with_its_smoke_up_a_chimney() {
        use engine::world::physics::{Collider, ColliderShape};
        let mut app = valley(false);
        let mut q = app.world.query::<(&Name, &Transform, &engine_fire::Flue)>();
        let fires: Vec<(String, DVec3, Vec3, DVec3)> = q
            .iter(&app.world)
            .map(|(n, t, f)| {
                let out = t.translation + (t.rotation * f.outlet).as_dvec3();
                (n.to_string(), t.translation, t.rotation * Vec3::NEG_Z, out)
            })
            .collect();
        let mut q = app.world.query::<(&Name, &Transform, &Collider)>();
        let solid: Vec<(String, DVec3, Vec3, Quat)> = q
            .iter(&app.world)
            .filter_map(|(n, t, c)| match c.shape {
                ColliderShape::Cuboid { half_extents } => {
                    Some((n.to_string(), t.translation, half_extents, t.rotation))
                }
                _ => None,
            })
            .collect();
        let named = |k: &str| fires.iter().filter(|f| f.0.contains(k)).count();
        assert_eq!(named("farmhouse"), 1, "{fires:?}");
        assert_eq!(
            named("tavern"),
            2,
            "the common room's hearth and the kitchen's"
        );
        assert_eq!(named("halfbell"), 1);
        assert_eq!(named("forge"), 1);
        let cottages = HOUSES
            .iter()
            .filter(|h| !matches!(h.trade, Trade::Oven))
            .count();
        assert_eq!(
            named("westend") - 1,
            cottages,
            "a fire in every cottage hearth"
        );
        for (name, at, front, out) in &fires {
            // The chimney it smokes up: a solid stack whose top is the outlet.
            let chimney = solid.iter().find(|(n, c, h, _)| {
                n.contains("chimney")
                    && (out.x - c.x).abs() <= f64::from(h.x) + 0.05
                    && (out.z - c.z).abs() <= f64::from(h.z) + 0.05
                    && (out.y - (c.y + f64::from(h.y))).abs() < 0.1
            });
            assert!(chimney.is_some(), "{name}: no chimney top at {out:.2}");
            assert!(out.y - at.y > 2.5, "{name}: its chimney is too short");
            assert!(
                DVec2::new(out.x - at.x, out.z - at.z).length() < 1.0,
                "{name}: the chimney isn't over the fire"
            );
            // A meter in front of it is clear of the fireplace's own stone: the room.
            let ahead = *at + (*front * 1.0).as_dvec3() + DVec3::Y * 0.6;
            // (In each block's own frame: the walls of turned houses are turned.)
            let blocked = solid.iter().find(|(_, c, h, r)| {
                let p = r.inverse() * (ahead - *c).as_vec3();
                p.x.abs() < h.x && p.y.abs() < h.y && p.z.abs() < h.z
            });
            assert!(blocked.is_none(), "{name} faces into {blocked:?}");
        }
    }

    /// Every house's household and room names follow the people records' pattern, every
    /// house stands inside the flat pad (40 m round its middle) and clear of the others, and
    /// the lane's mouth meets the road from the square.
    #[test]
    fn the_lane_fits_its_pad() {
        let pad = DVec3::new(-75.0, 0.0, 70.0);
        let site = Site::VALLEY;
        let mut boxes: Vec<(String, DVec3, f64)> = Vec::new();
        for o in built_over() {
            let c = site.at(DVec3::new(o.center[0], 0.0, o.center[1]));
            let reach = o.half[0].hypot(o.half[1]);
            if o.kind != "path" {
                assert!(
                    c.distance(pad) + reach < 38.0,
                    "{} at {:.1} m from the pad's middle",
                    o.id,
                    c.distance(pad)
                );
            }
            if o.kind == "building" {
                boxes.push((o.id, c, o.half[0].min(o.half[1])));
            }
        }
        for (i, (a, pa, ra)) in boxes.iter().enumerate() {
            for (b, pb, rb) in &boxes[i + 1..] {
                assert!(pa.distance(*pb) > ra + rb, "{a} and {b} overlap");
            }
        }
        // The road from the square ends at about world (−55, 52.5).
        let mouth = site.at(lane(LANE_X.1, 0.0));
        assert!(
            DVec2::new(mouth.x + 55.0, mouth.z - 52.5).length() < 6.0,
            "{mouth}"
        );
        for h in &HOUSES {
            assert_eq!(h.room(), format!("westend.{}", h.id));
            assert!(place(&h.room()).is_some());
            assert!(h.beds >= 1 && h.beds <= 4);
        }
        assert_eq!(place("westendish"), None);
        assert_eq!(place("tavern"), None);
    }

    use crate::people::PersonDef;
    use engine::core::time::TimeSource;
    use engine::world::interior::Indoors;
    use engine::world::{GameClock, SpotTaken, WaitRequest};
    use engine_npc::days::{Activity, Phase, Resident, ResidentState};

    /// The Valley as built (the farm, the tavern, Halfbell, the mill, the West End and the
    /// square), with its people and their days when `living`.
    fn valley(living: bool) -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        app.insert_resource(Site::VALLEY);
        crate::doors::register(&mut app);
        if living {
            app.add_plugins(engine_npc::NpcPlugin);
            app.insert_resource(GameClock {
                timescale: 0.0,
                ..GameClock::at(0, 9.0)
            });
            crate::people::register(&mut app);
            app.add_systems(
                Startup,
                (crate::stage::build, crate::people::spawn_all).chain(),
            );
        } else {
            app.add_systems(Startup, crate::stage::build);
        }
        app.update_n(3);
        app
    }

    /// Everyone in the person records who keeps a day.
    fn people() -> Vec<PersonDef> {
        let file: serde_json::Value =
            serde_json::from_str(include_str!("../../../assets/records/rpg/people.json")).unwrap();
        file["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| serde_json::from_value::<PersonDef>(v.clone()).unwrap())
            .filter(|p| p.day.is_some())
            .collect()
    }

    /// A spot as the days see it: its kind, owner, hours and room (its own, else the room it
    /// stands in).
    struct Spot {
        spot: UseSpot,
        room: String,
    }

    fn spots(app: &mut App) -> Vec<Spot> {
        let mut q = app.world.query::<(&UseSpot, &GlobalTransform)>();
        let indoors = app.world.resource::<Indoors>();
        q.iter(&app.world)
            .map(|(s, g)| Spot {
                spot: s.clone(),
                room: if s.room.is_empty() {
                    indoors
                        .room_at(g.translation())
                        .map(|r| r.name.clone())
                        .unwrap_or_default()
                } else {
                    s.room.clone()
                },
            })
            .collect()
    }

    /// Every hour of every day of the week, everyone whose day has them asleep, at work or on
    /// watch finds a free place of their own (their bed, their household's, their workplace,
    /// a post of their watch) in the room their day names, after everyone before them took
    /// theirs: no household has more sleepers than beds, no two smiths share one anvil. Every
    /// other block (meals, the inn, wandering, worship) has somewhere to go: a spot of its
    /// kind in its room, or a room by that name to stand about in.
    #[test]
    fn everyone_has_a_bed_and_a_place_to_work() {
        let mut app = valley(false);
        let spots = spots(&mut app);
        let indoors = app.world.resource::<Indoors>();
        let people = people();
        assert!(people.len() >= 40, "{} people keep a day", people.len());
        // What is wrong, and when it first is.
        let mut wrong: std::collections::BTreeMap<String, String> = Default::default();
        for weekday in 0..7u64 {
            for half in 0..48 {
                let hour = half as f64 * 0.5 + 0.25;
                let mut taken = vec![false; spots.len()];
                for p in &people {
                    let day = p.day.as_ref().unwrap();
                    let Some(i) = day.block_at(hour, weekday % day.week.max(1) as u64) else {
                        continue;
                    };
                    let b = &day.blocks[i];
                    let id = p.npc_id();
                    let mut groups: Vec<&str> = p.groups.iter().map(String::as_str).collect();
                    if !p.household.is_empty() {
                        groups.push(&p.household);
                    }
                    let kinds = b.kinds();
                    let own = b.activity.own_only();
                    // Their own, then their household's or faction's, then anyone's.
                    let tier = |s: &Spot| {
                        if s.spot.owner == id {
                            Some(0)
                        } else if !s.spot.owner.is_empty() && groups.contains(&&*s.spot.owner) {
                            Some(1)
                        } else if s.spot.owner.is_empty() && !own {
                            Some(2)
                        } else {
                            None
                        }
                    };
                    let fits = |s: &Spot| {
                        kinds.contains(&s.spot.kind)
                            && s.spot.open_at(hour)
                            && (b.room.is_empty() || s.room.starts_with(&b.room))
                    };
                    let what = format!(
                        "{} ({}): {} in '{}'",
                        p.id,
                        p.name,
                        b.activity.name(),
                        b.room
                    );
                    let when = format!("from day {weekday} at {:.1}", hour - 0.25);
                    let mut fail = |why: &str| {
                        wrong
                            .entry(format!("{what}: {why}"))
                            .or_insert(when.clone());
                    };
                    if kinds.is_empty() {
                        continue;
                    }
                    if matches!(
                        b.activity,
                        Activity::Sleep | Activity::Work | Activity::Guard
                    ) {
                        let best = (0..spots.len())
                            .filter(|&k| !taken[k] && fits(&spots[k]))
                            .filter_map(|k| tier(&spots[k]).map(|t| (t, k)))
                            .min();
                        match best {
                            // With no room named, only a place of their very own keeps them
                            // from wandering off to any bed or post in the Valley.
                            Some((t, _)) if b.room.is_empty() && t > 0 => {
                                fail("no room, and no place of their own")
                            }
                            Some((_, k)) => taken[k] = true,
                            None => fail("no free place"),
                        }
                    } else if !spots.iter().any(|s| fits(s) && tier(s).is_some())
                        && (b.room.is_empty() || indoors.room(&b.room).is_none())
                    {
                        fail("nowhere to go");
                    }
                }
            }
        }
        let wrong: Vec<String> = wrong.iter().map(|(w, t)| format!("{w} ({t})")).collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Played: at three in the morning everyone home in bed, at ten everyone at work or on
    /// watch, each at a place of their own.
    #[test]
    fn the_valley_sleeps_at_night_and_works_by_day() {
        let mut app = valley(true);
        let check = |app: &mut App, hours: f64, want: &[Activity], label: &str| {
            app.world.write_message(WaitRequest { hours });
            // Placed at once, a hot-bunked bed handed on in the same step.
            app.update_n(5);
            let mut q = app
                .world
                .query::<(Entity, &Resident, &ResidentState, &Transform)>();
            let mut spots = app
                .world
                .query::<(Entity, &UseSpot, &GlobalTransform, Option<&SpotTaken>)>();
            let held: Vec<(Entity, DVec3, Entity, String)> = spots
                .iter(&app.world)
                .filter_map(|(e, s, g, t)| Some((t?.by, g.translation(), e, s.owner.clone())))
                .collect();
            let mut busy = 0;
            let mut idle: Vec<String> = Vec::new();
            for (e, r, st, t) in q.iter(&app.world) {
                if !want.contains(&st.activity) {
                    continue;
                }
                busy += 1;
                let at_it = held
                    .iter()
                    .find(|h| h.0 == e)
                    .is_some_and(|h| h.1.distance(t.translation) < 0.5);
                if st.phase != Phase::Using || !at_it {
                    idle.push(format!(
                        "{} {:?} {:?} at {:.1}",
                        r.id, st.activity, st.phase, t.translation
                    ));
                }
            }
            assert!(busy >= 35, "{label}: only {busy} of them");
            assert!(idle.is_empty(), "{label}:\n{}", idle.join("\n"));
        };
        // 9:00 on the first day to 3:00 the next, then on to 10:00.
        check(
            &mut app,
            18.0,
            &[Activity::Sleep],
            "at three in the morning",
        );
        check(
            &mut app,
            7.0,
            &[Activity::Work, Activity::Guard],
            "at ten in the morning",
        );
    }
}
