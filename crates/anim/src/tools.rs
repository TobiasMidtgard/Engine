//! Tools in a person's hands while they work a spot ([`crate::build::humanoid::HAMMER`],
//! [`crate::build::humanoid::HOE`]): a smith's hand hammer in the right fist while `hammer`
//! is up, a long-handled hoe while `hoe` is, its blade on the ground ahead of the fists
//! (wherever the hoeing takes them); a ladle to `cook`, a kitchen knife to `chop`, a tankard
//! and a cloth to `serve`, a staff to `watch` with, a pipe at the lips to `pipe` for a dance,
//! a cup in the hand of anyone drinking at the inn, a rod and line to fish with (the line
//! down from the tip to a float on the water), a boat's oars from the fists through their
//! locks to the blades, a flat stone to skip, a basket on a shopper's arm, the ware a
//! stallholder hands over, a cup of water held up to one in the stocks, a rotten egg or a
//! cabbage to pelt them with, a battledore to beat the washing, a piece of linen between the
//! hands to peg out or take in, the washing in a basket on the hip, a crier's handbell and
//! proclamation, rolled or open, a sower's seed-lip, a reaper's sickle, a sheaf being bound, a
//! pail in each hand, the well's windlass handle, a crate, a barrel or a sack being hauled, a
//! lamplighter's pole, a juggler's three balls and a glove puppet on each of a puppeteer's
//! hands, a besom swept through both fists, a cloth shaken out, a woodcutter's axe and the
//! armful of split logs, a hawker's crate of pies and the pie served off it, a milk-seller's
//! tin measure ([`crate::build::humanoid::COOK`] and the rest).
//! Taken up when the parameter rises, gone when it drops.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, PointLight, Shape, StandardMaterial};
use engine_world::animation::AnimationParams;

use crate::alarm::{BELL_ROPE_IN_HAND, HORN_IN_HAND};
use crate::animator::Animator;
use crate::attach::{BoneAttachment, animator_world};
use crate::body::{Body, BodyKind};
use crate::brigade::{BOUGH_IN_HAND, BUCKET_IN_HAND};
use crate::build::humanoid::{
    AXE_BUTT, AXE_REACH, BARREL, BROOM_BELOW, BROOM_LENGTH, BRUSH_BUTT, BRUSH_REACH, BRUSH_WIDTH,
    CARRYING_BASKET, CARRYING_LAUNDRY, CARRYING_LOAF, CARRYING_PARCEL, CARRYING_STOOL, CHOP, COOK,
    CRAFT_LAYERS, CRANK_ARM, CRANK_HANDLE, CRATE, DRAWING, FISHING_SEATED, FISHING_STANDING,
    FLESHER_WIDTH, GIVING_WATER, HAMMER, HIDE_ALONG, HIDE_LENGTH, HIDE_RADIUS, HOE, HOE_HELD,
    HOLDING_CUP, HOLDING_LINEN, HOLDING_LOAD, HOLDING_PAILS, HOLDING_PELT, HOLDING_POLE,
    HOLDING_RING, HOLDING_SCRAP, HOLDING_SCROLL, HOLDING_SHEAF, HOLDING_STONE, HOLDING_WARE,
    JUGGLING, LAUNDRY_BASKET, LAUNDRY_ON_HIP, LOAD_KIND, Load, MOUTH, OAR_OUTBOARD, OARLOCK,
    PAIL_BELOW_FIST, PAIL_HEIGHT, PAIL_RADIUS, PAILS_FULL, PIPE, PIPE_DIR, PIPE_LENGTH,
    PLANE_LENGTH, POLE_BUTT, POLE_LIT, POLE_UP, PUPPETEERING, RAISING_CUP, REAP_HELD, REAPING,
    RINGING, ROD_BUTT, ROD_LENGTH, ROWING, SACK, SAW_LENGTH, SCROLL_OPEN, SEED_LIP,
    SEED_LIP_ON_HIPS, SERVE, SKIPPING, SOWING, STOOL_HEIGHT, STOOL_SEAT, WASHING, WATCH,
    WATER_BELOW_BANK, WATER_BELOW_DECK, WINDLASS,
};
use crate::build::humanoid::{
    BAR_LENGTH, BAR_LIFT, COIL_LOOPS, COILING, DAGGER_BLADE, HAMMER_FACE, LOCKPICK_LENGTH,
    PESTLE_LENGTH, PICK_BUTT, PICK_POINT, PICK_REACH, PIKE_LENGTH, PIKE_RIGHT_AT, ROPE_RADIUS,
    SMITH_HAMMER_REACH, SNOWBALL_RADIUS, SPOON_REACH, STICK_LENGTH, TONGS_LENGTH, WHET_BLADE,
    WHET_STONE,
};
use crate::build::humanoid::{BELL_ROPE_TOP, HORN_HELD, HORN_LENGTH, LANTERN_HELD};
use crate::build::humanoid::{DECOY_KEY, DECOY_MIDDLE, DECOY_RADIUS, TRAP_JAWS};
use crate::build::humanoid::{KEY_PINCH, KEY_REACH};
use crate::build::weapons::{BLADE_AXIS, BLADE_EDGE, GRIP, HANDLE_AXIS};
use crate::busk::{BALL_RADIUS, BALLS, JUGGLE_CLOCK, ball_at};
use crate::camp::STICK_IN_HAND;
use crate::delve::{LOCKPICKS_IN_HAND, LOOT_IN_HAND, MINE_PICK_IN_HAND, TORCH_IN_HAND};
use crate::dining::{SPOON_IN_HAND, TANKARD_IN_HAND};
use crate::doors::KEY_IN_HAND;
use crate::grip::{GripPresets, HeldItems};
use crate::hawk::{HOLDING_MEASURE, HOLDING_PIE, PIE_CRATE};
use crate::hunt::{HIDE_IN_HAND, SKIN_KNIFE_IN_HAND};
use crate::limewash::{LIME_BRUSH_IN_HAND, LIME_BUCKET_IN_HAND};
use crate::nip::{HOLDING_CUT_PURSE, HOLDING_NIP_KNIFE};
use crate::pike::PIKE_IN_HAND;
use crate::quay::{COIL_IN_HAND, HOOK_IN_HAND, LINE_SEGMENTS};
use crate::shop::HOLDING_BOARD_WARE;
use crate::smithy::{FLASK_IN_HAND, IRON_COLD, PESTLE_IN_HAND, SMITHING_IN_HAND, VIAL_IN_HAND};
use crate::snow::SNOWBALL_IN_HAND;
use crate::takedown::DAGGER_IN_HAND;
use crate::tend::WHET_IN_HAND;
use crate::traps::{DECOY_IN_HAND, TRAP_IN_HAND};
use crate::xform::Xf;
use crate::yardwork::{AXE_IN_HAND, BROOM_IN_HAND, CLOTH_IN_HAND, LOGS_IN_HAND};

/// A tool for working a spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Hammer,
    /// The tanner's two-handled flesher across both fists.
    Flesher,
    /// The net maker's wooden netting needle.
    NetNeedle,
    /// The spinner's spindle, its whorl below.
    Spindle,
    /// The boatwright's plane under the right palm.
    Plane,
    /// The joiner's handsaw, its blade along the right thumb.
    Saw,
    /// The long-handled limewash brush in the right fist, the head along the thumb.
    LimeBrush,
    /// The limewash bucket hanging from the right fist by its bail, the brush standing in it.
    LimeBucket,
    /// A hunter's skinning knife in the right fist, its blade on out of the thumb side.
    SkinKnife,
    /// A rolled hide held in the left fist, on over the left shoulder.
    Hide,
    /// A blade in the left fist and a whetstone in the right, honing.
    Whet,
    Hoe,
    Ladle,
    Knife,
    /// A tankard in the left hand, a cloth in the right.
    Tankard,
    Staff,
    /// A wooden pipe at the lips, played for a dance.
    Pipe,
    /// A pewter cup in the right hand, drinking at the inn.
    Cup,
    /// A fishing rod in the right fist, its line down to a float on the water (the water
    /// lower under a boat's deck when `afloat`, than under a bank).
    Rod {
        afloat: bool,
    },
    /// A boat's two oars, from the fists through the locks.
    Oars,
    /// A flat stone in the right hand to skip.
    Stone,
    /// A wicker basket on the left forearm.
    Basket,
    /// A wrapped ware in the right hand, handed over a stall's counter.
    Ware,
    /// Something rotten in the right hand to throw.
    Pelt,
    /// A gold ring held up between the right thumb and finger to give.
    Ring,
    /// A wooden battledore in the right fist, to beat the washing.
    Battledore,
    /// A piece of linen hanging from both hands.
    Linen,
    /// The washing in a basket on the left hip.
    LaundryBasket,
    /// A crier's brass handbell in the right fist and the proclamation rolled in the left.
    Bell,
    /// The proclamation rolled in the left fist.
    Scroll,
    /// The proclamation open between the hands, a roller along its top and bottom.
    Proclamation,
    /// A sower's seed-lip on the belly.
    SeedLip,
    /// A reaper's sickle in the right fist.
    Sickle,
    /// A sheaf held across in front, being bound.
    Sheaf,
    /// A wooden pail by its bail in each hand, full or not.
    Pails {
        full: bool,
    },
    /// The well windlass's crank arm and handle, turned in the fists.
    Crank,
    /// Goods being hauled: a crate or a barrel between the hands, a sack lifted in both and
    /// carried on the right shoulder.
    Load(Load),
    /// The lamplighter's pole in the right fist (and the left on it while both hold it), a
    /// little flame at its tip on the lighting round.
    Pole {
        lit: bool,
    },
    /// A juggler's three balls, in the cascade or in the hands.
    Balls,
    /// A glove puppet on each hand, worked over the head: a king in red and gold on the left,
    /// a fool in blue on the right.
    Puppets,
    /// A cutpurse's little knife in the right fist, and the purse it cut in the left hand.
    Nip {
        purse: bool,
    },
    /// A scrap for a dog, a bit of meat on a bone, in the right fist till it is tossed.
    Scrap,
    /// A besom: the shaft along the right fist's thumb (or through both fists), the bundle
    /// of twigs bound on at its foot.
    Broom,
    /// A cloth hanging from both hands, to shake out.
    Cloth,
    /// A woodcutter's axe in the right fist, its head on past the thumb.
    Axe,
    /// An armful of split logs across the forearms.
    Logs,
    /// A hawker's crate of pies carried in the arms, and one pie on the right palm while it
    /// is served (`pie`).
    PieCrate {
        pie: bool,
    },
    /// A milk-seller's tin measure on its long handle, along the right fist's thumb.
    Measure,
    /// A shopkeeper's loaf on the right palm, between the arms, the window board and the
    /// buyer.
    BoardLoaf,
    /// A loaf carried home along the left forearm, pressed to the belly.
    Loaf,
    /// A parcel tied with string, carried before the chest between the hands.
    Parcel,
    /// A three-legged stool under the right arm, its legs out ahead along the forearm.
    Stool,
    /// A coil of rope hanging from the left fist (half of it from the right while a line is
    /// being thrown), the rope running on to the ground ahead or out to where the line landed.
    Coil,
    /// A boat hook in both fists, its head down past the lower (left) one.
    BoatHook,
    /// A pike pole in both fists, its butt back past the right and its spike on up past the
    /// left.
    Pike,
    /// A lit torch held up in the left fist, its light with it.
    Torch,
    /// A miner's pick in the right fist (the left at the handle's end), its head on past the
    /// thumb, the point out on the palm's side.
    MinePick,
    /// A tension wrench in the left fist and a pick in the right, along the thumbs.
    Lockpicks,
    /// A leather purse taken out of a chest, in the right hand.
    Loot,
    /// A door key in the right fist, its shaft on out of the thumb side to the keyhole.
    DoorKey,
    /// A wooden spoon in the right fist, its bowl out along the thumb.
    Spoon,
    /// A stick to poke a fire with, along the thumb out of the right fist.
    Stick,
    /// A smith's tongs in the left fist holding a bar (glowing while `hot`), the hammer in the
    /// right.
    Smithing {
        hot: bool,
    },
    /// An alchemist's pestle held like a dagger in the right fist, down out of its heel.
    Pestle,
    /// A glass vial in the left hand, and the round flask in the right while `flask`.
    Flask {
        flask: bool,
    },
    /// A snowball in the right palm (between both while it is packed).
    Snowball,
    /// A dagger in the right fist, its blade on out of the thumb side (a takedown).
    Dagger,
    /// A spring trap carried by its jaws between the fists, its chain hanging.
    Trap,
    /// The clockwork decoy, a brass walker, carried between the hands.
    Decoy,
    /// An ox horn blown in the right fist, its mouthpiece on out of the thumb side (and a
    /// torch still in the left while `torch`).
    Horn {
        torch: bool,
    },
    /// The alarm bell's rope, hanging straight down from its wheel through both fists.
    BellRope,
    /// A horn-paned lantern hanging from the right fist by its bail.
    Lantern,
    /// A wooden bucket of water hanging from the right fist by its bail (a bucket chain's),
    /// turning with the hand through a throw.
    Bucket,
    /// A green bough in both fists, beating at flames.
    Bough,
}

/// The tool a person holds for the spot it works, and its parts.
#[derive(Component, Debug, Clone, Default)]
pub struct WorkTool {
    pub tool: Option<Tool>,
    parts: Vec<Entity>,
    /// Whether taking it up gave the person its [`HeldItems`] (put away with the tool).
    gripped: bool,
}

