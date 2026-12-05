//! The village tavern on the market street: a timber-framed house over a stone undercroft, the
//! way a first-floor hall was built. Outside stone steps climb to the door of the common room
//! (tables, benches, the hearth, the bar) with the kitchen through a door behind the bar; a
//! stair along the back wall climbs to three rooms off a passage upstairs (two to let, one the
//! innkeepers'); stone stairs under a trap door in the kitchen go down to the cellar (barrels,
//! the cheese, a lantern on its hook, the coal store with its own door out the back). The
//! cellar sits on the ground rather than in it, so it needs no cut in the terrain.
//!
//! Every room is a seamless interior (a [`Room`] with [`Portal`]s), named as the quests and the
//! fire module use them: `tavern.common`, `tavern.kitchen`, `tavern.rooms` (upstairs),
//! `tavern.cellar`, `tavern.coal_store`. The timber rooms are [`FireRoom`]s with their boards
//! as [`RoomLining`]s, so the story's fire burns the house room by room.

use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::interior::{Portal, PortalKind, Room, RoomBox};
use engine::world::physics::{Collider, RigidBody};
use engine::world::{Combustible, Saved, SpotKind, UseSpot};
use engine_fire::rooms::{FireRoom, Flour, Lining, RoomLining};
use engine_fire::{BurnTime, Burning, Charring, FlameShape};
use engine_rpg::{ItemContainer, WorldItem};

use crate::stage::{Site, block, mat, prop, stage_id};

/// The tavern's middle on the ground, in the farm's frame: on the Valley's market street
/// (75, 0, 70 in the world), a short walk west of the farm.
pub const TAVERN: DVec3 = DVec3::new(-50.0, 0.0, 105.0);
/// Its outer half size (x, z), and the steps and landing out front.
pub const TAVERN_HALF: [f64; 2] = [7.6, 5.6];
/// Its name: quests and places call it so.
pub const TAVERN_NAME: &str = "tavern";
pub const COMMON: &str = "tavern.common";
pub const KITCHEN: &str = "tavern.kitchen";
pub const UPSTAIRS: &str = "tavern.rooms";
pub const CELLAR: &str = "tavern.cellar";
pub const COAL_STORE: &str = "tavern.coal_store";
/// The doors and props the quests find by name (and put their scripts on).
pub const COAL_STORE_DOOR: &str = "Coal store door";
pub const BACK_DOOR: &str = "Coal store back door";
pub const TRAP_DOOR: &str = "Cellar trap door";
pub const CHEESE_BARREL: &str = "Cheese barrel";
/// The innkeepers' household: their bed, the bar, the kitchen.
pub const HOUSEHOLD: &str = "household.tavern";
/// How much faster than real the house burns (the story's pace).
const FIRE_PACE: f32 = 3.0;

/// Floor levels: the cellar's on the ground, the common room's and the rooms upstairs'.
const CELLAR_Y: f64 = 0.0;
const HALL_Y: f64 = 2.5;
const UPPER_Y: f64 = 5.5;
/// Ceilings: under the hall's floor, under the upstairs floor, under the roof.
const CELLAR_TOP: f64 = 2.3;
const HALL_TOP: f64 = 5.3;
const UPPER_TOP: f64 = 7.9;
/// Outer half size of the house itself.
const HX: f64 = 7.0;
const HZ: f64 = 4.0;
/// Inside faces of the timber walls and of the stone ones.
const IX: f64 = 6.75;
const IZ: f64 = 3.75;
const SX: f64 = 6.6;
const SZ: f64 = 3.6;
/// The partition between the common room and the kitchen, x.
const PART_X: f64 = 2.0;

fn stone() -> StandardMaterial {
    mat(MaterialPreset::Cobblestone, [0.66, 0.63, 0.58])
}

fn flags() -> StandardMaterial {
    mat(MaterialPreset::Cobblestone, [0.5, 0.48, 0.45])
}

fn plaster() -> StandardMaterial {
    mat(MaterialPreset::Plaster, [0.93, 0.88, 0.78])
}

fn boards() -> StandardMaterial {
    mat(MaterialPreset::WoodPlanks, [0.62, 0.47, 0.34])
}

fn timber() -> StandardMaterial {
    mat(MaterialPreset::WoodPlanks, [0.33, 0.24, 0.17])
}

fn roof_tiles() -> StandardMaterial {
    mat(MaterialPreset::WoodPlanks, [0.42, 0.22, 0.17])
}

/// Builds in the tavern's frame (its middle on the ground), in the world.
struct Builder<'a, 'w, 's> {
    c: &'a mut Commands<'w, 's>,
    o: DVec3,
}

