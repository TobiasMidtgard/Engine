//! Bones at the inns' tables (the rules in `engine_rpg::dice`): a leather-lined tray with six
//! bone dice and a cup on a table. E at the tray: who here plays (the place's dice records,
//! those about), and the stake. Then a game to their target, turn about: the dice tumble out of
//! the cup onto the tray, the panel beside it shows the throw; click the dice that count (or
//! 1 to 6) to set them aside, then throw the rest (Space) or bank the turn (B). A throw where
//! nothing counts loses the turn's points. The other plays by their nerve. The winner takes the
//! stake: chits change hands, and the story hears `dice_won` or `dice_lost` (item: the other's
//! record, place: the tray's room, amount: the stake).
//!
//! A table's view: a camera of its own over the tray while the game is on (the player's is
//! off). The panel is modal, so the world's time stands still; the dice and the other's turns
//! run on real time.
//!
//! Sounds (and anything else that wants the moments) hear them as `AnimationTrigger`s on the
//! tray: `dice_shake` (the cup rattles; the throw leaves it `SHAKE` s later), `dice_throw`
//! (they leave the cup or the hand), `dice_land` (they first strike the felt; they bounce on
//! for about 0.6 s and lie still), `dice_keep` (the counted ones slid aside), `dice_gather`
//! (swept back into the cup) and `dice_pay` (the stake changes hands, with the story's
//! `dice_won` or `dice_lost`). The tray's `AnimationParams` `dice_left` is how many dice the
//! last throw had.

use std::f32::consts::{PI, TAU};

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::animation::AnimationParams;
use engine::world::interact::{Interact, Interactable};
use engine_movement::camera::PilotCamera;
use engine_rpg::dice::{self, DicePlayer, Game, Stage};
use engine_rpg::{Belongings, RpgRecords};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::input::UiEvent;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Corners, Justify, Pick};
use engine_ui::widgets;
use serde_json::{Value, json};

use crate::Phase;
use crate::builder::Builder;
use crate::flow::hero;
use crate::stage::{mat, prop};
use crate::standing::{display, heading, line, small};

/// The panel's key.
pub const DICE_SCREEN: &str = "rpg_dice";
/// A tray's name (and what E at it says).
pub const BOARD: &str = "Dice tray";
/// A die's edge, m (bone dice, a little big).
const SIZE: f32 = 0.021;
/// The felt's height over the table top, m.
const FELT_Y: f32 = 0.0155;
/// The cup's middle on the tray (its frame: +Z toward the player).
const CUP: [f32; 2] = [0.165, -0.092];
/// The cup's height and radius, m.
const CUP_H: f32 = 0.088;
const CUP_R: f32 = 0.034;
/// Where the dice set aside lie: along the near rim, from this x.
const LEDGE: [f32; 2] = [-0.185, 0.118];
/// How long a throw tumbles, s.
const TUMBLE: f32 = 0.95;
/// How long the cup rattles before the throw leaves it, s.
const SHAKE: f32 = 0.36;
/// The cup tipped toward the tray, then righted, s.
const TIP: [f32; 2] = [0.12, 0.34];
/// Pauses in the other's turn, s.
const THINK: f32 = 0.85;
/// How long a bust shows before the turn passes, s.
const BUST_SHOWN: f32 = 1.7;

/// A tray of dice on a table: the room it is in (whose players play at it), and where the
/// player stands to play (its frame).
#[derive(Component, Debug, Clone)]
pub struct DiceBoard {
    pub place: String,
    pub stand: Vec3,
}

/// One of a tray's six dice.
#[derive(Component, Debug, Clone, Copy)]
pub struct Die {
    pub board: Entity,
    pub i: usize,
}

/// A tray's cup (its leather, mouth and rim are its children, its origin on the felt): it
/// rattles before a throw and tips the dice out.
#[derive(Component, Debug, Clone, Copy)]
pub struct DiceCup {
    pub board: Entity,
    /// Real seconds before it starts to rattle.
    wait: f32,
    /// Real seconds into the rattle and tip (none: at rest).
    at: Option<f32>,
}

/// The move a die makes once the one it is making ends.
#[derive(Component, Debug, Clone, Copy)]
struct DieNext(DieMove);

/// The dice table's own camera (while a game is on).
#[derive(Component, Debug, Clone, Copy)]
pub struct DiceCamera;

/// A die on its way: from where it was to where it rests, tumbling (spinning down to its face)
/// or sliding (turning straight to it), after `delay`.
#[derive(Component, Debug, Clone, Copy)]
struct DieMove {
    from: DVec3,
    from_rot: Quat,
    to: DVec3,
    to_rot: Quat,
    t: f32,
    dur: f32,
    delay: f32,
    hop: f32,
    hops: f32,
    spin: Vec3,
}

/// Where a die is in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Cup,
    /// The last throw's die at this index.
    Roll(usize),
    /// Set aside this turn, at this index.
    Kept(usize),
}

/// The game at a tray.
#[derive(Resource, Debug, Clone)]
pub struct DiceTable {
    pub board: Entity,
    /// Who plays here (and is about).
    pub players: Vec<DicePlayer>,
    pub who: usize,
    pub stake: u32,
    pub game: Option<Game>,
    /// The dice of the throw the player has picked (indices into `game.roll`).
    pub picked: Vec<usize>,
    /// What the other last said.
    pub said: String,
    /// What just happened.
    pub note: String,
    /// Real seconds before the next thing happens by itself (the other's move, a bust passing).
    pub wait: f32,
    /// The throw tumbling: real seconds left.
    pub tumble: f32,
    /// The other banks after setting these aside.
    pub their_bank: bool,
    pub dice: Vec<Entity>,
    pub slots: Vec<Slot>,
    /// Where the throw's dice lie on the tray (its frame: x, z, turn), as `game.roll`.
    pub spots: Vec<[f32; 3]>,
    pub throws: u64,
    pub settled: bool,
    /// The panel is up (closed by Esc, the player gets up).
    pub shown: bool,
    /// Moments to come for the sounds: real seconds from now, and the trigger's name.
    cues: Vec<(f32, &'static str)>,
    seed: u64,
    /// This game the other's first die is loaded (the chance it lands a one), and whether the
    /// player has caught it.
    pub loaded: Option<f32>,
    pub caught: bool,
}

impl DiceTable {
    pub fn player(&self) -> &DicePlayer {
        &self.players[self.who.min(self.players.len() - 1)]
    }

    /// Whether the game is on and not over (leaving now forfeits the stake).
    pub fn playing(&self) -> bool {
        self.game.as_ref().is_some_and(|g| g.winner().is_none()) && self.throws > 0
    }

    /// Whether the player can act now: their turn, nothing tumbling.
    fn mine(&self) -> bool {
        self.tumble <= 0.0 && self.game.as_ref().is_some_and(|g| g.turn == 0)
    }

    /// What the picked dice make (None if any of them doesn't count).
    pub fn picked_score(&self) -> Option<u32> {
        let g = self.game.as_ref()?;
        if self.picked.is_empty() {
            return None;
        }
        let d: Vec<u8> = self
            .picked
            .iter()
            .filter_map(|&i| g.roll.get(i).copied())
            .collect();
        dice::score(&d).filter(|&s| s > 0)
    }
}

// --- The tray in the world -----------------------------------------------------------------

/// Which way each face looks on a die (its own frame): opposite faces make seven.
fn face_dir(face: u8) -> Vec3 {
    match face {
        1 => Vec3::Y,
        6 => Vec3::NEG_Y,
        2 => Vec3::X,
        5 => Vec3::NEG_X,
        3 => Vec3::Z,
        _ => Vec3::NEG_Z,
    }
}

/// A die's turn to show `face` up, turned `yaw` about the up.
pub fn face_up(face: u8, yaw: f32) -> Quat {
    Quat::from_rotation_y(yaw) * Quat::from_rotation_arc(face_dir(face), Vec3::Y)
}

/// The face a die shows up at `rot`.
#[cfg(test)]
pub fn face_of(rot: Quat) -> u8 {
    (1..=6u8)
        .max_by(|a, b| (rot * face_dir(*a)).y.total_cmp(&(rot * face_dir(*b)).y))
        .unwrap_or(1)
}

/// The pips on a face, on a three-by-three grid (row after row).
fn pips(face: u8) -> &'static [usize] {
    match face {
        1 => &[4],
        2 => &[0, 8],
        3 => &[0, 4, 8],
        4 => &[0, 2, 6, 8],
        5 => &[0, 2, 4, 6, 8],
        _ => &[0, 2, 3, 5, 6, 8],
    }
}

fn leather() -> StandardMaterial {
    StandardMaterial::hex(0x5a3a24).with_roughness(0.78)
}

fn bone() -> StandardMaterial {
    StandardMaterial::hex(0xe6dabd).with_roughness(0.42)
}