/// A long prop's part, placed each frame from `person`'s fists: a hoe's shaft and blade from
/// the right fist to the ground ahead, a watchman's staff stood upright from the ground
/// under the fist, a fishing line and its float, an oar's shaft and blade.
#[derive(Component, Debug, Clone, Copy)]
pub struct HoePart {
    pub(crate) person: Entity,
    kind: PartKind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PartKind {
    HoeShaft,
    HoeBlade,
    Staff,
    /// From the rod's tip to the float, which sits this far below the person's feet.
    Line {
        drop: f32,
    },
    Float {
        drop: f32,
    },
    /// An oar's shaft and blade, left (0) or right (1).
    OarShaft(usize),
    OarBlade(usize),
    /// A basket's handle over the left forearm, its body hanging under, a cloth over it.
    BasketHandle,
    BasketBody,
    BasketCloth,
    /// A sheet hanging this far down from between the fists (the linen, or the
    /// proclamation), and the proclamation's rollers along its top and bottom.
    Sheet {
        hang: f32,
    },
    Roller {
        top: bool,
    },
    /// The washing basket on the left hip, and the linen heaped in it.
    LaundryBody,
    LaundryLinen,
    /// The seed-lip on the belly, and the seed in it.
    LipBody,
    LipSeed,
    /// A sheaf across the hands: its straw, the ears at its head, the band round it.
    SheafStraw,
    SheafEars,
    SheafBand,
    /// The windlass: the axle's end, the crank arm out to the handle, the handle in the fists.
    Axle,
    CrankArm,
    CrankHandle,
    /// A hauled load's body, and a barrel's two hoops (the top one, or not).
    LoadBody(Load),
    LoadHoop {
        top: bool,
    },
    /// The lamplighter's pole: its shaft, the brass snuffer cap on its tip, the wick holder
    /// out of the cap's side, and the wick's flame.
    PoleShaft,
    PoleCap,
    PoleWick,
    PoleFlame,
    /// A juggled ball (which of the three).
    Ball(usize),
    /// The besom's shaft, its twigs, and the band binding them on.
    BroomShaft,
    BroomTwigs,
    BroomBand,
    /// A split log in the armful (which of them).
    Log(usize),
    /// A pie on top of the hawker's crate (which of them).
    CratePie(usize),
    /// The milk running out of the tin measure while it is tipped.
    MilkStream,
    /// A loaf along the left forearm.
    LoafUnderArm,
    /// A parcel between the hands, and the string round it (the way it is tied: 0 across
    /// the hands, 1 the other way).
    Parcel,
    ParcelString(usize),
    /// A piece of something carried between the fists, placed in the fists' frame (x from
    /// the left fist to the right, y up, z back toward the body) by its middle.
    Between {
        at: Vec3,
        turn: Quat,
    },
    /// The stool's seat, and its legs (which of the three).
    StoolSeat,
    StoolLeg(usize),
    /// A loop of the coil (which of them), and a piece of the rope off it (which of them):
    /// hanging from the coiler's right fist to the ground, or a thrown line from the left
    /// fist out.
    CoilLoop(usize),
    LineSeg(usize),
    /// The boat hook's shaft, the spike on its head and the hook back from it.
    HookShaft,
    HookSpike,
    HookBarb,
    /// The pike pole's shaft and the spike on its end.
    PikeShaft,
    PikeSpike,
    /// The bell's rope: from the wheel down to the upper fist (0), between the fists (1),
    /// and its tail hanging below the lower (2); the woollen sally the hands hold.
    BellRope(usize),
    BellSally,
    /// The lantern: its bail, cap, glowing panes, base, and corner posts (which of four).
    LanternBail,
    LanternCap,
    LanternPanes,
    LanternBase,
    LanternPost(usize),
    /// The green bough: its stick through the fists (0), and the leafy sprays at its end.
    Bough(usize),
}

/// How far the cloth hangs from the hands (m).
const CLOTH_HANG: f32 = 0.5;
/// The besom's bundle of twigs: its length and its spread at the foot (radius), m.
const TWIGS: [f32; 2] = [0.42, 0.11];
/// The split logs in an armful: (across from the middle, up, back from the fists, radius,
/// length), m, in the arms' frame (right, up, ahead).
const LOGS: [[f32; 5]; 5] = [
    [0.0, 0.05, 0.04, 0.05, 0.42],
    [0.01, 0.05, 0.13, 0.055, 0.4],
    [-0.02, 0.06, -0.05, 0.045, 0.44],
    [0.02, 0.14, 0.0, 0.05, 0.38],
    [-0.01, 0.14, 0.09, 0.048, 0.41],
];

/// The pies on a hawker's crate: across and along its top from the middle (m).
const CRATE_PIES: [[f32; 2]; 4] = [[-0.12, -0.12], [0.12, -0.11], [-0.11, 0.12], [0.12, 0.12]];
/// A pie: radius and depth (m).
const PIE: [f32; 2] = [0.085, 0.04];
/// The tin measure: its handle's length out of the fist, the cup's radius and depth (m).
const MEASURE_HANDLE: f32 = 0.24;
const MEASURE_CUP: [f32; 2] = [0.045, 0.08];

fn pie_crust() -> StandardMaterial {
    StandardMaterial::hex(0xc4863a).with_roughness(0.65)
}

fn bread() -> StandardMaterial {
    StandardMaterial::hex(0xa8642c).with_roughness(0.75)
}

/// A loaf (m): across, deep, long.
const LOAF: [f32; 3] = [0.12, 0.085, 0.25];
/// A stool's seat thickness (m).
const STOOL_SEAT_THICK: f32 = 0.035;
/// A parcel (m): across between the hands, high, deep.
const PARCEL: [f32; 3] = [0.17, 0.12, 0.22];

fn tin() -> StandardMaterial {
    StandardMaterial::hex(0xa9acad)
        .with_metallic(1.0)
        .with_roughness(0.35)
}

/// How far the linen hangs from the hands, and the proclamation (m).
const LINEN_HANG: f32 = 0.72;
const PROCLAMATION_HANG: f32 = 0.44;
/// The battledore out of the right fist's thumb side, a little down; its blade's length.
const BAT_DIR: Vec3 = Vec3::new(0.0, -0.15, -0.99);
const BAT_BLADE: f32 = 0.3;

/// A sickle's blade: the radius of its curve and how far round it goes (radians).
const SICKLE_RADIUS: f32 = 0.13;
const SICKLE_SWEEP: f32 = 3.4;
/// A sheaf's straw: radius and length (m); held this far to the right of the left fist.
const SHEAF_RADIUS: f32 = 0.075;
const SHEAF_LENGTH: f32 = 0.6;
const SHEAF_FROM_LEFT: f32 = 0.2;
/// How far the windlass axle shows on ahead of the crank (m).
const AXLE_SHOWN: f32 = 0.3;

/// A basket's handle (radius) and body (across, high, along the arm), m.
const BASKET_HANDLE: f32 = 0.13;
const BASKET_BODY: [f32; 3] = [0.22, 0.14, 0.3];

/// How far out ahead of the rod's tip the float lies, m, and the oar blade's length and
/// width.
const FLOAT_AHEAD: f32 = 0.7;
const OAR_BLADE: [f32; 2] = [0.48, 0.15];

/// The hand hammer in the right hand's frame: the handle leaves the fist across it, tipped a
/// little down (as [`crate::demo`]'s sledgehammer), the head square to it in the swing.
const HAMMER_DIR: Vec3 = Vec3::new(0.0, -0.34, -0.94);
const HAMMER_HANDLE: f32 = 0.34;
/// From the right fist to the blade's edge, and on past the fist to the handle's top, m.
const HOE_REACH: f32 = 1.6;
const HOE_TOP: f32 = 0.12;

fn wood() -> StandardMaterial {
    StandardMaterial::hex(0x8a6a45).with_roughness(0.75)
}

fn paper() -> StandardMaterial {
    StandardMaterial::hex(0xe8dcbc).with_roughness(0.9)
}

fn linen() -> StandardMaterial {
    StandardMaterial::hex(0xeeeae0).with_roughness(0.95)
}

/// A carried torch's light (lumens).
pub const TORCH_LUMENS: f32 = 420.0;

fn iron() -> StandardMaterial {
    StandardMaterial::hex(0x3c3d40)
        .with_metallic(1.0)
        .with_roughness(0.5)
}

/// A ladle's handle leaves the little-finger side of the fist, tipped toward the fingers, so
/// the bowl hangs below a hand held over the pot.
const LADLE_DIR: Vec3 = Vec3::new(0.0, -0.55, 0.835);
/// A staff's length above the fist, and all of it, m.
const STAFF_UP: f32 = 0.42;
const STAFF_LENGTH: f32 = 1.55;

/// The parts of a small held tool: (bone, shape, material, offset and rotation in the fist).
/// The tool for the craft whose layer is (mostly) up, if any: by the eased weights of
/// [`CRAFT_LAYERS`] (scrape, mend, throw_pot, spin, plane, saw, twist_rope).
fn craft_tool(params: &AnimationParams) -> Option<Tool> {
    let tools = [
        Some(Tool::Flesher),
        Some(Tool::NetNeedle),
        None,
        Some(Tool::Spindle),
        Some(Tool::Plane),
        Some(Tool::Saw),
        None,
    ];
    CRAFT_LAYERS
        .iter()
        .zip(tools)
        .find(|((_, weight, _), _)| params.get(weight) > 0.5)
        .and_then(|(_, tool)| tool)
}

/// The fixed shapes a body holds for `tool`, each on a bone: (bone, shape, material, offset
/// and turn from the bone, attached as `BoneAttachment::new(person, bone).with_offset(offset,
/// turn).in_fist()`). Empty for the tools posed every frame (a hoe, a bell rope, a bough),
/// which follow the body's [`Animator`] here.
pub fn held_parts(tool: Tool) -> Vec<(&'static str, Shape, StandardMaterial, Vec3, Quat)> {
    let cyl = |radius: f32, height: f32| Shape::Cylinder {
        radius,
        height,
        segments: 12,
    };
    let along = |dir: Vec3| Quat::from_rotation_arc(Vec3::Y, dir.normalize());
    match tool {
        Tool::Ladle => {
            let d = LADLE_DIR.normalize();
            vec![
                (
                    "hand_r",
                    cyl(0.011, 0.42),
                    wood(),
                    GRIP + d * 0.15,
                    along(d),
                ),
                (
                    "hand_r",
                    Shape::Sphere {
                        radius: 0.045,
                        segments: 12,
                    },
                    iron(),
                    GRIP + d * 0.37,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::Knife => {
            let d = BLADE_AXIS.normalize();
            let edge = BLADE_EDGE.normalize();
            let blade = Quat::from_mat3(&Mat3::from_cols(edge.cross(d), d, edge)).normalize();
            vec![
                ("hand_r", cyl(0.014, 0.11), wood(), GRIP + d * 0.0, along(d)),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.003, 0.17, 0.035],
                    },
                    StandardMaterial::hex(0xbfc3c8)
                        .with_metallic(1.0)
                        .with_roughness(0.3),
                    GRIP + d * 0.14 + edge * 0.008,
                    blade,
                ),
            ]
        }
        Tool::Tankard => {
            // The tankard upright by its handle in the left fist (its body toward the palm),
            // a folded cloth in the right.
            let up = HANDLE_AXIS.normalize();
            let pewter = StandardMaterial::hex(0x9a9a94)
                .with_metallic(0.9)
                .with_roughness(0.35);
            vec![
                (
                    "hand_l",
                    cyl(0.045, 0.14),
                    pewter,
                    GRIP + Vec3::X * 0.065 + up * 0.01,
                    along(-up),
                ),
                (
                    "hand_r",
                    Shape::RoundedCuboid {
                        size: [0.06, 0.11, 0.07],
                        radius: 0.012,
                        segments: 0,
                    },
                    StandardMaterial::hex(0xd8d0bd).with_roughness(0.95),
                    GRIP,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::Pipe => {
            // At the lips in the head's frame (the hands are posed onto it), a darker bell
            // at its end.
            let d = PIPE_DIR.normalize();
            vec![
                (
                    "head",
                    cyl(0.0105, PIPE_LENGTH),
                    StandardMaterial::hex(0x6e4f32).with_roughness(0.6),
                    MOUTH + d * (PIPE_LENGTH * 0.5 + 0.005),
                    along(d),
                ),
                (
                    "head",
                    cyl(0.017, 0.035),
                    StandardMaterial::hex(0x4a3320).with_roughness(0.6),
                    MOUTH + d * (PIPE_LENGTH - 0.012),
                    along(d),
                ),
            ]
        }
        Tool::Cup => {
            // Upright by its handle in the right fist, its body toward the palm.
            let up = HANDLE_AXIS.normalize();
            vec![(
                "hand_r",
                cyl(0.042, 0.13),
                StandardMaterial::hex(0x9a9a94)
                    .with_metallic(0.9)
                    .with_roughness(0.35),
                GRIP - Vec3::X * 0.062 + up * 0.01,
                along(-up),
            )]
        }
        Tool::Rod { .. } => {
            // Along the thumb out of the fist: a cork grip either side of it, the blank
            // thinning toward the tip.
            let a = HANDLE_AXIS.normalize();
            let piece = |from: f32, to: f32| (GRIP + a * (from + to) * 0.5, to - from);
            let (grip_at, grip_len) = piece(-ROD_BUTT, 0.22);
            let (low_at, low_len) = piece(0.22, 1.3);
            let (tip_at, tip_len) = piece(1.3, ROD_LENGTH);
            let blank = || StandardMaterial::hex(0x3b2a1e).with_roughness(0.45);
            vec![
                (
                    "hand_r",
                    cyl(0.0135, grip_len),
                    StandardMaterial::hex(0xb08a5c).with_roughness(0.9),
                    grip_at,
                    along(a),
                ),
                ("hand_r", cyl(0.0075, low_len), blank(), low_at, along(a)),
                ("hand_r", cyl(0.0042, tip_len), blank(), tip_at, along(a)),
            ]
        }
        Tool::Ware => vec![(
            "hand_r",
            // A parcel in cloth, the fist under its near end.
            Shape::RoundedCuboid {
                size: [0.13, 0.1, 0.22],
                radius: 0.025,
                segments: 0,
            },
            StandardMaterial::hex(0xe4dccb).with_roughness(0.95),
            GRIP - Vec3::X * 0.07 + Vec3::Z * 0.0,
            Quat::IDENTITY,
        )],
        Tool::PieCrate { pie: true } => vec![(
            "hand_r",
            // Flat on the open palm (the right palm faces the hand's -X).
            Shape::Cylinder {
                radius: PIE[0],
                height: PIE[1],
                segments: 18,
            },
            pie_crust(),
            GRIP * 0.75 - Vec3::X * (0.02 + PIE[1] * 0.5),
            Quat::from_rotation_arc(Vec3::Y, Vec3::NEG_X),
        )],
        Tool::Measure => {
            // The handle along the thumb out of the fist, the cup at its end opening up the
            // hand's +Y (up while the measure is carried level).
            let a = HANDLE_AXIS.normalize();
            let cup_at = GRIP + a * (MEASURE_HANDLE + MEASURE_CUP[0]) + Vec3::Y * 0.02;
            vec![
                (
                    "hand_r",
                    cyl(0.008, MEASURE_HANDLE + 0.04),
                    wood(),
                    GRIP + a * (MEASURE_HANDLE * 0.5 - 0.02),
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cylinder {
                        radius: MEASURE_CUP[0],
                        height: MEASURE_CUP[1],
                        segments: 16,
                    },
                    tin(),
                    cup_at,
                    Quat::IDENTITY,
                ),
                (
                    "hand_r",
                    // The milk, a little under the rim.
                    Shape::Cylinder {
                        radius: MEASURE_CUP[0] - 0.004,
                        height: 0.006,
                        segments: 16,
                    },
                    StandardMaterial::hex(0xf4f1e8).with_roughness(0.3),
                    cup_at + Vec3::Y * (MEASURE_CUP[1] * 0.5 - 0.012),
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::BoardLoaf => vec![(
            "hand_r",
            // On the open palm (the right palm faces the hand's -X), across it along the
            // thumb, so it lies flat whether the hand is over it or under it.
            Shape::RoundedCuboid {
                size: [LOAF[1], LOAF[0], LOAF[2]],
                radius: 0.035,
                segments: 0,
            },
            bread(),
            GRIP * 0.8 - Vec3::X * (LOAF[1] * 0.5),
            Quat::IDENTITY,
        )],
        Tool::Pelt => vec![(
            "hand_r",
            Shape::Sphere {
                radius: 0.045,
                segments: 10,
            },
            StandardMaterial::hex(0x6b7a3a).with_roughness(0.9),
            GRIP - Vec3::X * 0.035,
            Quat::IDENTITY,
        )],
        Tool::Ring => vec![(
            "hand_r",
            Shape::Torus {
                radius: 0.016,
                tube: 0.0045,
                segments: 16,
            },
            StandardMaterial::hex(0xd4a640)
                .with_metallic(1.0)
                .with_roughness(0.25),
            GRIP + HANDLE_AXIS.normalize() * 0.045,
            Quat::from_rotation_arc(Vec3::Y, Vec3::X),
        )],
        Tool::Scrap => {
            // A knuckle of bone along the thumb, the meat on it against the palm.
            let a = HANDLE_AXIS.normalize();
            vec![
                (
                    "hand_r",
                    cyl(0.009, 0.1),
                    StandardMaterial::hex(0xe2d6bc).with_roughness(0.6),
                    GRIP + a * 0.01,
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::RoundedCuboid {
                        size: [0.034, 0.05, 0.045],
                        radius: 0.014,
                        segments: 0,
                    },
                    StandardMaterial::hex(0x7c3b2a).with_roughness(0.7),
                    GRIP - Vec3::X * 0.022 + a * 0.012,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::Stone => vec![(
            "hand_r",
            // Flat against the palm (the right palm faces the fist's -X).
            Shape::RoundedCuboid {
                size: [0.022, 0.06, 0.055],
                radius: 0.009,
                segments: 0,
            },
            StandardMaterial::hex(0x85827a).with_roughness(0.85),
            GRIP - Vec3::X * 0.03,
            Quat::IDENTITY,
        )],
        Tool::Battledore => {
            let d = BAT_DIR.normalize();
            let head = Vec3::X.cross(d).normalize();
            let blade = Quat::from_mat3(&Mat3::from_cols(d.cross(head), d, head)).normalize();
            vec![
                (
                    "hand_r",
                    cyl(0.016, 0.17),
                    wood(),
                    GRIP + d * 0.03,
                    along(d),
                ),
                (
                    "hand_r",
                    Shape::RoundedCuboid {
                        size: [0.1, BAT_BLADE, 0.018],
                        radius: 0.007,
                        segments: 0,
                    },
                    StandardMaterial::hex(0xa88a62).with_roughness(0.8),
                    GRIP + d * (0.1 + BAT_BLADE * 0.5),
                    blade,
                ),
            ]
        }
        Tool::Bell | Tool::Scroll => {
            let a = HANDLE_AXIS.normalize();
            let mut parts = vec![("hand_l", cyl(0.022, 0.32), paper(), GRIP, along(a))];
            if tool == Tool::Bell {
                // The handle up out of the thumb side, the bell's mouth down past the little
                // finger (a cone's tip is its +Y).
                parts.push(("hand_r", cyl(0.013, 0.1), wood(), GRIP + a * 0.02, along(a)));
                parts.push((
                    "hand_r",
                    Shape::Cone {
                        radius: 0.052,
                        height: 0.1,
                        segments: 16,
                    },
                    StandardMaterial::hex(0xb5893a)
                        .with_metallic(1.0)
                        .with_roughness(0.3),
                    GRIP - a * 0.09,
                    along(a),
                ));
            }
            parts
        }
        Tool::Sickle => {
            // A short handle out of the thumb side, the blade curving from its end round
            // toward the palm's side, flat in the plane of the handle and the palm.
            let a = HANDLE_AXIS.normalize();
            let n = Vec3::NEG_X;
            let handle_end = GRIP + a * 0.1;
            let centre = handle_end + n * SICKLE_RADIUS;
            let point = |phi: f32| centre + (-n * phi.cos() + a * phi.sin()) * SICKLE_RADIUS;
            let mut parts = vec![(
                "hand_r",
                cyl(0.015, 0.13),
                StandardMaterial::hex(0x6b4a2c).with_roughness(0.7),
                GRIP + a * 0.035,
                along(a),
            )];
            let steel = || {
                StandardMaterial::hex(0xa4a8ad)
                    .with_metallic(1.0)
                    .with_roughness(0.35)
            };
            let segments = 8;
            for i in 0..segments {
                let (p0, p1) = (
                    SICKLE_SWEEP * i as f32 / segments as f32,
                    SICKLE_SWEEP * (i + 1) as f32 / segments as f32,
                );
                let (a0, a1) = (point(p0), point(p1));
                let tangent = (a1 - a0).normalize();
                let mid = (a0 + a1) * 0.5;
                let radial = (centre - mid).normalize();
                let radial = (radial - tangent * radial.dot(tangent)).normalize();
                let normal = radial.cross(tangent);
                // Tapering to the point, the edge on the inside of the curve.
                let width = 0.028 * (1.0 - 0.75 * (i as f32 + 0.5) / segments as f32);
                parts.push((
                    "hand_r",
                    Shape::Cuboid {
                        size: [width, a0.distance(a1) + 0.004, 0.004],
                    },
                    steel(),
                    mid - radial * (width * 0.5 - 0.004),
                    Quat::from_mat3(&Mat3::from_cols(radial, tangent, normal)).normalize(),
                ));
            }
            parts
        }
        Tool::Pails { full } => {
            // Hanging under each fist by the bail (across the fist, the thumb side ahead), the
            // pail's top [`PAIL_BELOW_FIST`] down the fingers.
            let a = HANDLE_AXIS.normalize();
            let down = Vec3::NEG_Y;
            let top = GRIP + down * PAIL_BELOW_FIST;
            let oak = || StandardMaterial::hex(0x86663f).with_roughness(0.8);
            let mut parts = Vec::new();
            for hand in ["hand_l", "hand_r"] {
                parts.push((
                    hand,
                    cyl(PAIL_RADIUS, PAIL_HEIGHT),
                    oak(),
                    top + down * (PAIL_HEIGHT * 0.5),
                    Quat::IDENTITY,
                ));
                for at in [0.02, PAIL_HEIGHT - 0.03] {
                    parts.push((
                        hand,
                        Shape::Torus {
                            radius: PAIL_RADIUS + 0.002,
                            tube: 0.008,
                            segments: 20,
                        },
                        iron(),
                        top + down * at,
                        Quat::IDENTITY,
                    ));
                }
                // The bail: across the fist, and down each side to the rim.
                parts.push((hand, cyl(0.006, 0.1), iron(), GRIP, along(a)));
                for side in [-1.0f32, 1.0] {
                    let from = GRIP + a * (0.05 * side);
                    let to = top + a * (PAIL_RADIUS * side);
                    parts.push((
                        hand,
                        cyl(0.005, from.distance(to)),
                        iron(),
                        (from + to) * 0.5,
                        along(to - from),
                    ));
                }
                if full {
                    parts.push((
                        hand,
                        cyl(PAIL_RADIUS - 0.012, 0.01),
                        StandardMaterial::hex(0x3e5a66)
                            .with_metallic(0.0)
                            .with_roughness(0.08),
                        top - down * 0.002,
                        Quat::IDENTITY,
                    ));
                }
            }
            parts
        }
        Tool::Puppets => {
            // Worn over the hand, the fingers up in the head: the robe from the wrist up to the
            // neck, the head on the fingertips, its face (and nose) out of the palm, the
            // little hands out at the sides, a hat on top.
            let mut parts = Vec::new();
            let skin = || StandardMaterial::hex(0xe8b896).with_roughness(0.6);
            let flip = Quat::from_rotation_x(std::f32::consts::PI);
            for (bone, palm, robe, hat) in [
                ("hand_l", Vec3::X, 0xa8302a, 0xd8b030),
                ("hand_r", Vec3::NEG_X, 0x2f5f9a, 0xece4d4),
            ] {
                let cloth = |hex: u32| StandardMaterial::hex(hex).with_roughness(0.9);
                let up = Vec3::NEG_Y;
                parts.push((
                    bone,
                    Shape::Cone {
                        radius: 0.095,
                        height: 0.3,
                        segments: 14,
                    },
                    cloth(robe),
                    up * 0.0,
                    flip,
                ));
                // A collar where the robe meets the head.
                parts.push((
                    bone,
                    Shape::Torus {
                        radius: 0.035,
                        tube: 0.014,
                        segments: 14,
                    },
                    cloth(hat),
                    up * 0.135,
                    Quat::IDENTITY,
                ));
                let head = up * 0.2;
                parts.push((
                    bone,
                    Shape::Sphere {
                        radius: 0.062,
                        segments: 14,
                    },
                    skin(),
                    head,
                    Quat::IDENTITY,
                ));
                parts.push((
                    bone,
                    Shape::Sphere {
                        radius: 0.016,
                        segments: 8,
                    },
                    StandardMaterial::hex(0xd07060).with_roughness(0.6),
                    head + palm * 0.062,
                    Quat::IDENTITY,
                ));
                for side in [-1.0f32, 1.0] {
                    // The eyes, and the little hands at the sides.
                    parts.push((
                        bone,
                        Shape::Sphere {
                            radius: 0.008,
                            segments: 6,
                        },
                        StandardMaterial::hex(0x1a1410),
                        head + palm * 0.052 + Vec3::Z * (0.024 * side) + up * 0.02,
                        Quat::IDENTITY,
                    ));
                    parts.push((
                        bone,
                        Shape::Sphere {
                            radius: 0.024,
                            segments: 8,
                        },
                        skin(),
                        up * 0.08 + Vec3::Z * (0.1 * side) + palm * 0.02,
                        Quat::IDENTITY,
                    ));
                }
                // The king's crown, the fool's cap.
                parts.push((
                    bone,
                    Shape::Cone {
                        radius: 0.05,
                        height: 0.11,
                        segments: 10,
                    },
                    if bone == "hand_l" {
                        StandardMaterial::hex(hat)
                            .with_metallic(1.0)
                            .with_roughness(0.3)
                    } else {
                        cloth(hat)
                    },
                    up * 0.29,
                    flip,
                ));
            }
            parts
        }
        Tool::Nip { purse } => {
            // The knife's short handle in the fist along the thumb, its blade on past it.
            let a = HANDLE_AXIS.normalize();
            let mut parts = vec![
                (
                    "hand_r",
                    cyl(0.008, 0.07),
                    StandardMaterial::hex(0x4a3524).with_roughness(0.8),
                    GRIP + a * 0.01,
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.003, 0.055, 0.013],
                    },
                    iron(),
                    GRIP + a * 0.07,
                    along(a),
                ),
            ];
            if purse {
                // A leather purse on the left palm (the palm is the hand's +X), its strings cut.
                let leather = || StandardMaterial::hex(0x6b4a2e).with_roughness(0.85);
                parts.push((
                    "hand_l",
                    Shape::RoundedCuboid {
                        size: [0.055, 0.08, 0.07],
                        radius: 0.025,
                        segments: 0,
                    },
                    leather(),
                    GRIP + Vec3::X * 0.045,
                    Quat::IDENTITY,
                ));
                parts.push((
                    "hand_l",
                    cyl(0.012, 0.03),
                    leather(),
                    GRIP + Vec3::X * 0.045 + Vec3::NEG_Y * 0.05,
                    Quat::IDENTITY,
                ));
            }
            parts
        }
        Tool::Flesher => {
            // Two handles across the fists (along the thumbs, palms down), the blade between
            // them a little ahead, toward the fingers.
            let a = HANDLE_AXIS;
            let w = FLESHER_WIDTH;
            vec![
                ("hand_r", cyl(0.016, 0.11), wood(), GRIP, along(a)),
                ("hand_r", cyl(0.016, 0.11), wood(), GRIP + a * w, along(a)),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.006, 0.045, w - 0.1],
                    },
                    iron(),
                    GRIP + a * (w * 0.5) + Vec3::NEG_Y * 0.045,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::NetNeedle => vec![(
            "hand_r",
            Shape::Cuboid {
                size: [0.006, 0.026, 0.19],
            },
            StandardMaterial::hex(0xb89a6a).with_roughness(0.7),
            GRIP + HANDLE_AXIS * 0.08,
            Quat::IDENTITY,
        )],
        Tool::Spindle => vec![
            (
                "hand_r",
                cyl(0.006, 0.3),
                wood(),
                GRIP + Vec3::Z * 0.06,
                along(Vec3::Z),
            ),
            (
                "hand_r",
                cyl(0.032, 0.018),
                StandardMaterial::hex(0x6e4c30).with_roughness(0.8),
                GRIP + Vec3::Z * 0.17,
                along(Vec3::Z),
            ),
            (
                "hand_r",
                Shape::Sphere {
                    radius: 0.022,
                    segments: 8,
                },
                StandardMaterial::hex(0xe6dcc4).with_roughness(1.0),
                GRIP + Vec3::NEG_Z * 0.04,
                Quat::IDENTITY,
            ),
        ],
        Tool::Plane => {
            // Under the palm (the hand's -X), running ahead along the fingers (-Y).
            let body = GRIP + Vec3::NEG_X * 0.07 + Vec3::NEG_Y * (PLANE_LENGTH * 0.3);
            vec![
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.06, PLANE_LENGTH, 0.07],
                    },
                    StandardMaterial::hex(0x8a6a44).with_roughness(0.7),
                    body,
                    Quat::IDENTITY,
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.05, 0.012, 0.045],
                    },
                    iron(),
                    body + Vec3::X * 0.03 + Vec3::NEG_Y * 0.02,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::SkinKnife => {
            // A short horn handle in the fist along the thumb, the blade on past it with its
            // back up the thumb's side and the edge out over the knuckles.
            let a = HANDLE_AXIS.normalize();
            vec![
                (
                    "hand_r",
                    cyl(0.012, 0.1),
                    StandardMaterial::hex(0x3b2c22).with_roughness(0.7),
                    GRIP + a * 0.0,
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.003, 0.13, 0.024],
                    },
                    iron(),
                    GRIP + a * 0.115 + Vec3::NEG_Y * 0.004,
                    along(a),
                ),
            ]
        }
        Tool::Whet => {
            // The blade on out of the left thumb side, flat across the fingers' way (its
            // edges up and down when the fingers hang), a cross guard at the fist; the stone
            // in the right fist along the thumb.
            let a = HANDLE_AXIS.normalize();
            let steel = || {
                StandardMaterial::hex(0xb9bec4)
                    .with_metallic(1.0)
                    .with_roughness(0.25)
            };
            vec![
                (
                    "hand_l",
                    cyl(0.014, 0.11),
                    StandardMaterial::hex(0x3d2a1e).with_roughness(0.8),
                    GRIP,
                    along(a),
                ),
                (
                    "hand_l",
                    Shape::Cuboid {
                        size: [0.02, 0.11, 0.018],
                    },
                    iron(),
                    GRIP + a * 0.065,
                    Quat::IDENTITY,
                ),
                (
                    "hand_l",
                    Shape::Cuboid {
                        size: [0.004, 0.04, WHET_BLADE],
                    },
                    steel(),
                    GRIP + a * (0.075 + WHET_BLADE * 0.5),
                    Quat::IDENTITY,
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [WHET_STONE.y, WHET_STONE.x, WHET_STONE.z],
                    },
                    StandardMaterial::hex(0x6f6b62).with_roughness(0.95),
                    GRIP,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::Torch => {
            // An ash stave along the thumb, a little proud of the fist's heel; its head wrapped
            // in pitch-soaked cloth, the flame on it (the light goes on the outer flame).
            let a = HANDLE_AXIS.normalize();
            vec![
                (
                    "hand_l",
                    cyl(0.017, 0.55),
                    StandardMaterial::hex(0x6b4f33).with_roughness(0.85),
                    GRIP + a * 0.155,
                    along(a),
                ),
                (
                    "hand_l",
                    cyl(0.031, 0.13),
                    StandardMaterial::hex(0x2a2119).with_roughness(0.95),
                    GRIP + a * 0.39,
                    along(a),
                ),
                (
                    "hand_l",
                    Shape::Cone {
                        radius: 0.022,
                        height: 0.09,
                        segments: 10,
                    },
                    StandardMaterial::hex(0xffc060).with_emissive([1.0, 0.7, 0.3], 8.0),
                    GRIP + a * 0.49,
                    along(a),
                ),
                (
                    "hand_l",
                    Shape::Cone {
                        radius: 0.034,
                        height: 0.13,
                        segments: 12,
                    },
                    StandardMaterial::hex(0xff6a14).with_emissive([1.0, 0.32, 0.05], 4.0),
                    GRIP + a * 0.53,
                    along(a),
                ),
                // The flame's round foot on the wrap, last: the light goes on it.
                (
                    "hand_l",
                    Shape::Sphere {
                        radius: 0.038,
                        segments: 12,
                    },
                    StandardMaterial::hex(0xff8a2a).with_emissive([1.0, 0.42, 0.1], 5.0),
                    GRIP + a * 0.47,
                    along(a),
                ),
            ]
        }
        Tool::MinePick => {
            // The handle along the thumb; the iron head across it at its far end, the point
            // out on the palm's side (the hand's -X), the flat chisel end on the back's.
            let a = HANDLE_AXIS.normalize();
            let length = PICK_REACH + PICK_BUTT + 0.04;
            let head = GRIP + a * PICK_REACH;
            vec![
                (
                    "hand_r",
                    cyl(0.018, length),
                    StandardMaterial::hex(0x8f6d45).with_roughness(0.75),
                    GRIP + a * (length * 0.5 - PICK_BUTT),
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.05, 0.065, 0.05],
                    },
                    iron(),
                    head,
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [PICK_POINT + 0.1 - 0.08, 0.036, 0.032],
                    },
                    iron(),
                    head + Vec3::X * (0.1 - (PICK_POINT + 0.02) * 0.5),
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cone {
                        radius: 0.017,
                        height: 0.08,
                        segments: 8,
                    },
                    iron(),
                    head - Vec3::X * (PICK_POINT - 0.04),
                    Quat::from_rotation_arc(Vec3::Y, Vec3::NEG_X),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.05, 0.055, 0.012],
                    },
                    iron(),
                    head + Vec3::X * 0.12,
                    along(a),
                ),
            ]
        }
        Tool::Lockpicks => {
            // Thin steel along each thumb to the keyhole: a hooked pick with a little wooden
            // grip in the right fist, a flat wrench in the left.
            let a = HANDLE_AXIS.normalize();
            let steel = || {
                StandardMaterial::hex(0xc4c8cc)
                    .with_metallic(1.0)
                    .with_roughness(0.3)
            };
            vec![
                (
                    "hand_r",
                    cyl(0.0055, 0.05),
                    StandardMaterial::hex(0x4a3524).with_roughness(0.8),
                    GRIP,
                    along(a),
                ),
                (
                    "hand_r",
                    cyl(0.0022, LOCKPICK_LENGTH),
                    steel(),
                    GRIP + a * (LOCKPICK_LENGTH * 0.5),
                    along(a),
                ),
                (
                    "hand_r",
                    cyl(0.002, 0.014),
                    steel(),
                    GRIP + a * LOCKPICK_LENGTH + Vec3::Y * 0.006,
                    Quat::IDENTITY,
                ),
                (
                    "hand_l",
                    Shape::Cuboid {
                        size: [0.006, LOCKPICK_LENGTH, 0.0018],
                    },
                    steel(),
                    GRIP + a * (LOCKPICK_LENGTH * 0.5),
                    along(a),
                ),
                (
                    "hand_l",
                    Shape::Cuboid {
                        size: [0.006, 0.0018, 0.03],
                    },
                    steel(),
                    GRIP + Vec3::Y * 0.012,
                    along(a),
                ),
            ]
        }
        Tool::Stick => {
            // A thin branch along the thumb, its far end charred.
            let a = HANDLE_AXIS.normalize();
            vec![
                (
                    "hand_r",
                    cyl(0.011, STICK_LENGTH),
                    StandardMaterial::hex(0x6e5236).with_roughness(0.9),
                    GRIP + a * (STICK_LENGTH * 0.5 - 0.1),
                    along(a),
                ),
                (
                    "hand_r",
                    cyl(0.012, 0.1),
                    StandardMaterial::hex(0x1e1712).with_roughness(0.95),
                    GRIP + a * (STICK_LENGTH - 0.15),
                    along(a),
                ),
            ]
        }
        Tool::Spoon => {
            // A wooden spoon along the thumb out of the fist, its bowl flat across the palm.
            let a = HANDLE_AXIS.normalize();
            let wood = || StandardMaterial::hex(0xa47a4a).with_roughness(0.7);
            vec![
                (
                    "hand_r",
                    cyl(0.0055, SPOON_REACH),
                    wood(),
                    GRIP + a * (SPOON_REACH * 0.5 - 0.03),
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::RoundedCuboid {
                        size: [0.012, 0.036, 0.052],
                        radius: 0.006,
                        segments: 0,
                    },
                    wood(),
                    GRIP + a * SPOON_REACH,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::DoorKey => {
            // An iron key pinched between the thumb and the forefinger's side: its round bow
            // flat to the thumb, the shaft on along the fingers, the bit at its tip.
            let pinch = Vec3::new(0.0, -KEY_PINCH[0], -KEY_PINCH[1]);
            let key = || {
                StandardMaterial::hex(0x6b6259)
                    .with_metallic(1.0)
                    .with_roughness(0.45)
            };
            vec![
                (
                    "hand_r",
                    Shape::Torus {
                        radius: 0.016,
                        tube: 0.004,
                        segments: 14,
                    },
                    key(),
                    pinch + Vec3::new(0.0, 0.012, -0.006),
                    Quat::from_rotation_arc(Vec3::Y, Vec3::Z),
                ),
                (
                    "hand_r",
                    cyl(0.0042, KEY_REACH),
                    key(),
                    pinch - Vec3::Y * (KEY_REACH * 0.5),
                    Quat::IDENTITY,
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.016, 0.014, 0.004],
                    },
                    key(),
                    pinch - Vec3::Y * (KEY_REACH - 0.01) - Vec3::X * 0.008,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::Loot => {
            // A plump leather purse in the palm, its drawn neck and cord up past the thumb.
            let a = HANDLE_AXIS.normalize();
            let leather = || StandardMaterial::hex(0x6a4428).with_roughness(0.85);
            vec![
                (
                    "hand_r",
                    Shape::Sphere {
                        radius: 0.043,
                        segments: 12,
                    },
                    leather(),
                    GRIP + Vec3::X * -0.02,
                    Quat::IDENTITY,
                ),
                (
                    "hand_r",
                    cyl(0.014, 0.035),
                    leather(),
                    GRIP + Vec3::X * -0.02 + a * 0.05,
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Torus {
                        radius: 0.016,
                        tube: 0.003,
                        segments: 12,
                    },
                    StandardMaterial::hex(0xc9a35a).with_roughness(0.6),
                    GRIP + Vec3::X * -0.02 + a * 0.058,
                    along(a),
                ),
            ]
        }
        Tool::Smithing { hot } => {
            // The tongs' two reins along the left thumb to their jaws, the bar on past them
            // (last: a hot one carries a light); the hammer's handle along the right thumb, its
            // head across the end, the face on the palm's side (the hand's -X).
            let a = HANDLE_AXIS.normalize();
            let rein = |side: f32| {
                (
                    "hand_l",
                    cyl(0.007, TONGS_LENGTH + 0.06),
                    iron(),
                    GRIP + a * (TONGS_LENGTH * 0.5 - 0.03) + Vec3::X * 0.009 * side,
                    along(a),
                )
            };
            let bar = if hot {
                StandardMaterial::hex(0xff6a20).with_emissive([1.0, 0.3, 0.04], 7.0)
            } else {
                StandardMaterial::hex(0x2c2b2a)
                    .with_metallic(0.9)
                    .with_roughness(0.6)
            };
            let length = SMITH_HAMMER_REACH + 0.09;
            // The bar lifted out of the tongs' line toward the back of the fist (the hand's +Y).
            let lifted = (a * (1.0 - BAR_LIFT * BAR_LIFT).sqrt() + Vec3::Y * BAR_LIFT).normalize();
            vec![
                rein(1.0),
                rein(-1.0),
                (
                    "hand_l",
                    Shape::Cuboid {
                        size: [0.04, 0.03, 0.022],
                    },
                    iron(),
                    GRIP + a * TONGS_LENGTH,
                    along(a),
                ),
                (
                    "hand_r",
                    cyl(0.015, length),
                    StandardMaterial::hex(0x8f6d45).with_roughness(0.75),
                    GRIP + a * (length * 0.5 - 0.07),
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [HAMMER_FACE * 2.0, 0.045, 0.045],
                    },
                    iron(),
                    GRIP + a * SMITH_HAMMER_REACH,
                    along(a),
                ),
                (
                    "hand_l",
                    Shape::Cuboid {
                        size: [0.022, BAR_LENGTH, 0.014],
                    },
                    bar,
                    GRIP + a * TONGS_LENGTH + lifted * (BAR_LENGTH * 0.5 - 0.02),
                    along(lifted),
                ),
            ]
        }
        Tool::Snowball => {
            // Packed snow in the palm (the hand's -X).
            vec![(
                "hand_r",
                Shape::Sphere {
                    radius: SNOWBALL_RADIUS,
                    segments: 12,
                },
                StandardMaterial::hex(0xf4f7fb).with_roughness(0.95),
                GRIP + Vec3::new(-(SNOWBALL_RADIUS + 0.018), 0.012, 0.0),
                Quat::IDENTITY,
            )]
        }
        Tool::Dagger => {
            // A leather-bound grip in the fist along the thumb, an iron guard across it and a
            // double-edged blade on past it to its point.
            let a = HANDLE_AXIS.normalize();
            let steel = StandardMaterial::hex(0xc4c8cc)
                .with_metallic(1.0)
                .with_roughness(0.28);
            vec![
                (
                    "hand_r",
                    cyl(0.013, 0.11),
                    StandardMaterial::hex(0x2e2118).with_roughness(0.75),
                    GRIP + a * 0.005,
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.075, 0.012, 0.016],
                    },
                    iron(),
                    GRIP + a * 0.062,
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.026, DAGGER_BLADE - 0.03, 0.004],
                    },
                    steel,
                    GRIP + a * (0.068 + (DAGGER_BLADE - 0.03) * 0.5),
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cone {
                        radius: 0.013,
                        height: 0.04,
                        segments: 4,
                    },
                    steel,
                    GRIP + a * (0.068 + DAGGER_BLADE - 0.03 + 0.02),
                    along(a),
                ),
            ]
        }
        Tool::Pestle => {
            // Turned wood down out of the fist's heel, its round end in the bowl.
            let a = HANDLE_AXIS.normalize();
            let stone = || StandardMaterial::hex(0xb8b0a2).with_roughness(0.8);
            vec![
                (
                    "hand_r",
                    cyl(0.015, PESTLE_LENGTH + 0.04),
                    stone(),
                    GRIP - a * (PESTLE_LENGTH * 0.5 - 0.02),
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Sphere {
                        radius: 0.021,
                        segments: 10,
                    },
                    stone(),
                    GRIP - a * (PESTLE_LENGTH - 0.01),
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::Flask { flask } => {
            // The vial in the left fist, a cork in it and green in it; the flask a round
            // bottom below the right fist round its neck, blue in it.
            let a = HANDLE_AXIS.normalize();
            let glass = || {
                StandardMaterial::hex(0xd8e6e8)
                    .with_roughness(0.08)
                    .with_metallic(0.1)
            };
            let mut v = vec![
                ("hand_l", cyl(0.016, 0.1), glass(), GRIP, along(a)),
                (
                    "hand_l",
                    cyl(0.0135, 0.06),
                    StandardMaterial::hex(0x3fa35a).with_emissive([0.2, 0.8, 0.35], 0.8),
                    GRIP - a * 0.018,
                    along(a),
                ),
                (
                    "hand_l",
                    cyl(0.012, 0.022),
                    StandardMaterial::hex(0x9a7550).with_roughness(0.9),
                    GRIP + a * 0.058,
                    along(a),
                ),
            ];
            if flask {
                v.extend([
                    (
                        "hand_r",
                        Shape::Sphere {
                            radius: 0.055,
                            segments: 14,
                        },
                        glass(),
                        GRIP - a * 0.065,
                        Quat::IDENTITY,
                    ),
                    (
                        "hand_r",
                        Shape::Sphere {
                            radius: 0.046,
                            segments: 12,
                        },
                        StandardMaterial::hex(0x3a6fc0).with_emissive([0.25, 0.45, 1.0], 0.8),
                        GRIP - a * 0.072,
                        Quat::IDENTITY,
                    ),
                    (
                        "hand_r",
                        cyl(0.014, 0.11),
                        glass(),
                        GRIP + a * 0.02,
                        along(a),
                    ),
                ]);
            }
            v
        }
        Tool::Hide => {
            // The roll along the thumb, its middle HIDE_ALONG on toward the back, a few turns
            // of the hide showing as a darker skin side and a hairy outside.
            let a = HANDLE_AXIS.normalize();
            let mid = GRIP + a * HIDE_ALONG;
            vec![
                (
                    "hand_l",
                    cyl(HIDE_RADIUS, HIDE_LENGTH),
                    StandardMaterial::hex(0x7a5a3c).with_roughness(0.95),
                    mid,
                    along(a),
                ),
                (
                    "hand_l",
                    cyl(HIDE_RADIUS * 0.55, HIDE_LENGTH + 0.012),
                    StandardMaterial::hex(0xc9a587).with_roughness(0.8),
                    mid,
                    along(a),
                ),
                (
                    "hand_l",
                    cyl(HIDE_RADIUS * 1.04, 0.03),
                    StandardMaterial::hex(0x4a3524).with_roughness(0.85),
                    mid - a * (HIDE_LENGTH * 0.32),
                    along(a),
                ),
                (
                    "hand_l",
                    cyl(HIDE_RADIUS * 1.04, 0.03),
                    StandardMaterial::hex(0x4a3524).with_roughness(0.85),
                    mid + a * (HIDE_LENGTH * 0.32),
                    along(a),
                ),
            ]
        }
        Tool::LimeBrush => {
            // The ash handle along the thumb, a little proud of the fist's heel; the head
            // across its far end, broad side to side (the hand's X), the bristles both ways
            // off the handle so whichever side meets the wall is white with lime.
            let a = HANDLE_AXIS.normalize();
            let length = BRUSH_REACH + BRUSH_BUTT;
            let head = GRIP + a * BRUSH_REACH;
            vec![
                (
                    "hand_r",
                    cyl(0.015, length),
                    wood(),
                    GRIP + a * (BRUSH_REACH - BRUSH_BUTT) * 0.5,
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [BRUSH_WIDTH, 0.04, 0.06],
                    },
                    wood(),
                    head,
                    Quat::IDENTITY,
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [BRUSH_WIDTH - 0.01, 0.12, 0.05],
                    },
                    StandardMaterial::hex(0xe8e4d8).with_roughness(0.95),
                    head + a * 0.01,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::LimeBucket => {
            // Hung from the fist by the bail like the well's pail (the fingers down), the lime
            // near the brim and the brush stood in it, its handle up past the fist.
            let a = HANDLE_AXIS.normalize();
            let down = Vec3::NEG_Y;
            let top = GRIP + down * PAIL_BELOW_FIST;
            let mut parts = vec![
                (
                    "hand_r",
                    cyl(PAIL_RADIUS, PAIL_HEIGHT),
                    StandardMaterial::hex(0x86663f).with_roughness(0.8),
                    top + down * (PAIL_HEIGHT * 0.5),
                    Quat::IDENTITY,
                ),
                (
                    "hand_r",
                    cyl(PAIL_RADIUS - 0.012, 0.01),
                    StandardMaterial::hex(0xeeeae0).with_roughness(0.9),
                    top + down * 0.04,
                    Quat::IDENTITY,
                ),
                ("hand_r", cyl(0.006, 0.1), iron(), GRIP, along(a)),
            ];
            for side in [-1.0f32, 1.0] {
                let from = GRIP + a * (0.05 * side);
                let to = top + a * (PAIL_RADIUS * side);
                parts.push((
                    "hand_r",
                    cyl(0.005, from.distance(to)),
                    iron(),
                    (from + to) * 0.5,
                    along(to - from),
                ));
            }
            // The brush stood in the lime, leaned out against the rim beside the bail.
            let foot = top + down * (PAIL_HEIGHT - 0.06) + Vec3::X * 0.04;
            let lean = Vec3::new(0.12, 1.0, 0.0).normalize();
            let length = BRUSH_REACH + BRUSH_BUTT;
            parts.push((
                "hand_r",
                cyl(0.015, length),
                wood(),
                foot + lean * (length * 0.5),
                along(lean),
            ));
            parts
        }
        Tool::Saw => {
            // The blade along the thumb, its teeth toward the fingers; the handle round the fist.
            let a = HANDLE_AXIS;
            vec![
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.03, 0.12, 0.05],
                    },
                    wood(),
                    GRIP + a * 0.02,
                    Quat::IDENTITY,
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.0025, 0.1, SAW_LENGTH],
                    },
                    StandardMaterial::hex(0x9a9ca2)
                        .with_metallic(1.0)
                        .with_roughness(0.35),
                    GRIP + a * (SAW_LENGTH * 0.5 + 0.05) + Vec3::NEG_Y * 0.03,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::Axe => {
            // The ash handle along the thumb, a little proud of the fist's heel; the iron head
            // at its far end, the edge out on the palm's side (the hand's -X), its poll behind.
            let a = HANDLE_AXIS.normalize();
            let length = AXE_REACH + AXE_BUTT + 0.05;
            let head = GRIP + a * AXE_REACH;
            vec![
                (
                    "hand_r",
                    cyl(0.017, length),
                    StandardMaterial::hex(0x9c7a4e).with_roughness(0.7),
                    GRIP + a * (length * 0.5 - AXE_BUTT),
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.13, 0.065, 0.03],
                    },
                    iron(),
                    head - Vec3::X * 0.035,
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.025, 0.12, 0.012],
                    },
                    StandardMaterial::hex(0x8d9096)
                        .with_metallic(1.0)
                        .with_roughness(0.3),
                    head - Vec3::X * 0.105,
                    along(a),
                ),
            ]
        }
        Tool::Horn { torch } => {
            // An ox horn: a brass mouthpiece at the lips past the thumb, the horn widening
            // away from it (a cone, its point toward the mouth) to a brass-rimmed bell.
            let a = HANDLE_AXIS.normalize();
            let brass = || {
                StandardMaterial::hex(0xb08a3e)
                    .with_metallic(1.0)
                    .with_roughness(0.35)
            };
            let horn = StandardMaterial::hex(0xd9c7a0).with_roughness(0.45);
            let mouth = HORN_HELD;
            let bell = HORN_LENGTH - HORN_HELD;
            let length = mouth + bell - 0.015;
            let wide = 0.066;
            let mut v = vec![
                (
                    "hand_r",
                    cyl(0.009, 0.035),
                    brass(),
                    GRIP + a * (mouth - 0.005),
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Cone {
                        radius: wide,
                        height: length,
                        segments: 16,
                    },
                    horn,
                    GRIP + a * (mouth - 0.015 - length * 0.5),
                    along(a),
                ),
                // A band round it below the fist, the rim, and the dark of its throat.
                (
                    "hand_r",
                    Shape::Torus {
                        radius: wide * 0.42,
                        tube: 0.004,
                        segments: 16,
                    },
                    brass(),
                    GRIP - a * 0.06,
                    along(a),
                ),
                (
                    "hand_r",
                    Shape::Torus {
                        radius: wide,
                        tube: 0.006,
                        segments: 20,
                    },
                    brass(),
                    GRIP - a * (bell - 0.005),
                    along(a),
                ),
                (
                    "hand_r",
                    cyl(wide - 0.004, 0.004),
                    StandardMaterial::hex(0x1c1711).with_roughness(0.9),
                    GRIP - a * (bell - 0.01),
                    along(a),
                ),
            ];
            if torch {
                // The torch last, so its light goes on its flame.
                v.extend(held_parts(Tool::Torch));
            }
            v
        }
        // The staff stands on the ground (a [`HoePart`]), not in the fist's frame.
        _ => Vec::new(),
    }
}

