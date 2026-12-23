//! The West End's chapel: a small stone church behind the dancing ground, its bell in a
//! bellcote over the door, a walled churchyard round it with the old graves and room for the
//! newly dead, Mother Agnet its priest, and the rest day's service the hero can sit through.
//!
//! * **Why.** NPC AI keeps the day of rest (a bell, the pews filled, a hymn, prayer, the
//!   sermon, the blessing, talk outside after: `engine_npc::service`), weddings at the church
//!   door and funerals to a grave, and sanctuary in a church; every one of them wants a room
//!   named for a church or a chapel with an `Altar` spot in it, and the West End had only the
//!   shrine on its green. So on the rest day nobody went to church, nobody married and the dead
//!   were carried nowhere.
//! * **The chapel.** [`build`] lays it out at the far side of the dancing ground, its door
//!   toward the lane: coursed rubble walls with quoins at the corners, a slate roof, the front
//!   gable carried up past the roof as a parapet with a bellcote on its apex, three tall
//!   windows a side and two in the east wall; a porch over the door. Inside, limewashed walls
//!   under a boarded ceiling on tie beams, a flagged floor, the altar spot at the east end (the
//!   pews and the altar table NPC AI lays and draws itself), a dossal and a cross on the east
//!   wall, candles either side, two lanterns down the aisle, the font by the door and the bell
//!   rope.
//! * **The bell.** Hung in the bellcote's opening: each toll of the service's bell swings it
//!   out through the wall and back, dying away after the last ([`Swinging`]); a wedding's
//!   peal swings it high, a funeral's knell strikes it slowly (round 59); the audio module
//!   strikes the hours on it too (`Bell::CHAPEL`).
//! * **The churchyard.** A dry-stone wall round it with a lychgate on the path in; the old
//!   graves either side of the chapel (headstones, stone and wooden crosses, a ledger), one
//!   freshly dug, and [`OPEN_GRAVES`] places by the gate left for NPC AI's funerals (its `grave`
//!   spots); two junipers. A worn path from the shrine round the dancing ground to the gate
//!   ([`ways`]).
//! * **The hero.** While the service wants its pews filled, in the chapel or at its door: "Take
//!   a seat in the pews" ([`sit`]): the free seat nearest them, standing with the congregation
//!   for the hymns, kneeling for the prayer, sitting for the sermon. The move keys, or E on
//!   "Stand up", get them up ([`stand`]); the service going out does it by itself.
//!
//! The parish church of the English village: a two-cell stone chapel with a western bellcote,
//! a lychgate where the coffin rested on the way in (Platt, *The Parish Churches of Medieval
//! England*, 1981).

use engine::core::math::{hash01, smoothstep};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::animation::AnimationParams;
use engine::world::interact::{Interact, Interactable};
use engine::world::interior::Indoors;
use engine::world::{MoveIntent, SpotKind, StoryEvent, UseSpot};
use engine_anim::build::humanoid as clip;
use engine_fire::rooms::{FireRoom, Lining};
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::service::{Church, Run, Service, Step};
use serde_json::json;
use showcase::cottage::{Cottage, CottageLook, Part};
use showcase::outbuilding::{self as ob, Kit, LeanRoof, RoofTop, RubbleWall};

use crate::builder::{Builder, boards, flags, plaster, timber};
use crate::flow::hero;
use crate::lamps::{HOUSE_LANTERN_LM, Hook, LitHours, ROOM_LANTERN_LM, candle, lantern};
use crate::stage::{Site, mat, prop};
use crate::village::{LANE_YAW, lane};

/// The chapel's middle on the ground, the West End lane's frame: across the dancing ground
/// from the shrine.
pub const CHAPEL_AT: [f64; 2] = [0.8, 35.0];
/// Its frame's turn about Y, degrees: its +Z (the door) toward the lane.
pub const CHAPEL_YAW: f32 = LANE_YAW + 180.0;
/// Its room: a chapel to NPC AI (its service, weddings, funerals, sanctuary).
pub const CHAPEL: &str = "westend.chapel";
/// The churchyard (no room of its own: the windows look out on it).
pub const CHURCHYARD: &str = "westend.churchyard";
/// The bell's name (the audio module's bell).
pub const BELL_NAME: &str = "westend chapel bell";
/// What it builds over (no grass through the floor), farm frame: middle, half size, yaw
/// (radians), porch and all: the lane's (0.8, 34.0), turned with the lane.
pub const FOOTPRINT: ([f64; 2], [f64; 2], f64) = ([-177.09, 130.135], [4.0, 7.2], 0.715_585);
/// The places by the gate on the chapel's +X side left empty for NPC AI's funerals.
pub const OPEN_GRAVES: usize = 6;

/// Inside, half width (x) and half length (z); the walls' thickness; outside halves.
const HX: f64 = 3.3;
const HZ: f64 = 5.5;
const T: f64 = 0.6;
const OX: f64 = HX + T;
const OZ: f64 = HZ + T;
/// The walls' head (the ceiling inside), the roof's rise over it to the ridge, the front
/// gable's parapet over the roof.
const EAVES: f64 = 4.2;
const RISE: f64 = 4.0;
const PARAPET: f64 = 0.34;
/// The roof runs out over the side walls and the back gable this far.
const EAVES_OUT: f64 = 0.45;
const VERGE_OUT: f64 = 0.4;
/// The bellcote on the front gable's apex: its half width, its opening (bottom, top), its top.
const BC: f64 = 0.85;
const BELL_HOLE: [f64; 3] = [0.42, 8.35, 9.5];
const BELLCOTE_TOP: f64 = 10.1;
/// The bell's axle (the headstock) just under the opening's lintel.
const PIVOT_Y: f64 = 9.4;
/// The floor's top; the priest's place at the altar (z).
const FLOOR: f64 = 0.06;
const ALTAR_Z: f64 = -4.25;
/// The doorway (half width, height).
const DOOR: [f64; 2] = [0.65, 2.5];
/// The windows: along the sides (z), in the east wall (x); half width, sill and head.
const SIDE_WINDOWS: [f64; 3] = [-3.3, 0.0, 3.3];
const EAST_WINDOWS: [f64; 2] = [-1.4, 1.4];
const WINDOW: [f64; 3] = [0.38, 1.6, 3.6];
/// The porch: out from the front wall, half width, its posts' height.
const PORCH: [f64; 3] = [2.2, 1.1, 2.25];
/// The churchyard wall: its sides (x), back and front (z), its height, the lychgate's half
/// width.
const YARD: [f64; 4] = [10.0, -7.0, 10.0, 0.95];
const GATE_HALF: f64 = 1.6;
const YARD_T: f64 = 0.55;
/// The graves: columns either side of the chapel (|x|), rows (z, the middle of each).
const GRAVE_COLS: [f64; 3] = [5.3, 6.9, 8.5];
const GRAVE_ROWS: [f64; 5] = [7.4, 4.6, 1.8, -1.0, -3.8];
/// The tie beams across the nave (z).
const BEAMS: [f64; 5] = [-4.4, -2.2, 0.0, 2.2, 4.4];

/// The bell's swing at a toll (radians) and how fast it dies away after the last (s).
const SWING_RAD: f32 = 0.85;
const SWING_FADE_S: f32 = 2.8;
/// The hero may take a seat from this near the door outside (m); the use point's reach.
const NEAR_DOOR_M: f64 = 3.5;
const REACH_M: f32 = 6.0;
/// The move keys get the hero up after this long in the pew (s).
const SETTLE_S: f32 = 0.6;
const SIT_PROMPT: &str = "Take a seat in the pews";
const STAND_PROMPT: &str = "Stand up";

/// The hero in a pew (held still while it lasts).
#[derive(Resource, Debug, Clone, Copy)]
pub struct InPew {
    /// The seat's place (feet) and the way to the altar.
    pub at: DVec3,
    pub facing: DVec3,
    pub t: f32,
}

/// The bell's swing about its headstock: rung by each toll of the service's bell.
#[derive(Component, Debug, Clone, Copy)]
pub struct Swinging {
    /// The headstock's turn at rest.
    pub rest: Quat,
    pub phase: f32,
    pub amp: f32,
    /// When it was last rung (world seconds).
    pub rung: f64,
    /// How far it swings out of true now (radians).
    pub angle: f32,
}