/// A tray of dice on a table in a building's frame: its middle on the table top at `at`, its
/// near side (where the player sits) turned `yaw_deg` from the frame's +Z; the player stands
/// `stand_m` out from its middle on that side, `table_h` m down on the floor.
pub(crate) fn board(
    b: &mut Builder,
    place: &str,
    at: [f64; 3],
    yaw_deg: f32,
    stand_m: f32,
    table_h: f32,
) -> Entity {
    let rot = b.turn() * Quat::from_rotation_y(yaw_deg.to_radians());
    let pos = b.p(at[0], at[1], at[2]);
    let tray =
        b.c.spawn((
            Name::new(BOARD),
            Transform::from_translation(pos).with_rotation(rot),
            DiceBoard {
                place: place.to_string(),
                stand: Vec3::new(0.0, -table_h, stand_m),
            },
            Interactable::new("Play dice").reach(2.2),
        ))
        .id();
    let wood = mat(MaterialPreset::WoodPlanks, [0.36, 0.22, 0.14]);
    let mut part = |name: &str, at: Vec3, shape: Shape, m: StandardMaterial| {
        let e = prop(
            b.c,
            name,
            Transform::from_translation(at.as_dvec3()),
            shape,
            m,
        );
        b.c.entity(e).insert(ChildOf(tray));
    };
    part(
        "dice tray board",
        Vec3::new(0.0, 0.007, 0.0),
        Shape::RoundedCuboid {
            size: [0.46, 0.014, 0.32],
            radius: 0.004,
            segments: 2,
        },
        wood,
    );
    part(
        "dice tray felt",
        Vec3::new(0.0, FELT_Y - 0.001, 0.0),
        Shape::Cuboid {
            size: [0.424, 0.002, 0.284],
        },
        StandardMaterial::hex(0x4a1d18).with_roughness(0.97),
    );
    for (along_x, off) in [
        (true, 0.154f32),
        (true, -0.154),
        (false, 0.224),
        (false, -0.224),
    ] {
        let (size, at) = if along_x {
            ([0.46, 0.03, 0.012], Vec3::new(0.0, 0.015, off))
        } else {
            ([0.012, 0.03, 0.296], Vec3::new(off, 0.015, 0.0))
        };
        part(
            "dice tray rim",
            at,
            Shape::RoundedCuboid {
                size,
                radius: 0.003,
                segments: 2,
            },
            wood,
        );
    }
    // The cup: leather, open (a dark mouth under a rolled rim), its parts on one origin.
    let cup =
        b.c.spawn((
            Name::new("dice cup"),
            Transform::from_translation(Vec3::new(CUP[0], FELT_Y, CUP[1]).as_dvec3()),
            ChildOf(tray),
            DiceCup {
                board: tray,
                wait: 0.0,
                at: None,
            },
        ))
        .id();
    let mut cup_part = |name: &str, at: Vec3, shape: Shape, m: StandardMaterial| {
        let e = prop(
            b.c,
            name,
            Transform::from_translation(at.as_dvec3()),
            shape,
            m,
        );
        b.c.entity(e).insert(ChildOf(cup));
    };
    cup_part(
        "dice cup leather",
        Vec3::new(0.0, CUP_H * 0.5, 0.0),
        Shape::Cylinder {
            radius: CUP_R,
            height: CUP_H,
            segments: 24,
        },
        leather(),
    );
    cup_part(
        "dice cup mouth",
        Vec3::new(0.0, CUP_H + 0.0004, 0.0),
        Shape::Cylinder {
            radius: CUP_R - 0.004,
            height: 0.001,
            segments: 24,
        },
        StandardMaterial::hex(0x140c08).with_roughness(1.0),
    );
    cup_part(
        "dice cup rim",
        Vec3::new(0.0, CUP_H, 0.0),
        Shape::Torus {
            radius: CUP_R - 0.0015,
            tube: 0.0028,
            segments: 24,
        },
        leather(),
    );
    // The dice, lying where the last game left them.
    let rest = [
        (-0.13, 0.03, 5, 0.3),
        (-0.075, -0.05, 1, 1.1),
        (-0.02, 0.035, 3, 2.0),
        (0.035, -0.02, 6, 0.6),
        (0.085, 0.05, 2, 2.6),
        (-0.155, -0.075, 4, 1.7),
    ];
    for (i, (x, z, face, yaw)) in rest.into_iter().enumerate() {
        let local = Vec3::new(x, FELT_Y + SIZE * 0.5, z);
        spawn_die(
            b.c,
            tray,
            i,
            pos + (rot * local).as_dvec3(),
            rot * face_up(face, yaw),
        );
    }
    tray
}

fn spawn_die(c: &mut Commands, board: Entity, i: usize, at: DVec3, rot: Quat) -> Entity {
    let die = c
        .spawn((
            Name::new("Bone die"),
            Transform::from_translation(at).with_rotation(rot),
            MeshRenderer::new(
                Shape::RoundedCuboid {
                    size: [SIZE; 3],
                    radius: SIZE * 0.17,
                    segments: 3,
                },
                bone(),
            ),
            Die { board, i },
        ))
        .id();
    let ink = StandardMaterial::hex(0x1b1310).with_roughness(0.8);
    let r = SIZE * 0.085;
    for face in 1..=6u8 {
        let n = face_dir(face);
        let up = if n.y.abs() > 0.5 { Vec3::X } else { Vec3::Y };
        let u = (up - n * n.dot(up)).normalize();
        let v = n.cross(u);
        for &k in pips(face) {
            let (gx, gy) = ((k % 3) as f32 - 1.0, (k / 3) as f32 - 1.0);
            let at = n * (SIZE * 0.5 - r * 0.5) + (u * gx + v * gy) * SIZE * 0.27;
            let e = prop(
                c,
                "die pip",
                Transform::from_translation(at.as_dvec3()),
                Shape::Sphere {
                    radius: r,
                    segments: 8,
                },
                ink,
            );
            c.entity(e).insert(ChildOf(die));
        }
    }
    die
}

/// A tray's place in the world.
fn tray_at(world: &World, board: Entity) -> Option<(DVec3, Quat)> {
    world
        .get::<Transform>(board)
        .map(|t| (t.translation, t.rotation))
}

/// A point of the tray's frame in the world.
fn on_tray(world: &World, board: Entity, local: Vec3) -> DVec3 {
    let (p, r) = tray_at(world, board).unwrap_or((DVec3::ZERO, Quat::IDENTITY));
    p + (r * local).as_dvec3()
}

/// Real seconds before die `e` ends the move it is making (and any after it).
fn busy(world: &World, e: Entity) -> f32 {
    let left = |m: &DieMove| m.delay.max(0.0) + (1.0 - m.t) * m.dur;
    world.get::<DieMove>(e).map_or(0.0, left) + world.get::<DieNext>(e).map_or(0.0, |n| left(&n.0))
}

/// Sends die `e` to `to` (the tray's frame) showing `face` turned `yaw`, tumbling or sliding,
/// starting its delay from now; a die still on its way goes on from where that move ends.
fn send(world: &mut World, board: Entity, e: Entity, to: Vec3, face: u8, yaw: f32, how: How) {
    let rot = tray_at(world, board).map_or(Quat::IDENTITY, |t| t.1);
    let to_w = on_tray(world, board, to);
    let to_rot = rot * face_up(face, yaw);
    let Some(t) = world.get::<Transform>(e).cloned() else {
        return;
    };
    let (dur, delay, hop, hops, spin) = match how {
        How::Tumble {
            lead,
            stagger,
            seed,
        } => {
            let mut r = engine_rpg::fishing::Dice::new(seed);
            let axis = Vec3::new(r.range(-1.0, 1.0), r.range(-0.4, 0.4), r.range(-1.0, 1.0))
                .try_normalize()
                .unwrap_or(Vec3::X);
            (
                TUMBLE - stagger,
                lead + stagger,
                0.075 + 0.03 * r.f(),
                3.0,
                axis * TAU * r.range(1.6, 2.8),
            )
        }
        How::Slide(delay) => (0.32, delay, 0.025, 1.0, Vec3::ZERO),
        How::Cup(delay) => (0.42, delay, 0.11, 1.0, Vec3::ZERO),
    };
    let mut m = DieMove {
        from: t.translation,
        from_rot: t.rotation,
        to: to_w,
        to_rot,
        t: 0.0,
        dur: dur.max(0.05),
        delay,
        hop,
        hops,
        spin,
    };
    let mut w = world.entity_mut(e);
    w.remove::<DieNext>();
    match w.get::<DieMove>().copied() {
        Some(now) if now.t < 1.0 && now.delay.max(0.0) + (1.0 - now.t) * now.dur < delay => {
            // The new move waits past this one's end anyway: it goes on from there.
            m.from = now.to;
            m.from_rot = now.to_rot;
            m.delay = delay - (now.delay.max(0.0) + (1.0 - now.t) * now.dur);
            w.insert(DieNext(m));
        }
        _ => {
            w.insert(m);
        }
    }
}

#[derive(Clone, Copy)]
enum How {
    /// Thrown: `lead` s from now (the cup's rattle), `stagger` s after the first die (all land
    /// together), with a seed for its spin.
    Tumble { lead: f32, stagger: f32, seed: u64 },
    /// Moved aside.
    Slide(f32),
    /// Swept back into the cup.
    Cup(f32),
}