/// What is carried between the fists, piece by piece: (shape, material, middle and turn in
/// the fists' frame).
fn between_parts(tool: Tool) -> Vec<(Shape, StandardMaterial, Vec3, Quat)> {
    let iron = || {
        StandardMaterial::hex(0x3d3a37)
            .with_metallic(0.8)
            .with_roughness(0.55)
    };
    let brass = || {
        StandardMaterial::hex(0xb08a3e)
            .with_metallic(1.0)
            .with_roughness(0.35)
    };
    let ring = |r: f32, t: f32| Shape::Torus {
        radius: r,
        tube: t,
        segments: 18,
    };
    let flat = Quat::IDENTITY;
    match tool {
        Tool::Trap => {
            let mut v = vec![
                // The jaws, lying open, the fists closed on them either side.
                (ring(TRAP_JAWS, 0.011), iron(), Vec3::ZERO, flat),
                (
                    Shape::Cylinder {
                        radius: 0.09,
                        height: 0.03,
                        segments: 14,
                    },
                    iron(),
                    Vec3::new(0.0, -0.015, 0.0),
                    flat,
                ),
            ];
            // The chain hanging from the plate, and its stake at the end.
            for k in 0..6 {
                let y = -0.05 - 0.055 * k as f32;
                let turn = Quat::from_rotation_y(if k % 2 == 0 { 0.0 } else { 1.57 });
                v.push((
                    ring(0.022, 0.005),
                    iron(),
                    Vec3::new(0.0, y, 0.0),
                    turn * Quat::from_rotation_x(1.57),
                ));
            }
            v.push((
                Shape::Cylinder {
                    radius: 0.012,
                    height: 0.2,
                    segments: 8,
                },
                iron(),
                Vec3::new(0.0, -0.46, 0.0),
                flat,
            ));
            v
        }
        Tool::Decoy => {
            // Held by its body's middle (see build::humanoid::DECOY_MIDDLE), facing away.
            let m = DECOY_MIDDLE;
            let mut v = vec![
                (
                    Shape::Cylinder {
                        radius: DECOY_RADIUS,
                        height: 0.28,
                        segments: 14,
                    },
                    brass(),
                    Vec3::ZERO,
                    Quat::from_rotation_x(0.12),
                ),
                (
                    Shape::Sphere {
                        radius: 0.08,
                        segments: 12,
                    },
                    brass(),
                    Vec3::new(0.0, 0.46 - m, -0.02),
                    flat,
                ),
                (
                    ring(0.04, 0.008),
                    iron(),
                    DECOY_KEY - Vec3::Y * m,
                    Quat::from_rotation_x(1.57),
                ),
                (
                    Shape::Cuboid {
                        size: [0.05, 0.02, 0.01],
                    },
                    StandardMaterial::hex(0xe6b34d).with_emissive([1.0, 0.75, 0.35], 4.0),
                    Vec3::new(0.0, 0.47 - m, -0.085),
                    flat,
                ),
            ];
            for x in [-0.12f32, 0.12] {
                v.push((
                    ring(0.07, 0.015),
                    iron(),
                    Vec3::new(x, 0.075 - m, 0.0),
                    Quat::from_rotation_z(1.57),
                ));
            }
            v
        }
        _ => Vec::new(),
    }
}