/// What E does at the chapel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Sit,
    Stand,
}

/// The hero's use point at the chapel.
#[derive(Component, Debug, Clone, Copy, Default)]
struct Aim {
    pick: Option<Pick>,
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn turn() -> Quat {
    Quat::from_rotation_y(CHAPEL_YAW.to_radians())
}

/// A point of the chapel's frame (its middle on the ground, +Z out of its door toward the
/// lane), world.
pub fn point(site: &Site, x: f64, y: f64, z: f64) -> DVec3 {
    let o = site.at(lane(CHAPEL_AT[0], CHAPEL_AT[1]));
    o + (turn() * Vec3::new(x as f32, y as f32, z as f32)).as_dvec3()
}

/// The roof's underside over `x` (the chapel's frame): the side walls' outer faces at the
/// eaves, the ridge over the middle.
fn roof_y(x: f64) -> f64 {
    EAVES + RISE * (OX - x.abs()) / OX
}

/// The chapel, its bell, its porch and its churchyard (world frame, after the West End).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let o = point(&site, 0.0, 0.0, 0.0);
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        let mut b = Builder {
            c: &mut commands,
            o,
            yaw: CHAPEL_YAW,
        };
        shell(&mut b);
        inside(&mut b);
        bell(&mut b);
        porch(&mut b);
        yard(&mut b);
        // Gray mortar (the plaster part), dark-stained timber, old slates.
        let look = CottageLook {
            plaster: 4,
            timber: 1,
            roof: 2,
            slate: true,
        };
        for (name, parts) in [
            ("westend chapel stonework", stonework()),
            ("westend chapel roofs", roofs()),
            ("westend chapel timbers", timbers()),
        ] {
            commands.spawn((
                Name::new(name),
                Transform::from_translation(o).with_rotation(turn()),
                Cottage { parts, look },
            ));
        }
    }
    queue.apply(world);
}

/// A box that only stops people: the stone drawn round it.
fn solid(b: &mut Builder, name: &str, lo: [f64; 3], hi: [f64; 3]) {
    let e = b.bx(name, lo, hi, plaster());
    b.c.entity(e).remove::<MeshRenderer>();
}

/// The room, its walls (limewashed inside, the stone drawn round them), floor, door and
/// windows, the altar spot.
fn shell(b: &mut Builder) {
    b.room_ringing(
        CHAPEL,
        &[([-HX, 0.0, -HZ], [HX, EAVES, HZ])],
        FireRoom {
            lining: Lining::Plaster,
            lining_kg_m2: 2.0,
            pace: 3.0,
        },
        -1.0,
        1.6,
    );
    b.bx(
        "westend chapel floor",
        [-HX, -0.05, -HZ],
        [HX, FLOOR, HZ],
        flags(),
    );
    // The door first, then the windows (they look out on the churchyard, so the door is the
    // chapel's only way out to NPC AI).
    b.door(
        "westend chapel door",
        [0.0, FLOOR + 1.22, HZ + T * 0.5],
        0.0,
        [DOOR[0] as f32 - 0.03, 1.22],
        100.0,
        true,
        ("", CHAPEL),
    );
    b.bx(
        "westend chapel threshold",
        [-DOOR[0], -0.05, HZ],
        [DOOR[0], FLOOR, OZ + 0.02],
        flags(),
    );
    let tw = T - 0.1;
    let side_holes: Vec<[f64; 4]> = SIDE_WINDOWS
        .iter()
        .map(|&z| [z - WINDOW[0], z + WINDOW[0], WINDOW[1], WINDOW[2]])
        .collect();
    let east_holes: Vec<[f64; 4]> = EAST_WINDOWS
        .iter()
        .map(|&x| [x - WINDOW[0], x + WINDOW[0], WINDOW[1] + 0.2, WINDOW[2]])
        .collect();
    let door_hole = [[-DOOR[0], DOOR[0], -0.05, DOOR[1]]];
    for (axis, at, span, holes) in [
        (0, -HX - tw * 0.5, (-HZ, HZ), side_holes.as_slice()),
        (0, HX + tw * 0.5, (-HZ, HZ), side_holes.as_slice()),
        (
            2,
            -HZ - tw * 0.5,
            (-HX - tw, HX + tw),
            east_holes.as_slice(),
        ),
        (2, HZ + tw * 0.5, (-HX - tw, HX + tw), door_hole.as_slice()),
    ] {
        b.wall(
            "westend chapel wall",
            axis,
            at,
            span,
            (-0.05, EAVES),
            tw,
            holes,
            plaster(),
            None,
        );
    }
    let half = [
        WINDOW[0] as f32 - 0.02,
        ((WINDOW[2] - WINDOW[1]) * 0.5) as f32 - 0.02,
    ];
    let mid = (WINDOW[1] + WINDOW[2]) * 0.5;
    let mut n = 0;
    for (x, yaw) in [(-HX - T * 0.5, -90.0), (HX + T * 0.5, 90.0)] {
        for &z in &SIDE_WINDOWS {
            n += 1;
            b.window(
                &format!("westend chapel window {n}"),
                [x, mid, z],
                yaw,
                half,
                (CHURCHYARD, CHAPEL),
            );
        }
    }
    for &x in &EAST_WINDOWS {
        n += 1;
        b.window(
            &format!("westend chapel window {n}"),
            [x, mid + 0.1, -HZ - T * 0.5],
            180.0,
            [half[0], half[1] - 0.1],
            (CHURCHYARD, CHAPEL),
        );
    }
    // The priest's place before the altar, facing down the nave: NPC AI lays the pews back
    // from it and draws the altar table beyond it.
    b.spot(
        "westend chapel altar",
        [0.0, FLOOR, ALTAR_Z],
        Vec3::Z,
        UseSpot {
            kind: SpotKind::Altar,
            owner: String::new(),
            hours: [0.0, 0.0],
            action: "pray".into(),
            room: CHAPEL.into(),
        },
    );
}