/// The dice on their way (`Update`, on real time: the panel stops the world's).
fn animate(world: &mut World) {
    let dt = world.resource::<Time>().real_delta_secs().min(0.1);
    let mut done = Vec::new();
    let mut q = world.query::<(Entity, &mut Transform, &mut DieMove)>();
    for (e, mut tf, mut m) in q.iter_mut(world) {
        if m.delay > 0.0 {
            m.delay -= dt;
            continue;
        }
        m.t = (m.t + dt / m.dur).min(1.0);
        let s = m.t;
        let ease = 1.0 - (1.0 - s) * (1.0 - s);
        let lift = m.hop * (1.0 - s).powf(1.4) * (PI * m.hops * s).sin().abs();
        tf.translation = m.from.lerp(m.to, f64::from(ease)) + DVec3::Y * f64::from(lift);
        tf.rotation = if m.spin == Vec3::ZERO {
            m.from_rot.slerp(m.to_rot, ease)
        } else {
            m.to_rot * Quat::from_scaled_axis(m.spin * (1.0 - s) * (1.0 - s))
        };
        if s >= 1.0 {
            tf.translation = m.to;
            tf.rotation = m.to_rot;
            done.push(e);
        }
    }
    for e in done {
        let mut w = world.entity_mut(e);
        w.remove::<DieMove>();
        if let Some(DieNext(next)) = w.take::<DieNext>() {
            w.insert(next);
        }
    }
}

/// The cups rattling and tipping (`Update`, real time).
fn shake_cups(world: &mut World) {
    let dt = world.resource::<Time>().real_delta_secs().min(0.1);
    let rest = Vec3::new(CUP[0], FELT_Y, CUP[1]).as_dvec3();
    let mut q = world.query::<(&mut Transform, &mut DiceCup)>();
    for (mut tf, mut c) in q.iter_mut(world) {
        let Some(at) = c.at else { continue };
        if c.wait > 0.0 {
            c.wait -= dt;
            continue;
        }
        let k = at + dt;
        let (rot, jig) = cup_pose(k);
        tf.translation = rest + jig.as_dvec3();
        tf.rotation = rot;
        c.at = (k < SHAKE + TIP[0] + TIP[1]).then_some(k);
        if c.at.is_none() {
            tf.translation = rest;
            tf.rotation = Quat::IDENTITY;
        }
    }
}

/// The cup `k` s into its rattle: its turn about its foot (the tray's frame) and a jiggle.
fn cup_pose(k: f32) -> (Quat, Vec3) {
    if k < SHAKE {
        let up = (k / 0.06).min(1.0) * ((SHAKE - k) / 0.05).clamp(0.35, 1.0);
        let a = (k * 41.0).sin() * up;
        let b = (k * 29.0 + 0.7).cos() * up;
        (
            Quat::from_rotation_z(0.13 * a) * Quat::from_rotation_x(0.08 * b),
            Vec3::new(0.0035 * a, 0.0, 0.003 * b),
        )
    } else {
        // Tipped toward the tray's middle (its -x), then back.
        let s = k - SHAKE;
        let tip = if s < TIP[0] {
            let u = s / TIP[0];
            1.0 - (1.0 - u) * (1.0 - u)
        } else {
            let u = ((s - TIP[0]) / TIP[1]).min(1.0);
            1.0 - u * u * (3.0 - 2.0 * u)
        };
        (
            Quat::from_rotation_z(0.62 * tip) * Quat::from_rotation_x(-0.12 * tip),
            Vec3::ZERO,
        )
    }
}

/// A moment for the sounds, on the tray.
fn sound(world: &mut World, board: Entity, name: &str) {
    world.write_message(engine::world::animation::AnimationTrigger {
        entity: board,
        name: name.into(),
    });
}

/// Where a die rests in a slot (the tray's frame) and how it lies.
fn slot_spot(t: &DiceTable, k: usize) -> (Vec3, u8, f32) {
    let g = t.game.as_ref();
    match t.slots[k] {
        Slot::Roll(i) => {
            let s = t.spots.get(i).copied().unwrap_or([0.0, 0.0, 0.0]);
            let face = g.and_then(|g| g.roll.get(i).copied()).unwrap_or(1);
            (Vec3::new(s[0], FELT_Y + SIZE * 0.5, s[1]), face, s[2])
        }
        Slot::Kept(i) => {
            let face = g.and_then(|g| g.kept.get(i).copied()).unwrap_or(1);
            (
                Vec3::new(
                    LEDGE[0] + i as f32 * SIZE * 1.3,
                    FELT_Y + SIZE * 0.5,
                    LEDGE[1],
                ),
                face,
                0.0,
            )
        }
        Slot::Cup => (
            Vec3::new(CUP[0], FELT_Y + SIZE * 0.5 + k as f32 * 0.004, CUP[1]),
            1 + k as u8 % 6,
            k as f32,
        ),
    }
}

/// Fresh spots on the tray for a throw of `n` dice, apart from each other.
fn scatter(n: usize, seed: u64) -> Vec<[f32; 3]> {
    let mut r = engine_rpg::fishing::Dice::new(seed);
    let mut out: Vec<[f32; 3]> = Vec::with_capacity(n);
    let apart = SIZE * 1.9;
    for k in 0..n {
        let mut spot = [-0.15 + k as f32 * SIZE * 2.2, -0.02, 0.0];
        for _ in 0..200 {
            let c = [r.range(-0.16, 0.1), r.range(-0.105, 0.075)];
            if out
                .iter()
                .all(|o| (o[0] - c[0]).hypot(o[1] - c[1]) >= apart)
            {
                spot = [c[0], c[1], 0.0];
                break;
            }
        }
        spot[2] = r.range(0.0, TAU);
        out.push(spot);
    }
    out
}

/// Thrown: the dice not set aside take the throw's places, tumbling.
///
/// Dice in the cup are rattled first (once any still on their way there arrive) and tipped
/// out; dice thrown again from the felt go straight from the hand.
fn on_throw(world: &mut World, t: &mut DiceTable) {
    let n = t.game.as_ref().map_or(0, |g| g.roll.len());
    t.throws += 1;
    t.spots = scatter(n, t.seed ^ t.throws.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let was = t.slots.clone();
    let mut j = 0;
    for k in 0..t.slots.len() {
        if !matches!(t.slots[k], Slot::Kept(_)) {
            t.slots[k] = if j < n { Slot::Roll(j) } else { Slot::Cup };
            j += 1;
        }
    }
    let thrown: Vec<usize> = (0..t.slots.len())
        .filter(|&k| matches!(t.slots[k], Slot::Roll(_)))
        .collect();
    let settle = thrown
        .iter()
        .map(|&k| busy(world, t.dice[k]))
        .fold(0.0f32, f32::max);
    let from_cup = thrown.iter().any(|&k| was[k] == Slot::Cup);
    // How many dice this throw has, for the clatter (the tray's `dice_left`).
    if world.get::<AnimationParams>(t.board).is_none() {
        world.entity_mut(t.board).insert(AnimationParams::default());
    }
    if let Some(mut p) = world.get_mut::<AnimationParams>(t.board) {
        p.set("dice_left", thrown.len() as f32);
    }
    let lead = if from_cup {
        let mut q = world.query::<&mut DiceCup>();
        for mut c in q.iter_mut(world) {
            if c.board == t.board {
                c.wait = settle;
                c.at = Some(0.0);
            }
        }
        t.cues.push((settle, "dice_shake"));
        settle + SHAKE
    } else {
        settle
    };
    let mut stagger = 0.0;
    for &k in &thrown {
        let (to, face, yaw) = slot_spot(t, k);
        let seed = t.seed ^ (t.throws << 8) ^ k as u64;
        send(
            world,
            t.board,
            t.dice[k],
            to,
            face,
            yaw,
            How::Tumble {
                lead,
                stagger,
                seed,
            },
        );
        stagger += 0.035;
    }
    t.cues.push((lead, "dice_throw"));
    // The first strike on the felt: a third of the way down (three hops).
    t.cues.push((lead + TUMBLE / 3.0, "dice_land"));
    t.tumble = lead + TUMBLE + 0.05;
    t.picked.clear();
}

/// Set aside `picks` (sorted, of the roll before): those dice go to the ledge, the rest keep
/// their places; all six aside, they go back to the cup for the next throw.
fn on_keep(world: &mut World, t: &mut DiceTable, picks: &[usize], kept_before: usize) {
    let hot = t.game.as_ref().is_some_and(|g| g.kept.is_empty());
    for k in 0..t.slots.len() {
        if let Slot::Roll(i) = t.slots[k] {
            t.slots[k] = match picks.iter().position(|&p| p == i) {
                Some(rank) => Slot::Kept(kept_before + rank),
                None => Slot::Roll(i - picks.iter().filter(|&&p| p < i).count()),
            };
        }
    }
    for &i in picks.iter().rev() {
        if i < t.spots.len() {
            t.spots.remove(i);
        }
    }
    t.cues
        .push((0.0, if hot { "dice_gather" } else { "dice_keep" }));
    if hot {
        // Hot dice: the kept faces are gone from the game; slide them aside, then sweep.
        for k in 0..t.slots.len() {
            t.slots[k] = Slot::Cup;
            let (to, face, yaw) = slot_spot(t, k);
            send(
                world,
                t.board,
                t.dice[k],
                to,
                face,
                yaw,
                How::Cup(0.05 * k as f32),
            );
        }
        t.picked.clear();
        return;
    }
    for k in 0..t.slots.len() {
        if let Slot::Kept(i) = t.slots[k]
            && i >= kept_before
        {
            let (to, face, yaw) = slot_spot(t, k);
            send(
                world,
                t.board,
                t.dice[k],
                to,
                face,
                yaw,
                How::Slide(0.04 * (i - kept_before) as f32),
            );
        }
    }
    t.picked.clear();
}

/// The turn over: every die back into the cup.
fn gather(world: &mut World, t: &mut DiceTable, after: f32) {
    t.cues.push((after, "dice_gather"));
    for k in 0..t.slots.len() {
        t.slots[k] = Slot::Cup;
        let (to, face, yaw) = slot_spot(t, k);
        send(
            world,
            t.board,
            t.dice[k],
            to,
            face,
            yaw,
            How::Cup(after + 0.06 * k as f32),
        );
    }
    t.spots.clear();
    t.picked.clear();
}

// --- Opening and closing -------------------------------------------------------------------

fn tell(world: &mut World, good: bool, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        let kind = if good {
            engine_ui::toast::ToastKind::Good
        } else {
            engine_ui::toast::ToastKind::Bad
        };
        engine_ui::toast::notify(world, kind, "coins", title, text, 3.0);
    }
}