/// Take tools up and put them away as the work parameters change.
#[allow(clippy::type_complexity)]
pub(crate) fn take_up_tools(
    mut commands: Commands,
    presets: Option<Res<GripPresets>>,
    people: Query<(
        Entity,
        &Body,
        &AnimationParams,
        &GlobalTransform,
        Option<&WorkTool>,
        Option<&HeldItems>,
    )>,
) {
    for (person, body, params, gt, current, held) in &people {
        if body.kind != BodyKind::Human {
            continue;
        }
        let want = if params.get(BELL_ROPE_IN_HAND) > 0.5 {
            Some(Tool::BellRope)
        } else if params.get(HORN_IN_HAND) > 0.5 {
            Some(Tool::Horn {
                torch: params.get(TORCH_IN_HAND) > 0.5,
            })
        } else if params.get(BOUGH_IN_HAND) > 0.5 {
            Some(Tool::Bough)
        } else if params.get(TRAP_IN_HAND) > 0.5 {
            Some(Tool::Trap)
        } else if params.get(DECOY_IN_HAND) > 0.5 {
            Some(Tool::Decoy)
        } else if params.get(DAGGER_IN_HAND) > 0.5 {
            Some(Tool::Dagger)
        } else if params.get(SNOWBALL_IN_HAND) > 0.5 {
            Some(Tool::Snowball)
        } else if params.get(HOLDING_NIP_KNIFE) > 0.5 {
            Some(Tool::Nip {
                purse: params.get(HOLDING_CUT_PURSE) > 0.5,
            })
        } else if params.get(HOLDING_SCRAP) > 0.5 {
            Some(Tool::Scrap)
        } else if params.get(LOGS_IN_HAND) > 0.5 {
            Some(Tool::Logs)
        } else if params.get(AXE_IN_HAND) > 0.5 {
            Some(Tool::Axe)
        } else if params.get(BROOM_IN_HAND) > 0.5 {
            Some(Tool::Broom)
        } else if params.get(CLOTH_IN_HAND) > 0.5 {
            Some(Tool::Cloth)
        } else if params.get(GIVING_WATER) > 0.5
            || params.get(RAISING_CUP) > 0.5
            || params.get(TANKARD_IN_HAND) > 0.5
        {
            Some(Tool::Cup)
        } else if params.get(HOLDING_RING) > 0.5 {
            Some(Tool::Ring)
        } else if params.get(HOLDING_MEASURE) > 0.5 {
            Some(Tool::Measure)
        } else if params.get(HOLDING_LOAD) > 0.5 {
            let load = Load::from_index(params.get(LOAD_KIND).round().max(0.0) as usize);
            let pie = params.get(HOLDING_PIE) > 0.5;
            if load == Load::Crate && (pie || params.get(PIE_CRATE) > 0.5) {
                Some(Tool::PieCrate { pie })
            } else {
                Some(Tool::Load(load))
            }
        } else if params.get(PUPPETEERING) > 0.5 {
            Some(Tool::Puppets)
        } else if params.get(JUGGLING) > 0.5 {
            Some(Tool::Balls)
        } else if params.get(HOLDING_POLE) > 0.5 {
            Some(Tool::Pole {
                lit: params.get(POLE_LIT) > 0.5,
            })
        } else if params.get(SCROLL_OPEN) > 0.5 {
            Some(Tool::Proclamation)
        } else if params.get(HOLDING_LINEN) > 0.5 {
            Some(Tool::Linen)
        } else if params.get(RINGING) > 0.5 {
            Some(Tool::Bell)
        } else if params.get(HOLDING_SCROLL) > 0.5 {
            Some(Tool::Scroll)
        } else if params.get(WASHING) > 0.5 {
            Some(Tool::Battledore)
        } else if params.get(CARRYING_LAUNDRY) > 0.5 {
            Some(Tool::LaundryBasket)
        } else if params.get(HOLDING_SHEAF) > 0.5 {
            Some(Tool::Sheaf)
        } else if params.get(HOLDING_PAILS) > 0.5 {
            Some(Tool::Pails {
                full: params.get(PAILS_FULL) > 0.5,
            })
        } else if params.get(DRAWING) > 0.5 {
            Some(Tool::Crank)
        } else if params.get(REAP_HELD) > 0.5 || params.get(REAPING) > 0.5 {
            Some(Tool::Sickle)
        } else if params.get(SOWING) > 0.5 {
            Some(Tool::SeedLip)
        } else if params.get(HOLDING_BOARD_WARE) > 0.5 {
            Some(Tool::BoardLoaf)
        } else if params.get(HOLDING_WARE) > 0.5 {
            Some(Tool::Ware)
        } else if params.get(HOLDING_PELT) > 0.5 {
            Some(Tool::Pelt)
        } else if let Some(tool) = craft_tool(params) {
            Some(tool)
        } else if params.get(LIME_BRUSH_IN_HAND) > 0.5 {
            Some(Tool::LimeBrush)
        } else if params.get(LIME_BUCKET_IN_HAND) > 0.5 {
            Some(Tool::LimeBucket)
        } else if params.get(VIAL_IN_HAND) > 0.5 {
            Some(Tool::Flask {
                flask: params.get(FLASK_IN_HAND) > 0.5,
            })
        } else if params.get(SMITHING_IN_HAND) > 0.5 {
            Some(Tool::Smithing {
                hot: params.get(IRON_COLD) < 0.5,
            })
        } else if params.get(PESTLE_IN_HAND) > 0.5 {
            Some(Tool::Pestle)
        } else if params.get(LOOT_IN_HAND) > 0.5 {
            Some(Tool::Loot)
        } else if params.get(MINE_PICK_IN_HAND) > 0.5 {
            Some(Tool::MinePick)
        } else if params.get(LOCKPICKS_IN_HAND) > 0.5 {
            Some(Tool::Lockpicks)
        } else if params.get(KEY_IN_HAND) > 0.5 {
            Some(Tool::DoorKey)
        } else if params.get(SPOON_IN_HAND) > 0.5 {
            Some(Tool::Spoon)
        } else if params.get(STICK_IN_HAND) > 0.5 {
            Some(Tool::Stick)
        } else if params.get(PIKE_IN_HAND) > 0.5 {
            Some(Tool::Pike)
        } else if params.get(HOOK_IN_HAND) > 0.5 {
            Some(Tool::BoatHook)
        } else if params.get(COIL_IN_HAND) > 0.5 {
            Some(Tool::Coil)
        } else if params.get(WHET_IN_HAND) > 0.5 {
            Some(Tool::Whet)
        } else if params.get(SKIN_KNIFE_IN_HAND) > 0.5 {
            Some(Tool::SkinKnife)
        } else if params.get(HIDE_IN_HAND) > 0.5 {
            Some(Tool::Hide)
        } else if params.get(TORCH_IN_HAND) > 0.5 {
            Some(Tool::Torch)
        } else if params.get(HAMMER) > 0.5 {
            Some(Tool::Hammer)
        } else if params.get(HOE) > 0.5 || params.get(HOE_HELD) > 0.5 {
            Some(Tool::Hoe)
        } else if params.get(COOK) > 0.5 {
            Some(Tool::Ladle)
        } else if params.get(CHOP) > 0.5 {
            Some(Tool::Knife)
        } else if params.get(SERVE) > 0.5 {
            Some(Tool::Tankard)
        } else if params.get(WATCH) > 0.5 {
            Some(Tool::Staff)
        } else if params.get(PIPE) > 0.5 {
            Some(Tool::Pipe)
        } else if params.get(HOLDING_CUP) > 0.5 {
            Some(Tool::Cup)
        } else if params.get(FISHING_STANDING) > 0.5 || params.get(FISHING_SEATED) > 0.5 {
            Some(Tool::Rod {
                afloat: params.get(FISHING_SEATED) > params.get(FISHING_STANDING),
            })
        } else if params.get(ROWING) > 0.5 {
            Some(Tool::Oars)
        } else if params.get(SKIPPING) > 0.5 && params.get(HOLDING_STONE) > 0.5 {
            Some(Tool::Stone)
        } else if params.get(CARRYING_BASKET) > 0.5 {
            Some(Tool::Basket)
        } else if params.get(CARRYING_STOOL) > 0.5 {
            Some(Tool::Stool)
        } else if params.get(CARRYING_PARCEL) > 0.5 {
            Some(Tool::Parcel)
        } else if params.get(CARRYING_LOAF) > 0.5 {
            Some(Tool::Loaf)
        } else if params.get(BUCKET_IN_HAND) > 0.5 {
            Some(Tool::Bucket)
        } else if params.get(LANTERN_HELD) > 0.5 {
            Some(Tool::Lantern)
        } else {
            None
        };
        if current.and_then(|c| c.tool) == want {
            continue;
        }
        let mut gripped = false;
        if let Some(c) = current {
            for &p in &c.parts {
                commands.entity(p).despawn();
            }
            if c.gripped {
                commands.entity(person).remove::<HeldItems>();
            }
        }
        let at = Transform::from_translation(gt.translation());
        let mut parts = Vec::new();
        match want {
            Some(Tool::Hammer) => {
                let dir = HAMMER_DIR.normalize();
                let head = Vec3::X.cross(dir).normalize();
                for (shape, material, offset, rotation) in [
                    (
                        Shape::Cylinder {
                            radius: 0.014,
                            height: HAMMER_HANDLE,
                            segments: 10,
                        },
                        wood(),
                        GRIP + dir * (HAMMER_HANDLE * 0.5 - 0.06),
                        Quat::from_rotation_arc(Vec3::Y, dir),
                    ),
                    (
                        Shape::Cuboid {
                            size: [0.042, 0.13, 0.042],
                        },
                        iron(),
                        GRIP + dir * (HAMMER_HANDLE - 0.08),
                        Quat::from_rotation_arc(Vec3::Y, head),
                    ),
                ] {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                BoneAttachment::new(person, "hand_r")
                                    .with_offset(offset, rotation)
                                    .in_fist(),
                            ))
                            .id(),
                    );
                }
                if held.is_none() {
                    let preset = match presets.as_deref() {
                        Some(p) => p.get("hammer"),
                        None => GripPresets::builtin().get("hammer"),
                    };
                    commands
                        .entity(person)
                        .insert(HeldItems::default().hold_preset(
                            1,
                            preset.handle(dir, 0.0),
                            "hammer",
                            &preset,
                        ));
                    gripped = true;
                }
            }
            Some(Tool::Hoe) => {
                for (shape, material, kind) in [
                    (
                        Shape::Cylinder {
                            radius: 0.016,
                            height: HOE_REACH + HOE_TOP,
                            segments: 10,
                        },
                        wood(),
                        PartKind::HoeShaft,
                    ),
                    (
                        Shape::Cuboid {
                            size: [0.17, 0.13, 0.008],
                        },
                        iron(),
                        PartKind::HoeBlade,
                    ),
                ] {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            Some(tool @ (Tool::Ladle | Tool::Knife | Tool::Tankard | Tool::Staff)) => {
                if tool == Tool::Staff {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(
                                    Shape::Cylinder {
                                        radius: 0.017,
                                        height: STAFF_LENGTH,
                                        segments: 12,
                                    },
                                    wood(),
                                ),
                                HoePart {
                                    person,
                                    kind: PartKind::Staff,
                                },
                            ))
                            .id(),
                    );
                }
                for (bone, shape, material, offset, rotation) in held_parts(tool) {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                BoneAttachment::new(person, bone)
                                    .with_offset(offset, rotation)
                                    .in_fist(),
                            ))
                            .id(),
                    );
                }
                if held.is_none() {
                    let (side, name, axis) = match tool {
                        Tool::Ladle => (1, "ladle", LADLE_DIR),
                        Tool::Knife => (1, "knife", BLADE_AXIS),
                        Tool::Tankard => (0, "tankard", HANDLE_AXIS),
                        _ => (1, "staff", HANDLE_AXIS),
                    };
                    let preset = match presets.as_deref() {
                        Some(p) => p.get(name),
                        None => GripPresets::builtin().get(name),
                    };
                    commands
                        .entity(person)
                        .insert(HeldItems::default().hold_preset(
                            side,
                            preset.handle(axis.normalize(), 0.0),
                            name,
                            &preset,
                        ));
                    gripped = true;
                }
            }
            Some(
                tool @ (Tool::Pipe
                | Tool::Cup
                | Tool::Rod { .. }
                | Tool::Stone
                | Tool::Ware
                | Tool::Pelt
                | Tool::Ring
                | Tool::Battledore
                | Tool::Bell
                | Tool::Scroll
                | Tool::Sickle
                | Tool::Pails { .. }
                | Tool::Puppets
                | Tool::Nip { .. }
                | Tool::Scrap
                | Tool::Axe
                | Tool::Measure
                | Tool::BoardLoaf
                | Tool::Flesher
                | Tool::NetNeedle
                | Tool::Spindle
                | Tool::Plane
                | Tool::Saw
                | Tool::LimeBrush
                | Tool::LimeBucket
                | Tool::SkinKnife
                | Tool::Hide
                | Tool::Whet
                | Tool::Torch
                | Tool::MinePick
                | Tool::Lockpicks
                | Tool::DoorKey
                | Tool::Spoon
                | Tool::Stick
                | Tool::Loot
                | Tool::Smithing { .. }
                | Tool::Pestle
                | Tool::Flask { .. }
                | Tool::Snowball
                | Tool::Dagger
                | Tool::Horn { .. }),
            ) => {
                for (bone, shape, material, offset, rotation) in held_parts(tool) {
                    let attach = BoneAttachment::new(person, bone).with_offset(offset, rotation);
                    let attach = if bone.starts_with("hand") {
                        attach.in_fist()
                    } else {
                        attach
                    };
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                attach,
                            ))
                            .id(),
                    );
                }
                if tool == (Tool::Smithing { hot: true })
                    && let Some(&bar) = parts.last()
                {
                    commands.entity(bar).insert(PointLight {
                        color: [1.0, 0.4, 0.1],
                        intensity_lm: 90.0,
                        range: 3.0,
                        radius: 0.03,
                    });
                }
                if matches!(tool, Tool::Torch | Tool::Horn { torch: true })
                    && let Some(&flame) = parts.last()
                {
                    commands.entity(flame).insert(PointLight {
                        color: [1.0, 0.58, 0.26],
                        intensity_lm: TORCH_LUMENS,
                        range: 10.0,
                        radius: 0.05,
                    });
                }
                if tool == Tool::Measure {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(
                                    Shape::Cylinder {
                                        radius: 0.009,
                                        height: 1.0,
                                        segments: 8,
                                    },
                                    StandardMaterial::hex(0xf4f1e8).with_roughness(0.25),
                                ),
                                HoePart {
                                    person,
                                    kind: PartKind::MilkStream,
                                },
                            ))
                            .id(),
                    );
                }
            }
            Some(Tool::Oars) => {
                for side in 0..2 {
                    let [length, width] = OAR_BLADE;
                    for (shape, kind) in [
                        (
                            Shape::Cylinder {
                                radius: 0.019,
                                height: 1.0,
                                segments: 10,
                            },
                            PartKind::OarShaft(side),
                        ),
                        (
                            Shape::RoundedCuboid {
                                size: [0.014, length, width],
                                radius: 0.006,
                                segments: 0,
                            },
                            PartKind::OarBlade(side),
                        ),
                    ] {
                        parts.push(
                            commands
                                .spawn((
                                    at,
                                    GlobalTransform::from(at),
                                    MeshRenderer::new(shape, wood()),
                                    HoePart { person, kind },
                                ))
                                .id(),
                        );
                    }
                }
            }
            Some(Tool::Basket) => {
                let wicker = || StandardMaterial::hex(0x6e5230).with_roughness(0.9);
                for (shape, material, kind) in [
                    (
                        Shape::Torus {
                            radius: BASKET_HANDLE,
                            tube: 0.011,
                            segments: 16,
                        },
                        wicker(),
                        PartKind::BasketHandle,
                    ),
                    (
                        Shape::RoundedCuboid {
                            size: BASKET_BODY,
                            radius: 0.04,
                            segments: 0,
                        },
                        wicker(),
                        PartKind::BasketBody,
                    ),
                    (
                        Shape::RoundedCuboid {
                            size: [BASKET_BODY[0] - 0.03, 0.03, BASKET_BODY[2] - 0.03],
                            radius: 0.012,
                            segments: 0,
                        },
                        StandardMaterial::hex(0xd9d2c0).with_roughness(0.95),
                        PartKind::BasketCloth,
                    ),
                ] {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            Some(tool @ (Tool::Broom | Tool::Logs)) => {
                let set: Vec<(Shape, StandardMaterial, PartKind)> = if tool == Tool::Broom {
                    let [length, spread] = TWIGS;
                    vec![
                        (
                            Shape::Cylinder {
                                radius: 0.015,
                                height: BROOM_LENGTH - length * 0.6,
                                segments: 8,
                            },
                            StandardMaterial::hex(0x7d5f3c).with_roughness(0.8),
                            PartKind::BroomShaft,
                        ),
                        (
                            Shape::Cone {
                                radius: spread,
                                height: length,
                                segments: 14,
                            },
                            StandardMaterial::hex(0x8a6f45).with_roughness(1.0),
                            PartKind::BroomTwigs,
                        ),
                        (
                            Shape::Torus {
                                radius: spread * 0.4,
                                tube: 0.008,
                                segments: 12,
                            },
                            StandardMaterial::hex(0x4a3a28).with_roughness(0.9),
                            PartKind::BroomBand,
                        ),
                    ]
                } else {
                    LOGS.iter()
                        .enumerate()
                        .map(|(k, &[_, _, _, radius, length])| {
                            (
                                Shape::Cylinder {
                                    radius,
                                    height: length,
                                    segments: 7,
                                },
                                StandardMaterial::hex([0x9b7b55, 0xa4865d, 0x8e6f4a][k % 3])
                                    .with_roughness(0.95),
                                PartKind::Log(k),
                            )
                        })
                        .collect()
                };
                for (shape, material, kind) in set {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            Some(tool @ (Tool::Linen | Tool::Proclamation | Tool::LaundryBasket | Tool::Cloth)) => {
                let wicker = || StandardMaterial::hex(0x7a5c36).with_roughness(0.9);
                let roller = || Shape::Cylinder {
                    radius: 0.013,
                    height: 1.0,
                    segments: 10,
                };
                let sheet = Shape::Cuboid {
                    size: [1.0, 1.0, 0.004],
                };
                let set: Vec<(Shape, StandardMaterial, PartKind)> = match tool {
                    Tool::Linen => vec![(sheet, linen(), PartKind::Sheet { hang: LINEN_HANG })],
                    Tool::Cloth => vec![(
                        sheet,
                        StandardMaterial::hex(0x9a4a3a).with_roughness(0.95),
                        PartKind::Sheet { hang: CLOTH_HANG },
                    )],
                    Tool::Proclamation => vec![
                        (
                            sheet,
                            paper(),
                            PartKind::Sheet {
                                hang: PROCLAMATION_HANG,
                            },
                        ),
                        (roller(), wood(), PartKind::Roller { top: true }),
                        (roller(), wood(), PartKind::Roller { top: false }),
                    ],
                    _ => vec![
                        (
                            Shape::RoundedCuboid {
                                size: LAUNDRY_BASKET.to_array(),
                                radius: 0.05,
                                segments: 0,
                            },
                            wicker(),
                            PartKind::LaundryBody,
                        ),
                        (
                            Shape::RoundedCuboid {
                                size: [LAUNDRY_BASKET.x - 0.06, 0.1, LAUNDRY_BASKET.z - 0.07],
                                radius: 0.045,
                                segments: 0,
                            },
                            linen(),
                            PartKind::LaundryLinen,
                        ),
                    ],
                };
                for (shape, material, kind) in set {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            Some(tool @ (Tool::Trap | Tool::Decoy)) => {
                for (shape, material, at_, turn) in between_parts(tool) {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart {
                                    person,
                                    kind: PartKind::Between { at: at_, turn },
                                },
                            ))
                            .id(),
                    );
                }
            }
            Some(tool @ (Tool::Loaf | Tool::Parcel | Tool::Stool)) => {
                let set = if tool == Tool::Stool {
                    let mut set = vec![(
                        Shape::Cylinder {
                            radius: STOOL_SEAT,
                            height: STOOL_SEAT_THICK,
                            segments: 20,
                        },
                        wood(),
                        PartKind::StoolSeat,
                    )];
                    for k in 0..3 {
                        set.push((
                            Shape::Cylinder {
                                radius: 0.016,
                                height: 1.0,
                                segments: 8,
                            },
                            wood(),
                            PartKind::StoolLeg(k),
                        ));
                    }
                    set
                } else if tool == Tool::Loaf {
                    vec![(
                        Shape::RoundedCuboid {
                            size: LOAF,
                            radius: 0.035,
                            segments: 0,
                        },
                        bread(),
                        PartKind::LoafUnderArm,
                    )]
                } else {
                    let string = || StandardMaterial::hex(0xd8cfae).with_roughness(0.9);
                    let band = |k: usize| Shape::Cuboid {
                        size: if k == 0 {
                            [PARCEL[0] + 0.004, PARCEL[1] + 0.004, 0.006]
                        } else {
                            [0.006, PARCEL[1] + 0.004, PARCEL[2] + 0.004]
                        },
                    };
                    vec![
                        (
                            Shape::RoundedCuboid {
                                size: PARCEL,
                                radius: 0.01,
                                segments: 0,
                            },
                            StandardMaterial::hex(0x9c7b52).with_roughness(0.95),
                            PartKind::Parcel,
                        ),
                        (band(0), string(), PartKind::ParcelString(0)),
                        (band(1), string(), PartKind::ParcelString(1)),
                    ]
                };
                for (shape, material, kind) in set {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            Some(tool @ (Tool::Load(_) | Tool::PieCrate { .. })) => {
                let load = match tool {
                    Tool::Load(load) => load,
                    _ => Load::Crate,
                };
                let mut set: Vec<(Shape, StandardMaterial, PartKind)> = vec![match load {
                    Load::Crate => (
                        Shape::Cuboid {
                            size: CRATE.to_array(),
                        },
                        StandardMaterial::hex(0x8f6d43).with_roughness(0.8),
                        PartKind::LoadBody(load),
                    ),
                    Load::Sack => (
                        Shape::Capsule {
                            radius: SACK.x,
                            height: SACK.y,
                            segments: 12,
                        },
                        StandardMaterial::hex(0x857049).with_roughness(0.95),
                        PartKind::LoadBody(load),
                    ),
                    Load::Barrel => (
                        Shape::Cylinder {
                            radius: BARREL.x,
                            height: BARREL.y,
                            segments: 16,
                        },
                        StandardMaterial::hex(0x6d4a2b).with_roughness(0.75),
                        PartKind::LoadBody(load),
                    ),
                }];
                if let Tool::PieCrate { pie } = tool {
                    // The one in the hand is off the crate (the near right).
                    for k in (0..CRATE_PIES.len()).filter(|&k| !(pie && k == 1)) {
                        set.push((
                            Shape::Cylinder {
                                radius: PIE[0],
                                height: PIE[1],
                                segments: 18,
                            },
                            pie_crust(),
                            PartKind::CratePie(k),
                        ));
                    }
                    // The pie on the palm, held in the hand's frame.
                    for (bone, shape, material, offset, rotation) in held_parts(tool) {
                        let attach =
                            BoneAttachment::new(person, bone).with_offset(offset, rotation);
                        parts.push(
                            commands
                                .spawn((
                                    at,
                                    GlobalTransform::from(at),
                                    MeshRenderer::new(shape, material),
                                    attach,
                                ))
                                .id(),
                        );
                    }
                }
                if load == Load::Barrel {
                    for top in [false, true] {
                        set.push((
                            Shape::Cylinder {
                                radius: BARREL.x + 0.012,
                                height: 0.05,
                                segments: 16,
                            },
                            StandardMaterial::hex(0x3a3a38).with_roughness(0.5),
                            PartKind::LoadHoop { top },
                        ));
                    }
                }
                for (shape, material, kind) in set {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            Some(Tool::Pole { lit }) => {
                let brass = || {
                    StandardMaterial::hex(0xb08d3a)
                        .with_metallic(1.0)
                        .with_roughness(0.35)
                };
                let mut set: Vec<(Shape, StandardMaterial, PartKind)> = vec![
                    (
                        Shape::Cylinder {
                            radius: 0.017,
                            height: POLE_UP + POLE_BUTT,
                            segments: 8,
                        },
                        StandardMaterial::hex(0x5a4128).with_roughness(0.8),
                        PartKind::PoleShaft,
                    ),
                    (
                        Shape::Cone {
                            radius: 0.035,
                            height: 0.07,
                            segments: 10,
                        },
                        brass(),
                        PartKind::PoleCap,
                    ),
                    (
                        Shape::Cylinder {
                            radius: 0.006,
                            height: POLE_WICK,
                            segments: 6,
                        },
                        brass(),
                        PartKind::PoleWick,
                    ),
                ];
                if lit {
                    set.push((
                        Shape::Sphere {
                            radius: 0.016,
                            segments: 8,
                        },
                        StandardMaterial::hex(0xffc36a).with_emissive([1.0, 0.6, 0.2], 14.0),
                        PartKind::PoleFlame,
                    ));
                }
                for (shape, material, kind) in set {
                    let mut part = commands.spawn((
                        at,
                        GlobalTransform::from(at),
                        MeshRenderer::new(shape, material),
                        HoePart { person, kind },
                    ));
                    if kind == PartKind::PoleFlame {
                        part.insert(PointLight {
                            color: [1.0, 0.62, 0.3],
                            intensity_lm: 60.0,
                            range: 4.0,
                            radius: 0.02,
                        });
                    }
                    parts.push(part.id());
                }
            }
            Some(Tool::Balls) => {
                for k in 0..BALLS {
                    let color = [0xc0392b, 0xe0b030, 0x2c6fb0][k % 3];
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(
                                    Shape::Sphere {
                                        radius: BALL_RADIUS,
                                        segments: 14,
                                    },
                                    StandardMaterial::hex(color).with_roughness(0.7),
                                ),
                                HoePart {
                                    person,
                                    kind: PartKind::Ball(k),
                                },
                            ))
                            .id(),
                    );
                }
            }
            Some(tool @ (Tool::SeedLip | Tool::Sheaf | Tool::Crank)) => {
                let straw = || StandardMaterial::hex(0xc9a24e).with_roughness(0.95);
                let set: Vec<(Shape, StandardMaterial, PartKind)> = match tool {
                    Tool::SeedLip => vec![
                        (
                            Shape::RoundedCuboid {
                                size: SEED_LIP.to_array(),
                                radius: 0.05,
                                segments: 0,
                            },
                            StandardMaterial::hex(0x7a5c36).with_roughness(0.9),
                            PartKind::LipBody,
                        ),
                        (
                            Shape::RoundedCuboid {
                                size: [SEED_LIP.x - 0.05, 0.02, SEED_LIP.z - 0.05],
                                radius: 0.009,
                                segments: 0,
                            },
                            StandardMaterial::hex(0xa8864e).with_roughness(1.0),
                            PartKind::LipSeed,
                        ),
                    ],
                    Tool::Sheaf => vec![
                        (
                            Shape::Cylinder {
                                radius: SHEAF_RADIUS,
                                height: SHEAF_LENGTH,
                                segments: 14,
                            },
                            straw(),
                            PartKind::SheafStraw,
                        ),
                        (
                            Shape::Cylinder {
                                radius: SHEAF_RADIUS * 1.3,
                                height: 0.2,
                                segments: 14,
                            },
                            StandardMaterial::hex(0xb08a3c).with_roughness(1.0),
                            PartKind::SheafEars,
                        ),
                        (
                            Shape::Torus {
                                radius: SHEAF_RADIUS + 0.004,
                                tube: 0.014,
                                segments: 16,
                            },
                            StandardMaterial::hex(0xa98a45).with_roughness(1.0),
                            PartKind::SheafBand,
                        ),
                    ],
                    _ => vec![
                        (
                            Shape::Cylinder {
                                radius: 0.035,
                                height: 1.0,
                                segments: 12,
                            },
                            wood(),
                            PartKind::Axle,
                        ),
                        (
                            Shape::Cuboid {
                                size: [0.03, 1.0, 0.03],
                            },
                            iron(),
                            PartKind::CrankArm,
                        ),
                        (
                            Shape::Cylinder {
                                radius: 0.017,
                                height: 1.0,
                                segments: 10,
                            },
                            wood(),
                            PartKind::CrankHandle,
                        ),
                    ],
                };
                for (shape, material, kind) in set {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            Some(Tool::Bucket) => {
                for (shape, material, attach) in crate::props::bucket_parts(person) {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                attach,
                            ))
                            .id(),
                    );
                }
                if held.is_none() {
                    let preset = match presets.as_deref() {
                        Some(p) => p.get("bucket"),
                        None => GripPresets::builtin().get("bucket"),
                    };
                    commands
                        .entity(person)
                        .insert(HeldItems::default().hold_preset(
                            1,
                            preset.handle(Vec3::NEG_Z, 0.0),
                            "bucket",
                            &preset,
                        ));
                    gripped = true;
                }
            }
            Some(Tool::Bough) => {
                for k in 0..BOUGH_SPRAYS + 1 {
                    let (shape, material) = if k == 0 {
                        (
                            Shape::Cylinder {
                                radius: 0.017,
                                height: 1.0,
                                segments: 8,
                            },
                            StandardMaterial::hex(0x5a4630).with_roughness(0.9),
                        )
                    } else {
                        (
                            Shape::Sphere {
                                radius: 0.15,
                                segments: 10,
                            },
                            StandardMaterial::hex([0x2f4a22, 0x37542a, 0x2a4220][k % 3])
                                .with_roughness(0.9),
                        )
                    };
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart {
                                    person,
                                    kind: PartKind::Bough(k),
                                },
                            ))
                            .id(),
                    );
                }
            }
            Some(Tool::BellRope) => {
                let hemp = || StandardMaterial::hex(0xa88d5c).with_roughness(0.95);
                let rope = || Shape::Cylinder {
                    radius: 0.011,
                    height: 1.0,
                    segments: 8,
                };
                let set = [
                    (rope(), hemp(), PartKind::BellRope(0)),
                    (rope(), hemp(), PartKind::BellRope(1)),
                    (rope(), hemp(), PartKind::BellRope(2)),
                    (
                        Shape::Cylinder {
                            radius: 0.024,
                            height: 1.0,
                            segments: 12,
                        },
                        StandardMaterial::hex(0x8e2622).with_roughness(1.0),
                        PartKind::BellSally,
                    ),
                ];
                for (shape, material, kind) in set {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            Some(Tool::Lantern) => {
                let black = || {
                    StandardMaterial::hex(0x24221f)
                        .with_metallic(1.0)
                        .with_roughness(0.55)
                };
                let [radius, high] = LANTERN_BODY;
                let mut set = vec![
                    (
                        Shape::Torus {
                            radius: 0.045,
                            tube: 0.0035,
                            segments: 16,
                        },
                        black(),
                        PartKind::LanternBail,
                    ),
                    (
                        Shape::Cone {
                            radius: radius + 0.014,
                            height: 0.075,
                            segments: 12,
                        },
                        black(),
                        PartKind::LanternCap,
                    ),
                    (
                        Shape::Cylinder {
                            radius,
                            height: high,
                            segments: 12,
                        },
                        StandardMaterial::hex(0xffcf7a).with_emissive([1.0, 0.68, 0.3], 12.0),
                        PartKind::LanternPanes,
                    ),
                    (
                        Shape::Cylinder {
                            radius: radius + 0.01,
                            height: 0.022,
                            segments: 12,
                        },
                        black(),
                        PartKind::LanternBase,
                    ),
                ];
                for k in 0..4 {
                    set.push((
                        Shape::Cylinder {
                            radius: 0.0055,
                            height: high + 0.02,
                            segments: 6,
                        },
                        black(),
                        PartKind::LanternPost(k),
                    ));
                }
                for (shape, material, kind) in set {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            Some(Tool::Pike) => {
                let set = [
                    (
                        Shape::Cylinder {
                            radius: 0.022,
                            height: 1.0,
                            segments: 8,
                        },
                        StandardMaterial::hex(0x7a6044).with_roughness(0.85),
                        PartKind::PikeShaft,
                    ),
                    (
                        Shape::Cone {
                            radius: 0.02,
                            height: 0.16,
                            segments: 8,
                        },
                        iron(),
                        PartKind::PikeSpike,
                    ),
                ];
                for (shape, material, kind) in set {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            Some(tool @ (Tool::Coil | Tool::BoatHook)) => {
                let manila = || StandardMaterial::hex(0xb59a6a).with_roughness(0.95);
                let rope = || Shape::Cylinder {
                    radius: ROPE_RADIUS,
                    height: 1.0,
                    segments: 6,
                };
                let set: Vec<(Shape, StandardMaterial, PartKind)> = if tool == Tool::Coil {
                    (0..COIL_LOOPS)
                        .map(|k| {
                            (
                                Shape::Torus {
                                    radius: crate::quay::loop_radius(k),
                                    tube: ROPE_RADIUS,
                                    segments: 20,
                                },
                                manila(),
                                PartKind::CoilLoop(k),
                            )
                        })
                        .chain((0..LINE_SEGMENTS).map(|k| (rope(), manila(), PartKind::LineSeg(k))))
                        .collect()
                } else {
                    vec![
                        (
                            Shape::Cylinder {
                                radius: 0.018,
                                height: 1.0,
                                segments: 8,
                            },
                            StandardMaterial::hex(0x6b4f33).with_roughness(0.8),
                            PartKind::HookShaft,
                        ),
                        (
                            Shape::Cone {
                                radius: 0.016,
                                height: 0.13,
                                segments: 8,
                            },
                            iron(),
                            PartKind::HookSpike,
                        ),
                        (
                            Shape::Cylinder {
                                radius: 0.009,
                                height: 0.11,
                                segments: 6,
                            },
                            iron(),
                            PartKind::HookBarb,
                        ),
                    ]
                };
                for (shape, material, kind) in set {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart { person, kind },
                            ))
                            .id(),
                    );
                }
            }
            None => {}
        }
        if let Some(Tool::Rod { afloat }) = want {
            let drop = if afloat {
                WATER_BELOW_DECK
            } else {
                WATER_BELOW_BANK
            };
            for (shape, material, kind) in [
                (
                    Shape::Cylinder {
                        radius: 0.0024,
                        height: 1.0,
                        segments: 6,
                    },
                    StandardMaterial::hex(0xe6e2d6).with_roughness(0.6),
                    PartKind::Line { drop },
                ),
                (
                    Shape::Sphere {
                        radius: 0.02,
                        segments: 12,
                    },
                    StandardMaterial::hex(0xc8362a).with_roughness(0.5),
                    PartKind::Float { drop },
                ),
            ] {
                parts.push(
                    commands
                        .spawn((
                            at,
                            GlobalTransform::from(at),
                            MeshRenderer::new(shape, material),
                            HoePart { person, kind },
                        ))
                        .id(),
                );
            }
        }
        commands.entity(person).insert(WorkTool {
            tool: want,
            parts,
            gripped,
        });
    }
}