/// The ceiling on its tie beams, the runner down the aisle, the dossal and the cross, the
/// candles, the lanterns, the font and the bell rope.
fn inside(b: &mut Builder) {
    b.deco(
        "westend chapel ceiling",
        [-HX, EAVES - 0.04, -HZ],
        [HX, EAVES, HZ],
        boards(),
    );
    for &z in &BEAMS {
        b.deco(
            "westend chapel tie beam",
            [-HX, EAVES - 0.26, z - 0.1],
            [HX, EAVES - 0.04, z + 0.1],
            timber(),
        );
    }
    for s in [-1.0, 1.0] {
        let x0 = s * HX;
        b.deco(
            "westend chapel wall plate",
            [x0.min(x0 - s * 0.16), EAVES - 0.2, -HZ],
            [x0.max(x0 - s * 0.16), EAVES - 0.04, HZ],
            timber(),
        );
    }
    let wool = |hex: u32| StandardMaterial::hex(hex).with_roughness(0.95);
    b.deco(
        "westend chapel runner",
        [-0.45, FLOOR, -3.3],
        [0.45, FLOOR + 0.008, HZ - 0.25],
        wool(0x6b2a22),
    );
    b.deco(
        "westend chapel dossal",
        [-0.95, 1.0, -HZ],
        [0.95, 2.55, -HZ + 0.025],
        wool(0x2b3a5c),
    );
    b.deco(
        "westend chapel cross",
        [-0.06, 2.75, -HZ],
        [0.06, 3.95, -HZ + 0.1],
        timber(),
    );
    b.deco(
        "westend chapel cross",
        [-0.4, 3.42, -HZ],
        [0.4, 3.54, -HZ + 0.1],
        timber(),
    );
    // Candles on iron stands either side of the altar, kept burning.
    let iron = || {
        StandardMaterial::hex(0x2b2b2d)
            .with_metallic(0.85)
            .with_roughness(0.45)
    };
    for s in [-1.0, 1.0] {
        let (x, z) = (s * 1.45, -4.9);
        b.deco(
            "westend chapel candle stand",
            [x - 0.15, FLOOR, z - 0.15],
            [x + 0.15, FLOOR + 0.03, z + 0.15],
            iron(),
        );
        b.deco(
            "westend chapel candle stand",
            [x - 0.02, FLOOR, z - 0.02],
            [x + 0.02, 1.15, z + 0.02],
            iron(),
        );
        b.deco(
            "westend chapel candle stand",
            [x - 0.07, 1.15, z - 0.07],
            [x + 0.07, 1.17, z + 0.07],
            iron(),
        );
        b.lamp(
            "westend chapel candle",
            candle(60.0),
            [x, 1.17, z],
            1.4,
            LitHours::always(),
        );
    }
    // Two lanterns down the aisle on chains from the tie beams, lit for the morning and the
    // evening.
    for (k, z) in [(1, 0.0), (2, 2.2)] {
        b.hung_lantern(
            &format!("westend chapel lantern {k}"),
            [0.0, 3.15, z],
            Hook::Chain(EAVES - 0.26),
            lantern(ROOM_LANTERN_LM),
            1.0,
            LitHours(vec![[6.0, 11.5], [16.0, 21.5]]),
        );
    }
    // The font by the door.
    let stone = mat(MaterialPreset::Rock, [0.72, 0.7, 0.66]);
    let (fx, fz) = (-2.3, 4.5);
    for (name, y, r, h, m) in [
        (
            "westend chapel font step",
            FLOOR + 0.04,
            0.42f32,
            0.08f32,
            stone,
        ),
        ("westend chapel font", FLOOR + 0.39, 0.13, 0.62, stone),
        ("westend chapel font bowl", FLOOR + 0.83, 0.34, 0.26, stone),
        (
            "westend chapel font water",
            FLOOR + 0.93,
            0.29,
            0.01,
            StandardMaterial::hex(0x1d2a2e).with_roughness(0.05),
        ),
    ] {
        prop(
            b.c,
            name,
            Transform::from_translation(b.p(fx, y, fz)),
            Shape::Cylinder {
                radius: r,
                height: h,
                segments: 24,
            },
            m,
        );
    }
    solid(
        b,
        "westend chapel font block",
        [fx - 0.36, 0.0, fz - 0.36],
        [fx + 0.36, 0.95, fz + 0.36],
    );
    // The bell rope down the front wall inside, its woollen sally.
    b.deco(
        "westend chapel rope",
        [1.58, 1.0, HZ - 0.37],
        [1.62, EAVES - 0.04, HZ - 0.33],
        StandardMaterial::hex(0x9c8a66).with_roughness(0.9),
    );
    b.deco(
        "westend chapel rope sally",
        [1.565, 1.35, HZ - 0.385],
        [1.635, 1.8, HZ - 0.315],
        wool(0x8a2a2a),
    );
}

/// The bell under its headstock in the bellcote's opening: the headstock swings (with the
/// bell hung from it) about the axle across the opening.
fn bell(b: &mut Builder) {
    let rest = b.turn();
    let root =
        b.c.spawn((
            Name::new("westend chapel headstock"),
            Transform::from_translation(b.p(0.0, PIVOT_Y, OZ - T * 0.5)).with_rotation(rest),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.9, 0.13, 0.15],
                },
                timber(),
            ),
            Swinging {
                rest,
                phase: 0.0,
                amp: 0.0,
                rung: 0.0,
                angle: 0.0,
            },
        ))
        .id();
    // A bronze bell some 0.65 m across its mouth (180 kg): the crown, the waist, the lip.
    let bronze = || {
        StandardMaterial::hex(0x7a6643)
            .with_metallic(0.85)
            .with_roughness(0.4)
    };
    for (name, y, shape, scale) in [
        (
            "westend chapel crown",
            -0.17,
            Shape::Sphere {
                radius: 0.22,
                segments: 16,
            },
            Vec3::new(1.0, 0.6, 1.0),
        ),
        (
            BELL_NAME,
            -0.408,
            Shape::Cylinder {
                radius: 0.235,
                height: 0.437,
                segments: 24,
            },
            Vec3::ONE,
        ),
        (
            "westend chapel lip",
            -0.58,
            Shape::Cone {
                radius: 0.32,
                height: 0.2,
                segments: 24,
            },
            Vec3::ONE,
        ),
    ] {
        let e =
            b.c.spawn((
                Name::new(name),
                Transform::from_translation(DVec3::new(0.0, y, 0.0)).with_scale(scale),
                MeshRenderer::new(shape, bronze()),
                ChildOf(root),
            ))
            .id();
        if name == BELL_NAME {
            b.c.entity(e).insert(engine_audio::bells::Bell::CHAPEL);
        }
    }
}

/// The porch's floor and stone benches, its lantern (the posts and roof are drawn).
fn porch(b: &mut Builder) {
    let [out, half, _] = PORCH;
    b.bx(
        "westend chapel porch floor",
        [-half, -0.1, OZ],
        [half, 0.03, OZ + out],
        flags(),
    );
    for s in [-1.0, 1.0] {
        let x0 = s * (half - 0.08);
        let x1 = s * (half - 0.4);
        b.bx(
            "westend chapel porch bench",
            [x0.min(x1), 0.0, OZ + 0.25],
            [x0.max(x1), 0.45, OZ + out - 0.3],
            mat(MaterialPreset::Rock, [0.66, 0.64, 0.6]),
        );
    }
    b.hung_lantern(
        "westend chapel porch lantern",
        [0.0, 2.62, OZ + out * 0.5],
        Hook::Chain(2.98),
        lantern(HOUSE_LANTERN_LM),
        1.0,
        LitHours::between(16.5, 7.0),
    );
}

/// Whether the grave places of row `row` on side `side` (0: the chapel's −X, 1: +X) are left
/// open for funerals: the two rows by the gate on the +X side.
fn open_grave(side: usize, row: usize) -> bool {
    side == 1 && row < 2
}

/// The churchyard: the wall's colliders, the path, the open graves' spots, the fresh grave.
fn yard(b: &mut Builder) {
    let [yx, back, front, h] = YARD;
    let ht = YARD_T * 0.5;
    for (name, lo, hi) in [
        (
            "westend churchyard wall",
            [-yx - ht, 0.0, front - ht],
            [-GATE_HALF, h, front + ht],
        ),
        (
            "westend churchyard wall",
            [GATE_HALF, 0.0, front - ht],
            [yx + ht, h, front + ht],
        ),
        (
            "westend churchyard wall",
            [-yx - ht, 0.0, back - ht],
            [yx + ht, h, back + ht],
        ),
        (
            "westend churchyard wall",
            [-yx - ht, 0.0, back + ht],
            [-yx + ht, h, front - ht],
        ),
        (
            "westend churchyard wall",
            [yx - ht, 0.0, back + ht],
            [yx + ht, h, front - ht],
        ),
    ] {
        solid(b, name, lo, hi);
    }
    // The lychgate's posts.
    for (x, z) in [(-1.25, -0.55), (1.25, -0.55), (-1.25, 0.55), (1.25, 0.55)] {
        solid(
            b,
            "westend lychgate post",
            [x - 0.08, 0.0, front + z - 0.08],
            [x + 0.08, 2.2, front + z + 0.08],
        );
    }
    let mut k = 0;
    for (side, s) in [(0usize, -1.0), (1, 1.0)] {
        for &cx in &GRAVE_COLS {
            for (ri, &rz) in GRAVE_ROWS.iter().enumerate() {
                if !open_grave(side, ri) {
                    continue;
                }
                k += 1;
                b.spot(
                    &format!("westend churchyard grave {k}"),
                    [s * cx, 0.0, rz],
                    Vec3::NEG_Z,
                    UseSpot {
                        kind: SpotKind::Other(engine_npc::funeral::GRAVE_KIND.into()),
                        owner: String::new(),
                        hours: [0.0, 0.0],
                        action: String::new(),
                        room: String::new(),
                    },
                );
            }
        }
    }
    debug_assert_eq!(k, OPEN_GRAVES);
    // A grave dug and filled not long since: a heap of earth, a wooden cross (drawn) at its
    // head.
    let (gx, gz) = (-GRAVE_COLS[0], GRAVE_ROWS[0]);
    let mound = Transform::from_translation(b.p(gx, 0.02, gz))
        .with_rotation(b.turn())
        .with_scale(Vec3::new(0.5, 0.17, 1.0));
    prop(
        b.c,
        "westend churchyard fresh grave",
        mound,
        Shape::Sphere {
            radius: 1.0,
            segments: 16,
        },
        mat(MaterialPreset::ForestSoil, [0.46, 0.37, 0.29]),
    );
}