impl Builder<'_, '_, '_> {
    fn p(&self, x: f64, y: f64, z: f64) -> DVec3 {
        self.o + DVec3::new(x, y, z)
    }

    /// A solid box from its low and high corners.
    fn bx(&mut self, name: &str, lo: [f64; 3], hi: [f64; 3], m: StandardMaterial) -> Entity {
        let c = self.p(
            (lo[0] + hi[0]) * 0.5,
            (lo[1] + hi[1]) * 0.5,
            (lo[2] + hi[2]) * 0.5,
        );
        let size = [
            (hi[0] - lo[0]) as f32,
            (hi[1] - lo[1]) as f32,
            (hi[2] - lo[2]) as f32,
        ];
        block(self.c, name, c, size, 0.0, m)
    }

    /// A drawn box nothing collides with.
    fn deco(&mut self, name: &str, lo: [f64; 3], hi: [f64; 3], m: StandardMaterial) -> Entity {
        let c = self.p(
            (lo[0] + hi[0]) * 0.5,
            (lo[1] + hi[1]) * 0.5,
            (lo[2] + hi[2]) * 0.5,
        );
        prop(
            self.c,
            name,
            Transform::from_translation(c),
            Shape::Cuboid {
                size: [
                    (hi[0] - lo[0]) as f32,
                    (hi[1] - lo[1]) as f32,
                    (hi[2] - lo[2]) as f32,
                ],
            },
            m,
        )
    }

    /// A solid box that is part of a room's burnable lining.
    fn lined(&mut self, name: &str, lo: [f64; 3], hi: [f64; 3], m: StandardMaterial, room: &str) {
        let e = self.bx(name, lo, hi, m);
        self.c.entity(e).insert((
            RoomLining { room: room.into() },
            Charring {
                shrink: 0.0,
                char_secs: 60.0,
                ..Default::default()
            },
            Burning::default(),
        ));
    }

    /// A wall `t` thick across X (`axis` 2: at z = `at`, from x `from` to `to`) or across Z
    /// (`axis` 0: at x = `at`, from z `from` to `to`), from `y0` to `y1`, with rectangular
    /// holes `[a0, a1, b0, b1]` (along it, and up). `room`: whose lining it is, if it burns.
    #[allow(clippy::too_many_arguments)]
    fn wall(
        &mut self,
        name: &str,
        axis: usize,
        at: f64,
        (from, to): (f64, f64),
        (y0, y1): (f64, f64),
        t: f64,
        holes: &[[f64; 4]],
        m: StandardMaterial,
        room: Option<&str>,
    ) {
        let mut pieces: Vec<[f64; 4]> = Vec::new();
        let mut holes = holes.to_vec();
        holes.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut x = from;
        for h in &holes {
            pieces.push([x, h[0], y0, y1]);
            pieces.push([h[0], h[1], y0, h[2]]);
            pieces.push([h[0], h[1], h[3], y1]);
            x = h[1];
        }
        pieces.push([x, to, y0, y1]);
        for [a0, a1, b0, b1] in pieces {
            if a1 - a0 < 1e-3 || b1 - b0 < 1e-3 {
                continue;
            }
            let (lo, hi) = if axis == 0 {
                ([at - t * 0.5, b0, a0], [at + t * 0.5, b1, a1])
            } else {
                ([a0, b0, at - t * 0.5], [a1, b1, at + t * 0.5])
            };
            match room {
                Some(r) => self.lined(name, lo, hi, m, r),
                None => {
                    self.bx(name, lo, hi, m);
                }
            }
        }
    }

    /// A room of boxes (low and high corners), with its fire.
    fn room(&mut self, name: &str, boxes: &[([f64; 3], [f64; 3])], fire: FireRoom, ev: f32) {
        let (lo, hi) = boxes[0];
        let center = DVec3::new(
            (lo[0] + hi[0]) * 0.5,
            (lo[1] + hi[1]) * 0.5,
            (lo[2] + hi[2]) * 0.5,
        );
        let boxes = boxes
            .iter()
            .map(|(lo, hi)| RoomBox {
                center: Vec3::new(
                    ((lo[0] + hi[0]) * 0.5 - center.x) as f32,
                    ((lo[1] + hi[1]) * 0.5 - center.y) as f32,
                    ((lo[2] + hi[2]) * 0.5 - center.z) as f32,
                ),
                half_extents: Vec3::new(
                    ((hi[0] - lo[0]) * 0.5) as f32,
                    ((hi[1] - lo[1]) * 0.5) as f32,
                    ((hi[2] - lo[2]) * 0.5) as f32,
                ),
            })
            .collect();
        self.c.spawn((
            Name::new(name.to_string()),
            Transform::from_translation(self.o + center),
            Room {
                name: name.into(),
                boxes,
                indoor: true,
                reverb_s: if name == CELLAR || name == COAL_STORE {
                    0.9
                } else {
                    0.55
                },
                exposure_ev: ev,
                ..Default::default()
            },
            fire,
        ));
    }

    /// An opening: its middle, which way its front faces (yaw about Y from +Z; `up` lays it
    /// flat with its front up, turned by the yaw), half size, kind, how open, and the rooms in
    /// front and behind.
    #[allow(clippy::too_many_arguments)]
    fn portal(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        up: bool,
        half: [f32; 2],
        kind: PortalKind,
        open: f32,
        (front, back): (&str, &str),
    ) -> (Entity, Transform) {
        let rotation = if up {
            Quat::from_rotation_y(yaw_deg.to_radians())
                * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
        } else {
            Quat::from_rotation_y(yaw_deg.to_radians())
        };
        let t = Transform::from_translation(self.p(at[0], at[1], at[2])).with_rotation(rotation);
        let e = self
            .c
            .spawn((
                Name::new(name.to_string()),
                t,
                Portal {
                    kind,
                    half_size: Vec2::new(half[0], half[1]),
                    open,
                    glass: if kind == PortalKind::Window { 1.0 } else { 0.0 },
                    front: front.into(),
                    back: back.into(),
                },
            ))
            .id();
        (e, t)
    }

    /// A glazed window: the pane (dark glass) and the portal.
    #[allow(clippy::too_many_arguments)]
    fn window(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        half: [f32; 2],
        (front, back): (&str, &str),
    ) {
        let (_, t) = self.portal(
            name,
            at,
            yaw_deg,
            false,
            half,
            PortalKind::Window,
            0.0,
            (front, back),
        );
        prop(
            self.c,
            "tavern window pane",
            t,
            Shape::Cuboid {
                size: [half[0] * 2.0, half[1] * 2.0, 0.03],
            },
            StandardMaterial::hex(0x2a3a40)
                .with_roughness(0.06)
                .with_metallic(0.5),
        );
        // Mullions: a cross of dark timber.
        for (sx, sy) in [(0.05, half[1] * 2.0), (half[0] * 2.0, 0.05)] {
            prop(
                self.c,
                "tavern window mullion",
                t,
                Shape::Cuboid {
                    size: [sx, sy, 0.08],
                },
                timber(),
            );
        }
    }

    /// A spot where people sit, sleep, serve or lean (the NPC module's days use them).
    fn spot(&mut self, name: &str, at: [f64; 3], facing: Vec3, s: UseSpot) {
        self.c.spawn((
            Name::new(name.to_string()),
            Transform::from_translation(self.p(at[0], at[1], at[2]))
                .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z))),
            s,
        ));
    }

    /// Furniture that burns: a box with its fuel.
    fn furniture(&mut self, name: &str, lo: [f64; 3], hi: [f64; 3], kg: f32, solid: bool) {
        let e = if solid {
            self.bx(name, lo, hi, boards())
        } else {
            self.deco(name, lo, hi, boards())
        };
        let (x, y, z) = (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
        let faces = (2.0 * (x * y + y * z + x * z)) as f32;
        self.c.entity(e).insert((
            Combustible {
                fuel_kg: kg,
                moisture: 0.08,
                ignition_c: 300.0,
                ..Default::default()
            },
            BurnTime::wood(kg, faces),
            FlameShape {
                radius: ((x.max(z)) * 0.5).max(0.3) as f32,
                height: (1.2 + kg / 40.0).min(2.6),
                offset: [0.0, -(y as f32) * 0.5, 0.0],
            },
            Charring {
                shrink: 0.15,
                char_secs: 40.0,
                ..Default::default()
            },
        ));
    }

    fn light(&mut self, name: &str, at: [f64; 3], lm: f32, range: f32, color: [f32; 3]) {
        self.c.spawn((
            Name::new(name.to_string()),
            Transform::from_translation(self.p(at[0], at[1], at[2])),
            PointLight {
                color,
                intensity_lm: lm,
                range,
                radius: 0.06,
            },
        ));
    }

    /// Something to pick up, kept in saves.
    fn item(&mut self, name: &str, id: &str, count: u32, at: [f64; 3], yaw_deg: f32) {
        self.c.spawn((
            Name::new(name.to_string()),
            Transform::from_translation(self.p(at[0], at[1], at[2]))
                .with_rotation(Quat::from_rotation_y(yaw_deg.to_radians())),
            WorldItem::new(id, count),
            stage_id(name),
            Saved,
        ));
    }

    /// A door that opens, hung in a portal, kept in saves.
    #[allow(clippy::too_many_arguments)]
    fn door(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        half: [f32; 2],
        swing_deg: f32,
        open: bool,
        rooms: (&str, &str),
    ) -> Entity {
        self.hung(name, at, yaw_deg, false, half, swing_deg, open, rooms)
    }

    /// A trap door: a door laid flat in a floor with its front up, hinged on the edge the yaw
    /// turns its left to, swinging up `swing_deg` when open.
    #[allow(clippy::too_many_arguments)]
    fn hatch(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        half: [f32; 2],
        swing_deg: f32,
        open: bool,
        rooms: (&str, &str),
    ) -> Entity {
        self.hung(name, at, yaw_deg, true, half, swing_deg, open, rooms)
    }

    #[allow(clippy::too_many_arguments)]
    fn hung(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        up: bool,
        half: [f32; 2],
        swing_deg: f32,
        open: bool,
        rooms: (&str, &str),
    ) -> Entity {
        let (e, t) = self.portal(
            name,
            at,
            yaw_deg,
            up,
            half,
            PortalKind::Door,
            if open { 1.0 } else { 0.0 },
            rooms,
        );
        self.c.entity(e).insert((stage_id(name), Saved));
        crate::doors::hang(
            self.c,
            e,
            &t,
            Vec2::new(half[0], half[1]),
            swing_deg,
            timber(),
            open,
        );
        e
    }
}

