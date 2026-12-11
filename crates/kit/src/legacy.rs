//! The first kit's pieces (the editor's rounds 48-53), made of the engine's shapes. Pieces
//! without a detailed builder in `pieces` still come from here; the furniture, the square's
//! pieces and the yard's are among them.

#![allow(clippy::excessive_precision)]

use engine_core::math::{Quat, Vec3};
use engine_render::Shape;

use crate::build::Builder;
use crate::mats::Mat;
use crate::{CELL, KitPiece, LEVEL};

/// The first kit only knew timber and stone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    Timber,
    Stone,
}

/// Build `piece` from the first kit's shapes.
pub(crate) fn build(piece: &KitPiece, b: &mut Builder) {
    let style = match piece.style {
        crate::Style::Stone | crate::Style::Castle => Style::Stone,
        _ => Style::Timber,
    };
    let list = match piece.piece.as_str() {
        "roof" if piece.size[0] > 0.0 => {
            let s = piece.size();
            span_roof(s.x, s.z, style)
        }
        "chimney" if piece.size[1] > 0.0 => chimney(piece.size[1]),
        key => parts(key, style, piece.level),
    };
    for part in list {
        b.add(part.mat, &part.shape.mesh(), part.at, part.rot);
        if part.solid
            && let Shape::RoundedCuboid { size, .. } | Shape::Cuboid { size } = part.shape
        {
            b.solid(part.mat, Vec3::from(size), part.at, part.rot);
        }
    }
}

// --------------------------------------------------------------------------------- parts

/// One mesh of a piece, in the piece's frame.
#[derive(Debug, Clone)]
pub(crate) struct Part {
    #[allow(dead_code)]
    pub name: &'static str,
    pub shape: Shape,
    pub mat: Mat,
    pub at: Vec3,
    pub rot: Quat,
    /// Gets a fixed box collider (walls, floors, roofs; not doors, cloth or crops).
    pub solid: bool,
}

fn rounded(size: [f32; 3]) -> Shape {
    let least = size[0].min(size[1]).min(size[2]);
    Shape::RoundedCuboid {
        size,
        radius: (least * 0.18).min(0.025),
        segments: 2,
    }
}

/// A box part.
fn bx(name: &'static str, size: [f32; 3], at: [f32; 3], mat: Mat) -> Part {
    Part {
        name,
        shape: rounded(size),
        mat,
        at: Vec3::from(at),
        rot: Quat::IDENTITY,
        solid: false,
    }
}

/// A solid box part.
fn wall(name: &'static str, size: [f32; 3], at: [f32; 3], mat: Mat) -> Part {
    Part {
        solid: true,
        ..bx(name, size, at, mat)
    }
}

/// A round part standing up (cylinder of `radius` and `height`, its middle at `at`).
fn post(name: &'static str, radius: f32, height: f32, at: [f32; 3], mat: Mat) -> Part {
    Part {
        name,
        shape: Shape::Cylinder {
            radius,
            height,
            segments: 0,
        },
        mat,
        at: Vec3::from(at),
        rot: Quat::IDENTITY,
        solid: false,
    }
}

impl Part {
    fn turned(mut self, rot: Quat) -> Self {
        self.rot = rot;
        self
    }

    fn solid(mut self) -> Self {
        self.solid = true;
        self
    }
}

/// A beam from `a` to `b` (in the piece's XY plane at depth `z`), `w` × `d` thick.
fn brace(name: &'static str, a: [f32; 2], b: [f32; 2], w: f32, d: f32, z: f32, mat: Mat) -> Part {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt();
    bx(
        name,
        [len, w, d],
        [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, z],
        mat,
    )
    .turned(Quat::from_rotation_z(dy.atan2(dx)))
}

/// A steady 0..1 number for `i`, so stones and reeds differ but stay the same on every build.
fn hash01(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.0
}

const H: f32 = LEVEL;
const C: f32 = CELL;
/// Plaster infill thickness; beams stand proud of it.
const INFILL: f32 = 0.18;
const BEAM: f32 = 0.24;
const STONE: f32 = 0.46;
/// Doorway width and height.
const DOOR_W: f32 = 1.2;
const DOOR_H: f32 = 2.2;
/// Window: sill height, top and width.
const SILL: f32 = 1.0;
const WIN_TOP: f32 = 2.2;
const WIN_W: f32 = 1.2;
/// Roof plate thickness, eave overhang.
const ROOF_T: f32 = 0.2;
const EAVE: f32 = 0.45;

/// A wall's beams (sill, top plate) for the timber style, leaving `gap` open at the middle of
/// the sill.
fn timber_frame(parts: &mut Vec<Part>, gap: f32) {
    if gap > 0.0 {
        let side = (C - gap) * 0.5;
        for s in [-1.0, 1.0] {
            parts.push(bx(
                "Sill beam",
                [side, 0.22, BEAM],
                [s * (gap + side) * 0.5, 0.11, 0.0],
                Mat::Beam,
            ));
        }
    } else {
        parts.push(bx(
            "Sill beam",
            [C, 0.22, BEAM],
            [0.0, 0.11, 0.0],
            Mat::Beam,
        ));
    }
    parts.push(bx(
        "Top plate",
        [C, 0.22, BEAM],
        [0.0, H - 0.11, 0.0],
        Mat::Beam,
    ));
}