/// Where a long prop's part goes this frame (and its scale): a hoe laid from its person's
/// right fist down to the ground ahead, the blade flat there; a staff upright through the
/// fist; a fishing line from the rod's tip to its float on the water; an oar from the fist
/// through its lock, the blade square in the water at the end. Placed by
/// [`crate::attach::attachment_system`] with the other held props, so no extra pass writes
/// transforms.
pub(crate) fn hoe_pose(
    part: &HoePart,
    animator: &Animator,
    owner: &GlobalTransform,
    params: Option<&AnimationParams>,
) -> Option<(DVec3, Quat, Vec3)> {
    let s = &animator.skeleton;
    let fist_of = |bone: &str| -> Option<DVec3> {
        let hand = *animator.model.get(s.index_of(bone)?)?;
        Some(animator_world(owner, Xf::from_tr(hand.t + hand.r * GRIP, Quat::IDENTITY)).0)
    };
    // A stretch from `a` to `b` for a unit-high cylinder.
    let span = |a: DVec3, b: DVec3| {
        let d = b - a;
        let len = d.length().max(0.01);
        (
            (a + b) * 0.5,
            Quat::from_rotation_arc(Vec3::Y, (d / len).as_vec3()),
            Vec3::new(1.0, len as f32, 1.0),
        )
    };
    match part.kind {
        PartKind::Line { drop } | PartKind::Float { drop } => {
            let hand = *animator.model.get(s.index_of("hand_r")?)?;
            let tip = hand.t + hand.r * (GRIP + HANDLE_AXIS.normalize() * ROD_LENGTH);
            let (tip, _) = animator_world(owner, Xf::from_tr(tip, Quat::IDENTITY));
            let water = owner.translation().y - drop as f64;
            let ahead = (owner.rotation() * Vec3::NEG_Z).as_dvec3();
            let ahead = DVec3::new(ahead.x, 0.0, ahead.z).normalize_or_zero();
            let float = DVec3::new(tip.x, water, tip.z) + ahead * FLOAT_AHEAD as f64;
            return Some(if matches!(part.kind, PartKind::Float { .. }) {
                (float + DVec3::Y * 0.006, Quat::IDENTITY, Vec3::ONE)
            } else {
                span(tip, float)
            });
        }
        PartKind::BasketHandle | PartKind::BasketBody | PartKind::BasketCloth => {
            let elbow = *animator.model.get(s.index_of("lower_arm_l")?)?;
            let wrist = *animator.model.get(s.index_of("hand_l")?)?;
            let (elbow, _) = animator_world(owner, elbow);
            let (wrist, _) = animator_world(owner, wrist);
            // Hung from the forearm near the elbow, along it, plumb.
            let hang = elbow.lerp(wrist, 0.42);
            let along = DVec3::new(wrist.x - elbow.x, 0.0, wrist.z - elbow.z).normalize_or_zero();
            let along = if along == DVec3::ZERO {
                (owner.rotation() * Vec3::NEG_Z).as_dvec3()
            } else {
                along
            };
            let yaw = Quat::from_rotation_arc(Vec3::NEG_Z, along.as_vec3());
            let [_, high, _] = BASKET_BODY.map(|x| x as f64);
            let ring = BASKET_HANDLE as f64;
            let top = hang + DVec3::Y * 0.04;
            let body_top = top - DVec3::Y * (2.0 * ring - 0.04);
            return Some(match part.kind {
                PartKind::BasketHandle => (
                    top - DVec3::Y * ring,
                    Quat::from_rotation_arc(Vec3::Y, along.as_vec3()),
                    Vec3::ONE,
                ),
                PartKind::BasketBody => (body_top - DVec3::Y * high * 0.5, yaw, Vec3::ONE),
                _ => (body_top + DVec3::Y * 0.005, yaw, Vec3::ONE),
            });
        }
        PartKind::Sheet { .. } | PartKind::Roller { .. } => {
            let (l, r) = (fist_of("hand_l")?, fist_of("hand_r")?);
            let across = r - l;
            let width = across.length().max(0.05);
            let x = across / width;
            // Hanging plumb from the fists (square to the line between them).
            let down = (DVec3::NEG_Y + x * x.y).normalize_or(DVec3::NEG_Y);
            let up = -down;
            let normal = x.cross(up);
            let rot = Quat::from_mat3(&DMat3::from_cols(x, up, normal).as_mat3()).normalize();
            let mid = (l + r) * 0.5;
            return Some(match part.kind {
                // Below the fists on the rollers, a little out from the hands.
                PartKind::Sheet { hang } => (
                    mid + down * (hang as f64 * 0.5 + 0.015) - normal * 0.05,
                    rot,
                    Vec3::new(width as f32 + 0.06, hang, 1.0),
                ),
                PartKind::Roller { top } => {
                    let at = if top {
                        mid
                    } else {
                        mid + down * PROCLAMATION_HANG as f64
                    };
                    (
                        at,
                        Quat::from_rotation_arc(Vec3::Y, x.as_vec3()),
                        Vec3::new(1.0, width as f32 + 0.1, 1.0),
                    )
                }
                _ => unreachable!(),
            });
        }
        PartKind::LoadBody(_) | PartKind::LoadHoop { .. } | PartKind::CratePie(_) => {
            return load_pose(part.kind, animator, owner);
        }
        PartKind::PoleShaft | PartKind::PoleCap | PartKind::PoleWick | PartKind::PoleFlame => {
            return pole_pose(part.kind, animator, owner);
        }
        PartKind::BroomShaft | PartKind::BroomTwigs | PartKind::BroomBand => {
            return broom_pose(part.kind, animator, owner);
        }
        PartKind::BellRope(_)
        | PartKind::BellSally
        | PartKind::LanternBail
        | PartKind::LanternCap
        | PartKind::LanternPanes
        | PartKind::LanternBase
        | PartKind::LanternPost(_) => {
            return alarm_pose(part.kind, animator, owner);
        }
        PartKind::Bough(k) => {
            // The stick along the line from the left fist through the right, on past it; the
            // sprays bunched along its end, flattened across the swing.
            let hand =
                |bone: &str| -> Option<Xf> { animator.model.get(s.index_of(bone)?).copied() };
            let (hl, hr) = (hand("hand_l")?, hand("hand_r")?);
            let (l, r) = (hl.t + hl.r * GRIP, hr.t + hr.r * GRIP);
            let dir = (r - l).normalize_or(Vec3::NEG_Y);
            let butt = l - dir * 0.15;
            let tip = r + dir * BOUGH[1];
            let flat = hr.r * Vec3::X;
            let x = (flat - dir * flat.dot(dir)).normalize_or(Vec3::X);
            let rot = Quat::from_mat3(&Mat3::from_cols(x, dir, x.cross(dir))).normalize();
            if k == 0 {
                let len = butt.distance(tip);
                let (c, rot) = animator_world(owner, Xf::from_tr((butt + tip) * 0.5, rot));
                return Some((c, rot, Vec3::new(1.0, len, 1.0)));
            }
            // Spray k: along the last third of the stick, a little to either side.
            let u = (k - 1) as f32 / (BOUGH_SPRAYS - 1).max(1) as f32;
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let at = tip - dir * (0.42 - 0.36 * u) + x * side * 0.05;
            let at = Vec3::new(at.x, at.y.max(0.06), at.z);
            let (c, rot) = animator_world(owner, Xf::from_tr(at, rot));
            return Some((c, rot, Vec3::new(BOUGH[0], 1.6 + 0.5 * u, 0.5)));
        }
        PartKind::CoilLoop(_)
        | PartKind::LineSeg(_)
        | PartKind::HookShaft
        | PartKind::HookSpike
        | PartKind::HookBarb
        | PartKind::PikeShaft
        | PartKind::PikeSpike => {
            return quay_pose(part.kind, animator, owner, params?);
        }
        PartKind::Log(k) => {
            // Across the forearms, the stack on them a little back from the fists.
            let fist = |bone: &str| -> Option<Vec3> {
                let hand = *animator.model.get(s.index_of(bone)?)?;
                Some(hand.t + hand.r * GRIP)
            };
            let (l, r) = (fist("hand_l")?, fist("hand_r")?);
            let i = s.index_of("hips")?;
            let turn = animator.model.get(i)?.r * s.rest_model.get(i)?.r.inverse();
            let right = turn * Vec3::X;
            let right = Vec3::new(right.x, 0.0, right.z).normalize_or(Vec3::X);
            let ahead = Vec3::Y.cross(right);
            let [x, y, back, ..] = LOGS[k];
            let at = (l + r) * 0.5 + right * x + Vec3::Y * y - ahead * back;
            let tilt = Quat::from_axis_angle(ahead, 0.06 * (k as f32 - 2.0));
            let rot = tilt * Quat::from_rotation_arc(Vec3::Y, right);
            let (at, rot) = animator_world(owner, Xf::from_tr(at, rot));
            return Some((at, rot, Vec3::ONE));
        }
        PartKind::LoafUnderArm => {
            // Along the left forearm, on it, pressed back against the belly.
            let elbow = animator.model.get(s.index_of("lower_arm_l")?)?.t;
            let wrist = animator.model.get(s.index_of("hand_l")?)?.t;
            let along = (wrist - elbow).normalize_or(Vec3::NEG_Z);
            let up = (Vec3::Y - along * along.y).normalize_or(Vec3::Y);
            let at = elbow.lerp(wrist, 0.55) + up * (LOAF[1] * 0.5 + 0.035);
            let rot = Quat::from_mat3(&Mat3::from_cols(up.cross(along), up, along)).normalize();
            let (at, rot) = animator_world(owner, Xf::from_tr(at, rot));
            return Some((at, rot, Vec3::ONE));
        }
        PartKind::StoolSeat | PartKind::StoolLeg(_) => {
            // Under the right arm: the seat's top back against the side, the legs out ahead,
            // the fist round the near leg's middle.
            let hand = *animator.model.get(s.index_of("hand_r")?)?;
            let fist = hand.t + hand.r * GRIP;
            let i = s.index_of("hips")?;
            let turn = animator.model.get(i)?.r * s.rest_model.get(i)?.r.inverse();
            let back = turn * Vec3::Z;
            let back = Vec3::new(back.x, 0.0, back.z).normalize_or(Vec3::Z);
            let up = Vec3::Y;
            let right = up.cross(back);
            // The stool's own frame: its up (seat to feet reversed) toward the back.
            let rot = Quat::from_mat3(&Mat3::from_cols(right, back, -up)).normalize();
            // A leg's point `r` out from the middle and `y` down from the seat's top, the first
            // leg out and down (the fist's), the others round from it.
            let leg = |k: usize, r: f32, y: f32| {
                let a = 0.6 + std::f32::consts::TAU * (k as f32 / 3.0);
                rot * Vec3::new(a.cos() * r, y, a.sin() * r)
            };
            let seat = fist - leg(0, STOOL_SEAT * 0.9, -STOOL_HEIGHT * 0.5);
            let (at, r, scale) = match part.kind {
                PartKind::StoolSeat => (seat - back * STOOL_SEAT_THICK * 0.5, rot, Vec3::ONE),
                PartKind::StoolLeg(k) => {
                    // Each leg from under the seat's rim out to its foot, splayed.
                    let a = seat + leg(k, STOOL_SEAT * 0.65, -STOOL_SEAT_THICK);
                    let b = seat + leg(k, STOOL_SEAT * 1.15, -STOOL_HEIGHT);
                    let d = b - a;
                    (
                        (a + b) * 0.5,
                        Quat::from_rotation_arc(Vec3::Y, d.normalize()),
                        Vec3::new(1.0, d.length(), 1.0),
                    )
                }
                _ => unreachable!(),
            };
            let (at, r) = animator_world(owner, Xf::from_tr(at, r));
            return Some((at, r, scale));
        }
        PartKind::Between { at: local, turn } => {
            // In the frame between the fists, by the middle of what they hold.
            let fist = |bone: &str| -> Option<Vec3> {
                let hand = *animator.model.get(s.index_of(bone)?)?;
                Some(hand.t + hand.r * GRIP)
            };
            let (l, r) = (fist("hand_l")?, fist("hand_r")?);
            let x = (r - l).normalize_or(Vec3::X);
            let up = (Vec3::Y - x * x.y).normalize_or(Vec3::Y);
            let rot = Quat::from_mat3(&Mat3::from_cols(x, up, x.cross(up))).normalize();
            let (at, rot) =
                animator_world(owner, Xf::from_tr((l + r) * 0.5 + rot * local, rot * turn));
            return Some((at, rot, Vec3::ONE));
        }
        PartKind::Parcel | PartKind::ParcelString(_) => {
            // Between the fists' palms, square to the line between them.
            let fist = |bone: &str| -> Option<Vec3> {
                let hand = *animator.model.get(s.index_of(bone)?)?;
                Some(hand.t + hand.r * GRIP)
            };
            let (l, r) = (fist("hand_l")?, fist("hand_r")?);
            let x = (r - l).normalize_or(Vec3::X);
            let up = (Vec3::Y - x * x.y).normalize_or(Vec3::Y);
            let rot = Quat::from_mat3(&Mat3::from_cols(x, up, x.cross(up))).normalize();
            // The string's bands cross on the parcel; the parcel sits a little up the palms.
            let (at, rot) = animator_world(owner, Xf::from_tr((l + r) * 0.5 + up * 0.02, rot));
            return Some((at, rot, Vec3::ONE));
        }
        PartKind::MilkStream => {
            // From the cup's lip straight down, while the cup is tipped past its side.
            let hand = *animator.model.get(s.index_of("hand_r")?)?;
            let a = HANDLE_AXIS.normalize();
            let cup = hand.t + hand.r * (GRIP + a * (MEASURE_HANDLE + MEASURE_CUP[0]));
            let opening = hand.r * Vec3::Y;
            let pour = ((0.45 - opening.y) / 0.25).clamp(0.0, 1.0);
            let lip = cup + opening * (MEASURE_CUP[1] * 0.5) - Vec3::Y * 0.01;
            let length = 0.16 * pour;
            let (at, _) = animator_world(
                owner,
                Xf::from_tr(lip - Vec3::Y * length * 0.5, Quat::IDENTITY),
            );
            return Some((at, Quat::IDENTITY, Vec3::new(1.0, length.max(0.0001), 1.0)));
        }
        PartKind::Ball(k) => {
            // In the animator's model space, where the hands' path is.
            let fist = |bone: &str| -> Option<Vec3> {
                let hand = *animator.model.get(s.index_of(bone)?)?;
                Some(hand.t + hand.r * GRIP)
            };
            let fists = [fist("hand_l")?, fist("hand_r")?];
            let clock = params.map_or(0.0, |p| p.get(JUGGLE_CLOCK));
            let at = ball_at(k, clock, fists);
            let (at, _) = animator_world(owner, Xf::from_tr(at, Quat::IDENTITY));
            return Some((at, Quat::IDENTITY, Vec3::ONE));
        }
        PartKind::LipBody | PartKind::LipSeed => {
            // On the belly, turning with the hips.
            let i = s.index_of("hips")?;
            let hips = *animator.model.get(i)?;
            let turn = hips.r * s.rest_model.get(i)?.r.inverse();
            let mut at = hips.t + turn * SEED_LIP_ON_HIPS;
            if part.kind == PartKind::LipSeed {
                at += turn * Vec3::Y * (SEED_LIP.y * 0.5 - 0.012);
            }
            let (at, rot) = animator_world(owner, Xf::from_tr(at, turn));
            return Some((at, rot, Vec3::ONE));
        }
        PartKind::SheafStraw | PartKind::SheafEars | PartKind::SheafBand => {
            // Across in front, from the left fist to the right, the ears to the right.
            let i = s.index_of("hips")?;
            let turn = animator.model.get(i)?.r * s.rest_model.get(i)?.r.inverse();
            let right = turn * Vec3::X;
            let right = Vec3::new(right.x, 0.0, right.z).normalize_or(Vec3::X);
            let hand = *animator.model.get(s.index_of("hand_l")?)?;
            let fist = hand.t + hand.r * GRIP;
            let mid = fist + right * SHEAF_FROM_LEFT + Vec3::new(0.0, -0.02, -0.03);
            let at = match part.kind {
                PartKind::SheafEars => mid + right * (SHEAF_LENGTH * 0.5 + 0.06),
                PartKind::SheafBand => mid - right * 0.04,
                _ => mid,
            };
            let rot = Quat::from_rotation_arc(Vec3::Y, right);
            let (at, rot) = animator_world(owner, Xf::from_tr(at, rot));
            return Some((at, rot, Vec3::ONE));
        }
        PartKind::Axle | PartKind::CrankArm | PartKind::CrankHandle => {
            // The arm from the axle out to the handle at the right fist's turn; the handle out
            // toward the winder through both fists.
            let hand = *animator.model.get(s.index_of("hand_r")?)?;
            let fist = hand.t + hand.r * GRIP;
            let scale = owner.scale();
            let axle = WINDLASS / scale;
            let out = Vec2::new(fist.x - axle.x, fist.y - axle.y).normalize_or(Vec2::Y);
            let base = axle + (out * CRANK_ARM / scale.x).extend(0.0);
            let world = |p: Vec3| animator_world(owner, Xf::from_tr(p, Quat::IDENTITY)).0;
            return Some(match part.kind {
                PartKind::Axle => span(
                    world(axle - Vec3::Z * 0.03),
                    world(axle - Vec3::Z * AXLE_SHOWN),
                ),
                PartKind::CrankArm => span(world(axle), world(base)),
                _ => span(world(base), world(base + Vec3::Z * CRANK_HANDLE)),
            });
        }
        PartKind::LaundryBody | PartKind::LaundryLinen => {
            // On the left hip, turning and swaying with the hips.
            let i = s.index_of("hips")?;
            let hips = *animator.model.get(i)?;
            let turn = hips.r * s.rest_model.get(i)?.r.inverse();
            let mut at = hips.t + turn * LAUNDRY_ON_HIP;
            if part.kind == PartKind::LaundryLinen {
                at += turn * Vec3::Y * (LAUNDRY_BASKET.y * 0.5);
            }
            let (at, rot) = animator_world(owner, Xf::from_tr(at, turn));
            return Some((at, rot, Vec3::ONE));
        }
        PartKind::OarShaft(side) | PartKind::OarBlade(side) => {
            let fist = fist_of(if side == 0 { "hand_l" } else { "hand_r" })?;
            let lock = OARLOCK * Vec3::new(if side == 0 { -1.0 } else { 1.0 }, 1.0, 1.0);
            let (lock, _) =
                animator_world(owner, Xf::from_tr(lock / owner.scale(), Quat::IDENTITY));
            let axis = (lock - fist).normalize_or_zero();
            let handle = fist - axis * 0.1;
            let end = lock + axis * OAR_OUTBOARD as f64;
            let blade = OAR_BLADE[0] as f64;
            return Some(if matches!(part.kind, PartKind::OarShaft(_)) {
                span(handle, end - axis * blade * 0.8)
            } else {
                // Square to the stroke: flat across the oar, upright.
                let y = axis.as_vec3();
                let x = y.cross(Vec3::Y).normalize_or_zero();
                let z = x.cross(y);
                (
                    end - axis * blade * 0.5,
                    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize(),
                    Vec3::ONE,
                )
            });
        }
        _ => {}
    }
    let hips = s.index_of("hips")?;
    let fist = fist_of("hand_r")?;
    let (hips, _) = animator_world(owner, *animator.model.get(hips)?);
    let ground = owner.translation().y + 0.01;
    if part.kind == PartKind::Staff {
        // Upright through the fist, its foot by the ground under it (the watchman's fist is
        // about 1.12 m up).
        let top = fist + DVec3::Y * STAFF_UP as f64;
        return Some((
            top - DVec3::Y * STAFF_LENGTH as f64 * 0.5,
            Quat::IDENTITY,
            Vec3::ONE,
        ));
    }
    // Ahead, swung a little toward where the fists are.
    let ahead = (owner.rotation() * Vec3::NEG_Z).as_dvec3();
    let ahead = DVec3::new(ahead.x, 0.0, ahead.z).normalize_or_zero();
    let side = DVec3::new(fist.x - hips.x, 0.0, fist.z - hips.z);
    let side = side - ahead * side.dot(ahead);
    let out = (ahead + side * 0.6).normalize_or_zero();
    let h = (fist.y - ground).max(0.0);
    let reach = HOE_REACH as f64;
    let d = (reach * reach - h * h).max(0.04).sqrt();
    let edge = DVec3::new(fist.x, ground, fist.z) + out * d;
    let axis = (edge - fist).normalize_or_zero();
    Some(if part.kind == PartKind::HoeBlade {
        let side = out.cross(DVec3::Y).normalize_or_zero();
        let back = -out;
        let up = side.cross(back);
        let m = DMat3::from_cols(side, back, up);
        (
            edge + back * 0.065 + DVec3::Y * 0.006,
            Quat::from_mat3(&m.as_mat3()).normalize(),
            Vec3::ONE,
        )
    } else {
        let top = fist - axis * HOE_TOP as f64;
        (
            (top + edge) * 0.5,
            Quat::from_rotation_arc(Vec3::Y, axis.as_vec3()),
            Vec3::ONE,
        )
    })
}