/// The tavern in the world (after the farm has moved to its [`Site`]).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        let mut b = Builder {
            c: &mut commands,
            o: site.at(TAVERN),
        };
        rooms(&mut b);
        undercroft(&mut b);
        hall(&mut b);
        upstairs(&mut b);
        roof(&mut b);
        steps(&mut b);
        common_room(&mut b);
        kitchen(&mut b);
        cellar(&mut b);
        bedrooms(&mut b);
        b.c.spawn((
            Name::new(TAVERN_NAME),
            Transform::from_translation(site.at(TAVERN)),
        ));
    }
    queue.apply(world);
}

fn rooms(b: &mut Builder) {
    let timber_room = FireRoom {
        lining: Lining::Timber,
        lining_kg_m2: 10.0,
        pace: FIRE_PACE,
    };
    let stone_room = FireRoom {
        lining: Lining::Stone,
        lining_kg_m2: 0.0,
        pace: FIRE_PACE,
    };
    b.room(
        COMMON,
        &[([-IX, HALL_Y, -IZ], [PART_X - 0.1, HALL_TOP, IZ])],
        timber_room,
        -1.0,
    );
    b.room(
        KITCHEN,
        &[([PART_X + 0.1, HALL_Y, -IZ], [IX, HALL_TOP, IZ])],
        timber_room,
        -1.0,
    );
    b.room(
        UPSTAIRS,
        &[([-IX, UPPER_Y, -IZ], [IX, UPPER_TOP, IZ])],
        timber_room,
        -1.2,
    );
    // The cellar is the undercroft but for the coal store in its back west corner.
    b.room(
        CELLAR,
        &[
            ([-3.35, CELLAR_Y, -SZ], [SX, CELLAR_TOP, SZ]),
            ([-SX, CELLAR_Y, -SZ], [-3.35, CELLAR_TOP, 0.35]),
        ],
        stone_room,
        -2.0,
    );
    b.room(
        COAL_STORE,
        &[([-SX, CELLAR_Y, 0.65], [-3.65, CELLAR_TOP, SZ])],
        stone_room,
        -2.5,
    );
}

/// The stone undercroft: walls, flagged floor, the coal store's walls, vents.
fn undercroft(b: &mut Builder) {
    let t = HX - SX;
    // Front and back walls run the full width; the ends fit between them.
    let vent_front = [2.5, 3.3, 1.7, 2.1];
    b.wall(
        "tavern cellar wall",
        2,
        -HZ + t * 0.5,
        (-HX, HX),
        (CELLAR_Y, CELLAR_TOP),
        t,
        &[vent_front],
        stone(),
        None,
    );
    // The coal store's door out the back, and a vent.
    let coal_door = [-5.6, -4.6, CELLAR_Y, 1.9];
    let vent_back = [1.0, 1.8, 1.7, 2.1];
    b.wall(
        "tavern cellar wall",
        2,
        HZ - t * 0.5,
        (-HX, HX),
        (CELLAR_Y, CELLAR_TOP),
        t,
        &[coal_door, vent_back],
        stone(),
        None,
    );
    for x in [-HX + t * 0.5, HX - t * 0.5] {
        b.wall(
            "tavern cellar wall",
            0,
            x,
            (-SZ, SZ),
            (CELLAR_Y, CELLAR_TOP),
            t,
            &[],
            stone(),
            None,
        );
    }
    b.bx(
        "tavern cellar floor",
        [-SX, CELLAR_Y - 0.1, -SZ],
        [SX, CELLAR_Y + 0.04, SZ],
        flags(),
    );
    // The coal store: a stone wall along z 0.5 and one along x -3.5 with a doorway.
    b.wall(
        "tavern coal store wall",
        2,
        0.5,
        (-SX, -3.35),
        (CELLAR_Y, CELLAR_TOP),
        0.3,
        &[],
        stone(),
        None,
    );
    b.wall(
        "tavern coal store wall",
        0,
        -3.5,
        (0.35, SZ),
        (CELLAR_Y, CELLAR_TOP),
        0.3,
        &[[1.2, 2.1, CELLAR_Y, 1.9]],
        stone(),
        None,
    );
    // Vents: open slits, light and air in.
    b.portal(
        "tavern cellar vent",
        [2.9, 1.9, -HZ + t * 0.5],
        0.0,
        false,
        [0.4, 0.2],
        PortalKind::Opening,
        1.0,
        (CELLAR, ""),
    );
    b.portal(
        "tavern cellar back vent",
        [1.4, 1.9, HZ - t * 0.5],
        0.0,
        false,
        [0.4, 0.2],
        PortalKind::Opening,
        1.0,
        ("", CELLAR),
    );
    // Doors: into the coal store (open; the quest shuts the rat in with it), and from it out
    // the back (shut: the way out when the house burns).
    b.door(
        COAL_STORE_DOOR,
        [-3.5, CELLAR_Y + 0.95, 1.65],
        90.0,
        [0.45, 0.95],
        -90.0,
        true,
        (CELLAR, COAL_STORE),
    );
    b.door(
        BACK_DOOR,
        [-5.1, CELLAR_Y + 0.95, HZ - t * 0.5],
        0.0,
        [0.5, 0.95],
        95.0,
        false,
        ("", COAL_STORE),
    );
    // The arches' piers down the middle hold the hall floor.
    for x in [-1.2, 2.0] {
        b.bx(
            "tavern cellar pier",
            [x - 0.25, CELLAR_Y, -0.25],
            [x + 0.25, CELLAR_TOP, 0.25],
            stone(),
        );
    }
}