/// One rough dressed slab `thick` thick and `depth` deep (z) laid on the line from `a` to `b`
/// (x, y) at `z`: coping, a bellcote's cap.
fn slab(k: &mut Kit, a: Vec2, b: Vec2, z: f32, thick: f32, depth: f32, seed: u64) {
    let d = b - a;
    let angle = d.y.atan2(d.x);
    let mut n = Vec2::new(-angle.sin(), angle.cos());
    if n.y < 0.0 {
        n = -n;
    }
    let mid = (a + b) * 0.5 + n * (thick * 0.5);
    k.place(
        Mat4::from_rotation_translation(Quat::from_rotation_z(angle), Vec3::new(mid.x, mid.y, z)),
        |k| {
            ob::stone_block(
                k,
                Vec3::ZERO,
                Vec3::new(d.length() * 0.5, thick * 0.5, depth * 0.5),
                seed,
            )
        },
    );
}

fn noise(p: Vec3, f: f32, salt: u64) -> f32 {
    hash01(
        (p.x * f).floor() as i64,
        (p.y * f).floor() as i64,
        (p.z * f).floor() as i64,
        salt,
    )
}

/// The stone as drawn, in the chapel's frame: the walls' coursed rubble round the game's
/// plaster boxes, quoins at the corners; the gables, the front one a parapet with its coping
/// and kneelers and the bellcote on its apex; the churchyard's dry-stone wall; the graves.
fn stonework() -> Vec<(Part, Mesh)> {
    use std::f32::consts::FRAC_PI_2;
    let (ox, oz, t) = (OX as f32, OZ as f32, T as f32);
    let (eaves, parapet, bc) = (EAVES as f32, PARAPET as f32, BC as f32);
    let ry = |x: f32| roof_y(f64::from(x)) as f32;
    let mut k = Kit::new();
    let along_x = |k: &mut Kit, x: f32, z: f32, w: &RubbleWall| {
        k.place(ob::at(Vec3::new(x, 0.0, z), 0.0), |k| ob::rubble_wall(k, w));
    };
    let along_z = |k: &mut Kit, x: f32, z: f32, w: &RubbleWall| {
        k.place(ob::at(Vec3::new(x, 0.0, z), -FRAC_PI_2), |k| {
            ob::rubble_wall(k, w)
        });
    };
    let seed = |n: u64| 0xc4a9_0000 + n;
    let (wh, sill, head) = (WINDOW[0] as f32, WINDOW[1] as f32, WINDOW[2] as f32);
    // The side walls between the gables, faced outside only (limewash within).
    for (s, n) in [(-1.0f32, 1u64), (1.0, 2)] {
        let mut w = RubbleWall::new(2.0 * HZ as f32, t, eaves, seed(n));
        w.bottom = -0.4;
        // Along Z, the wall's +Z face looks out to −X.
        w.faces = [s < 0.0, s > 0.0];
        w.holes = SIDE_WINDOWS
            .iter()
            .map(|&z| [z as f32 - wh, z as f32 + wh, sill, head])
            .collect();
        along_z(&mut k, s * (ox - t * 0.5), 0.0, &w);
    }
    // The front (the doorway) and the east end (two windows), quoins at both ends; their
    // gables above.
    let low = eaves - 0.3;
    for (z, face, holes, n) in [
        (
            oz - t * 0.5,
            true,
            vec![[-DOOR[0] as f32, DOOR[0] as f32, 0.0, DOOR[1] as f32]],
            3u64,
        ),
        (
            -(oz - t * 0.5),
            false,
            EAST_WINDOWS
                .iter()
                .map(|&x| [x as f32 - wh, x as f32 + wh, sill + 0.2, head])
                .collect(),
            4,
        ),
    ] {
        let mut w = RubbleWall::new(2.0 * ox, t, low, seed(n));
        w.bottom = -0.4;
        w.faces = [face, !face];
        w.ends = [true, true];
        w.holes = holes;
        along_x(&mut k, 0.0, z, &w);
    }
    // The east gable: two halves up under the roof.
    for (s, n) in [(-1.0f32, 5u64), (1.0, 6)] {
        let mut w = RubbleWall::new(ox, t, low, seed(n));
        w.bottom = low;
        let (outer, apex) = (ry(ox) - 0.04, ry(0.0) - 0.04);
        w.top = if s < 0.0 {
            (outer, apex)
        } else {
            (apex, outer)
        };
        w.faces = [false, true];
        w.ends = [s < 0.0, s > 0.0];
        along_x(&mut k, s * ox * 0.5, -(oz - t * 0.5), &w);
    }
    // The front gable carried up past the roof as a parapet, in two halves either side of the
    // bellcote.
    let fz = oz - t * 0.5;
    for (s, n) in [(-1.0f32, 7u64), (1.0, 8)] {
        let mut w = RubbleWall::new(ox - bc, t, low, seed(n));
        w.bottom = low;
        let (outer, inner) = (ry(ox) + parapet, ry(bc) + parapet);
        w.top = if s < 0.0 {
            (outer, inner)
        } else {
            (inner, outer)
        };
        w.ends = [s < 0.0, s > 0.0];
        along_x(&mut k, s * (ox + bc) * 0.5, fz, &w);
        // Its coping down to a kneeler at the foot.
        slab(
            &mut k,
            Vec2::new(s * (ox + 0.06), outer - 0.06),
            Vec2::new(s * bc, inner),
            fz,
            0.13,
            t + 0.08,
            seed(20 + n),
        );
        ob::stone_block(
            &mut k,
            Vec3::new(s * (ox - 0.2), eaves + 0.12, fz),
            Vec3::new(0.25, 0.26, t * 0.5 + 0.05),
            seed(30 + n),
        );
    }
    // The bellcote: the opening for the bell, a gabled cap of slabs, a stone cross.
    let top = BELLCOTE_TOP as f32;
    let mut w = RubbleWall::new(2.0 * bc, t, top, seed(9));
    w.bottom = low;
    w.ends = [true, true];
    w.holes = vec![[
        -BELL_HOLE[0] as f32,
        BELL_HOLE[0] as f32,
        BELL_HOLE[1] as f32,
        BELL_HOLE[2] as f32,
    ]];
    along_x(&mut k, 0.0, fz, &w);
    let rise = 0.5;
    for (s, n) in [(-1.0f32, 10u64), (1.0, 11)] {
        let mut w = RubbleWall::new(bc, t, top, seed(n));
        w.bottom = top - 0.02;
        w.top = if s < 0.0 {
            (top + 0.05, top + rise)
        } else {
            (top + rise, top + 0.05)
        };
        along_x(&mut k, s * bc * 0.5, fz, &w);
        let slope = (rise - 0.05) / bc;
        slab(
            &mut k,
            Vec2::new(s * (bc + 0.1), top + 0.05 - 0.1 * slope),
            Vec2::new(0.0, top + rise + 0.02),
            fz,
            0.12,
            t + 0.1,
            seed(40 + n),
        );
    }
    let cross = top + rise + 0.1;
    ob::stone_block(
        &mut k,
        Vec3::new(0.0, cross + 0.32, fz),
        Vec3::new(0.06, 0.32, 0.06),
        seed(50),
    );
    ob::stone_block(
        &mut k,
        Vec3::new(0.0, cross + 0.42, fz),
        Vec3::new(0.21, 0.06, 0.06),
        seed(51),
    );
    // Weathered: damp at the foot, lichen here and there, the bellcote greener.
    k.shade(|p| {
        let damp = 0.8 + 0.2 * smoothstep(-0.1, 1.1, p.y);
        damp * (0.9 + 0.14 * noise(p, 1.4, 7))
    });

    // The churchyard's dry-stone wall, coped with stones on edge, the gap for the lychgate.
    let mut yard = Kit::new();
    let [yx, back, front, h] = YARD.map(|v| v as f32);
    let (yt, gate) = (YARD_T as f32, GATE_HALF as f32);
    let dry = |len: f32, n: u64| {
        let mut w = RubbleWall::new(len, yt, h, seed(n));
        w.bottom = -0.4;
        w.dry = true;
        w.coping = true;
        w
    };
    let side = yx + yt * 0.5 - gate;
    for (s, n) in [(-1.0f32, 60u64), (1.0, 61)] {
        let mut w = dry(side, n);
        w.ends = [s > 0.0, s < 0.0];
        along_x(&mut yard, s * (gate + side * 0.5), front, &w);
    }
    let mut w = dry(2.0 * yx + yt, 62);
    w.ends = [true, true];
    along_x(&mut yard, 0.0, back, &w);
    for (s, n) in [(-1.0f32, 63u64), (1.0, 64)] {
        let w = dry(front - back - yt, n);
        along_z(&mut yard, s * yx, (front + back) * 0.5, &w);
    }
    // The graves: lying east and west, their stones at the head (west, toward the door).
    for (side, s) in [(0usize, -1.0f32), (1, 1.0)] {
        for (ci, &cx) in GRAVE_COLS.iter().enumerate() {
            for (ri, &rz) in GRAVE_ROWS.iter().enumerate() {
                // The open places, the fresh grave, the juniper's corner.
                if open_grave(side, ri) || (side == 0 && ri == 0 && ci != 1) {
                    continue;
                }
                let (i, j, kk) = (side as i64, ci as i64, ri as i64);
                let pick = |salt: u64| hash01(i, j, kk, 0xc4a9_2000 + salt);
                let n = 100 + (side * 20 + ci * 5 + ri) as u64;
                let head = Vec3::new(s * cx as f32 + (pick(1) - 0.5) * 0.3, 0.0, rz as f32 + 0.85);
                let lean = Quat::from_rotation_x((pick(2) - 0.5) * 0.22)
                    * Quat::from_rotation_z((pick(3) - 0.5) * 0.14);
                let at = Mat4::from_rotation_translation(lean, head);
                let kind = pick(4);
                if kind < 0.45 {
                    // A headstone, sunk a little.
                    let (hw, hh) = (0.24 + 0.08 * pick(5), 0.32 + 0.16 * pick(6));
                    yard.place(at, |k| {
                        ob::stone_block(
                            k,
                            Vec3::new(0.0, hh - 0.08, 0.0),
                            Vec3::new(hw, hh, 0.06),
                            seed(n),
                        )
                    });
                } else if kind < 0.7 {
                    // A stone cross.
                    yard.place(at, |k| {
                        ob::stone_block(
                            k,
                            Vec3::new(0.0, 0.4, 0.0),
                            Vec3::new(0.06, 0.48, 0.06),
                            seed(n),
                        );
                        ob::stone_block(
                            k,
                            Vec3::new(0.0, 0.66, 0.0),
                            Vec3::new(0.24, 0.06, 0.06),
                            seed(n + 1000),
                        );
                    });
                } else if kind < 0.88 {
                    // A wooden cross, grey with weather.
                    yard.place(at, |k| {
                        ob::rail(
                            k,
                            Vec3::new(0.0, -0.1, 0.0),
                            Vec3::new(0.0, 0.95, 0.0),
                            0.08,
                            0.06,
                            seed(n),
                        );
                        ob::rail(
                            k,
                            Vec3::new(-0.26, 0.68, 0.0),
                            Vec3::new(0.26, 0.68, 0.0),
                            0.07,
                            0.05,
                            seed(n + 1000),
                        );
                    });
                } else {
                    // A ledger stone over the whole grave.
                    ob::stone_block(
                        &mut yard,
                        Vec3::new(head.x, 0.04, rz as f32),
                        Vec3::new(0.42, 0.08, 0.95),
                        seed(n),
                    );
                }
            }
        }
    }
    // The fresh grave's wooden cross.
    let fresh = Vec3::new(-GRAVE_COLS[0] as f32, 0.0, GRAVE_ROWS[0] as f32 + 1.05);
    ob::rail(
        &mut yard,
        fresh + Vec3::new(0.0, -0.1, 0.0),
        fresh + Vec3::new(0.0, 1.0, 0.0),
        0.08,
        0.06,
        seed(90),
    );
    ob::rail(
        &mut yard,
        fresh + Vec3::new(-0.27, 0.72, 0.0),
        fresh + Vec3::new(0.27, 0.72, 0.0),
        0.07,
        0.05,
        seed(91),
    );
    yard.shade(|p| {
        let foot = 0.72 + 0.28 * smoothstep(-0.05, 0.7, p.y);
        foot * (0.85 + 0.2 * noise(p, 2.2, 11))
    });
    let mut parts = k.finish();
    parts.extend(yard.finish());
    parts
}