/// The wick holder's length out of the cap's side (m).
const POLE_WICK: f32 = 0.09;

/// Where the lamplighter's pole is this frame: along the right fist's thumb, or along the line
/// from the left fist to the right while the left holds it lower down.
fn pole_pose(
    kind: PartKind,
    animator: &Animator,
    owner: &GlobalTransform,
) -> Option<(DVec3, Quat, Vec3)> {
    let s = &animator.skeleton;
    let hand_r = *animator.model.get(s.index_of("hand_r")?)?;
    let hand_l = *animator.model.get(s.index_of("hand_l")?)?;
    // In the animator's model space: the fists and the right thumb's line.
    let r = hand_r.t + hand_r.r * GRIP;
    let l = hand_l.t + hand_l.r * GRIP;
    let thumb = (hand_r.r * HANDLE_AXIS).normalize();
    // How near the left fist is to the pole's line through the right (both hold it).
    let off = (l - r) - thumb * (l - r).dot(thumb);
    let both = ((0.13 - off.length()) / 0.08).clamp(0.0, 1.0)
        * if (r - l).dot(thumb) > 0.2 { 1.0 } else { 0.0 };
    let axis = thumb
        .lerp((r - l).normalize_or(thumb), both)
        .normalize_or(thumb);
    let tip = r + axis * POLE_UP;
    let foot = r - axis * POLE_BUTT;
    // The wick's side: toward where the pole leans (the lantern), square to the pole.
    let lean = Vec3::new(axis.x, 0.0, axis.z);
    let side = (lean - axis * lean.dot(axis)).normalize_or(Vec3::NEG_Z);
    let along = |a: Vec3| Quat::from_rotation_arc(Vec3::Y, a);
    let (at, rot) = match kind {
        PartKind::PoleShaft => ((tip + foot) * 0.5, along(axis)),
        // The cap over the tip, its mouth down (a cone's point is its +Y).
        PartKind::PoleCap => (tip + axis * 0.03, along(axis)),
        PartKind::PoleWick => {
            let out = (side + axis).normalize();
            (tip - axis * 0.02 + out * (POLE_WICK * 0.5), along(out))
        }
        _ => {
            let out = (side + axis).normalize();
            (
                tip - axis * 0.02 + out * (POLE_WICK + 0.012),
                Quat::IDENTITY,
            )
        }
    };
    let (at, rot) = animator_world(owner, Xf::from_tr(at, rot));
    Some((at, rot, Vec3::ONE))
}