/// The common room's and kitchen's floor (over the cellar), walls and partition.
fn hall(b: &mut Builder) {
    let y0 = CELLAR_TOP;
    // Floor boards with the hole for the cellar stair (x 5.6 .. IX, z -0.5 .. 1.9).
    b.lined(
        "tavern hall floor",
        [-IX, y0, -IZ],
        [PART_X, HALL_Y, IZ],
        boards(),
        COMMON,
    );
    for (lo, hi) in [
        ([PART_X, y0, -IZ], [5.6, HALL_Y, IZ]),
        ([5.6, y0, -IZ], [IX, HALL_Y, -0.5]),
        ([5.6, y0, 1.9], [IX, HALL_Y, IZ]),
    ] {
        b.lined("tavern kitchen floor", lo, hi, boards(), KITCHEN);
    }
    let t = HX - IX;
    let wy = (y0, HALL_TOP);
    // Front: the door, two windows in the common room, one in the kitchen.
    let door = [-4.1, -2.9, HALL_Y, HALL_Y + 2.1];
    let win = |a: f64| [a - 0.5, a + 0.5, HALL_Y + 0.95, HALL_Y + 2.0];
    b.wall(
        "tavern front wall",
        2,
        -HZ + t * 0.5,
        (-HX, PART_X),
        wy,
        t,
        &[door, win(-6.0 + 0.3), win(-0.5)],
        plaster(),
        Some(COMMON),
    );
    b.wall(
        "tavern front wall",
        2,
        -HZ + t * 0.5,
        (PART_X, HX),
        wy,
        t,
        &[win(4.5)],
        plaster(),
        Some(KITCHEN),
    );
    b.wall(
        "tavern back wall",
        2,
        HZ - t * 0.5,
        (-HX, PART_X),
        wy,
        t,
        &[win(-1.0)],
        plaster(),
        Some(COMMON),
    );
    b.wall(
        "tavern back wall",
        2,
        HZ - t * 0.5,
        (PART_X, HX),
        wy,
        t,
        &[win(4.0)],
        plaster(),
        Some(KITCHEN),
    );
    b.wall(
        "tavern west wall",
        0,
        -HX + t * 0.5,
        (-IZ, IZ),
        wy,
        t,
        &[],
        plaster(),
        Some(COMMON),
    );
    b.wall(
        "tavern east wall",
        0,
        HX - t * 0.5,
        (-IZ, IZ),
        wy,
        t,
        &[[-2.5, -1.5, HALL_Y + 0.95, HALL_Y + 2.0]],
        plaster(),
        Some(KITCHEN),
    );
    // The partition, with the kitchen door behind the bar's end.
    b.wall(
        "tavern partition",
        0,
        PART_X,
        (-IZ, IZ),
        (HALL_Y, HALL_TOP),
        0.2,
        &[[-2.6, -1.6, HALL_Y, HALL_Y + 2.1]],
        boards(),
        Some(KITCHEN),
    );
    // Windows (glazed) and doors.
    for (x, room) in [(-5.7, COMMON), (-0.5, COMMON), (4.5, KITCHEN)] {
        b.window(
            "tavern front window",
            [x, HALL_Y + 1.475, -HZ + t * 0.5],
            0.0,
            [0.5, 0.525],
            (room, ""),
        );
    }
    for (x, room) in [(-1.0, COMMON), (4.0, KITCHEN)] {
        b.window(
            "tavern back window",
            [x, HALL_Y + 1.475, HZ - t * 0.5],
            0.0,
            [0.5, 0.525],
            ("", room),
        );
    }
    b.window(
        "tavern kitchen east window",
        [HX - t * 0.5, HALL_Y + 1.475, -2.0],
        90.0,
        [0.5, 0.525],
        ("", KITCHEN),
    );
    b.door(
        "tavern front door",
        [-3.5, HALL_Y + 1.05, -HZ + t * 0.5],
        0.0,
        [0.6, 1.05],
        100.0,
        true,
        (COMMON, ""),
    );
    b.door(
        "tavern kitchen door",
        [PART_X, HALL_Y + 1.05, -2.1],
        90.0,
        [0.5, 1.05],
        95.0,
        true,
        (KITCHEN, COMMON),
    );
    // Half-timbering on the outside: posts, the sill, the floor line, the plate.
    let dark = timber();
    for (x, z) in [(-HX, -HZ), (HX, -HZ), (-HX, HZ), (HX, HZ)] {
        b.deco(
            "tavern corner post",
            [x - 0.16, CELLAR_TOP, z - 0.16],
            [x + 0.16, UPPER_TOP + 0.2, z + 0.16],
            dark,
        );
    }
    for z in [-HZ - 0.03, HZ + 0.03] {
        for (y, h) in [(CELLAR_TOP, 0.22), (HALL_TOP, 0.2), (UPPER_TOP, 0.2)] {
            b.deco(
                "tavern beam",
                [-HX - 0.05, y, z - 0.06],
                [HX + 0.05, y + h, z + 0.06],
                dark,
            );
        }
        for x in [-4.8, -2.3, PART_X, 5.4] {
            b.deco(
                "tavern stud",
                [x - 0.09, CELLAR_TOP, z - 0.05],
                [x + 0.09, UPPER_TOP, z + 0.05],
                dark,
            );
        }
    }
    for x in [-HX - 0.03, HX + 0.03] {
        for (y, h) in [(CELLAR_TOP, 0.22), (HALL_TOP, 0.2), (UPPER_TOP, 0.2)] {
            b.deco(
                "tavern beam",
                [x - 0.06, y, -HZ - 0.05],
                [x + 0.06, y + h, HZ + 0.05],
                dark,
            );
        }
    }
    // Ceiling joists in the common room.
    for k in 0..6 {
        let x = -6.2 + f64::from(k) * 1.6;
        b.deco(
            "tavern joist",
            [x - 0.09, HALL_TOP - 0.18, -IZ],
            [x + 0.09, HALL_TOP, IZ],
            dark,
        );
    }
}

/// The upstairs floor (with the stairwell), walls, passage and partitions.
fn upstairs(b: &mut Builder) {
    // Floor with the stairwell over the stair (x -IX .. -3.5, z 2.75 .. IZ).
    b.lined(
        "tavern upstairs floor",
        [-IX, HALL_TOP, -IZ],
        [IX, UPPER_Y, 2.75],
        boards(),
        UPSTAIRS,
    );
    b.lined(
        "tavern upstairs floor",
        [-3.5, HALL_TOP, 2.75],
        [IX, UPPER_Y, IZ],
        boards(),
        UPSTAIRS,
    );
    let t = HX - IX;
    let wy = (HALL_TOP, UPPER_TOP);
    let win = |a: f64| [a - 0.45, a + 0.45, UPPER_Y + 0.9, UPPER_Y + 1.8];
    b.wall(
        "tavern upstairs wall",
        2,
        -HZ + t * 0.5,
        (-HX, HX),
        wy,
        t,
        &[win(-4.0), win(0.4), win(4.6)],
        plaster(),
        Some(UPSTAIRS),
    );
    b.wall(
        "tavern upstairs wall",
        2,
        HZ - t * 0.5,
        (-HX, HX),
        wy,
        t,
        &[win(3.0)],
        plaster(),
        Some(UPSTAIRS),
    );
    for x in [-HX + t * 0.5, HX - t * 0.5] {
        b.wall(
            "tavern upstairs wall",
            0,
            x,
            (-IZ, IZ),
            wy,
            t,
            &[],
            plaster(),
            Some(UPSTAIRS),
        );
    }
    for x in [-4.0, 0.4, 4.6] {
        b.window(
            "tavern upstairs window",
            [x, UPPER_Y + 1.35, -HZ + t * 0.5],
            0.0,
            [0.45, 0.45],
            (UPSTAIRS, ""),
        );
    }
    b.window(
        "tavern upstairs back window",
        [3.0, UPPER_Y + 1.35, HZ - t * 0.5],
        0.0,
        [0.45, 0.45],
        ("", UPSTAIRS),
    );
    // The passage wall with three doorways, and the partitions between the rooms.
    let doorway = |a: f64| [a - 0.45, a + 0.45, UPPER_Y, UPPER_Y + 2.0];
    b.wall(
        "tavern passage wall",
        2,
        1.5,
        (-IX, IX),
        (UPPER_Y, UPPER_TOP),
        0.12,
        &[doorway(-3.2), doorway(1.3), doorway(5.6)],
        boards(),
        Some(UPSTAIRS),
    );
    for x in [-2.2, 2.2] {
        b.wall(
            "tavern room partition",
            0,
            x,
            (-IZ, 1.44),
            (UPPER_Y, UPPER_TOP),
            0.12,
            &[],
            boards(),
            Some(UPSTAIRS),
        );
    }
    // Rails round the stairwell.
    b.bx(
        "tavern stairwell rail",
        [-5.9, UPPER_Y, 2.68],
        [-3.5, UPPER_Y + 1.0, 2.76],
        timber(),
    );
    b.bx(
        "tavern stairwell rail",
        [-3.58, UPPER_Y, 2.68],
        [-3.5, UPPER_Y + 1.0, IZ],
        timber(),
    );
    // The ceiling under the roof.
    b.lined(
        "tavern ceiling",
        [-HX, UPPER_TOP, -HZ],
        [HX, UPPER_TOP + 0.2, HZ],
        boards(),
        UPSTAIRS,
    );
    // The stairwell's opening between the common room and the passage.
    b.portal(
        "tavern stairwell",
        [-5.1, HALL_TOP + 0.1, 3.25],
        0.0,
        true,
        [1.55, 0.5],
        PortalKind::Opening,
        1.0,
        (UPSTAIRS, COMMON),
    );
}