/// The slate roofs: the chapel's (into the front parapet, out over the east gable), the
/// porch's, the lychgate's.
fn roofs() -> Vec<(Part, Mesh)> {
    use std::f32::consts::FRAC_PI_2;
    let (ox, oz, t) = (OX as f32, OZ as f32, T as f32);
    let (eaves, rise, out) = (EAVES as f32, RISE as f32, EAVES_OUT as f32);
    let mut k = Kit::new();
    // Ridged along Z: the roof's own X runs to the chapel's −Z.
    let pair = |k: &mut Kit, x: (f32, f32), eaves_at: Vec2, top: Vec2, seed: u64| {
        for (s, edge) in [(-1.0f32, RoofTop::Ridge), (1.0, RoofTop::Open)] {
            ob::lean_roof(
                k,
                &LeanRoof {
                    x,
                    eaves: Vec2::new(s * eaves_at.x, eaves_at.y),
                    top,
                    rafters: true,
                    top_edge: edge,
                    seed: seed + (s > 0.0) as u64,
                },
            );
        }
    };
    k.place(ob::at(Vec3::ZERO, FRAC_PI_2), |k| {
        pair(
            k,
            (-(oz - t + 0.05), oz + VERGE_OUT as f32),
            Vec2::new(ox + out, eaves - rise * out / ox),
            Vec2::new(0.0, eaves + rise),
            0xc4a9_0400,
        );
        // The porch, its ridge from the front wall out.
        let [po, ph, py] = PORCH.map(|v| v as f32);
        pair(
            k,
            (-(oz + po + 0.15), -oz),
            Vec2::new(ph + 0.35, py - 0.05),
            Vec2::new(0.0, py + 0.85),
            0xc4a9_0410,
        );
    });
    // The lychgate, its ridge across the path.
    let front = YARD[2] as f32;
    for (s, edge) in [(-1.0f32, RoofTop::Ridge), (1.0, RoofTop::Open)] {
        ob::lean_roof(
            &mut k,
            &LeanRoof {
                x: (-1.75, 1.75),
                eaves: Vec2::new(front + s * 1.0, 2.0),
                top: Vec2::new(front, 2.78),
                rafters: true,
                top_edge: edge,
                seed: 0xc4a9_0420 + (s > 0.0) as u64,
            },
        );
    }
    k.shade(|p| 0.8 + 0.25 * noise(p, 1.1, 21));
    k.finish()
}

/// The timber as drawn: the lintels' fellows over the porch (its posts, plates and tie beam),
/// the lychgate's posts and beams.
fn timbers() -> Vec<(Part, Mesh)> {
    let oz = OZ as f32;
    let [po, ph, py] = PORCH.map(|v| v as f32);
    let mut k = Kit::new();
    let post = 0.15;
    for (x, z) in [
        (-ph, oz + 0.2),
        (ph, oz + 0.2),
        (-ph, oz + po - 0.1),
        (ph, oz + po - 0.1),
    ] {
        ob::rail(
            &mut k,
            Vec3::new(x, -0.05, z),
            Vec3::new(x, py, z),
            post,
            post,
            0xc4a9_0500 + (x > 0.0) as u64 + 2 * (z > oz + 1.0) as u64,
        );
    }
    for (n, s) in [(0u64, -1.0f32), (1, 1.0)] {
        ob::rail(
            &mut k,
            Vec3::new(s * ph, py + 0.07, oz),
            Vec3::new(s * ph, py + 0.07, oz + po + 0.1),
            0.16,
            0.14,
            0xc4a9_0510 + n,
        );
    }
    ob::rail(
        &mut k,
        Vec3::new(-ph - 0.1, py + 0.07, oz + po - 0.1),
        Vec3::new(ph + 0.1, py + 0.07, oz + po - 0.1),
        0.16,
        0.14,
        0xc4a9_0512,
    );
    let front = YARD[2] as f32;
    for (n, (x, z)) in [
        (-1.25f32, -0.55f32),
        (1.25, -0.55),
        (-1.25, 0.55),
        (1.25, 0.55),
    ]
    .into_iter()
    .enumerate()
    {
        ob::rail(
            &mut k,
            Vec3::new(x, -0.05, front + z),
            Vec3::new(x, 2.2, front + z),
            0.15,
            0.15,
            0xc4a9_0520 + n as u64,
        );
    }
    for (n, z) in [(0u64, -0.55f32), (1, 0.55)] {
        ob::rail(
            &mut k,
            Vec3::new(-1.45, 2.26, front + z),
            Vec3::new(1.45, 2.26, front + z),
            0.15,
            0.13,
            0xc4a9_0530 + n,
        );
    }
    k.shade(|p| 0.85 + 0.2 * noise(p, 3.0, 31));
    k.finish()
}