/// Where a quay prop's part is this frame: a coil loop plumb under the fist that has it, the
/// coiler's rope from the right fist to the ground ahead, a piece of a thrown line, the boat
/// hook from the right fist down through the left. A part with nothing to show is shrunk
/// away.
fn quay_pose(
    kind: PartKind,
    animator: &Animator,
    owner: &GlobalTransform,
    params: &AnimationParams,
) -> Option<(DVec3, Quat, Vec3)> {
    use crate::quay::{coil_loop, hook_line, line_lands, line_point, loop_hand, rope_tail};
    let s = &animator.skeleton;
    let hand_r = *animator.model.get(s.index_of("hand_r")?)?;
    let hand_l = *animator.model.get(s.index_of("hand_l")?)?;
    let r = hand_r.t + hand_r.r * GRIP;
    let l = hand_l.t + hand_l.r * GRIP;
    let hidden = Some((owner.translation(), Quat::IDENTITY, Vec3::ZERO));
    let world = |at: Vec3, rot: Quat, scale: Vec3| {
        let (at, rot) = animator_world(owner, Xf::from_tr(at, rot));
        Some((at, rot, scale))
    };
    // A unit-high cylinder stretched from `a` to `b` (model space).
    let span = |a: Vec3, b: Vec3| {
        let d = b - a;
        let len = d.length().max(0.001);
        world(
            (a + b) * 0.5,
            Quat::from_rotation_arc(Vec3::Y, d / len),
            Vec3::new(1.0, len, 1.0),
        )
    };
    let throw = crate::quay::throw_clock(params).filter(|_| params.get(COILING) < 0.5);
    let after = throw.map(|t| t - crate::build::humanoid::LINE_THROWN_AT);
    match kind {
        PartKind::PikeShaft | PartKind::PikeSpike => {
            // Up the line from the right fist through the left, the butt back past the right.
            let dir = (l - r).normalize_or(Vec3::NEG_Z);
            let butt = r - dir * PIKE_RIGHT_AT;
            let tip = butt + dir * PIKE_LENGTH;
            if kind == PartKind::PikeShaft {
                span(butt, tip)
            } else {
                world(
                    tip + dir * 0.07,
                    Quat::from_rotation_arc(Vec3::Y, dir),
                    Vec3::ONE,
                )
            }
        }
        PartKind::CoilLoop(k) => {
            let Some(right) = loop_hand(k, params) else {
                return hidden;
            };
            let (fist, thumb) = if right {
                (r, hand_r.r * HANDLE_AXIS)
            } else {
                (l, hand_l.r * HANDLE_AXIS)
            };
            let (at, rot) = coil_loop(k, fist, thumb);
            world(at, rot, Vec3::ONE)
        }
        PartKind::LineSeg(k) => {
            let u = |i: usize| i as f32 / LINE_SEGMENTS as f32;
            match (throw, after) {
                // Coiling: the rope hangs from the right fist and runs to the ground ahead.
                (None, _) => span(rope_tail(u(k), r), rope_tail(u(k + 1), r)),
                (Some(_), Some(t)) if t >= 0.0 => {
                    let lands = line_lands(params);
                    span(
                        line_point(u(k), l, t, lands),
                        line_point(u(k + 1), l, t, lands),
                    )
                }
                _ => hidden,
            }
        }
        _ => {
            let (butt, head, dir) = hook_line(r, l);
            let side = dir.cross(Vec3::X).normalize_or(Vec3::Z);
            match kind {
                PartKind::HookShaft => span(butt, head),
                // The cone's point (its +Y) on out past the head.
                PartKind::HookSpike => world(
                    head + dir * 0.06,
                    Quat::from_rotation_arc(Vec3::Y, dir),
                    Vec3::ONE,
                ),
                _ => {
                    let barb = (side * 0.8 - dir * 0.6).normalize();
                    world(
                        head - dir * 0.01 + barb * 0.05,
                        Quat::from_rotation_arc(Vec3::Y, barb),
                        Vec3::ONE,
                    )
                }
            }
        }
    }
}