/// Someone about by their person record: the body nearest `near` within 14 m (any, when no
/// people are in the world at all, as in a tour without them).
fn present(world: &mut World, person: &str, near: DVec3) -> Option<Option<Entity>> {
    // Without the villagers (`--no-people`, the tours on a small machine) everyone plays.
    if world
        .get_resource::<crate::GameArgs>()
        .is_some_and(|a| a.no_people)
    {
        return Some(None);
    }
    let mut q = world.query::<(Entity, &crate::people::Person, &Transform)>();
    let mut any = false;
    let mut best: Option<(f64, Entity)> = None;
    for (e, p, t) in q.iter(world) {
        any = true;
        let d = t.translation.distance(near);
        if p.id == person && d < 14.0 && best.is_none_or(|b| d < b.0) {
            best = Some((d, e));
        }
    }
    match (best, any) {
        (Some((_, e)), _) => Some(Some(e)),
        (None, false) => Some(None),
        (None, true) => None,
    }
}

/// Sits down at a tray: who here plays, a stake to choose (`only`: that player alone).
pub fn open(world: &mut World, board: Entity, only: Option<&str>) -> Result<(), String> {
    if world.contains_resource::<DiceTable>() {
        return Err("already at the dice".into());
    }
    let h = hero(world).ok_or("no character")?;
    let tray = world
        .get::<DiceBoard>(board)
        .cloned()
        .ok_or("no dice here")?;
    let at = tray_at(world, board).ok_or("no dice here")?.0;
    let records = world.resource::<RpgRecords>().clone();
    let players: Vec<DicePlayer> = records
        .dice_players
        .values()
        .filter(|p| p.place == tray.place && only.is_none_or(|o| p.id == o))
        .filter(|p| present(world, &p.person, at).is_some())
        .cloned()
        .collect();
    if players.is_empty() {
        return Err("nobody here is playing dice".into());
    }
    let bones: Vec<Entity> = {
        let mut q = world.query::<(Entity, &Die)>();
        let mut v: Vec<(usize, Entity)> = q
            .iter(world)
            .filter(|(_, d)| d.board == board)
            .map(|(e, d)| (d.i, e))
            .collect();
        v.sort_by_key(|x| x.0);
        v.into_iter().map(|x| x.1).collect()
    };
    if bones.len() != dice::DICE {
        return Err("the dice are missing".into());
    }
    let chits = world.get::<Belongings>(h).map_or(0, |b| b.chits);
    let p = &players[0];
    let stake = default_stake(p, chits);
    let seed = world
        .resource::<Time>()
        .real_elapsed_secs_f64()
        .to_bits()
        .wrapping_mul(0x2545_f491_4f6c_dd1d)
        ^ board.to_bits();
    let said = p
        .line("greet", "A throw or two? Pull up a stool.")
        .to_string();
    // Stand at the near side and look down over the tray.
    let (pos, rot) = tray_at(world, board).unwrap_or((at, Quat::IDENTITY));
    let feet = pos + (rot * tray.stand).as_dvec3();
    let toward = rot * Vec3::NEG_Z;
    crate::flow::place_hero(world, h, feet, toward);
    crate::flow::face(world, h, toward);
    camera_on(world, board);
    let n = bones.len();
    world.insert_resource(DiceTable {
        board,
        players,
        who: 0,
        stake,
        game: None,
        picked: Vec::new(),
        said,
        note: String::new(),
        wait: 0.0,
        tumble: 0.0,
        their_bank: false,
        dice: bones,
        slots: vec![Slot::Cup; n],
        spots: Vec::new(),
        throws: 0,
        settled: false,
        shown: false,
        cues: Vec::new(),
        seed,
        loaded: None,
        caught: false,
    });
    redraw(world);
    Ok(())
}

/// The tour's way in: the tray in `player`'s room, against them alone.
pub fn open_with(world: &mut World, player: &str) -> Result<(), String> {
    let place = world
        .resource::<RpgRecords>()
        .dice_players
        .get(player)
        .map(|p| p.place.clone())
        .ok_or("no such dice player")?;
    let board = {
        let mut q = world.query::<(Entity, &DiceBoard)>();
        q.iter(world)
            .find(|(_, b)| b.place == place)
            .map(|(e, _)| e)
            .ok_or("no tray there")?
    };
    open(world, board, Some(player))
}

fn default_stake(p: &DicePlayer, chits: u64) -> u32 {
    let lo = p.stakes[0];
    let want = (lo * 2).min(p.stakes[1]);
    want.min(u32::try_from(chits).unwrap_or(u32::MAX)).max(lo)
}

fn stake_step(p: &DicePlayer) -> u32 {
    let span = p.stakes[1].saturating_sub(p.stakes[0]);
    if span >= 100 { 10 } else { 5 }
}

/// The table's camera over the tray, the player's off.
fn camera_on(world: &mut World, board: Entity) {
    let Some((pos, rot)) = tray_at(world, board) else {
        return;
    };
    // The tray left of middle, the panel on the right.
    let eye = pos + (rot * Vec3::new(0.0, 0.56, 0.4)).as_dvec3();
    let look = pos + (rot * Vec3::new(0.125, 0.0, -0.015)).as_dvec3();
    let mut camera = Camera::perspective(38.0);
    camera.order = 20;
    world.spawn((
        Name::new("Dice camera"),
        camera,
        Transform::from_translation(eye).looking_at(look, Vec3::Y),
        DiceCamera,
    ));
    let mut q = world.query_filtered::<&mut Camera, With<PilotCamera>>();
    for mut c in q.iter_mut(world) {
        c.active = false;
    }
}

fn camera_off(world: &mut World) {
    let cams: Vec<Entity> = world
        .query_filtered::<Entity, With<DiceCamera>>()
        .iter(world)
        .collect();
    for c in cams {
        world.despawn(c);
    }
    let mut q = world.query_filtered::<&mut Camera, With<PilotCamera>>();
    for mut c in q.iter_mut(world) {
        c.active = true;
    }
}

fn redraw(world: &mut World) {
    if let Some(e) = screens::find_screen(world, DICE_SCREEN) {
        screens::close_screen(world, e, true);
    }
    if !world.contains_resource::<ScreenRegistry>() {
        return;
    }
    let shown = match screens::show(world, DICE_SCREEN, &json!({})) {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!("dice: {e}");
            false
        }
    };
    if let Some(mut t) = world.get_resource_mut::<DiceTable>() {
        t.shown = shown;
    }
}

/// Gets up from the table (forfeiting the stake if a game is on).
pub fn leave(world: &mut World) {
    let Some(t) = world.get_resource::<DiceTable>().cloned() else {
        return;
    };
    if t.playing() {
        pay(world, &t, 1);
        tell(
            world,
            false,
            "Forfeit",
            &format!("{} takes the {} chits", t.player().name, t.stake),
        );
    }
    world.remove_resource::<DiceTable>();
    if let Some(e) = screens::find_screen(world, DICE_SCREEN) {
        screens::close_screen(world, e, false);
    }
    camera_off(world);
}

/// The other's throw with a loaded die: a one may catch the player's eye (by Perception),
/// once a game, and the story hears `dice_noticed`.
fn watch_their_die(world: &mut World, t: &mut DiceTable) {
    let Some(c) = t.loaded else { return };
    let one = t.game.as_ref().is_some_and(|g| g.roll.first() == Some(&1));
    if t.caught || !one {
        return;
    }
    let Some(h) = hero(world) else { return };
    let eye = world
        .get::<engine_rpg::Attributes>(h)
        .map_or(4, |a| a.perception);
    // A roll of its own from the table's seed and the throw (the game's dice stay the game's).
    let mut x = (t.seed ^ t.throws.wrapping_mul(0xd6e8_feb8_6659_fd93)).wrapping_add(0x9e37);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    let roll = (x >> 40) as f32 / (1u64 << 24) as f32;
    if roll >= dice::notice_chance(eye) {
        return;
    }
    t.caught = true;
    let at = tray_at(world, t.board).map_or(DVec3::ZERO, |x| x.0);
    let other = present(world, &t.player().person, at).flatten();
    let place = world
        .get::<DiceBoard>(t.board)
        .map(|b| b.place.clone())
        .unwrap_or_default();
    world.write_message(engine::world::StoryEvent {
        kind: "dice_noticed".into(),
        actor: Some(h),
        target: other,
        item: t.player().id.clone(),
        place,
        amount: f64::from(c),
    });
}