/// A pitched roof with its ridge along X, gable ends, and the chimney.
fn roof(b: &mut Builder) {
    let eaves = UPPER_TOP + 0.2;
    let pitch = 40f64.to_radians();
    let run = HZ + 0.6;
    let rise = run * pitch.tan();
    let slope = run / pitch.cos();
    for side in [-1.0f64, 1.0] {
        let center = b.p(0.0, eaves + rise * 0.5, side * run * 0.5);
        prop(
            b.c,
            "tavern roof",
            Transform::from_translation(center)
                .with_rotation(Quat::from_rotation_x((side * pitch) as f32)),
            Shape::Cuboid {
                size: [(HX * 2.0 + 1.0) as f32, 0.16, slope as f32],
            },
            roof_tiles(),
        );
    }
    b.deco(
        "tavern ridge",
        [-HX - 0.5, eaves + rise - 0.05, -0.12],
        [HX + 0.5, eaves + rise + 0.12, 0.12],
        timber(),
    );
    // Gable ends in plaster, stepped under the slopes.
    let steps = 8;
    for x in [-HX + 0.12, HX - 0.12] {
        for k in 0..steps {
            let y = eaves + rise * f64::from(k) / f64::from(steps);
            let h = rise / f64::from(steps);
            let half = HZ * (1.0 - (f64::from(k) + 0.5) / f64::from(steps));
            b.deco(
                "tavern gable",
                [x - 0.12, y, -half],
                [x + 0.12, y + h, half],
                plaster(),
            );
        }
    }
    // The chimney up the west end, from the common room's hearth.
    b.bx(
        "tavern chimney",
        [-HX - 0.4, HALL_TOP, -0.6],
        [-HX + 0.6, eaves + rise + 1.0, 0.6],
        stone(),
    );
}

/// Stone steps up the front to a landing at the door.
fn steps(b: &mut Builder) {
    let (z0, z1) = (-HZ - 1.3, -HZ);
    // A landing wide enough for a few to stand at the door (the grey coats come in pairs),
    // and the flight down toward the east from its end.
    let top_x = -1.7;
    b.bx(
        "tavern landing",
        [-5.3, 0.0, z0],
        [top_x, HALL_Y, z1],
        stone(),
    );
    let n = 11;
    let rise = HALL_Y / f64::from(n + 1);
    for k in 0..n {
        let top = HALL_Y - rise * f64::from(k + 1);
        let x = top_x + 0.3 * f64::from(k);
        b.bx("tavern step", [x, 0.0, z0], [x + 0.3, top, z1], stone());
    }
    // A rail along the open side.
    let len = 0.3 * f64::from(n);
    let a = (HALL_Y / len).atan();
    prop(
        b.c,
        "tavern step rail",
        Transform::from_translation(b.p(top_x + len * 0.5, HALL_Y * 0.5 + 0.95, z0 + 0.05))
            .with_rotation(Quat::from_rotation_z(-a as f32)),
        Shape::Cuboid {
            size: [(len / a.cos()) as f32, 0.07, 0.07],
        },
        timber(),
    );
    for k in [0, 5, 10] {
        let x = top_x + 0.3 * f64::from(k) + 0.15;
        let top = HALL_Y - rise * f64::from(k + 1);
        b.deco(
            "tavern step post",
            [x - 0.04, top, z0 + 0.01],
            [x + 0.04, top + 0.95 + 0.1, z0 + 0.09],
            timber(),
        );
    }
    // The sign over the door.
    b.deco(
        "tavern sign",
        [-3.9, HALL_TOP - 0.55, -HZ - 0.5],
        [-3.1, HALL_TOP - 0.05, -HZ - 0.45],
        mat(MaterialPreset::WoodPlanks, [0.55, 0.36, 0.2]),
    );
    b.deco(
        "tavern sign bracket",
        [-3.52, HALL_TOP - 0.05, -HZ - 0.55],
        [-3.48, HALL_TOP, -HZ],
        timber(),
    );
}

/// Tables and benches, the hearth, the bar, the stair up.
fn common_room(b: &mut Builder) {
    let y = HALL_Y;
    // The hearth on the west wall, its fire, its glow.
    b.bx(
        "tavern hearth",
        [-IX, y, -1.0],
        [-6.05, HALL_TOP, 1.0],
        stone(),
    );
    b.deco(
        "tavern hearth fire",
        [-6.1, y + 0.05, -0.45],
        [-5.95, y + 0.45, 0.45],
        StandardMaterial::hex(0x2a1a10).with_emissive([1.0, 0.42, 0.12], 2.5),
    );
    b.light(
        "tavern hearth glow",
        [-5.7, y + 0.6, 0.0],
        1600.0,
        7.0,
        [1.0, 0.5, 0.22],
    );
    for (x, z) in [(-1.6, -3.2), (-4.0, 1.7)] {
        b.light(
            "tavern lamp",
            [x, y + 2.3, z],
            900.0,
            7.0,
            [1.0, 0.72, 0.42],
        );
    }
    // Three tables with benches either side; a chair spot at each bench place.
    for (k, (tx, tz)) in [(-4.2, -2.2), (-1.4, -2.2), (-1.8, 1.0)]
        .into_iter()
        .enumerate()
    {
        b.furniture(
            "tavern table",
            [tx - 0.8, y, tz - 0.42],
            [tx + 0.8, y + 0.76, tz + 0.42],
            30.0,
            true,
        );
        for side in [-1.0f64, 1.0] {
            let bz = tz + side * 0.72;
            b.furniture(
                "tavern bench",
                [tx - 0.75, y, bz - 0.15],
                [tx + 0.75, y + 0.45, bz + 0.15],
                12.0,
                false,
            );
            for along in [-0.4, 0.4] {
                // Seated facing the table: the spot 0.38 m in front of the seat's middle.
                let at = [tx + along, y, bz - side * 0.38];
                b.spot(
                    &format!(
                        "tavern seat {}",
                        k * 4 + (side > 0.0) as usize * 2 + (along > 0.0) as usize
                    ),
                    at,
                    Vec3::new(0.0, 0.0, -side as f32),
                    UseSpot {
                        kind: SpotKind::Chair,
                        action: "sit".into(),
                        room: COMMON.into(),
                        ..Default::default()
                    },
                );
            }
        }
    }
    // The bar along the partition: the counter, barrels behind it, the innkeeper's place.
    b.furniture(
        "tavern bar",
        [0.6, y, -1.0],
        [1.1, y + 1.05, 2.6],
        40.0,
        true,
    );
    b.deco(
        "tavern bar top",
        [0.55, y + 1.05, -1.05],
        [1.15, y + 1.1, 2.65],
        timber(),
    );
    for z in [0.2, 1.0, 1.8] {
        b.furniture(
            "tavern ale barrel",
            [1.45, y, z - 0.3],
            [1.85, y + 0.8, z + 0.3],
            15.0,
            true,
        );
    }
    b.spot(
        "tavern bar spot",
        [1.35, y, -0.6],
        Vec3::NEG_X,
        UseSpot {
            kind: SpotKind::Counter,
            owner: HOUSEHOLD.into(),
            room: COMMON.into(),
            hours: [7.0, 23.5],
            ..Default::default()
        },
    );
    // Somewhere to lean at the bar's front, and by the hearth.
    for (name, at, face) in [
        ("tavern bar lean", [0.2, y, 1.6], Vec3::X),
        ("tavern hearth lean", [-5.6, y, -1.6], Vec3::Z),
    ] {
        b.spot(
            name,
            at,
            face,
            UseSpot {
                kind: SpotKind::Lean,
                action: "lean".into(),
                room: COMMON.into(),
                ..Default::default()
            },
        );
    }
    // The stair to the rooms: up along the back wall, toward the west.
    let n = 15;
    let rise = (UPPER_Y - HALL_Y) / f64::from(n);
    for k in 0..n {
        let x1 = -2.5 - 0.27 * f64::from(k);
        let top = HALL_Y + rise * f64::from(k + 1);
        b.lined(
            "tavern stair",
            [x1 - 0.27, top - 0.2, 2.75],
            [x1, top, IZ],
            timber(),
            COMMON,
        );
    }
    // A string under the steps, so the stair reads as one piece.
    let len = 0.27 * f64::from(n);
    let a = ((UPPER_Y - HALL_Y) / len).atan();
    prop(
        b.c,
        "tavern stair string",
        Transform::from_translation(b.p(-2.5 - len * 0.5, (HALL_Y + UPPER_Y) * 0.5 - 0.2, 2.72))
            .with_rotation(Quat::from_rotation_z(a as f32)),
        Shape::Cuboid {
            size: [(len / a.cos()) as f32, 0.3, 0.06],
        },
        timber(),
    );
    // On the tables: a jug, bread.
    b.item("tavern table jug", "ale", 1, [-1.2, y + 0.78, -2.1], 0.0);
    b.item(
        "tavern table bread",
        "festival_bread",
        1,
        [-4.0, y + 0.8, -2.3],
        0.0,
    );
}