/// Two junipers in the churchyard's corners (after the foliage module has started).
pub fn plant_trees(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    for (k, (x, z, size)) in [(-8.9, 9.0, 0.8), (8.9, -6.0, 0.9)].into_iter().enumerate() {
        let at = point(&site, x, 0.0, z);
        let _ = call_api(
            world,
            "foliage.plant",
            json!({"species": "juniper", "at": [at.x, at.y, at.z], "size": size, "seed": 960 + k}),
        );
    }
}

/// The worn way from the shrine round the dancing ground to the lychgate and the porch, the
/// farm frame (laid into the Valley's ground with the West End's own).
pub fn ways() -> Vec<(Vec<[f64; 2]>, f64)> {
    let at = |x: f64, z: f64| {
        let p = lane(x, z);
        [p.x, p.z]
    };
    let gate = CHAPEL_AT[1] - YARD[2];
    let porch = CHAPEL_AT[1] - OZ - PORCH[0];
    vec![(
        vec![
            at(2.0, 12.1),
            at(3.4, 12.3),
            at(5.4, 13.6),
            at(6.8, 16.0),
            at(7.0, 18.6),
            at(6.4, 21.4),
            at(4.2, 23.6),
            at(1.6, gate - 0.4),
            at(CHAPEL_AT[0], gate + 0.4),
            at(CHAPEL_AT[0], porch + 0.1),
        ],
        1.1,
    )]
}

/// The service in the chapel now, if one is going: its church and its run.
pub fn service(world: &World) -> Option<(Church, Run)> {
    let s = world.get_resource::<Service>()?;
    s.runs.iter().find_map(|r| {
        let c = s.churches.get(r.church)?;
        (c.room == CHAPEL).then(|| (c.clone(), r.clone()))
    })
}

/// Does the service still want its pews filled (before the blessing)?
fn seating(step: Step) -> bool {
    !matches!(step, Step::Blessing | Step::Out)
}

/// The free seat nearest `me`: one the congregation has not been given.
pub fn free_seat(c: &Church, r: &Run, me: DVec3) -> Option<DVec3> {
    c.seats
        .iter()
        .enumerate()
        .filter(|(i, _)| !r.seated.iter().any(|s| s.1 == *i))
        .map(|(_, s)| s.0)
        .min_by(|a, b| flat(*a, me).total_cmp(&flat(*b, me)))
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

/// In the chapel, or before its door.
fn near(world: &World, c: &Church, me: DVec3) -> bool {
    let inside = world
        .get_resource::<Indoors>()
        .and_then(|i| i.room_at(me + DVec3::Y))
        .is_some_and(|r| r.name == CHAPEL);
    inside || c.door.is_some_and(|(d, _)| flat(me, d) < NEAR_DOOR_M)
}

fn busy(world: &World, h: Entity) -> bool {
    crate::dining::seated(world, h)
        || crate::beds::abed(world, h)
        || crate::woodcut::at_it(world)
        || crate::wells::at_it(world)
        || crate::stocks::at_it(world)
        || crate::street::at_it(world)
        || crate::dancing::at_it(world)
        || crate::wedding::at_it(world)
        || crate::firepit::at_it(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::reactions::holding(world)
        || crate::rest::fight_on(world)
        || world.get::<crate::riding::Mounted>(h).is_some()
}

/// Whether the hero is in a pew.
pub fn at_it(world: &World) -> bool {
    world.contains_resource::<InPew>()
}

fn hold_still(world: &mut World, h: Entity) {
    if world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out)
    {
        let _ = call_api(world, "rpg.arms", json!({"out": false}));
    }
    let mut ent = world.entity_mut(h);
    ent.remove::<PlayerControlled>();
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = ent.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
}

fn let_go(world: &mut World, h: Entity) {
    let mut ent = world.entity_mut(h);
    ent.insert(PlayerControlled::default());
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = false;
        m.reset_motion();
    }
}

/// Standing for the hymns, kneeling for the prayer, sitting for the sermon.
fn pose(world: &mut World, h: Entity, step: Step) {
    let sit = if step == Step::Sermon { 1.0 } else { 0.0 };
    let pray = if step == Step::Prayer { 1.0 } else { 0.0 };
    param(world, h, clip::SIT, sit);
    param(world, h, clip::PRAY, pray);
}

/// The hero takes the free seat nearest them while the chapel's service wants its pews
/// filled, facing the altar, and keeps the service with the congregation. False if busy,
/// in a pew already, no service in the chapel, or neither in it nor at its door.
pub fn sit(world: &mut World, h: Entity) -> bool {
    if at_it(world) || busy(world, h) {
        return false;
    }
    let Some((c, r)) = service(world) else {
        return false;
    };
    let Some(me) = feet(world, h) else {
        return false;
    };
    if !seating(r.step) || !near(world, &c, me) {
        return false;
    }
    let Some(at) = free_seat(&c, &r, me) else {
        return false;
    };
    hold_still(world, h);
    crate::flow::place_hero(world, h, at, c.ahead.as_vec3());
    world.insert_resource(InPew {
        at,
        facing: c.ahead,
        t: 0.0,
    });
    pose(world, h, r.step);
    world.write_message(StoryEvent {
        kind: "took_pew".into(),
        actor: Some(h),
        target: r.priest,
        item: String::new(),
        place: CHAPEL.into(),
        amount: 0.0,
    });
    true
}

/// The hero gets up out of the pew: the keys back.
pub fn stand(world: &mut World, h: Entity) {
    if world.remove_resource::<InPew>().is_none() {
        return;
    }
    param(world, h, clip::SIT, 0.0);
    param(world, h, clip::PRAY, 0.0);
    let_go(world, h);
}

/// The hero in the pew: with the service's step, up when it goes out or ends, or on the move
/// keys (`Update`).
fn acting(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(mut p) = world.get_resource::<InPew>().copied() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<InPew>();
        return;
    };
    p.t += dt;
    world.insert_resource(p);
    let moving = world
        .get_resource::<engine::input::ActionState>()
        .is_some_and(|s| s.axis("move").length() > 0.5);
    match service(world) {
        Some((_, r)) if r.step != Step::Out && !(moving && p.t > SETTLE_S) => {
            pose(world, h, r.step)
        }
        _ => stand(world, h),
    }
}