/// The stake to the winner (0 the player): chits, and the story told.
fn pay(world: &mut World, t: &DiceTable, winner: usize) {
    let Some(h) = hero(world) else { return };
    if let Some(mut b) = world.get_mut::<Belongings>(h) {
        if winner == 0 {
            b.chits += u64::from(t.stake);
        } else {
            b.chits = b.chits.saturating_sub(u64::from(t.stake));
        }
    }
    let at = tray_at(world, t.board).map_or(DVec3::ZERO, |x| x.0);
    let other = present(world, &t.player().person, at).flatten();
    let place = world
        .get::<DiceBoard>(t.board)
        .map(|b| b.place.clone())
        .unwrap_or_default();
    sound(world, t.board, "dice_pay");
    if let Some(c) = t.loaded {
        world.write_message(engine::world::StoryEvent {
            kind: "dice_loaded".into(),
            actor: Some(h),
            target: other,
            item: t.player().id.clone(),
            place: place.clone(),
            amount: f64::from(c),
        });
    }
    world.write_message(engine::world::StoryEvent {
        kind: if winner == 0 { "dice_won" } else { "dice_lost" }.into(),
        actor: Some(h),
        target: other,
        item: t.player().id.clone(),
        place,
        amount: f64::from(t.stake),
    });
}

// --- Playing -------------------------------------------------------------------------------

/// What the player asks (from the panel or a key).
pub(crate) fn act(world: &mut World, what: &str) {
    if what == "leave" {
        leave(world);
        return;
    }
    let Some(mut t) = world.remove_resource::<DiceTable>() else {
        return;
    };
    let chits = hero(world)
        .and_then(|h| world.get::<Belongings>(h))
        .map_or(0, |b| b.chits);
    let mut changed = true;
    match what {
        "up" | "down" if t.game.is_none() => {
            let p = t.player().clone();
            let step = stake_step(&p);
            t.stake = if what == "up" {
                (t.stake + step).min(p.stakes[1])
            } else {
                t.stake.saturating_sub(step).max(p.stakes[0])
            };
        }
        "start" if t.game.is_none() => {
            if chits < u64::from(t.stake) {
                t.note = format!("You haven't {} chits to put down.", t.stake);
            } else {
                let p = t.player().clone();
                t.seed = t
                    .seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1);
                t.game = Some(Game::new(p.target, t.stake, t.seed, 0));
                let loads = hero(world).and_then(|h| world.get::<dice::DiceLoads>(h));
                t.loaded = dice::loaded_of(&p, loads);
                t.caught = false;
                t.note = format!("To {}. You throw first.", p.target);
                t.throws = 0;
                t.settled = false;
                gather(world, &mut t, 0.0);
            }
        }
        "again" if t.game.as_ref().is_some_and(|g| g.winner().is_some()) => {
            t.game = None;
            t.note.clear();
            let p = t.player().clone();
            t.stake = t
                .stake
                .min(u32::try_from(chits).unwrap_or(u32::MAX))
                .max(p.stakes[0]);
        }
        w if w.starts_with("who.") && t.game.is_none() => {
            if let Ok(i) = w[4..].parse::<usize>()
                && i < t.players.len()
            {
                t.who = i;
                let p = t.player().clone();
                t.stake = default_stake(&p, chits);
                t.said = p.line("greet", "").to_string();
            }
        }
        w if w.starts_with("pick.") && t.mine() => {
            let stage = t.game.as_ref().map(|g| (g.stage, g.roll.len()));
            if let (Ok(i), Some((Stage::Choose, n))) = (w[5..].parse::<usize>(), stage)
                && i < n
            {
                if let Some(at) = t.picked.iter().position(|&p| p == i) {
                    t.picked.remove(at);
                } else {
                    t.picked.push(i);
                }
            }
        }
        "throw" if t.mine() => player_throw(world, &mut t, false),
        "bank" if t.mine() => player_throw(world, &mut t, true),
        _ => changed = false,
    }
    world.insert_resource(t);
    if changed {
        redraw(world);
    }
}

/// The player throws on (or banks): setting aside the picked dice first when it is time to.
fn player_throw(world: &mut World, t: &mut DiceTable, bank: bool) {
    let Some(stage) = t.game.as_ref().map(|g| g.stage) else {
        return;
    };
    if stage == Stage::Choose {
        let mut picks = t.picked.clone();
        picks.sort_unstable();
        picks.dedup();
        let before = t.game.as_ref().map_or(0, |g| g.kept.len());
        let got = t.game.as_mut().map(|g| g.keep(&picks));
        match got {
            Some(Ok(s)) => {
                t.note = format!("Set aside {s}.");
                on_keep(world, t, &picks, before);
            }
            Some(Err(_)) => {
                t.note = if picks.is_empty() {
                    "Set aside at least one die that counts.".into()
                } else {
                    "Every die you set aside must count.".into()
                };
                return;
            }
            None => return,
        }
    }
    let Some(g) = t.game.as_mut() else { return };
    if bank {
        match g.bank() {
            Ok(got) => {
                t.note = format!("You bank {got}.");
                gather(world, t, 0.35);
                after_bank(t);
            }
            Err(e) => t.note = e,
        }
    } else if g.throw(None).is_ok() {
        on_throw(world, t);
        if t.game.as_ref().is_some_and(|g| g.stage == Stage::Bust) {
            t.wait = BUST_SHOWN;
        }
    }
}

/// After a bank: the game won, or the other's turn begins.
fn after_bank(t: &mut DiceTable) {
    t.wait = THINK + 0.4;
    t.their_bank = false;
}

/// What happens by itself (`Update`, real time): tumbles land, busts pass, the other plays,
/// a win is paid.
fn tick(world: &mut World) {
    let dt = world.resource::<Time>().real_delta_secs().min(0.1);
    let Some(mut t) = world.remove_resource::<DiceTable>() else {
        return;
    };
    for c in &mut t.cues {
        c.0 -= dt;
    }
    let board = t.board;
    t.cues.retain(|&(left, name)| {
        if left > 0.0 {
            return true;
        }
        world.write_message(engine::world::animation::AnimationTrigger {
            entity: board,
            name: name.into(),
        });
        false
    });
    let mut changed = false;
    if t.tumble > 0.0 {
        t.tumble -= dt;
        if t.tumble <= 0.0 {
            t.tumble = 0.0;
            changed = true;
            if let Some(g) = &t.game
                && g.stage == Stage::Bust
            {
                let lost = g.turn_points;
                t.note = if g.turn == 0 {
                    format!("Nothing counts. Your turn's {lost} is lost.")
                } else {
                    format!("Nothing counts for {}.", t.player().name)
                };
                if g.turn == 1 {
                    t.said = t.player().line("bust", "Bah.").to_string();
                }
            }
        }
    } else if let Some(stage) = t.game.as_ref().map(|g| (g.turn, g.stage)) {
        let nerve = t.player().nerve;
        match stage {
            (_, Stage::Won(w)) if !t.settled => {
                t.settled = true;
                changed = true;
                let name = t.player().name.clone();
                pay(world, &t, w);
                if w == 0 {
                    t.said = t.player().line("lose", "Well thrown.").to_string();
                    t.note = format!("You win {} chits.", t.stake);
                    tell(world, true, "Won at dice", &format!("+{} chits", t.stake));
                } else {
                    t.said = t.player().line("win", "Mine, I think.").to_string();
                    t.note = format!("{name} wins {} chits.", t.stake);
                    tell(world, false, "Lost at dice", &format!("−{} chits", t.stake));
                }
            }
            (_, Stage::Bust) => {
                t.wait -= dt;
                if t.wait <= 0.0 {
                    if let Some(g) = t.game.as_mut() {
                        g.pass();
                    }
                    gather(world, &mut t, 0.0);
                    t.wait = THINK + 0.4;
                    t.their_bank = false;
                    let mine = t.game.as_ref().is_some_and(|g| g.turn == 0);
                    t.note = if mine {
                        "Your turn.".into()
                    } else {
                        format!("{}'s turn.", t.player().name)
                    };
                    changed = true;
                }
            }
            (1, Stage::Throw) => {
                t.wait -= dt;
                if t.wait <= 0.0 {
                    changed = true;
                    let bank = t.their_bank && t.game.as_ref().is_some_and(Game::can_bank);
                    if bank {
                        let got = t.game.as_mut().and_then(|g| g.bank().ok()).unwrap_or(0);
                        t.said = t.player().line("bank", "That'll do.").to_string();
                        t.note = format!("{} banks {got}. Your turn.", t.player().name);
                        gather(world, &mut t, 0.3);
                        t.wait = THINK;
                    } else if t.game.as_mut().is_some_and(|g| g.throw(t.loaded).is_ok()) {
                        on_throw(world, &mut t);
                        watch_their_die(world, &mut t);
                        t.wait = THINK;
                        if t.game.as_ref().is_some_and(|g| g.stage == Stage::Bust) {
                            t.wait = BUST_SHOWN;
                        }
                    }
                }
            }
            (1, Stage::Choose) => {
                t.wait -= dt;
                if t.wait <= 0.0
                    && let Some((mut picks, bank)) =
                        t.game.as_ref().and_then(|g| dice::plan(g, nerve))
                {
                    changed = true;
                    picks.sort_unstable();
                    let before = t.game.as_ref().map_or(0, |g| g.kept.len());
                    if let Some(Ok(s)) = t.game.as_mut().map(|g| g.keep(&picks)) {
                        t.note = format!("{} sets aside {s}.", t.player().name);
                        on_keep(world, &mut t, &picks, before);
                        t.their_bank = bank;
                        let points = t.game.as_ref().map_or(0, |g| g.turn_points);
                        if !bank && points >= 500 {
                            t.said = t.player().line("bold", "Again.").to_string();
                        }
                    }
                    t.wait = THINK * 0.8;
                }
            }
            _ => {}
        }
    }
    world.insert_resource(t);
    if changed {
        redraw(world);
    }
}