/// The kitchen: the oven and hearth, the work table, flour, the trap door and the stair down.
fn kitchen(b: &mut Builder) {
    let y = HALL_Y;
    b.bx(
        "tavern kitchen hearth",
        [2.3, y, 2.9],
        [3.7, y + 1.4, IZ],
        stone(),
    );
    b.deco(
        "tavern kitchen fire",
        [2.6, y + 0.1, 2.85],
        [3.4, y + 0.5, 2.9],
        StandardMaterial::hex(0x2a1a10).with_emissive([1.0, 0.45, 0.15], 2.0),
    );
    b.light(
        "tavern kitchen glow",
        [3.0, y + 0.8, 2.4],
        1100.0,
        6.0,
        [1.0, 0.55, 0.25],
    );
    b.light(
        "tavern kitchen lamp",
        [4.2, y + 2.3, -1.0],
        700.0,
        6.0,
        [1.0, 0.72, 0.42],
    );
    b.furniture(
        "tavern kitchen table",
        [3.5, y, -1.6],
        [5.0, y + 0.85, -0.6],
        25.0,
        true,
    );
    b.spot(
        "tavern kitchen table spot",
        [4.25, y, -0.2],
        Vec3::NEG_Z,
        UseSpot {
            kind: SpotKind::Workbench,
            owner: HOUSEHOLD.into(),
            room: KITCHEN.into(),
            hours: [6.0, 22.0],
            ..Default::default()
        },
    );
    b.spot(
        "tavern kitchen hearth spot",
        [3.0, y, 2.2],
        Vec3::Z,
        UseSpot {
            kind: SpotKind::Hearth,
            owner: HOUSEHOLD.into(),
            room: KITCHEN.into(),
            ..Default::default()
        },
    );
    // Flour sacks by the back wall (they flash in a fire).
    for (k, x) in [4.4, 5.0].into_iter().enumerate() {
        let e = b.deco(
            "tavern flour sack",
            [x - 0.25, y, 3.2],
            [x + 0.25, y + 0.7, 3.65],
            mat(MaterialPreset::Plaster, [0.86, 0.8, 0.68]),
        );
        b.c.entity(e).insert(Flour {
            kg: 40.0 - k as f32 * 10.0,
            ..Default::default()
        });
    }
    // The trap door over the stair down: flush with the floor while shut (you can stand on
    // it), hinged along the east wall, and lifted up against it when open.
    b.hatch(
        TRAP_DOOR,
        [6.175, HALL_Y - 0.03, 0.7],
        180.0,
        [0.575, 1.2],
        86.0,
        false,
        (KITCHEN, CELLAR),
    );
    let n = 9;
    let rise = (HALL_Y - CELLAR_Y) / f64::from(n + 1);
    for k in 0..n {
        let z = -0.5 + 0.26 * f64::from(k);
        let top = HALL_Y - rise * f64::from(k + 1);
        b.bx(
            "tavern cellar stair",
            [5.6, CELLAR_Y, z],
            [SX, top, z + 0.26],
            stone(),
        );
    }
    // A rail along the hole's open side.
    b.bx(
        "tavern trap rail",
        [5.52, HALL_Y, -0.2],
        [5.6, HALL_Y + 0.95, 1.9],
        timber(),
    );
}

/// The cellar: barrels, the cheese, the lantern on its hook, coal in the coal store.
fn cellar(b: &mut Builder) {
    let y = CELLAR_Y + 0.04;
    let barrel = mat(MaterialPreset::WoodPlanks, [0.48, 0.34, 0.22]);
    // Racks of barrels along the front wall, on their sides.
    for k in 0..5 {
        let x = -5.8 + f64::from(k) * 1.0;
        for (row, h) in [(0, 0.0), (1, 0.72)] {
            if row == 1 && k % 2 == 1 {
                continue;
            }
            commands_barrel(
                b,
                "tavern cellar barrel",
                [x, y + 0.36 + h, -SZ + 0.55],
                &barrel,
            );
        }
    }
    // Standing barrels in the middle, a gap to jump between two stacks.
    for (x, z) in [
        (-1.8, -0.6),
        (-1.0, -0.6),
        (0.6, 1.4),
        (0.6, 2.2),
        (3.8, 2.6),
    ] {
        b.bx(
            "tavern cellar barrel",
            [x - 0.32, y, z - 0.32],
            [x + 0.32, y + 0.85, z + 0.32],
            barrel,
        );
    }
    // The cheese barrel, the rat's.
    let cheese = b.bx(CHEESE_BARREL, [2.6, y, -2.9], [3.3, y + 0.9, -2.2], barrel);
    b.c.entity(cheese).insert((
        stage_id(CHEESE_BARREL),
        Saved,
        ItemContainer::with_loot(CHEESE_BARREL, "cellar_crate"),
    ));
    b.item(
        "cellar cheese",
        "cheese_wedge",
        1,
        [2.95, y + 0.95, -2.55],
        30.0,
    );
    // Shelving to crawl under along the back.
    b.bx(
        "tavern cellar shelf",
        [1.9, y + 0.75, 2.9],
        [4.9, y + 0.8, SZ],
        barrel,
    );
    for x in [1.95, 4.85] {
        b.bx(
            "tavern cellar shelf leg",
            [x - 0.04, y, 2.92],
            [x + 0.04, y + 1.6, 2.98],
            barrel,
        );
    }
    b.bx(
        "tavern cellar shelf",
        [1.9, y + 1.5, 2.9],
        [4.9, y + 1.55, SZ],
        barrel,
    );
    // The lantern on its hook by the stair's foot, lit; a dim glow from the vents.
    b.deco(
        "Cellar lantern hook",
        [5.5, 1.95, 2.3],
        [5.55, 2.25, 2.35],
        timber(),
    );
    b.item("Cellar lantern", "lantern", 1, [5.52, 1.7, 2.32], 0.0);
    b.light(
        "tavern cellar lantern light",
        [5.4, 1.8, 2.2],
        260.0,
        6.0,
        [1.0, 0.7, 0.4],
    );
    // The coal store: a heap, a chute's mouth under the back door's lintel.
    prop(
        b.c,
        "tavern coal heap",
        Transform::from_translation(b.p(-5.6, y + 0.2, 2.8)).with_scale(Vec3::new(1.4, 0.5, 1.0)),
        Shape::Sphere {
            radius: 0.8,
            segments: 0,
        },
        StandardMaterial::hex(0x111214).with_roughness(0.7),
    );
}