/// The wall with an opening `w` wide from `low` to `high` (no opening: `w` 0).
fn opening_wall(parts: &mut Vec<Part>, style: Style, w: f32, low: f32, high: f32) {
    let (mat, t) = match style {
        Style::Timber => (Mat::Plaster, INFILL),
        Style::Stone => (Mat::Stone, STONE),
    };
    if w <= 0.0 {
        parts.push(wall("Infill", [C, H, t], [0.0, H * 0.5, 0.0], mat));
        return;
    }
    let side = (C - w) * 0.5;
    for s in [-1.0, 1.0] {
        parts.push(wall(
            "Infill",
            [side, H, t],
            [s * (w + side) * 0.5, H * 0.5, 0.0],
            mat,
        ));
    }
    if low > 0.0 {
        parts.push(wall("Infill", [w, low, t], [0.0, low * 0.5, 0.0], mat));
    }
    parts.push(wall(
        "Infill",
        [w, H - high, t],
        [0.0, (H + high) * 0.5, 0.0],
        mat,
    ));
}

/// The parts of `key` in `style` at storey `level`.
pub(crate) fn parts(key: &str, style: Style, level: i32) -> Vec<Part> {
    let mut p = Vec::new();
    let timber = style == Style::Timber;
    match key {
        "floor" => {
            p.push(wall("Boards", [C, 0.12, C], [0.0, 0.06, 0.0], Mat::Planks));
            if level == 0 {
                p.push(wall(
                    "Footing",
                    [C + 0.2, 0.5, C + 0.2],
                    [0.0, -0.19, 0.0],
                    if timber { Mat::Footing } else { Mat::Stone },
                ));
            }
        }
        "wall" => {
            opening_wall(&mut p, style, 0.0, 0.0, 0.0);
            if timber {
                timber_frame(&mut p, 0.0);
                p.push(bx(
                    "Stud",
                    [0.2, H - 0.44, BEAM],
                    [0.0, H * 0.5, 0.0],
                    Mat::Beam,
                ));
                for s in [-1.0f32, 1.0] {
                    p.push(brace(
                        "Brace",
                        [s * 0.75, 0.22],
                        [s * 1.9, 1.75],
                        0.16,
                        BEAM - 0.01,
                        0.0,
                        Mat::Beam,
                    ));
                }
            } else {
                p.push(bx(
                    "Plinth",
                    [C, 0.35, STONE + 0.1],
                    [0.0, 0.175, 0.0],
                    Mat::Footing,
                ));
            }
        }
        "door" => {
            opening_wall(&mut p, style, DOOR_W, 0.0, DOOR_H);
            if timber {
                timber_frame(&mut p, DOOR_W);
            }
            let depth = if timber { BEAM + 0.02 } else { STONE + 0.04 };
            for s in [-1.0, 1.0] {
                p.push(bx(
                    "Door post",
                    [0.16, DOOR_H, depth],
                    [s * (DOOR_W * 0.5 + 0.02), DOOR_H * 0.5, 0.0],
                    Mat::Beam,
                ));
            }
            p.push(bx(
                "Lintel",
                [DOOR_W + 0.4, 0.2, depth],
                [0.0, DOOR_H + 0.08, 0.0],
                Mat::Beam,
            ));
            p.push(bx(
                "Door",
                [DOOR_W - 0.06, DOOR_H - 0.04, 0.07],
                [0.0, DOOR_H * 0.5, -depth * 0.5 + 0.05],
                Mat::Boards,
            ));
            for y in [0.45, DOOR_H - 0.45] {
                p.push(bx(
                    "Hinge strap",
                    [0.8, 0.07, 0.02],
                    [-0.18, y, -depth * 0.5 + 0.095],
                    Mat::Iron,
                ));
            }
            p.push(
                post(
                    "Ring",
                    0.05,
                    0.03,
                    [0.38, 1.05, -depth * 0.5 + 0.1],
                    Mat::Iron,
                )
                .turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            );
            p.push(bx(
                "Step",
                [DOOR_W + 0.3, 0.12, 0.5],
                [0.0, 0.06, depth * 0.5 + 0.25],
                Mat::Footing,
            ));
        }
        "window" => {
            opening_wall(&mut p, style, WIN_W, SILL, WIN_TOP);
            if timber {
                timber_frame(&mut p, 0.0);
            }
            let depth = if timber { BEAM + 0.02 } else { STONE + 0.04 };
            p.push(bx(
                "Window sill",
                [WIN_W + 0.3, 0.08, depth + 0.1],
                [0.0, SILL, 0.05],
                Mat::Beam,
            ));
            p.push(bx(
                "Window head",
                [WIN_W + 0.24, 0.16, depth],
                [0.0, WIN_TOP + 0.04, 0.0],
                Mat::Beam,
            ));
            for s in [-1.0, 1.0] {
                p.push(bx(
                    "Window post",
                    [0.12, WIN_TOP - SILL, depth],
                    [s * (WIN_W * 0.5 + 0.02), (SILL + WIN_TOP) * 0.5, 0.0],
                    Mat::Beam,
                ));
                // Open shutters, folded back against the wall outside.
                p.push(bx(
                    "Shutter",
                    [WIN_W * 0.5, WIN_TOP - SILL - 0.04, 0.045],
                    [
                        s * (WIN_W * 0.75 + 0.12),
                        (SILL + WIN_TOP) * 0.5,
                        depth * 0.5 + 0.03,
                    ],
                    Mat::Shutter,
                ));
            }
            p.push(bx(
                "Glass",
                [WIN_W, WIN_TOP - SILL, 0.02],
                [0.0, (SILL + WIN_TOP) * 0.5, -0.02],
                Mat::Glass,
            ));
            p.push(bx(
                "Mullion",
                [0.05, WIN_TOP - SILL, 0.06],
                [0.0, (SILL + WIN_TOP) * 0.5, 0.0],
                Mat::Beam,
            ));
            p.push(bx(
                "Transom",
                [WIN_W, 0.05, 0.06],
                [0.0, (SILL + WIN_TOP) * 0.5 + 0.12, 0.0],
                Mat::Beam,
            ));
        }
        "corner" => {
            if timber {
                p.push(wall(
                    "Corner post",
                    [0.28, H, 0.28],
                    [0.0, H * 0.5, 0.0],
                    Mat::Beam,
                ));
            } else {
                // Quoins: long and short stones turn about, like a real corner.
                for i in 0..6 {
                    let y = 0.25 + i as f32 * 0.5;
                    let size = if i % 2 == 0 {
                        [0.78, 0.48, 0.56]
                    } else {
                        [0.56, 0.48, 0.78]
                    };
                    p.push(wall("Quoin", size, [0.0, y, 0.0], Mat::Footing));
                }
            }
        }
        "roof" => {
            // Two 45° plates from the eaves (overhanging the walls) to the ridge.
            let half = C * 0.5;
            let run = half + EAVE;
            let len = run * std::f32::consts::SQRT_2 + 0.12;
            for s in [-1.0f32, 1.0] {
                let (mz, my) = (s * run * 0.5, half - run * 0.5);
                let n = Vec3::new(0.0, 1.0, s).normalize() * (ROOF_T * 0.5);
                p.push(
                    bx(
                        "Roof",
                        [C, ROOF_T, len],
                        [0.0 + n.x, my + n.y + 0.03, mz + n.z],
                        Mat::Roof,
                    )
                    .turned(Quat::from_rotation_x(s * std::f32::consts::FRAC_PI_4))
                    .solid(),
                );
                // Fascia board along the eave.
                p.push(bx(
                    "Fascia",
                    [C, 0.22, 0.05],
                    [0.0, -EAVE + 0.05, s * (run + 0.06)],
                    Mat::Beam,
                ));
            }
            p.push(
                bx("Ridge", [C, 0.22, 0.22], [0.0, half + 0.22, 0.0], Mat::Beam)
                    .turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_4)),
            );
        }
        "gable" => {
            let half = C * 0.5;
            if timber {
                p.push(bx("Tie beam", [C, 0.22, BEAM], [0.0, 0.11, 0.0], Mat::Beam));
                // Vertical boards, each reaching into the roof plate above it.
                let w = 0.25;
                let n = (C / w) as i32;
                for i in 0..n {
                    let x = -half + w * (i as f32 + 0.5);
                    let h = half - x.abs() + w * 0.5;
                    p.push(wall(
                        "Board",
                        [w - 0.012, h, 0.05],
                        [x, h * 0.5, 0.0],
                        if i % 3 == 1 { Mat::Beam } else { Mat::Boards },
                    ));
                }
            } else {
                // Crow steps: courses narrowing upward, rising above the roof.
                for k in 0..4 {
                    let w = C - k as f32;
                    let top = 0.5 * k as f32 + 0.9;
                    p.push(wall(
                        "Course",
                        [w, top, STONE + 0.012 * k as f32],
                        [0.0, top * 0.5, 0.0],
                        Mat::Stone,
                    ));
                    p.push(bx(
                        "Step cap",
                        [0.62, 0.1, STONE + 0.1],
                        [half - 0.5 * k as f32 - 0.25, top + 0.05, 0.0],
                        Mat::Footing,
                    ));
                    p.push(bx(
                        "Step cap",
                        [0.62, 0.1, STONE + 0.1],
                        [-(half - 0.5 * k as f32 - 0.25), top + 0.05, 0.0],
                        Mat::Footing,
                    ));
                }
            }
        }
        "chimney" => p.extend(chimney(6.4)),
        "stairs" => {
            let steps = 12;
            let rise = H / steps as f32;
            let run = 0.3;
            for i in 0..steps {
                let h = rise * (i + 1) as f32;
                p.push(wall(
                    "Step",
                    [run, h, 1.0],
                    [-1.8 + run * (i as f32 + 0.5), h * 0.5, -1.4],
                    Mat::Planks,
                ));
            }
        }
        "bed" => {
            for (x, z) in [(-0.48, -0.98), (0.48, -0.98), (-0.48, 0.98), (0.48, 0.98)] {
                let h = if z < 0.0 { 1.0 } else { 0.6 };
                p.push(bx("Bed post", [0.08, h, 0.08], [x, h * 0.5, z], Mat::Beam));
            }
            p.push(bx(
                "Headboard",
                [0.9, 0.45, 0.05],
                [0.0, 0.7, -0.98],
                Mat::Planks,
            ));
            for x in [-0.48, 0.48] {
                p.push(bx("Bed rail", [0.06, 0.18, 1.9], [x, 0.3, 0.0], Mat::Beam));
            }
            p.push(bx(
                "Mattress",
                [0.9, 0.18, 1.9],
                [0.0, 0.44, 0.0],
                Mat::Linen,
            ));
            p.push(bx(
                "Pillow",
                [0.6, 0.12, 0.34],
                [0.0, 0.58, -0.72],
                Mat::Linen,
            ));
            p.push(bx(
                "Blanket",
                [0.96, 0.06, 1.2],
                [0.0, 0.55, 0.32],
                Mat::Wool,
            ));
        }
        "chair" => {
            p.push(bx(
                "Seat",
                [0.46, 0.05, 0.46],
                [0.0, 0.45, 0.0],
                Mat::Planks,
            ));
            for (x, z) in [(-0.2, -0.2), (0.2, -0.2), (-0.2, 0.2), (0.2, 0.2)] {
                let h = if z < 0.0 { 0.95 } else { 0.45 };
                p.push(bx("Leg", [0.05, h, 0.05], [x, h * 0.5, z], Mat::Beam));
            }
            p.push(bx(
                "Back",
                [0.42, 0.3, 0.04],
                [0.0, 0.78, -0.2],
                Mat::Planks,
            ));
        }
        "bench" => {
            p.push(bx("Seat", [1.6, 0.06, 0.36], [0.0, 0.45, 0.0], Mat::Planks));
            for x in [-0.65, 0.65] {
                p.push(bx("Leg", [0.06, 0.42, 0.32], [x, 0.21, 0.0], Mat::Beam));
            }
        }
        "table" => {
            p.push(bx("Top", [1.6, 0.06, 0.9], [0.0, 0.76, 0.0], Mat::Planks));
            for (x, z) in [(-0.7, -0.36), (0.7, -0.36), (-0.7, 0.36), (0.7, 0.36)] {
                p.push(bx("Leg", [0.08, 0.73, 0.08], [x, 0.365, z], Mat::Beam));
            }
            p.push(post("Bowl", 0.14, 0.07, [0.2, 0.825, 0.05], Mat::Planks));
            p.push(post("Jug", 0.06, 0.2, [-0.3, 0.89, -0.1], Mat::Footing));
        }
        "hearth" => {
            p.push(wall(
                "Hearthstone",
                [1.8, 0.3, 1.1],
                [0.0, 0.15, 0.0],
                Mat::Footing,
            ));
            p.push(wall(
                "Fireback",
                [1.8, 1.5, 0.3],
                [0.0, 1.05, -0.4],
                Mat::Stone,
            ));
            for x in [-0.78, 0.78] {
                p.push(wall("Cheek", [0.24, 0.8, 0.7], [x, 0.7, -0.1], Mat::Stone));
            }
            p.push(bx(
                "Embers",
                [0.7, 0.05, 0.45],
                [0.0, 0.325, -0.05],
                Mat::Ember,
            ));
            for (z, turn) in [(-0.12f32, 0.25f32), (0.02, -0.2)] {
                p.push(post("Log", 0.07, 0.75, [0.0, 0.39, z], Mat::Bark).turned(
                    Quat::from_rotation_y(turn)
                        * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                ));
            }
            p.push(post("Pot", 0.2, 0.26, [0.0, 0.62, -0.05], Mat::Iron));
            p.push(bx(
                "Crane",
                [0.04, 0.04, 0.55],
                [0.0, 0.92, -0.25],
                Mat::Iron,
            ));
        }
        "workbench" => {
            p.push(bx("Top", [2.0, 0.1, 0.8], [0.0, 0.85, 0.0], Mat::Planks));
            for (x, z) in [(-0.9, -0.32), (0.9, -0.32), (-0.9, 0.32), (0.9, 0.32)] {
                p.push(bx("Leg", [0.1, 0.8, 0.1], [x, 0.4, z], Mat::Beam));
            }
            p.push(bx("Shelf", [1.9, 0.04, 0.7], [0.0, 0.2, 0.0], Mat::Planks));
            p.push(bx("Vise", [0.22, 0.18, 0.2], [0.78, 0.99, 0.3], Mat::Iron));
            p.push(bx("Plane", [0.3, 0.08, 0.08], [-0.2, 0.94, 0.1], Mat::Beam));
            p.push(bx("Saw", [0.6, 0.12, 0.01], [-0.6, 0.91, -0.15], Mat::Iron));
        }
        "anvil" => {
            p.push(post("Stump", 0.32, 0.55, [0.0, 0.275, 0.0], Mat::Bark));
            p.push(bx("Foot", [0.38, 0.1, 0.26], [0.0, 0.6, 0.0], Mat::Iron));
            p.push(bx("Waist", [0.24, 0.14, 0.16], [0.0, 0.72, 0.0], Mat::Iron));
            p.push(bx("Face", [0.5, 0.12, 0.2], [0.04, 0.85, 0.0], Mat::Iron));
            p.push(
                Part {
                    name: "Horn",
                    shape: Shape::Cone {
                        radius: 0.07,
                        height: 0.28,
                        segments: 0,
                    },
                    mat: Mat::Iron,
                    at: Vec3::new(-0.34, 0.86, 0.0),
                    rot: Quat::IDENTITY,
                    solid: false,
                }
                .turned(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            );
            p.push(post("Slack tub", 0.28, 0.5, [0.75, 0.25, 0.2], Mat::Boards));
            p.push(post("Water", 0.25, 0.02, [0.75, 0.48, 0.2], Mat::Water));
            p.push(bx(
                "Hammer",
                [0.3, 0.04, 0.04],
                [0.1, 0.93, 0.05],
                Mat::Beam,
            ));
        }
        "stall" => {
            for (x, z, h) in [
                (-1.2f32, -0.7f32, 2.5f32),
                (1.2, -0.7, 2.5),
                (-1.2, 0.7, 2.1),
                (1.2, 0.7, 2.1),
            ] {
                p.push(bx("Stall post", [0.1, h, 0.1], [x, h * 0.5, z], Mat::Beam));
            }
            p.push(bx(
                "Counter",
                [2.6, 0.08, 1.0],
                [0.0, 0.92, 0.25],
                Mat::Planks,
            ));
            p.push(bx(
                "Front",
                [2.6, 0.88, 0.05],
                [0.0, 0.44, 0.74],
                Mat::Boards,
            ));
            // A striped awning sloping toward the buyers.
            let tilt = Quat::from_rotation_x(0.22);
            for i in 0..6 {
                let x = -1.375 + 0.55 * i as f32;
                p.push(
                    bx(
                        "Awning",
                        [0.55, 0.03, 1.95],
                        [x, 2.34, 0.0],
                        if i % 2 == 0 { Mat::Stripe } else { Mat::Canvas },
                    )
                    .turned(tilt),
                );
            }
            for (x, mat) in [(-0.8f32, Mat::Apple), (0.0, Mat::Crop), (0.8, Mat::Apple)] {
                p.push(bx("Basket", [0.5, 0.18, 0.4], [x, 1.05, 0.35], Mat::Boards));
                for k in 0..3 {
                    p.push(Part {
                        name: "Produce",
                        shape: Shape::Sphere {
                            radius: 0.07,
                            segments: 0,
                        },
                        mat,
                        at: Vec3::new(
                            x - 0.12 + 0.12 * k as f32,
                            1.18,
                            0.35 + 0.05 * (k % 2) as f32,
                        ),
                        rot: Quat::IDENTITY,
                        solid: false,
                    });
                }
            }
            p.push(bx(
                "Crate",
                [0.55, 0.45, 0.45],
                [0.9, 0.225, -0.35],
                Mat::Planks,
            ));
        }
        "counter" => {
            p.push(wall(
                "Counter",
                [2.4, 0.98, 0.55],
                [0.0, 0.49, 0.0],
                Mat::Boards,
            ));
            p.push(bx(
                "Counter top",
                [2.5, 0.06, 0.65],
                [0.0, 1.01, 0.0],
                Mat::Planks,
            ));
        }
        "barrel" => {
            p.push(post("Barrel", 0.32, 0.9, [0.0, 0.45, 0.0], Mat::Planks).solid());
            for y in [0.15f32, 0.75] {
                p.push(post("Hoop", 0.335, 0.05, [0.0, y, 0.0], Mat::Iron));
            }
        }
        "crate" => p.push(wall(
            "Crate",
            [0.7, 0.7, 0.7],
            [0.0, 0.35, 0.0],
            Mat::Planks,
        )),
        "well" => {
            p.push(post("Well ring", 0.9, 0.8, [0.0, 0.4, 0.0], Mat::Stone).solid());
            p.push(post("Well water", 0.74, 0.02, [0.0, 0.62, 0.0], Mat::Water));
            p.push(post("Rim", 0.95, 0.08, [0.0, 0.84, 0.0], Mat::Footing));
            for x in [-0.86f32, 0.86] {
                p.push(bx(
                    "Well post",
                    [0.14, 2.3, 0.14],
                    [x, 1.15, 0.0],
                    Mat::Beam,
                ));
            }
            p.push(
                post("Windlass", 0.07, 1.9, [0.0, 1.75, 0.0], Mat::Beam)
                    .turned(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            );
            for s in [-1.0f32, 1.0] {
                p.push(
                    bx(
                        "Well roof",
                        [2.2, 0.06, 0.85],
                        [0.0, 2.45, s * 0.32],
                        Mat::Roof,
                    )
                    .turned(Quat::from_rotation_x(s * 0.65)),
                );
            }
            p.push(post("Bucket", 0.14, 0.22, [0.62, 0.99, 0.35], Mat::Boards));
        }
        "lamp" => {
            p.push(bx(
                "Base",
                [0.32, 0.25, 0.32],
                [0.0, 0.125, 0.0],
                Mat::Footing,
            ));
            p.push(post("Lamp post", 0.05, 2.7, [0.0, 1.6, 0.0], Mat::Iron));
            p.push(bx("Arm", [0.5, 0.05, 0.05], [0.22, 2.85, 0.0], Mat::Iron));
            p.push(bx(
                "Lantern",
                [0.24, 0.05, 0.24],
                [0.42, 2.82, 0.0],
                Mat::Brass,
            ));
            p.push(bx(
                "Lantern glass",
                [0.18, 0.26, 0.18],
                [0.42, 2.66, 0.0],
                Mat::Flame,
            ));
            p.push(bx(
                "Lantern foot",
                [0.22, 0.04, 0.22],
                [0.42, 2.51, 0.0],
                Mat::Brass,
            ));
        }
        "fountain" => {
            p.push(post("Basin", 2.0, 0.55, [0.0, 0.275, 0.0], Mat::Marble).solid());
            p.push(post("Pool", 1.82, 0.02, [0.0, 0.48, 0.0], Mat::Water));
            p.push(post("Column", 0.2, 1.45, [0.0, 1.2, 0.0], Mat::Marble));
            p.push(post("Bowl", 0.65, 0.18, [0.0, 1.95, 0.0], Mat::Marble));
            p.push(post("Bowl water", 0.55, 0.02, [0.0, 2.04, 0.0], Mat::Water));
            p.push(post("Finial", 0.08, 0.35, [0.0, 2.22, 0.0], Mat::Marble));
        }
        "altar" => {
            p.push(wall(
                "Altar",
                [1.4, 0.95, 0.7],
                [0.0, 0.475, 0.0],
                Mat::Stone,
            ));
            p.push(bx(
                "Altar top",
                [1.55, 0.08, 0.82],
                [0.0, 0.99, 0.0],
                Mat::Marble,
            ));
            p.push(bx(
                "Altar cloth",
                [0.42, 0.012, 0.84],
                [0.0, 1.036, 0.0],
                Mat::Stripe,
            ));
            p.push(bx(
                "Altar cloth fall",
                [0.42, 0.5, 0.012],
                [0.0, 0.79, 0.42],
                Mat::Stripe,
            ));
            for x in [-0.55f32, -0.42, 0.42, 0.55] {
                let h = if x.abs() > 0.5 { 0.26 } else { 0.18 };
                p.push(post(
                    "Candle",
                    0.03,
                    h,
                    [x, 1.03 + h * 0.5, -0.15],
                    Mat::Linen,
                ));
                p.push(Part {
                    name: "Flame",
                    shape: Shape::Sphere {
                        radius: 0.018,
                        segments: 0,
                    },
                    mat: Mat::Flame,
                    at: Vec3::new(x, 1.05 + h, -0.15),
                    rot: Quat::IDENTITY,
                    solid: false,
                });
            }
        }
        "plinth" => {
            p.push(wall(
                "Plinth base",
                [1.5, 0.22, 1.5],
                [0.0, 0.11, 0.0],
                Mat::Footing,
            ));
            p.push(wall(
                "Plinth",
                [1.15, 1.1, 1.15],
                [0.0, 0.77, 0.0],
                Mat::Marble,
            ));
            p.push(bx(
                "Plinth cap",
                [1.35, 0.14, 1.35],
                [0.0, 1.39, 0.0],
                Mat::Marble,
            ));
        }
        "signpost" => {
            p.push(post("Sign post", 0.07, 2.6, [0.0, 1.3, 0.0], Mat::Beam));
            for (y, yaw) in [(2.25f32, 0.4f32), (1.9, -0.9)] {
                let r = Quat::from_rotation_y(yaw);
                p.push(
                    bx(
                        "Sign",
                        [0.9, 0.2, 0.04],
                        (r * Vec3::new(0.42, 0.0, 0.0) + Vec3::new(0.0, y, 0.0)).to_array(),
                        Mat::Boards,
                    )
                    .turned(r),
                );
            }
        }
        "brazier" => {
            for k in 0..3 {
                let a = k as f32 * std::f32::consts::TAU / 3.0;
                let foot = Vec3::new(a.cos() * 0.4, 0.0, a.sin() * 0.4);
                let top = Vec3::new(0.0, 0.95, 0.0);
                let mid = (foot + top) * 0.5;
                let dir = (top - foot).normalize();
                p.push(Part {
                    name: "Tripod leg",
                    shape: rounded([0.04, (top - foot).length(), 0.04]),
                    mat: Mat::Iron,
                    at: mid,
                    rot: Quat::from_rotation_arc(Vec3::Y, dir),
                    solid: false,
                });
            }
            p.push(post("Fire bowl", 0.3, 0.18, [0.0, 1.0, 0.0], Mat::Iron));
            p.push(post("Coals", 0.26, 0.04, [0.0, 1.1, 0.0], Mat::Ember));
        }
        "paving" => p.push(wall("Cobbles", [C, 0.1, C], [0.0, 0.03, 0.0], Mat::Cobbles)),
        "plot" => {
            p.push(wall(
                "Tilled soil",
                [C - 0.2, 0.12, C - 0.2],
                [0.0, 0.02, 0.0],
                Mat::Soil,
            ));
            for i in 0..6 {
                let z = -1.5 + 0.6 * i as f32;
                p.push(Part {
                    name: "Ridge",
                    shape: Shape::RoundedCuboid {
                        size: [C - 0.5, 0.16, 0.34],
                        radius: 0.07,
                        segments: 2,
                    },
                    mat: Mat::Soil,
                    at: Vec3::new(0.0, 0.1, z),
                    rot: Quat::IDENTITY,
                    solid: false,
                });
                p.push(Part {
                    name: "Crop row",
                    shape: Shape::RoundedCuboid {
                        size: [C - 0.7, 0.26 + 0.05 * (i % 2) as f32, 0.22],
                        radius: 0.1,
                        segments: 2,
                    },
                    mat: Mat::Crop,
                    at: Vec3::new(0.0, 0.3, z),
                    rot: Quat::IDENTITY,
                    solid: false,
                });
            }
            for (size, at) in [
                ([C, 0.14, 0.08], [0.0, 0.05, C * 0.5 - 0.04]),
                ([C, 0.14, 0.08], [0.0, 0.05, -C * 0.5 + 0.04]),
                ([0.08, 0.14, C], [C * 0.5 - 0.04, 0.05, 0.0]),
                ([0.08, 0.14, C], [-C * 0.5 + 0.04, 0.05, 0.0]),
            ] {
                p.push(bx("Edging", size, at, Mat::Boards));
            }
        }
        "fence" => {
            if timber {
                for i in 0..5 {
                    let x = -1.9 + 0.95 * i as f32;
                    p.push(bx(
                        "Fence post",
                        [0.12, 1.15, 0.12],
                        [x, 0.575, 0.0],
                        Mat::Beam,
                    ));
                }
                for y in [0.5f32, 0.95] {
                    p.push(wall("Rail", [C, 0.08, 0.05], [0.0, y, 0.07], Mat::Boards));
                }
            } else {
                p.push(wall(
                    "Dry-stone wall",
                    [C, 0.85, 0.55],
                    [0.0, 0.425, 0.0],
                    Mat::Stone,
                ));
                p.push(bx("Coping", [C, 0.12, 0.62], [0.0, 0.9, 0.0], Mat::Footing));
            }
        }
        "pond" => {
            // Stones around the rim, each a little different; a muddy bed under the water.
            let n = 26;
            for i in 0..n {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                let h = hash01(i as u32 * 7 + 3);
                let r = 3.55 + h * 0.12;
                let size = [0.62 + h * 0.3, 0.26 + hash01(i as u32 * 13 + 1) * 0.16, 0.5];
                p.push(
                    bx(
                        "Rim stone",
                        size,
                        [a.cos() * r, size[1] * 0.5 - 0.02, a.sin() * r],
                        Mat::Stone,
                    )
                    .turned(Quat::from_rotation_y(-a + std::f32::consts::FRAC_PI_2)),
                );
            }
            p.push(post("Pond bed", 3.5, 0.03, [0.0, 0.016, 0.0], Mat::Soil));
            for (i, (x, z)) in [(-2.2f32, 2.0f32), (-2.6, 1.4), (2.5, -1.8)]
                .iter()
                .enumerate()
            {
                for k in 0..5 {
                    let h = hash01((i * 5 + k) as u32 + 40);
                    p.push(
                        post(
                            "Reed",
                            0.025,
                            0.9 + h * 0.6,
                            [
                                x + (h - 0.5) * 0.5,
                                0.45 + h * 0.3,
                                z + (hash01(k as u32 + 9) - 0.5) * 0.5,
                            ],
                            Mat::Crop,
                        )
                        .turned(Quat::from_rotation_z((h - 0.5) * 0.3)),
                    );
                }
            }
        }
        "bridge" => {
            // The deck rises in five planks of a flat arch along local X.
            let rise = |x: f32| 0.75 - 0.45 * (x / 3.0) * (x / 3.0);
            let n = 6;
            let len = 6.0 / n as f32;
            for i in 0..n {
                let (x0, x1) = (-3.0 + i as f32 * len, -3.0 + (i + 1) as f32 * len);
                let (y0, y1) = (rise(x0), rise(x1));
                let pitch = (y1 - y0).atan2(len);
                p.push(
                    bx(
                        "Deck",
                        [len / pitch.cos() + 0.02, 0.1, 1.8],
                        [(x0 + x1) * 0.5, (y0 + y1) * 0.5, 0.0],
                        Mat::Planks,
                    )
                    .turned(Quat::from_rotation_z(pitch))
                    .solid(),
                );
                for z in [-0.96f32, 0.96] {
                    p.push(
                        bx(
                            "Rail",
                            [len / pitch.cos() + 0.02, 0.08, 0.08],
                            [(x0 + x1) * 0.5, (y0 + y1) * 0.5 + 0.95, z],
                            Mat::Beam,
                        )
                        .turned(Quat::from_rotation_z(pitch)),
                    );
                }
            }
            for i in 0..=n {
                let x = -3.0 + i as f32 * len;
                for z in [-0.96f32, 0.96] {
                    p.push(bx(
                        "Baluster",
                        [0.1, 1.0, 0.1],
                        [x, rise(x) + 0.5, z],
                        Mat::Beam,
                    ));
                }
            }
            for x in [-3.2f32, 3.2] {
                p.push(wall("Footing", [0.8, 0.5, 2.2], [x, 0.2, 0.0], Mat::Stone));
            }
        }
        "jetty" => {
            p.push(wall(
                "Jetty deck",
                [1.6, 0.08, 4.4],
                [0.0, 0.42, 2.0],
                Mat::Planks,
            ));
            for z in [0.2f32, 2.0, 3.8] {
                for x in [-0.7f32, 0.7] {
                    p.push(post("Pile", 0.09, 1.1, [x, -0.1, z], Mat::Beam));
                }
            }
            p.push(post("Mooring post", 0.12, 1.0, [0.62, 0.9, 4.0], Mat::Beam));
            p.push(post("Rope", 0.13, 0.06, [0.62, 1.05, 4.0], Mat::Linen));
        }
        _ => {}
    }
    p
}