/// The green bough: how wide its sprays spread (× their radius), and how far the stick runs on
/// past the right fist (m); how many sprays.
const BOUGH: [f32; 2] = [1.25, 0.95];
const BOUGH_SPRAYS: usize = 5;

/// A carried lantern's panes: radius and height (m).
const LANTERN_BODY: [f32; 2] = [0.07, 0.18];

/// Where the alarm's long props are this frame: the bell's rope plumb from its wheel down
/// through the fists (the right above), its tail hanging below the left and the sally
/// between them; a lantern hanging plumb under the right fist by its bail, turned with the
/// hips.
fn alarm_pose(
    kind: PartKind,
    animator: &Animator,
    owner: &GlobalTransform,
) -> Option<(DVec3, Quat, Vec3)> {
    let s = &animator.skeleton;
    let fist = |bone: &str| -> Option<Vec3> {
        let hand = *animator.model.get(s.index_of(bone)?)?;
        Some(hand.t + hand.r * GRIP)
    };
    let world = |at: Vec3, rot: Quat, scale: Vec3| {
        let (at, rot) = animator_world(owner, Xf::from_tr(at, rot));
        Some((at, rot, scale))
    };
    let span = |a: Vec3, b: Vec3| {
        let d = b - a;
        let len = d.length().max(0.001);
        world(
            (a + b) * 0.5,
            Quat::from_rotation_arc(Vec3::Y, d / len),
            Vec3::new(1.0, len, 1.0),
        )
    };
    match kind {
        PartKind::BellRope(_) | PartKind::BellSally => {
            let (r, l) = (fist("hand_r")?, fist("hand_l")?);
            let (high, low) = if r.y >= l.y { (r, l) } else { (l, r) };
            let top = Vec3::new(high.x, BELL_ROPE_TOP, high.z);
            let down = (low - high).normalize_or(Vec3::NEG_Y);
            match kind {
                PartKind::BellRope(0) => span(top, high),
                PartKind::BellRope(1) => span(high, low),
                PartKind::BellRope(_) => {
                    // The tail a little on from the line between the fists, then plumb.
                    let bend = low + down * 0.08;
                    span(bend, Vec3::new(bend.x, (bend.y - 0.5).max(0.05), bend.z))
                }
                _ => span(low - down * 0.06, high + down * 0.08),
            }
        }
        _ => {
            let r = fist("hand_r")?;
            let i = s.index_of("hips")?;
            let turn = animator.model.get(i)?.r * s.rest_model.get(i)?.r.inverse();
            let ahead = turn * Vec3::NEG_Z;
            let ahead = Vec3::new(ahead.x, 0.0, ahead.z).normalize_or(Vec3::NEG_Z);
            let yaw = Quat::from_rotation_arc(Vec3::NEG_Z, ahead);
            let [radius, high] = LANTERN_BODY;
            // The bail's top in the fist, its ring hanging square to the way ahead.
            let ring = r - Vec3::Y * 0.045;
            let cap = ring - Vec3::Y * 0.05;
            let panes = cap - Vec3::Y * (0.035 + high * 0.5);
            let base = panes - Vec3::Y * (high * 0.5 + 0.011);
            match kind {
                PartKind::LanternBail => world(
                    ring,
                    yaw * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                    Vec3::ONE,
                ),
                PartKind::LanternCap => world(cap, yaw, Vec3::ONE),
                PartKind::LanternPanes => world(panes, yaw, Vec3::ONE),
                PartKind::LanternBase => world(base, yaw, Vec3::ONE),
                PartKind::LanternPost(k) => {
                    let a = std::f32::consts::FRAC_PI_4 + k as f32 * std::f32::consts::FRAC_PI_2;
                    let off = yaw * Vec3::new(a.cos(), 0.0, a.sin()) * (radius + 0.004);
                    world(panes + off, yaw, Vec3::ONE)
                }
                _ => None,
            }
        }
    }
}

/// Where the besom is this frame: down along the right fist's thumb line from the fist, or
/// along the line from the left fist to the right while both hold it, the twigs at its foot
/// [`BROOM_BELOW`] down from the right fist.
fn broom_pose(
    kind: PartKind,
    animator: &Animator,
    owner: &GlobalTransform,
) -> Option<(DVec3, Quat, Vec3)> {
    let s = &animator.skeleton;
    let hand_r = *animator.model.get(s.index_of("hand_r")?)?;
    let hand_l = *animator.model.get(s.index_of("hand_l")?)?;
    let r = hand_r.t + hand_r.r * GRIP;
    let l = hand_l.t + hand_l.r * GRIP;
    // The thumb runs up the shaft; down is the other way.
    let down = -(hand_r.r * HANDLE_AXIS).normalize();
    // Held by both hands, it stands on the ground under them, the shaft sliding through the
    // fists (swept, leant on); carried in one, its twigs are where the fist has them.
    let off = (l - r) + down * (l - r).dot(down);
    let both = ((0.14 - off.length()) / 0.08).clamp(0.0, 1.0)
        * if (r - l).dot(down) > 0.03 { 1.0 } else { 0.0 };
    let reach = if down.y < -0.3 {
        (r.y / -down.y).clamp(0.5, BROOM_LENGTH - 0.12)
    } else {
        BROOM_BELOW
    };
    let below = BROOM_BELOW + (reach - BROOM_BELOW) * both;
    let [length, _] = TWIGS;
    let foot = r + down * below;
    let top = foot - down * BROOM_LENGTH;
    let along = |a: Vec3| Quat::from_rotation_arc(Vec3::Y, a);
    let (at, rot) = match kind {
        PartKind::BroomShaft => {
            let end = foot - down * (length * 0.6);
            ((top + end) * 0.5, along(down))
        }
        // The cone's point (its +Y) up the shaft, the twigs spread on the ground.
        PartKind::BroomTwigs => (foot - down * (length * 0.5), along(-down)),
        _ => (foot - down * (length * 0.78), along(down)),
    };
    let (at, rot) = animator_world(owner, Xf::from_tr(at, rot));
    Some((at, rot, Vec3::ONE))
}

/// Where a hauled load is this frame, from the fists: a crate square between them; a barrel
/// between them gripped at its sides, or behind them hugged round its front; a sack between
/// them low, or across the right shoulder once the right hand has it up there.
fn load_pose(
    kind: PartKind,
    animator: &Animator,
    owner: &GlobalTransform,
) -> Option<(DVec3, Quat, Vec3)> {
    let s = &animator.skeleton;
    let fist = |bone: &str| -> Option<Vec3> {
        let hand = *animator.model.get(s.index_of(bone)?)?;
        Some(hand.t + hand.r * GRIP)
    };
    let (l, r) = (fist("hand_l")?, fist("hand_r")?);
    let mid = (l + r) * 0.5;
    let i = s.index_of("hips")?;
    let turn = animator.model.get(i)?.r * s.rest_model.get(i)?.r.inverse();
    let right = turn * Vec3::X;
    let right = Vec3::new(right.x, 0.0, right.z).normalize_or(Vec3::X);
    let ahead = Vec3::Y.cross(right);
    let across = Vec3::new(r.x - l.x, 0.0, r.z - l.z).normalize_or(right);
    let load = match kind {
        PartKind::LoadBody(load) => load,
        PartKind::CratePie(_) => Load::Crate,
        _ => Load::Barrel,
    };
    let (at, rot) = match load {
        Load::Crate => {
            // Between the fists at its sides; on the left fist alone while the right is away
            // (serving out of it), the crate kept square to the body.
            let side = CRATE.x * 0.5 + 0.02;
            let on_left = l + right * side;
            let away = (r.distance(on_left + right * side) - 0.04) / 0.12;
            let away = away.clamp(0.0, 1.0);
            let away = away * away * (3.0 - 2.0 * away);
            let at = mid.lerp(on_left, away) + Vec3::Y * 0.05;
            let rot =
                Quat::from_rotation_arc(Vec3::X, across.lerp(right, away).normalize_or(right));
            match kind {
                PartKind::CratePie(k) => {
                    let [x, z] = CRATE_PIES[k];
                    let lift = Vec3::new(x, CRATE.y * 0.5 + PIE[1] * 0.5, z);
                    (at + rot * lift, rot)
                }
                _ => (at, rot),
            }
        }
        Load::Barrel => {
            // Hugged (the hands close together round its front) or gripped at the sides, high
            // and towards its near edge (the lift's hold).
            let hug = ((0.56 - l.distance(r)) / 0.18).clamp(0.0, 1.0);
            let mut at =
                mid + ahead * (0.22 * hug + 0.06 * (1.0 - hug)) - Vec3::Y * (0.16 - 0.11 * hug);
            if let PartKind::LoadHoop { top } = kind {
                at += Vec3::Y * if top { 0.22 } else { -0.22 };
            }
            (at, Quat::IDENTITY)
        }
        Load::Sack => {
            let shoulder = animator.model.get(s.index_of("upper_arm_r")?)?.t;
            let up = ((r.y - shoulder.y + 0.1) / 0.3).clamp(0.0, 1.0);
            let up = up * up * (3.0 - 2.0 * up);
            let low = mid + Vec3::Y * 0.03;
            // Over the shoulder front to back, the front end down a little under the hand.
            let high = shoulder + turn * Vec3::new(0.03, 0.17, 0.05);
            let over = turn * Vec3::new(0.1, 0.22, -1.0).normalize();
            let axis = (r - l)
                .normalize_or(right)
                .lerp(over, up)
                .normalize_or(right);
            let (at, rot) = animator_world(
                owner,
                Xf::from_tr(low.lerp(high, up), Quat::from_rotation_arc(Vec3::Y, axis)),
            );
            // Slumped flat.
            return Some((at, rot, Vec3::new(1.0, 1.0, 0.72)));
        }
    };
    let (at, rot) = animator_world(owner, Xf::from_tr(at, rot));
    Some((at, rot, Vec3::ONE))
}