/// A barrel on its side along Z.
fn commands_barrel(b: &mut Builder, name: &str, at: [f64; 3], m: &StandardMaterial) {
    let e = prop(
        b.c,
        name,
        Transform::from_translation(b.p(at[0], at[1], at[2]))
            .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        Shape::Cylinder {
            radius: 0.36,
            height: 0.95,
            segments: 0,
        },
        *m,
    );
    b.c.entity(e).insert((
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(0.36, 0.475, 0.36)),
    ));
}

/// Three rooms upstairs: two to let, the east one the innkeepers'.
fn bedrooms(b: &mut Builder) {
    let y = UPPER_Y;
    for (k, x) in [-5.6, -1.0, 3.4].into_iter().enumerate() {
        let owner = if k == 2 { HOUSEHOLD } else { "" };
        // A bed against the front wall, drawn half a meter high but solid only to 0.3 m.
        let (z0, z1) = (-IZ, -IZ + 2.0);
        b.furniture(
            "tavern bed",
            [x - 0.5, y, z0],
            [x + 0.5, y + 0.3, z1],
            25.0,
            true,
        );
        b.deco(
            "tavern bed blanket",
            [x - 0.48, y + 0.3, z0 + 0.35],
            [x + 0.48, y + 0.5, z1],
            StandardMaterial::hex(if k == 2 { 0x5a3b62 } else { 0x7a4b2e }).with_roughness(0.95),
        );
        b.deco(
            "tavern bed bolster",
            [x - 0.45, y + 0.3, z0 + 0.05],
            [x + 0.45, y + 0.55, z0 + 0.35],
            StandardMaterial::hex(0xd8d0bc).with_roughness(0.95),
        );
        b.spot(
            &format!("tavern bed {}", k + 1),
            [x, y, (z0 + z1) * 0.5],
            Vec3::Z,
            UseSpot {
                kind: SpotKind::Bed,
                owner: owner.into(),
                action: "sleep".into(),
                room: UPSTAIRS.into(),
                hours: [21.0, 7.0],
            },
        );
        // A chest at the foot, a candle.
        b.furniture(
            "tavern room chest",
            [x + 0.7, y, -IZ + 0.05],
            [x + 1.4, y + 0.5, -IZ + 0.55],
            10.0,
            true,
        );
        b.light(
            "tavern room candle",
            [x + 1.0, y + 0.7, -IZ + 0.3],
            120.0,
            4.0,
            [1.0, 0.68, 0.36],
        );
    }
    b.light(
        "tavern passage lamp",
        [0.0, y + 2.1, 2.6],
        500.0,
        7.0,
        [1.0, 0.72, 0.42],
    );
}