/// E at a tray (`Update`).
fn use_board(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let presses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for m in presses {
        if m.actor != h || world.get::<DiceBoard>(m.target).is_none() {
            continue;
        }
        if crate::flow::menu_open(world) {
            continue;
        }
        if let Err(e) = open(world, m.target, None) {
            tell(world, false, "Dice", &capital(&e));
        }
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// The panel's buttons and keys (`Update`).
fn keys(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let events = if world.contains_resource::<Messages<UiEvent>>() {
        engine_ui::input::read_events(world, &mut seen)
    } else {
        Vec::new()
    };
    if !world.contains_resource::<DiceTable>() {
        return;
    }
    if world
        .get_resource::<Phase>()
        .is_some_and(|p| *p != Phase::Play)
    {
        leave(world);
        return;
    }
    let mut todo: Vec<String> = Vec::new();
    for ev in events {
        if let UiEvent::Action { action, .. } = ev
            && let Some(rest) = action.strip_prefix("dice.")
        {
            todo.push(rest.to_string());
        }
    }
    let setting = world.resource::<DiceTable>().game.is_none();
    let over = world
        .resource::<DiceTable>()
        .game
        .as_ref()
        .is_some_and(|g| g.winner().is_some());
    if let Some(k) = world.get_resource::<ButtonInput<KeyCode>>() {
        let digits = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
        ];
        for (i, d) in digits.into_iter().enumerate() {
            if k.just_pressed(d) {
                todo.push(format!("pick.{i}"));
            }
        }
        if setting {
            if k.just_pressed(KeyCode::ArrowLeft) || k.just_pressed(KeyCode::A) {
                todo.push("down".into());
            }
            if k.just_pressed(KeyCode::ArrowRight) || k.just_pressed(KeyCode::D) {
                todo.push("up".into());
            }
            if k.just_pressed(KeyCode::Enter) || k.just_pressed(KeyCode::Space) {
                todo.push("start".into());
            }
        } else if over {
            if k.just_pressed(KeyCode::Enter) || k.just_pressed(KeyCode::Space) {
                todo.push("again".into());
            }
        } else {
            if k.just_pressed(KeyCode::Space) {
                todo.push("throw".into());
            }
            if k.just_pressed(KeyCode::B) {
                todo.push("bank".into());
            }
        }
    }
    for t in todo {
        act(world, &t);
    }
    // Closed with Esc (only when no stake is on the table): up from the table.
    if world.get_resource::<DiceTable>().is_some_and(|t| t.shown)
        && screens::find_screen(world, DICE_SCREEN).is_none()
    {
        leave(world);
    }
}

/// The tour's throw: a game on at the open table (started if need be), thrown, landing
/// `faces`, with `picks` picked.
pub(crate) fn tour_throw(world: &mut World, faces: &[u8], picks: &[usize]) {
    if world
        .get_resource::<DiceTable>()
        .is_some_and(|t| t.game.is_none())
    {
        act(world, "start");
    }
    let Some(mut t) = world.remove_resource::<DiceTable>() else {
        return;
    };
    if let Some(g) = t.game.as_mut()
        && g.stage == Stage::Throw
        && g.throw(None).is_ok()
    {
        g.roll = faces.iter().copied().take(g.free()).collect();
        g.stage = if dice::scores_any(&g.roll) {
            Stage::Choose
        } else {
            Stage::Bust
        };
        on_throw(world, &mut t);
        t.picked = picks.to_vec();
        t.note.clear();
    }
    world.insert_resource(t);
    redraw(world);
}

/// The tour's win: whatever is on the tray, the player one bank from the target with a one to
/// set aside, set aside and banked.
pub(crate) fn tour_win(world: &mut World) {
    let Some(mut t) = world.remove_resource::<DiceTable>() else {
        return;
    };
    t.tumble = 0.0;
    let mut q = world.query::<&mut DieMove>();
    for mut m in q.iter_mut(world) {
        m.t = 1.0;
        m.delay = 0.0;
    }
    if let Some(g) = t.game.as_mut() {
        g.turn = 0;
        g.banked = [g.target.saturating_sub(150), g.target.saturating_sub(650)];
        g.turn_points = 100;
        g.kept.truncate(3);
        let n = g.free().min(3);
        g.roll = [1, 4, 6][..n].to_vec();
        g.stage = Stage::Choose;
    }
    t.picked = vec![0];
    world.insert_resource(t);
    act(world, "bank");
}

// --- The panel -----------------------------------------------------------------------------

/// A die drawn in the panel: its pips on bone, gold-edged when picked, dim when it can't count.
fn die_tile(face: u8, size: f32, picked: bool, dim: bool, action: Option<String>) -> El {
    let d = size * 0.19;
    let inner = size - size * 0.24 - 4.0;
    let ink = Color::hex(0x24180f);
    let lay = pips(face);
    let cell = move |k: usize| {
        let on = lay.contains(&k);
        El::new()
            .with_style(move |s| {
                let s = s.size(d, d).radius(Corners::all(d * 0.5));
                if on { s.background(ink) } else { s }
            })
            .pick_ignore()
    };
    let row = |r: usize| {
        El::new()
            .class("row")
            .with_style(move |s| s.width(inner).justify(Justify::SpaceBetween))
            .child(cell(r * 3))
            .child(cell(r * 3 + 1))
            .child(cell(r * 3 + 2))
            .pick_ignore()
    };
    let (bg, edge, w) = if picked {
        (Color::hex(0xfff3d6), Color::hex(0xe0b85a), 3.0)
    } else if dim {
        (Color::hex(0x9a927f), Color::hexa(0x00000060), 2.0)
    } else {
        (Color::hex(0xe9dfc6), Color::hexa(0x00000080), 2.0)
    };
    let mut tile = El::new()
        .class("col")
        .with_style(move |s| {
            s.size(size, size)
                .padding(size * 0.12)
                .radius(Corners::all(size * 0.16))
                .background(bg)
                .border(w, edge)
                .justify(Justify::SpaceBetween)
                .align_items(Align::Center)
        })
        .child(row(0))
        .child(row(1))
        .child(row(2));
    if let Some(a) = action {
        tile = tile.on_click(a);
    }
    tile
}

fn score_col(name: &str, points: u32, target: u32, turn: bool) -> El {
    let c = if turn {
        Colors::accent_light()
    } else {
        Colors::text_dim()
    };
    El::new()
        .class("col")
        .with_style(|s| s.gap(3.0).align_items(Align::Center).width(190.0))
        .child(line(name.to_string(), 15.0, c))
        .child(display(format!("{points}"), 34.0, Colors::text()))
        .child(meridian::meter(150.0, points as f32 / target.max(1) as f32))
}

fn rules() -> El {
    let mut col = El::new().class("col").with_style(|s| {
        s.gap(2.0)
            .align_items(Align::Center)
            .margin([8.0, 0.0, 0.0, 0.0])
    });
    for l in [
        "A one 100 · a five 50",
        "Three alike: the face × 100 (three ones 1000), doubled for each more",
        "One to five 500 · two to six 750 · one to six 1500",
        "Set aside dice that count, then throw the rest or bank.",
        "A throw where nothing counts loses the turn.",
    ] {
        col = col.child(small(l, 13.0, Colors::text_dim()));
    }
    col
}

fn content(world: &mut World) -> El {
    let t = world.resource::<DiceTable>().clone();
    let chits = hero(world)
        .and_then(|h| world.get::<Belongings>(h))
        .map_or(0, |b| b.chits);
    let p = t.player().clone();
    let mut panel = meridian::plate()
        .class("col")
        .with_style(|s| {
            s.width(480.0)
                .padding([20.0, 26.0])
                .gap(6.0)
                .align_items(Align::Center)
        })
        .child(display("Bones", 30.0, Colors::text()));
    match &t.game {
        None => {
            if t.players.len() > 1 {
                let mut row = El::new()
                    .class("row")
                    .with_style(|s| s.gap(8.0).wrap(true).justify(Justify::Center));
                for (i, q) in t.players.iter().enumerate() {
                    let b = if i == t.who {
                        El::button(q.name.clone(), format!("dice.who.{i}"))
                    } else {
                        El::new()
                            .class("button ghost")
                            .on_click(format!("dice.who.{i}"))
                            .child(El::text(q.name.clone()).pick_ignore())
                    };
                    row = row.child(b);
                }
                panel = panel.child(heading("Play against")).child(row);
            } else {
                panel = panel.child(line(p.name.clone(), 18.0, Colors::text()));
            }
            if !t.said.is_empty() {
                panel = panel.child(small(format!("“{}”", t.said), 16.0, Colors::text()));
            }
            panel = panel
                .child(small(
                    format!("First to {}", p.target),
                    14.0,
                    Colors::text_dim(),
                ))
                .child(heading("Stake"))
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(18.0).align_items(Align::Center))
                        .child(meridian::medallion("ui_minus", 40.0, "dice.down"))
                        .child(display(
                            format!("{}", t.stake),
                            46.0,
                            Colors::accent_light(),
                        ))
                        .child(meridian::medallion("ui_plus", 40.0, "dice.up")),
                )
                .child(small(
                    format!(
                        "{} to {} chits · you have {chits}",
                        p.stakes[0], p.stakes[1]
                    ),
                    14.0,
                    Colors::text_dim(),
                ));
            if !t.note.is_empty() {
                panel = panel.child(line(t.note.clone(), 15.0, Colors::bad()));
            }
            panel = panel
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(10.0).margin([12.0, 0.0, 0.0, 0.0]))
                        .child(El::button(format!("Play for {}", t.stake), "dice.start"))
                        .child(
                            El::new()
                                .class("button ghost")
                                .on_click("dice.leave")
                                .child(El::text("Leave").pick_ignore()),
                        ),
                )
                .child(rules())
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(18.0).margin([8.0, 0.0, 0.0, 0.0]))
                        .child(widgets::key_hint2(["Left", "Right"], ["", ""], "Stake"))
                        .child(widgets::key_hint("Enter", "A", "Play"))
                        .child(widgets::key_hint("Esc", "B", "Leave")),
                );
        }
        Some(g) => {
            let mine = g.turn == 0;
            panel = panel.child(
                El::new()
                    .class("row")
                    .with_style(|s| s.gap(12.0).justify(Justify::Center))
                    .child(score_col("You", g.banked[0], g.target, mine))
                    .child(score_col(&p.name, g.banked[1], g.target, !mine)),
            );
            let whose = match g.winner() {
                Some(0) => "You win".to_string(),
                Some(_) => format!("{} wins", p.name),
                None if mine => "Your turn".to_string(),
                None => format!("{}'s turn", p.name),
            };
            panel = panel.child(heading(&whose)).child(line(
                format!("This turn: {}", g.turn_points),
                18.0,
                Colors::text(),
            ));
            if !g.kept.is_empty() {
                let mut row = El::new()
                    .class("row")
                    .with_style(|s| s.gap(5.0).align_items(Align::Center));
                row = row.child(small("Set aside", 13.0, Colors::text_dim()));
                for &f in &g.kept {
                    row = row.child(die_tile(f, 26.0, false, false, None));
                }
                panel = panel.child(row);
            }
            let rolled = t.tumble <= 0.0 && matches!(g.stage, Stage::Choose | Stage::Bust);
            if rolled && !g.roll.is_empty() {
                let choose = mine && g.stage == Stage::Choose;
                let mut row = El::new()
                    .class("row")
                    .with_style(|s| s.gap(9.0).margin([6.0, 0.0, 2.0, 0.0]));
                for (i, &f) in g.roll.iter().enumerate() {
                    let counts = dice::score(&[f]).is_some_and(|s| s > 0)
                        || g.roll.iter().filter(|&&o| o == f).count() >= 3;
                    row = row.child(die_tile(
                        f,
                        54.0,
                        t.picked.contains(&i),
                        g.stage == Stage::Bust || !counts,
                        choose.then(|| format!("dice.pick.{i}")),
                    ));
                }
                panel = panel.child(row);
            } else if t.tumble > 0.0 {
                panel = panel.child(line("…", 30.0, Colors::text_dim()));
            }
            if mine && g.stage == Stage::Choose && t.tumble <= 0.0 {
                let (text, c) = match t.picked_score() {
                    Some(s) => (format!("Set aside {s}"), Colors::good()),
                    None if t.picked.is_empty() => {
                        ("Pick the dice to set aside".to_string(), Colors::text_dim())
                    }
                    None => ("Not every one of those counts".to_string(), Colors::bad()),
                };
                panel = panel.child(line(text, 16.0, c));
            }
            if !t.note.is_empty() {
                panel = panel.child(line(t.note.clone(), 15.0, Colors::text_dim()));
            }
            if t.caught {
                panel = panel.child(line(
                    format!("{}'s first die keeps landing a one.", p.name),
                    15.0,
                    Colors::bad(),
                ));
            }
            if !t.said.is_empty() {
                panel = panel.child(El::new().with_style(|s| s.max_width(420.0)).child(small(
                    format!("{}: “{}”", p.name, t.said),
                    16.0,
                    Colors::text(),
                )));
            }
            let mut buttons = El::new()
                .class("row")
                .with_style(|s| s.gap(10.0).margin([12.0, 0.0, 0.0, 0.0]).wrap(true));
            if g.winner().is_some() {
                buttons = buttons.child(El::button("Again", "dice.again"));
            } else if mine && t.tumble <= 0.0 {
                match g.stage {
                    Stage::Throw => {
                        buttons =
                            buttons.child(El::button(format!("Throw {}", g.free()), "dice.throw"));
                        if g.can_bank() {
                            buttons = buttons
                                .child(El::button(format!("Bank {}", g.turn_points), "dice.bank"));
                        }
                    }
                    Stage::Choose => {
                        let s = t.picked_score().unwrap_or(0);
                        let left = g.free() - t.picked.len();
                        let left = if left == 0 { dice::DICE } else { left };
                        buttons = buttons
                            .child(El::button(format!("Set aside, throw {left}"), "dice.throw"));
                        buttons = buttons.child(El::button(
                            format!("Set aside, bank {}", g.turn_points + s),
                            "dice.bank",
                        ));
                    }
                    _ => {}
                }
            }
            let quit = if t.playing() {
                format!("Forfeit {}", t.stake)
            } else {
                "Leave".to_string()
            };
            buttons = buttons.child(
                El::new()
                    .class("button ghost")
                    .on_click("dice.leave")
                    .child(El::text(quit).pick_ignore()),
            );
            panel = panel.child(buttons).child(
                El::new()
                    .class("row")
                    .with_style(|s| s.gap(16.0).margin([8.0, 0.0, 0.0, 0.0]))
                    .child(widgets::key_hint("1–6", "", "Pick"))
                    .child(widgets::key_hint("Space", "A", "Throw"))
                    .child(widgets::key_hint("B", "X", "Bank")),
            );
        }
    }
    El::new()
        .class("row")
        .with_style(|s| {
            s.fill_parent()
                .justify(Justify::End)
                .align_items(Align::Center)
                .padding([0.0, 64.0, 0.0, 0.0])
                .pick(Pick::Ignore)
        })
        .child(panel)
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    if !world.contains_resource::<DiceTable>() {
        return Err("not at the dice".into());
    }
    let c = content(world);
    let playing = world.resource::<DiceTable>().playing();
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: DICE_SCREEN.into(),
            modal: true,
            layer: 24,
            closable: !playing,
            ..Default::default()
        },
        &El::new().class("screen").child(c),
    )?;
    sp.root.ok_or_else(|| "the dice panel is empty".into())
}