/// The use point: "Stand up" at the hero in a pew, else over the free seat nearest them while
/// the service seats people and they are in the chapel or at its door (`Update`).
fn prompts(world: &mut World) {
    let h = hero(world);
    let me = h.and_then(|h| feet(world, h));
    let seated = at_it(world);
    let free = h.is_some_and(|h| !busy(world, h));
    let going = service(world);
    let (pick, point) = match (me, seated) {
        (Some(me), true) => {
            let ahead = world
                .get_resource::<InPew>()
                .map_or(DVec3::ZERO, |p| p.facing);
            (Some(Pick::Stand), Some(me + ahead * 0.6 + DVec3::Y * 1.1))
        }
        (Some(me), false) if free => match &going {
            Some((c, r)) if seating(r.step) && near(world, c, me) => match free_seat(c, r, me) {
                Some(s) => (Some(Pick::Sit), Some(s + DVec3::Y * 0.9)),
                None => (None, None),
            },
            _ => (None, None),
        },
        _ => (None, None),
    };
    let aim = world
        .query_filtered::<Entity, With<Aim>>()
        .iter(world)
        .next();
    let aim = match (aim, pick) {
        (Some(a), _) => a,
        (None, Some(_)) => world
            .spawn((
                Name::new("at the pews"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                Aim::default(),
                Interactable {
                    enabled: false,
                    ..Interactable::new(SIT_PROMPT).reach(REACH_M)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some(p) = point {
        let t = Transform::from_translation(p);
        world.entity_mut(aim).insert((t, GlobalTransform::from(t)));
    }
    let verb = if pick == Some(Pick::Stand) {
        STAND_PROMPT
    } else {
        SIT_PROMPT
    };
    if let Some(mut a) = world.get_mut::<Aim>(aim) {
        a.pick = pick;
    }
    if let Some(mut i) = world.get_mut::<Interactable>(aim) {
        if i.enabled != pick.is_some() {
            i.enabled = pick.is_some();
        }
        if i.verb != verb {
            i.verb = verb.to_string();
        }
    }
}

/// The use key at the pews (`Update`).
fn use_pew(mut commands: Commands, mut used: MessageReader<Interact>, aims: Query<&Aim>) {
    for u in used.read() {
        let Ok(a) = aims.get(u.target) else { continue };
        let Some(pick) = a.pick else { continue };
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            match pick {
                Pick::Sit => {
                    sit(world, actor);
                }
                Pick::Stand => stand(world, actor),
            }
        });
    }
}

/// The bell rung for a wedding (`wedded`: a peal, swung high for as long as the audio module
/// rings it) or for the dead (`knell`: struck every [`engine_audio::funeral::TOLL_S`] until
/// they are `buried`).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
struct Ringing {
    until: f64,
    /// How far it swings (radians) and a swing there and back (s).
    amp: f32,
    period: f32,
    /// Struck again this often (s); 0: kept swinging.
    every: f64,
}

/// A peal swings the bell this high (radians), a swing there and back this long (s); a
/// knell's stroke this high.
const PEAL_RAD: f32 = 1.15;
const PEAL_PERIOD_S: f32 = 1.8;
const KNELL_RAD: f32 = 0.6;

/// The bell: each toll of the chapel's bell swings it out to [`SWING_RAD`] and back, a swing
/// a toll, dying away after the last; a wedding's peal keeps it swinging high, a funeral's
/// knell strikes it slowly ([`Ringing`], round 59) (`Update`).
fn swing(
    mut commands: Commands,
    mut tolls: MessageReader<StoryEvent>,
    time: Res<Time>,
    ringing: Option<Res<Ringing>>,
    mut bells: Query<(&mut Swinging, &mut Transform)>,
) {
    let now = time.elapsed_secs_f64();
    let was = ringing.as_deref().copied().filter(|r| now < r.until);
    let mut ring = was;
    let mut rung = false;
    for e in tolls.read() {
        match e.kind.as_str() {
            "church_bell" if e.place == CHAPEL => rung = true,
            "wedded" => {
                ring = Some(Ringing {
                    until: now + f64::from(engine_audio::wedding::PEAL_S),
                    amp: PEAL_RAD,
                    period: PEAL_PERIOD_S,
                    every: 0.0,
                });
            }
            "knell" => {
                ring = Some(Ringing {
                    until: now + engine_audio::funeral::KNELL_MOST_S,
                    amp: KNELL_RAD,
                    period: engine_npc::service::TOLL_S as f32,
                    every: engine_audio::funeral::TOLL_S,
                });
            }
            "buried" if ring.is_some_and(|r| r.every > 0.0) => ring = None,
            _ => {}
        }
    }
    if ring != was || (ring.is_none() && ringing.is_some()) {
        match ring {
            Some(r) => commands.insert_resource(r),
            None => commands.remove_resource::<Ringing>(),
        }
    }
    let period = ring.map_or(engine_npc::service::TOLL_S as f32, |r| r.period);
    let step = time.delta_secs() * std::f32::consts::TAU / period;
    for (mut s, mut t) in &mut bells {
        // A peal keeps it swung up; a knell's stroke swings it from the bottom again.
        let pealing = ring.is_some_and(|r| r.every <= 0.0);
        let stroke = ring.is_some_and(|r| r.every > 0.0 && now - s.rung >= r.every);
        if rung || pealing || stroke {
            if s.amp <= 0.0 || stroke {
                s.phase = 0.0;
            }
            s.amp = ring.map_or(SWING_RAD, |r| r.amp);
            s.rung = now;
        }
        if s.amp <= 0.0 {
            continue;
        }
        let left = s.amp * (-((now - s.rung) as f32) / SWING_FADE_S).exp();
        if left < 0.01 {
            s.amp = 0.0;
            s.angle = 0.0;
            t.rotation = s.rest;
            continue;
        }
        s.phase += step;
        s.angle = left * s.phase.sin();
        t.rotation = s.rest * Quat::from_rotation_x(s.angle);
    }
}

/// How far the bell swings out now (radians, 0 at rest).
pub fn bell_swing(world: &mut World) -> f32 {
    let mut q = world.query::<&Swinging>();
    q.iter(world).next().map_or(0.0, |s| s.angle.abs())
}

/// The service, the congregation, the priest, the hero and the bell, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let swing = bell_swing(world);
    let pew = world.get_resource::<InPew>().copied();
    let hero_at = hero(world).and_then(|h| feet(world, h));
    let laid = world.get_resource::<Service>().map(|s| {
        s.churches
            .iter()
            .filter(|c| c.room == CHAPEL)
            .map(|c| (c.seats.len(), c.pews.len(), c.door.is_some()))
            .collect::<Vec<_>>()
    });
    let run = service(world).map(|(c, r)| {
        let near_seat = r
            .seated
            .iter()
            .filter(|s| {
                world
                    .get::<Transform>(s.0)
                    .is_some_and(|t| flat(t.translation, c.seats[s.1].0) < 0.6)
            })
            .count();
        let priest = r.priest.and_then(|p| world.get::<Transform>(p)).map(|t| {
            (
                flat(t.translation, c.altar),
                c.door.map(|d| flat(t.translation, d.0)),
            )
        });
        format!(
            "step {:?} tolls {} seated {} (at their seats {}) knots {} priest (from altar, from \
             door) {priest:?}",
            r.step,
            r.tolls,
            r.seated.len(),
            near_seat,
            r.knots.len()
        )
    });
    let prompt = world
        .query::<(&Aim, &Interactable)>()
        .iter(world)
        .next()
        .map(|(_, i)| (i.enabled, i.verb.clone()));
    format!(
        "chapel laid out (seats, pews, door) {laid:?}; service {run:?}; hero at {hero_at:?} in \
         pew {:?}; prompt {prompt:?}; bell swing {swing:.2}",
        pew.map(|p| (p.at, p.t))
    )
}

/// The chapel's systems.
pub fn register(app: &mut App) {
    app.add_systems(Update, (prompts, use_pew, acting, swing).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_npc::service::{Altar, Attendee, lay_out};
    use engine_rpg::RpgRecords;

    fn app() -> App {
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
                records: Some(RpgRecords::base()),
            },
        ));
        app.add_message::<StoryEvent>();
        app.insert_resource(Site::default());
        app.init_resource::<Service>();
        register(&mut app);
        build(&mut app.world);
        app.update();
        app
    }

    fn run(app: &mut App, secs: f32) {
        for _ in 0..(secs * 20.0).round() as usize {
            app.update();
        }
    }

    /// The chapel's church as NPC AI lays it out, with the town's way out.
    fn church(app: &mut App) -> Church {
        let mut q = app.world.query::<(&UseSpot, &Transform)>();
        let altars: Vec<(DVec3, Vec3)> = q
            .iter(&app.world)
            .filter(|(s, _)| s.kind == SpotKind::Altar && s.room == CHAPEL)
            .map(|(_, t)| (t.translation, t.rotation * Vec3::NEG_Z))
            .collect();
        assert_eq!(altars.len(), 1, "one altar");
        let indoors = app.world.resource::<Indoors>();
        let altar = Altar {
            room: CHAPEL.into(),
            at: altars[0].0,
            facing: altars[0].1,
            chairs: Vec::new(),
            door: None,
        };
        lay_out(&altar, indoors, |_| true).expect("pews laid out")
    }

    /// NPC AI takes it for a church: a chapel by its name, with its altar, one door to the
    /// outside (the windows look out on the churchyard), and pews for the whole West End in
    /// rows down the nave toward the altar; the open graves' spots.
    #[test]
    fn the_chapel_is_a_church_with_room_for_the_west_end() {
        let mut app = app();
        assert!(engine_npc::law::sanctuary(CHAPEL));
        let indoors = app.world.resource::<Indoors>();
        assert!(indoors.room(CHAPEL).is_some_and(|r| r.indoor));
        let ways_out: Vec<_> = indoors
            .portals_of(CHAPEL)
            .filter(|p| p.portal.front.is_empty() || p.portal.back.is_empty())
            .collect();
        assert_eq!(ways_out.len(), 1, "the door is the only way out");
        assert_eq!(
            ways_out[0].portal.kind,
            engine::world::interior::PortalKind::Door
        );
        assert_eq!(
            indoors.portals_of(CHAPEL).count(),
            9,
            "a door and eight windows"
        );
        let c = church(&mut app);
        assert!(c.seats.len() >= 40, "{} seats", c.seats.len());
        let site = Site::default();
        let down_the_nave =
            (point(&site, 0.0, 0.0, -1.0) - point(&site, 0.0, 0.0, 0.0)).normalize();
        assert!(c.ahead.dot(down_the_nave) > 0.99, "{}", c.ahead);
        let door = c.door.expect("the way out");
        assert!(flat(door.0, point(&site, 0.0, 0.0, OZ)) < 3.0, "{door:?}");
        let mut q = app.world.query::<&UseSpot>();
        let graves = q
            .iter(&app.world)
            .filter(
                |s| matches!(&s.kind, SpotKind::Other(k) if k == engine_npc::funeral::GRAVE_KIND),
            )
            .count();
        assert_eq!(graves, OPEN_GRAVES);
        let mut q = app.world.query::<(&Name, &engine_audio::bells::Bell)>();
        let bells: Vec<String> = q.iter(&app.world).map(|(n, _)| n.to_string()).collect();
        assert_eq!(bells, vec![BELL_NAME.to_string()]);
    }

    /// The footprint the ground keeps its grass off is where the chapel stands, porch and all.
    #[test]
    fn the_footprint_is_the_chapels() {
        let c = lane(CHAPEL_AT[0], CHAPEL_AT[1] - 1.0);
        assert!(
            DVec2::new(c.x - FOOTPRINT.0[0], c.z - FOOTPRINT.0[1]).length() < 0.01,
            "{c}"
        );
        assert!((FOOTPRINT.2.to_degrees() - f64::from(LANE_YAW)).abs() < 0.01);
        assert!(FOOTPRINT.1[0] >= OX && FOOTPRINT.1[1] + 1e-6 >= (OZ + PORCH[0] + OZ) * 0.5);
        let way = &ways()[0].0;
        let end = way.last().unwrap();
        let porch = lane(CHAPEL_AT[0], CHAPEL_AT[1] - OZ - PORCH[0]);
        assert!(DVec2::new(end[0] - porch.x, end[1] - porch.z).length() < 0.5);
    }

    fn folk(app: &mut App, n: usize, at: DVec3) -> Vec<Entity> {
        (0..n)
            .map(|k| {
                app.world
                    .spawn((
                        Name::new(format!("Worshipper {k}")),
                        Transform::from_translation(at),
                    ))
                    .id()
            })
            .collect()
    }

    /// One step of the service at `hour` on the rest day, everyone calm.
    fn tend(app: &mut App, priest: Entity, folk: &[Entity], hour: f64) {
        let pos = |e: Entity| app.world.get::<Transform>(e).unwrap().translation;
        let mut all = vec![Attendee {
            who: priest,
            pos: pos(priest),
            home: "westend.vell".into(),
            priest: true,
            worship: None,
            calm: true,
        }];
        for (k, &e) in folk.iter().enumerate() {
            all.push(Attendee {
                who: e,
                pos: pos(e),
                home: format!("westend.house{}", k / 3),
                priest: false,
                worship: Some((9.0, 11.0)),
                calm: true,
            });
        }
        let now = app.world.resource::<Time>().elapsed_secs_f64();
        let mut events = Vec::new();
        app.world
            .resource_mut::<Service>()
            .tend(&all, |_| true, true, 6, hour, now, &mut events);
        for e in events {
            app.world.write_message(e);
        }
    }

    fn p(app: &App, h: Entity, name: &str) -> f32 {
        app.world
            .get::<AnimationParams>(h)
            .map_or(0.0, |p| p.get(name))
    }

    /// At the door while the bell rings, the hero takes the free seat nearest them (not one of
    /// the congregation's), facing the altar, and keeps the service: standing for the hymn,
    /// kneeling for the prayer, sitting for the sermon; up of themselves when it goes out.
    #[test]
    fn the_hero_keeps_the_service_in_a_pew() {
        let mut app = app();
        let c = church(&mut app);
        app.world.resource_mut::<Service>().churches.push(c.clone());
        let site = Site::default();
        let priest = folk(&mut app, 1, c.altar)[0];
        let congregation = folk(&mut app, 6, point(&site, 0.0, 0.0, OZ + 2.0));
        let door = c.door.unwrap().0;
        let t = Transform::from_translation(door + DVec3::Y * 0.95);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                PlayerControlled::default(),
                Mover::default(),
                t,
                GlobalTransform::from(t),
            ))
            .id();
        assert!(!sit(&mut app.world, h), "no service yet");
        tend(&mut app, priest, &congregation, 8.8);
        let (_, r) = service(&app.world).expect("the bell rings");
        assert_eq!(r.step, Step::Bell);
        assert_eq!(r.seated.len(), 6);
        assert!(sit(&mut app.world, h));
        let pew = *app.world.resource::<InPew>();
        let taken: Vec<DVec3> = r.seated.iter().map(|s| c.seats[s.1].0).collect();
        assert!(taken.iter().all(|s| flat(*s, pew.at) > 0.3), "a free seat");
        let free = free_seat(&c, &r, door).unwrap();
        assert!(flat(free, pew.at) < 1e-6, "the nearest free one");
        assert!(feet(&app.world, h).is_some_and(|f| flat(f, pew.at) < 1e-6));
        assert!(app.world.get::<PlayerControlled>(h).is_none());
        let face = crate::flow::facing(&app.world, h);
        assert!(face.dot(c.ahead.as_vec3()) > 0.99, "facing the altar");
        for (hour, sit_v, pray_v) in [(9.15, 0.0, 0.0), (9.35, 0.0, 1.0), (9.5, 1.0, 0.0)] {
            tend(&mut app, priest, &congregation, hour);
            run(&mut app, 0.2);
            assert!(at_it(&app.world), "still in the pew at {hour}");
            assert_eq!(p(&app, h, clip::SIT), sit_v, "sitting at {hour}");
            assert_eq!(p(&app, h, clip::PRAY), pray_v, "kneeling at {hour}");
        }
        tend(&mut app, priest, &congregation, 10.2);
        run(&mut app, 0.2);
        assert!(!at_it(&app.world), "up as the service goes out");
        assert_eq!(p(&app, h, clip::SIT), 0.0);
        assert!(
            app.world.get::<PlayerControlled>(h).is_some(),
            "the keys back"
        );
        assert!(!sit(&mut app.world, h), "no seats after the blessing");
    }

    /// Each toll swings the bell out through the bellcote and back; after the last it comes
    /// to rest.
    #[test]
    fn the_bell_swings_with_the_tolls_and_comes_to_rest() {
        let mut app = app();
        assert_eq!(bell_swing(&mut app.world), 0.0);
        let toll = |app: &mut App| {
            app.world.write_message(StoryEvent {
                kind: "church_bell".into(),
                place: CHAPEL.into(),
                ..Default::default()
            });
        };
        toll(&mut app);
        let mut most = 0.0f32;
        for _ in 0..3 {
            for _ in 0..48 {
                app.update();
                most = most.max(bell_swing(&mut app.world));
            }
            toll(&mut app);
        }
        assert!(most > 0.6, "swung out {most}");
        run(&mut app, 20.0);
        assert!(bell_swing(&mut app.world) < 1e-4, "at rest");
        // Another place's bell leaves it be.
        app.world.write_message(StoryEvent {
            kind: "church_bell".into(),
            place: "elsewhere".into(),
            ..Default::default()
        });
        run(&mut app, 1.0);
        assert!(bell_swing(&mut app.world) < 1e-4);
    }
}