/// A chimney stack `height` meters tall against a wall, outside it, with its cap and flue.
pub(crate) fn chimney(height: f32) -> Vec<Part> {
    let z = 0.48 + 0.12;
    vec![
        wall(
            "Stack",
            [0.95, height, 0.95],
            [0.0, height * 0.5, z],
            Mat::Stone,
        ),
        bx(
            "Cap",
            [1.15, 0.14, 1.15],
            [0.0, height + 0.05, z],
            Mat::Footing,
        ),
        bx("Flue", [0.5, 0.04, 0.5], [0.0, height + 0.13, z], Mat::Iron),
    ]
}

/// Roof pitch of a roof made to fit, radians (40°: steep enough for rain and snow, and the
/// gables read from the street).
pub(crate) const PITCH: f32 = 0.70;

/// A gabled roof over a `len` × `span` rectangle (meters, the ridge along local X), with
/// its origin at the middle of the rectangle on top of the walls: two plates from
/// overhanging eaves up to the ridge, fascias, a ridge beam, and a gable at each end (boards
/// on a tie beam for timber, crow-stepped courses for stone).
pub(crate) fn span_roof(len: f32, span: f32, style: Style) -> Vec<Part> {
    let mut p = Vec::new();
    let half = span * 0.5;
    let (sin, cos) = PITCH.sin_cos();
    let tan = sin / cos;
    let rise = half * tan;
    let run = half + EAVE;
    let slope = run / cos + 0.1;
    let over = 0.35;
    for s in [-1.0f32, 1.0] {
        let n = Vec3::new(0.0, cos, s * sin) * (ROOF_T * 0.5);
        let mid = Vec3::new(0.0, (rise - EAVE * tan) * 0.5, s * run * 0.5);
        p.push(
            bx(
                "Roof",
                [len + over * 2.0, ROOF_T, slope],
                (mid + n).into(),
                Mat::Roof,
            )
            .turned(Quat::from_rotation_x(s * PITCH))
            .solid(),
        );
        p.push(bx(
            "Fascia",
            [len + over * 2.0, 0.22, 0.05],
            [0.0, -EAVE * tan + 0.02, s * (run + 0.04)],
            Mat::Beam,
        ));
    }
    p.push(
        bx(
            "Ridge",
            [len + over * 2.0 + 0.05, 0.24, 0.24],
            [0.0, rise + 0.17, 0.0],
            Mat::Beam,
        )
        .turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_4)),
    );
    for e in [-1.0f32, 1.0] {
        let x = e * (len * 0.5);
        match style {
            Style::Timber => {
                p.push(bx(
                    "Tie beam",
                    [BEAM, 0.22, span],
                    [x, 0.11, 0.0],
                    Mat::Beam,
                ));
                let w = 0.25;
                let n = (span / w).round() as i32;
                for i in 0..n {
                    let z = -half + w * (i as f32 + 0.5);
                    let h = (half - z.abs()) * tan + w * 0.5 * tan;
                    p.push(wall(
                        "Board",
                        [0.05, h, w - 0.012],
                        [x, h * 0.5, z],
                        if i % 3 == 1 { Mat::Beam } else { Mat::Boards },
                    ));
                }
            }
            Style::Stone => {
                let steps = ((span / 1.0).round() as i32).max(3) / 2;
                for k in 0..=steps {
                    let w = span + 0.2 - k as f32 * (span / (steps as f32 + 1.0));
                    let top = rise * (k as f32 + 1.0) / (steps as f32 + 1.0) + 0.6;
                    p.push(wall(
                        "Course",
                        [STONE + 0.012 * k as f32, top, w],
                        [x, top * 0.5, 0.0],
                        Mat::Stone,
                    ));
                    for side in [-1.0f32, 1.0] {
                        p.push(bx(
                            "Step cap",
                            [STONE + 0.1, 0.1, 0.62],
                            [x, top + 0.05, side * (w * 0.5 - 0.25)],
                            Mat::Footing,
                        ));
                    }
                }
            }
        }
    }
    p
}