pub fn register(app: &mut App) {
    if let Some(mut r) = app.world.get_resource_mut::<ScreenRegistry>() {
        r.add(
            DICE_SCREEN,
            "Bones at an inn's dice tray: who plays here and the stake, then the game (the scores, \
         the throw's dice to pick, throw on or bank; engine_rpg::dice).",
            "{}",
            build_screen,
        );
    }
    app.add_systems(Update, (use_board, keys, tick, animate, shake_cups).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::animation::AnimationTrigger;

    /// The tray's sounds heard so far, in order.
    #[derive(Resource, Default)]
    struct Heard(Vec<String>);

    fn hear(mut heard: ResMut<Heard>, mut said: MessageReader<AnimationTrigger>) {
        heard.0.extend(
            said.read()
                .filter(|t| t.name.starts_with("dice_"))
                .map(|t| t.name.clone()),
        );
    }

    fn app() -> (App, Entity, Entity) {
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
                records: Some(RpgRecords::base()),
            },
        ));
        register(&mut app);
        app.init_resource::<Heard>();
        app.add_systems(Update, hear);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, 2.0)),
            ))
            .id();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand",
                   "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        let mut queue = bevy_ecs::world::CommandQueue::default();
        let board = {
            let mut c = Commands::new(&mut queue, &app.world);
            let mut b = Builder::at(&mut c, DVec3::new(0.0, 0.0, 0.0));
            board(&mut b, "tavern.common", [0.0, 0.76, 0.0], 0.0, 1.1, 0.76)
        };
        queue.apply(&mut app.world);
        app.update();
        app.world.get_mut::<Belongings>(h).unwrap().chits = 500;
        (app, h, board)
    }

    #[test]
    fn every_face_shows_up_where_it_is_turned() {
        for face in 1..=6u8 {
            for yaw in [0.0, 1.3, 4.0] {
                assert_eq!(face_of(face_up(face, yaw)), face);
            }
            assert_eq!(face_dir(face) + face_dir(7 - face), Vec3::ZERO, "opposites");
            assert_eq!(pips(face).len(), face as usize);
        }
        let s = scatter(6, 9);
        for (i, a) in s.iter().enumerate() {
            assert!((-0.17..0.11).contains(&a[0]) && (-0.11..0.08).contains(&a[1]));
            for b in &s[i + 1..] {
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) >= SIZE * 1.85);
            }
        }
    }

    /// At the tray: Harl plays for a stake; a throw lands faces up as the game rolled them, the
    /// picked ones go aside, a bank passes the turn, and a win pays the stake.
    #[test]
    fn a_game_at_the_tray_throws_sets_aside_banks_and_pays() {
        let (mut app, h, board) = app();
        open(&mut app.world, board, Some("harl")).unwrap();
        let t = app.world.resource::<DiceTable>().clone();
        assert_eq!((t.player().id.as_str(), t.dice.len()), ("harl", 6));
        assert!(t.stake >= 20 && t.stake <= 150);
        let _ = content(&mut app.world);
        act(&mut app.world, "up");
        let stake = app.world.resource::<DiceTable>().stake;
        assert_eq!(stake, t.stake + stake_step(t.player()));
        act(&mut app.world, "start");
        assert!(app.world.resource::<DiceTable>().game.is_some());
        app.update_n(40);
        // A throw the test chooses: three ones, a five and two that don't count.
        {
            let mut t = app.world.remove_resource::<DiceTable>().unwrap();
            let g = t.game.as_mut().unwrap();
            g.throw(None).unwrap();
            g.roll = vec![1, 5, 1, 3, 1, 6];
            g.stage = Stage::Choose;
            on_throw(&mut app.world, &mut t);
            // From the cup: it rattles first (once the gathered dice are in), then tips them.
            assert!(t.tumble > TUMBLE + SHAKE, "{}", t.tumble);
            app.world.insert_resource(t);
        }
        app.update_n(10);
        let cup = app
            .world
            .query::<(&DiceCup, &Transform)>()
            .iter(&app.world)
            .find(|(c, _)| c.board == board)
            .map(|(c, t)| (c.at, t.rotation))
            .unwrap();
        assert!(cup.0.is_some(), "the cup is shaking");
        app.update_n(90);
        let faces = |app: &mut App| -> Vec<(Slot, u8)> {
            let t = app.world.resource::<DiceTable>().clone();
            t.dice
                .iter()
                .zip(&t.slots)
                .map(|(e, s)| {
                    let r = app.world.get::<Transform>(*e).unwrap().rotation;
                    let tray = app.world.get::<Transform>(t.board).unwrap().rotation;
                    (*s, face_of(tray.inverse() * r))
                })
                .collect()
        };
        let landed = faces(&mut app);
        let roll = [1, 5, 1, 3, 1, 6];
        for (s, f) in &landed {
            let Slot::Roll(i) = s else {
                panic!("all thrown: {landed:?}")
            };
            assert_eq!(*f, roll[*i], "{landed:?}");
        }
        assert!(
            app.world
                .query::<&DieMove>()
                .iter(&app.world)
                .next()
                .is_none()
        );
        let _ = content(&mut app.world);
        // Pick the ones (keys 1, 3, 5) and throw the other three.
        for k in ["pick.0", "pick.2", "pick.4"] {
            act(&mut app.world, k);
        }
        assert_eq!(app.world.resource::<DiceTable>().picked_score(), Some(1000));
        act(&mut app.world, "throw");
        app.update_n(70);
        let heard = app.world.resource::<Heard>().0.clone();
        let at = |n: &str| heard.iter().position(|h| h == n).unwrap_or(usize::MAX);
        assert!(
            at("dice_gather") < at("dice_shake")
                && at("dice_shake") < at("dice_throw")
                && at("dice_throw") < at("dice_land")
                && at("dice_land") < at("dice_keep"),
            "{heard:?}"
        );
        // Thrown again from the felt: no rattle, but a throw and a landing.
        assert_eq!(
            heard.iter().filter(|h| *h == "dice_shake").count(),
            1,
            "{heard:?}"
        );
        assert_eq!(
            heard.iter().filter(|h| *h == "dice_land").count(),
            2,
            "{heard:?}"
        );
        let rest = app
            .world
            .query::<(&DiceCup, &Transform)>()
            .iter(&app.world)
            .map(|(c, t)| (c.at, t.rotation))
            .next()
            .unwrap();
        assert!(
            rest.0.is_none() && rest.1 == Quat::IDENTITY,
            "the cup back upright"
        );
        let t = app.world.resource::<DiceTable>().clone();
        let g = t.game.clone().unwrap();
        assert_eq!(g.kept, vec![1, 1, 1]);
        let kept = faces(&mut app)
            .into_iter()
            .filter(|(s, _)| matches!(s, Slot::Kept(_)))
            .map(|x| x.1)
            .collect::<Vec<_>>();
        assert_eq!(kept, vec![1, 1, 1]);
        // The rest thrown again: busted or choosing, three dice on the felt.
        assert_eq!(g.roll.len(), 3);
        assert!(matches!(g.stage, Stage::Choose | Stage::Bust));
        // A win at the next bank pays the stake.
        let before = app.world.get::<Belongings>(h).unwrap().chits;
        {
            let mut t = app.world.resource_mut::<DiceTable>();
            let g = t.game.as_mut().unwrap();
            g.banked[0] = g.target - 100;
            g.roll = vec![1, 2, 3];
            g.stage = Stage::Choose;
        }
        act(&mut app.world, "pick.0");
        act(&mut app.world, "bank");
        app.update();
        let t = app.world.resource::<DiceTable>().clone();
        assert_eq!(t.game.as_ref().unwrap().winner(), Some(0));
        assert!(t.settled);
        assert_eq!(
            app.world.get::<Belongings>(h).unwrap().chits,
            before + u64::from(stake)
        );
        let m = app.world.resource::<Messages<engine::world::StoryEvent>>();
        let mut cursor = m.get_cursor();
        let won: Vec<_> = cursor.read(m).filter(|e| e.kind == "dice_won").collect();
        assert_eq!(won.len(), 1);
        assert_eq!(
            (won[0].item.as_str(), won[0].place.as_str(), won[0].amount),
            ("harl", "tavern.common", f64::from(stake))
        );
        app.update_n(30);
        let _ = content(&mut app.world);
        // Up from the table: the player's camera back.
        leave(&mut app.world);
        assert!(!app.world.contains_resource::<DiceTable>());
        assert!(
            app.world
                .query::<&DiceCamera>()
                .iter(&app.world)
                .next()
                .is_none()
        );
    }

    /// The other plays a whole turn by themselves: throws, sets aside, banks or busts, and the
    /// turn comes back.
    #[test]
    fn the_other_plays_their_turn_and_hands_it_back() {
        let (mut app, _, board) = app();
        open(&mut app.world, board, Some("harl")).unwrap();
        act(&mut app.world, "start");
        {
            let mut t = app.world.resource_mut::<DiceTable>();
            let g = t.game.as_mut().unwrap();
            g.turn = 1;
            t.wait = 0.1;
        }
        let mut back = false;
        for _ in 0..2400 {
            app.update();
            let t = app.world.resource::<DiceTable>();
            if t.game.as_ref().is_some_and(|g| g.turn == 0) {
                back = true;
                break;
            }
        }
        assert!(back, "the turn comes back");
        let t = app.world.resource::<DiceTable>().clone();
        assert!(t.throws >= 1 && !t.note.is_empty());
    }

    /// A story loads Harl's die: his first die lands a one every throw, a sharp eye catches it,
    /// and the story hears it was loaded before it hears who won.
    #[test]
    fn a_loaded_die_lands_ones_is_caught_and_the_story_hears_of_it() {
        let (mut app, h, board) = app();
        let r = engine::core::registry::call_api(
            &mut app.world,
            "rpg.dice_load",
            serde_json::json!({"id": "harl", "loaded": 1.0}),
        )
        .unwrap();
        assert_eq!(r["loaded"], 1.0, "{r}");
        app.world
            .get_mut::<engine_rpg::Attributes>(h)
            .unwrap()
            .perception = 10;
        open(&mut app.world, board, Some("harl")).unwrap();
        act(&mut app.world, "start");
        assert_eq!(app.world.resource::<DiceTable>().loaded, Some(1.0));
        let mut theirs = 0;
        for _ in 0..40 {
            {
                let mut t = app.world.resource_mut::<DiceTable>();
                let g = t.game.as_mut().unwrap();
                g.turn = 1;
                g.stage = Stage::Throw;
                g.banked = [0, 0];
                t.wait = 0.05;
            }
            for _ in 0..600 {
                app.update();
                let t = app.world.resource::<DiceTable>();
                let g = t.game.as_ref().unwrap();
                if g.turn == 1 && g.stage == Stage::Choose && t.tumble > 0.0 {
                    theirs += 1;
                    assert_eq!(g.roll[0], 1, "his loaded die");
                }
                if g.turn == 0 || t.caught {
                    break;
                }
            }
            if app.world.resource::<DiceTable>().caught {
                break;
            }
        }
        assert!(theirs >= 1);
        assert!(
            app.world.resource::<DiceTable>().caught,
            "a sharp eye sees it"
        );
        let noticed = {
            let m = app.world.resource::<Messages<engine::world::StoryEvent>>();
            m.get_cursor()
                .read(m)
                .any(|e| e.kind == "dice_noticed" && e.item == "harl")
        };
        assert!(noticed, "the story hears the player caught it");
        let _ = content(&mut app.world);
        {
            let mut t = app.world.resource_mut::<DiceTable>();
            let g = t.game.as_mut().unwrap();
            g.turn = 0;
            g.banked[0] = g.target - 100;
            g.roll = vec![1, 2, 3];
            g.stage = Stage::Choose;
            t.tumble = 0.0;
        }
        act(&mut app.world, "pick.0");
        act(&mut app.world, "bank");
        app.update();
        let m = app.world.resource::<Messages<engine::world::StoryEvent>>();
        let mut cursor = m.get_cursor();
        let kinds: Vec<_> = cursor
            .read(m)
            .filter(|e| e.kind.starts_with("dice_") && e.item == "harl")
            .map(|e| e.kind.clone())
            .collect();
        let at = kinds.iter().position(|k| k == "dice_loaded").unwrap();
        assert_eq!(kinds.get(at + 1).map(String::as_str), Some("dice_won"));
    }
}