/// Whether a point (the farm's frame) is inside the tavern's walls.
pub fn in_tavern(p: DVec3) -> bool {
    let l = p - TAVERN;
    l.x.abs() < HX && l.z.abs() < HZ && l.y < UPPER_TOP
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::Interact;
    use engine::world::interior::Indoors;

    fn app() -> App {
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
        crate::people::register(&mut app);
        crate::doors::register(&mut app);
        app.add_systems(Startup, (build, crate::people::spawn_all).chain());
        app.update_n(3);
        app
    }

    fn named(world: &mut World, name: &str) -> Option<Entity> {
        let mut q = world.query::<(Entity, &Name)>();
        q.iter(world)
            .find(|(_, n)| n.as_str() == name)
            .map(|(e, _)| e)
    }

    #[test]
    fn every_room_is_where_the_quests_and_the_fire_look_for_it() {
        let app = app();
        let site = Site::VALLEY;
        let at = |x: f64, y: f64, z: f64| site.at(TAVERN + DVec3::new(x, y, z));
        let indoors = app.world.resource::<Indoors>();
        for (p, room) in [
            (at(-3.0, HALL_Y + 1.0, 0.0), COMMON),
            (at(4.5, HALL_Y + 1.0, 0.0), KITCHEN),
            (at(0.0, UPPER_Y + 1.0, -2.0), UPSTAIRS),
            (at(0.0, 1.0, -1.0), CELLAR),
            (at(-5.0, 1.0, 2.0), COAL_STORE),
            // The foot of the cellar stair, and the top of the hall's.
            (at(6.1, 0.6, 1.7), CELLAR),
            (at(-6.0, UPPER_Y + 0.5, 2.2), UPSTAIRS),
        ] {
            assert_eq!(
                indoors.room_at(p).map(|r| r.name.as_str()),
                Some(room),
                "{p:?}"
            );
        }
        assert!(indoors.room_at(at(0.0, 1.0, -6.0)).is_none(), "outside");
        // Every portal joins rooms that exist (or the outside).
        let names: Vec<&str> = indoors.rooms.iter().map(|r| r.name.as_str()).collect();
        for p in &indoors.portals {
            for side in [&p.portal.front, &p.portal.back] {
                assert!(side.is_empty() || names.contains(&side.as_str()), "{side}");
            }
        }
    }

    #[test]
    fn the_coal_store_door_opens_with_the_use_key_and_lets_you_out() {
        let mut app = app();
        let door = named(&mut app.world, BACK_DOOR).unwrap();
        assert_eq!(app.world.get::<Portal>(door).unwrap().open, 0.0, "shut");
        let h = *app.world.get::<crate::doors::Hinged>(door).unwrap();
        assert!(app.world.get::<Collider>(h.blocker).is_some(), "barred");
        let shut_leaf = app.world.get::<Transform>(h.leaf).unwrap().rotation;
        let someone = app.world.spawn(Transform::default()).id();
        app.world.write_message(Interact {
            actor: someone,
            target: door,
            from: DVec3::ZERO,
        });
        app.update_n(90);
        assert_eq!(app.world.get::<Portal>(door).unwrap().open, 1.0);
        assert!(
            app.world.get::<Collider>(h.blocker).is_none(),
            "the way is clear"
        );
        let open_leaf = app.world.get::<Transform>(h.leaf).unwrap().rotation;
        assert!(shut_leaf.angle_between(open_leaf) > 1.5, "swung about 95°");
        assert_eq!(
            app.world
                .get::<engine::world::Interactable>(door)
                .unwrap()
                .verb,
            "Shut"
        );
    }

    #[test]
    fn the_props_the_quests_script_are_there_by_name() {
        let mut app = app();
        for name in [COAL_STORE_DOOR, BACK_DOOR, TRAP_DOOR, CHEESE_BARREL] {
            let e = named(&mut app.world, name).expect(name);
            assert!(
                app.world.get::<engine::world::Interactable>(e).is_some(),
                "{name} can be used"
            );
        }
        // The trap door lies shut in the kitchen floor, and you can stand on it.
        let trap = named(&mut app.world, TRAP_DOOR).unwrap();
        let p = app.world.get::<Portal>(trap).unwrap().clone();
        assert_eq!(
            (p.open, p.front.as_str(), p.back.as_str()),
            (0.0, KITCHEN, CELLAR)
        );
        let h = *app.world.get::<crate::doors::Hinged>(trap).unwrap();
        assert!(app.world.get::<Collider>(h.blocker).is_some(), "a floor");
        let floor = Site::VALLEY.at(TAVERN).y + HALL_Y;
        let shut = app.world.get::<Transform>(h.leaf).unwrap().translation;
        assert!((shut.y - floor).abs() < 0.06, "flush: {shut:?}");
        let someone = app.world.spawn(Transform::default()).id();
        app.world.write_message(Interact {
            actor: someone,
            target: trap,
            from: DVec3::ZERO,
        });
        app.update_n(90);
        let open = app.world.get::<Transform>(h.leaf).unwrap().translation;
        assert!(open.y > floor + 0.5, "lifted: {open:?}");
        let east = Site::VALLEY.at(TAVERN).x + IX;
        assert!(
            (open.x - east).abs() < 0.12,
            "against the east wall: {open:?}"
        );
        assert!(
            app.world.get::<Collider>(h.blocker).is_none(),
            "the way down"
        );
    }

    #[test]
    fn the_story_opens_and_locks_doors_by_name() {
        let mut app = app();
        let call = |app: &mut App, args| {
            engine::core::registry::call_api(&mut app.world, "game.door", args).unwrap()
        };
        let r = call(
            &mut app,
            serde_json::json!({"name": "coal store back door", "locked": true}),
        );
        assert_eq!(r, serde_json::json!({"open": false, "locked": true}));
        let door = named(&mut app.world, BACK_DOOR).unwrap();
        let someone = app.world.spawn(Transform::default()).id();
        app.world.write_message(Interact {
            actor: someone,
            target: door,
            from: DVec3::ZERO,
        });
        app.update_n(5);
        assert_eq!(app.world.get::<Portal>(door).unwrap().open, 0.0, "locked");
        assert!(
            !app.world
                .get::<engine::world::Interactable>(door)
                .unwrap()
                .enabled
        );
        let r = call(
            &mut app,
            serde_json::json!({"name": BACK_DOOR, "open": true}),
        );
        assert_eq!(r["open"], true, "the story can still open it");
        assert!(
            engine::core::registry::call_api(
                &mut app.world,
                "game.door",
                serde_json::json!({"name": "no such door"})
            )
            .is_err()
        );
    }

    #[test]
    fn the_story_brings_people_in_by_name_and_kills_them() {
        use engine::world::Died;
        use engine::world::animation::Ragdoll;
        use engine_npc::days::Resident;
        use engine_script::quest_world::Talk;
        let mut app = app();
        let door = Site::VALLEY.at(TAVERN + DVec3::new(-3.5, HALL_Y, -HZ - 1.0));
        let call = |app: &mut App, api: &str, args: serde_json::Value| {
            engine::core::registry::call_api(&mut app.world, api, args).unwrap()
        };
        let one = call(
            &mut app,
            "rpg.spawn_person",
            serde_json::json!({"person": "seal_warden", "name": "Grey coat 1", "at": door.to_array()}),
        );
        let two = call(
            &mut app,
            "rpg.spawn_person",
            serde_json::json!({"person": "seal_warden", "name": "Grey coat 2", "at": door.to_array()}),
        );
        let again = call(
            &mut app,
            "rpg.spawn_person",
            serde_json::json!({"person": "seal_warden", "name": "Grey coat 1"}),
        );
        assert_ne!(one["entity"], two["entity"], "two bodies of one record");
        assert_eq!(one["entity"], again["entity"], "asked twice, one body");
        assert_eq!(two["save_id"], "npc.seal_warden:Grey coat 2");
        let warden = Entity::from_bits(two["entity"].as_u64().unwrap());
        assert_eq!(
            app.world.get::<Name>(warden).unwrap().as_str(),
            "Grey coat 2"
        );
        assert_eq!(app.world.get::<Talk>(warden).unwrap().tags, vec!["warden"]);
        let kit = call(
            &mut app,
            "rpg.spawn_person",
            serde_json::json!({"person": "kit_fenn", "name": "Kit Fenn", "at": door.to_array()}),
        );
        assert_eq!(
            kit["save_id"], "npc.kit_fenn",
            "under his own name, his own id"
        );
        let kit = Entity::from_bits(kit["entity"].as_u64().unwrap());
        let r = call(
            &mut app,
            "rpg.kill",
            serde_json::json!({"who": "Kit Fenn", "cause": "bolt"}),
        );
        assert_eq!(r["already"], false);
        let died = app.world.resource::<Messages<Died>>();
        assert!(
            died.get_cursor().read(died).any(|d| d.entity == kit),
            "the quests hear of it"
        );
        app.update_n(2);
        assert_eq!(app.world.get::<Ragdoll>(kit).unwrap().weight, 1.0, "limp");
        assert!(app.world.get::<Talk>(kit).is_none(), "says nothing");
        assert_eq!(
            app.world.get::<crate::people::Fallen>(kit).unwrap().cause,
            "bolt"
        );
        // What a load does: his record stands him up with a day again; he stays down.
        let def = crate::people::records(&mut app.world).0["innkeeper"].clone();
        if let Some(day) = def.day {
            app.world
                .entity_mut(kit)
                .insert(Resident::new("npc.kit_fenn", day));
        }
        app.world.entity_mut(kit).insert(Ragdoll { weight: 0.0 });
        app.update_n(2);
        assert!(app.world.get::<Resident>(kit).is_none());
        assert_eq!(app.world.get::<Ragdoll>(kit).unwrap().weight, 1.0);
        let r = call(
            &mut app,
            "rpg.kill",
            serde_json::json!({"who": "npc.kit_fenn"}),
        );
        assert_eq!(r["already"], true, "once");
    }

    #[test]
    fn the_innkeepers_are_at_work_inside() {
        let mut app = app();
        let site = Site::VALLEY;
        for id in ["innkeeper", "cook"] {
            let e = crate::people::body(&mut app.world, id).expect(id);
            let p = app.world.get::<Transform>(e).unwrap().translation;
            assert!(in_tavern(site.local(p)), "{id} at {p:?}");
        }
        assert!(
            crate::people::body(&mut app.world, "kit_fenn").is_none(),
            "not yet"
        );
        let r = engine::core::registry::call_api(
            &mut app.world,
            "game.people",
            serde_json::json!({"spawn": "kit_fenn"}),
        )
        .unwrap();
        let kit = Entity::from_bits(r["id"].as_u64().unwrap());
        let bag = app.world.get::<engine_rpg::Belongings>(kit).unwrap();
        assert!(bag.count("kits_case") == 1, "he carries the case");
    }
}
