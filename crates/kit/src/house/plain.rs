//! Plain parts out of boxes, in the kit's own materials: what a house is made of where the
//! models of its look are not at hand.

use engine_core::math::Vec3;
use engine_render::Mesh;

use super::merge;
use super::plan::{PARTS, Plan};
use crate::build::chamfer_box;
use crate::mats::Mat;
use crate::{Cover, KitPiece, Style};

/// The boxes of one part: their material, size and middle, in the part's own frame.
type Boxes = Vec<(Mat, [f32; 3], [f32; 3])>;

fn covering(p: &KitPiece) -> Mat {
    match p.cover {
        Cover::Clay => Mat::ClayTile,
        Cover::Slate => Mat::Slate,
        Cover::Shingle => Mat::Shingle,
        Cover::Thatch => Mat::Thatch,
        Cover::Copper => Mat::Copper,
    }
}

/// What `part` is made of in the style of `p`.
fn boxes(part: &str, p: &KitPiece) -> Boxes {
    let wall = match p.style {
        Style::Timber => Mat::Boards,
        Style::Stone => Mat::Stone,
        Style::Castle => Mat::Ashlar,
        Style::Lacquer => Mat::Lacquer,
    };
    let trim = match p.style {
        Style::Timber | Style::Lacquer => Mat::Beam,
        _ => Mat::Ashlar,
    };
    let sheet = |w: f32, h: f32| (wall, [w, h, 0.1], [0.0, h * 0.5, -0.05]);
    // A window `w` by `h` with its middle at `y`, its frame, sill and glazing bars.
    let pane = |x: f32, y: f32, w: f32, h: f32| -> Boxes {
        vec![
            (Mat::Glass, [w, h, 0.03], [x, y, 0.015]),
            (
                Mat::Beam,
                [w + 0.2, 0.1, 0.08],
                [x, y + h * 0.5 + 0.05, 0.04],
            ),
            (
                Mat::Beam,
                [w + 0.3, 0.1, 0.16],
                [x, y - h * 0.5 - 0.05, 0.08],
            ),
            (Mat::Beam, [0.1, h, 0.08], [x - w * 0.5 - 0.05, y, 0.04]),
            (Mat::Beam, [0.1, h, 0.08], [x + w * 0.5 + 0.05, y, 0.04]),
            (Mat::Beam, [0.05, h, 0.05], [x, y, 0.03]),
            (Mat::Beam, [w, 0.05, 0.05], [x, y, 0.03]),
        ]
    };
    let door = |x: f32| -> Boxes {
        vec![
            (Mat::Planks, [0.95, 2.1, 0.05], [x, 1.05, 0.025]),
            (Mat::Beam, [0.12, 2.2, 0.1], [x - 0.54, 1.1, 0.05]),
            (Mat::Beam, [0.12, 2.2, 0.1], [x + 0.54, 1.1, 0.05]),
            (Mat::Beam, [1.2, 0.14, 0.12], [x, 2.24, 0.06]),
        ]
    };
    let with = |mut a: Boxes, b: Boxes| {
        a.extend(b);
        a
    };
    match part {
        "wall" => vec![sheet(2.0, 3.0)],
        "window" => with(
            with(vec![sheet(2.0, 3.0)], pane(0.0, 1.55, 0.8, 1.15)),
            vec![
                (Mat::Shutter, [0.42, 1.2, 0.04], [-0.76, 1.55, 0.05]),
                (Mat::Shutter, [0.42, 1.2, 0.04], [0.76, 1.55, 0.05]),
            ],
        ),
        "window_low" => with(vec![sheet(2.0, 3.0)], pane(0.0, 1.6, 1.1, 1.2)),
        "window_attic" => with(vec![sheet(2.0, 3.0)], pane(0.0, 1.35, 0.6, 0.9)),
        "door" => with(
            with(vec![sheet(2.0, 3.0)], door(0.0)),
            pane(0.0, 2.62, 0.8, 0.3),
        ),
        "shop" => with(
            with(vec![sheet(4.0, 3.0)], door(1.2)),
            with(
                pane(-0.75, 1.75, 2.0, 1.2),
                vec![
                    (Mat::Planks, [2.4, 0.08, 0.45], [-0.75, 0.95, 0.22]),
                    (Mat::Planks, [3.6, 0.4, 0.06], [0.0, 2.72, 0.1]),
                ],
            ),
        ),
        "balcony" => vec![
            (Mat::Deck, [2.0, 0.1, 1.0], [0.0, 0.05, 0.5]),
            (Mat::Beam, [2.0, 0.08, 0.08], [0.0, 1.05, 0.94]),
            (Mat::Boards, [1.9, 0.75, 0.04], [0.0, 0.55, 0.94]),
            (Mat::Boards, [0.04, 0.75, 0.9], [-0.95, 0.55, 0.48]),
            (Mat::Boards, [0.04, 0.75, 0.9], [0.95, 0.55, 0.48]),
        ],
        "post" => vec![(trim, [0.35, 3.0, 0.35], [0.0, 1.5, 0.0])],
        "band" => vec![(trim, [2.0, 0.3, 0.14], [0.0, 0.17, 0.07])],
        "foot" => vec![(Mat::Footing, [2.0, 0.6, 0.12], [0.0, 0.3, 0.06])],
        "bracket" => vec![
            (Mat::Beam, [0.2, 0.25, 0.5], [0.0, 0.57, 0.25]),
            (Mat::Beam, [0.2, 0.45, 0.22], [0.0, 0.24, 0.11]),
        ],
        "eaves" => vec![
            (trim, [2.0, 0.19, 0.03], [0.0, 0.3, 0.485]),
            (Mat::Copper, [2.0, 0.09, 0.13], [0.0, 0.33, 0.57]),
        ],
        "rafters" => (0..4)
            .map(|i| {
                let x = -0.75 + i as f32 * 0.5;
                (Mat::Beam, [0.1, 0.17, 1.0], [x, 0.085, 0.5])
            })
            .collect(),
        "downpipe" => vec![(Mat::Copper, [0.1, 3.0, 0.1], [0.0, 1.5, 0.07])],
        "roof" => vec![(covering(p), [2.0, 2.0, 0.08], [0.0, 1.0, 0.0])],
        "ridge" => vec![(covering(p), [2.0, 0.12, 0.3], [0.0, 0.08, 0.0])],
        "verge" => vec![(trim, [2.0, 0.3, 0.12], [0.0, 0.02, 0.06])],
        "dormer" => with(
            vec![
                (wall, [1.3, 1.4, 1.9], [0.0, 0.7, -0.96]),
                (covering(p), [1.6, 0.12, 2.0], [0.0, 1.48, -0.95]),
                (covering(p), [1.0, 0.2, 2.0], [0.0, 1.62, -0.95]),
                (covering(p), [0.45, 0.2, 2.0], [0.0, 1.8, -0.95]),
            ],
            pane(0.0, 0.8, 0.7, 0.85),
        ),
        "chimney" => vec![
            (Mat::Brick, [0.7, 1.9, 0.7], [0.0, 0.95, 0.0]),
            (Mat::Ashlar, [0.88, 0.12, 0.88], [0.0, 1.96, 0.0]),
            (Mat::ClayTile, [0.2, 0.2, 0.2], [0.0, 2.1, 0.0]),
        ],
        "awning" => vec![(Mat::AwningRed, [2.0, 0.05, 1.2], [0.0, 0.5, 0.6])],
        "parapet" => vec![(trim, [2.0, 0.9, 0.3], [0.0, 0.45, 0.0])],
        "sign" => vec![
            (Mat::Iron, [0.05, 0.05, 0.9], [0.0, 0.9, 0.45]),
            (Mat::Planks, [0.05, 0.55, 0.6], [0.0, 0.5, 0.55]),
        ],
        "lamp" => vec![
            (Mat::Iron, [0.05, 0.05, 0.45], [0.0, 0.72, 0.22]),
            (Mat::LitWindow, [0.18, 0.28, 0.18], [0.0, 0.45, 0.42]),
        ],
        "planter" => vec![
            (Mat::Planks, [1.1, 0.22, 0.25], [0.0, 0.12, 0.13]),
            (Mat::Leaves, [1.0, 0.14, 0.2], [0.0, 0.28, 0.13]),
        ],
        "hoist" => vec![
            (Mat::Beam, [0.18, 0.2, 1.5], [0.0, 1.05, 0.75]),
            (Mat::Rope, [0.04, 0.9, 0.04], [0.0, 0.5, 1.35]),
        ],
        "boards" => vec![(Mat::Boards, [1.0, 1.0, 0.02], [0.0, 0.5, -0.01])],
        _ => Vec::new(),
    }
}

fn block(size: [f32; 3], at: [f32; 3]) -> Mesh {
    let size = Vec3::from(size);
    let mut m = chamfer_box(size, (size.min_element() * 0.12).min(0.02));
    for v in &mut m.vertices {
        v.position = (Vec3::from(v.position) + Vec3::from(at)).to_array();
    }
    m
}

/// The parts of `plan` out of boxes, one mesh for each material.
pub fn merge(plan: &Plan, p: &KitPiece) -> Vec<(Mat, Mesh)> {
    let kinds: Vec<(&str, Vec<(Mat, Mesh)>)> = PARTS
        .iter()
        .map(|part| {
            let made = boxes(part.name, p)
                .into_iter()
                .map(|(mat, size, at)| (mat, block(size, at)))
                .collect();
            (part.name, made)
        })
        .collect();
    let mut out: Vec<(Mat, Mesh)> = Vec::new();
    for placed in &plan.parts {
        let Some((_, made)) = kinds.iter().find(|(name, _)| *name == placed.part) else {
            continue;
        };
        for (mat, mesh) in made {
            let i = out.iter().position(|(m, _)| m == mat).unwrap_or_else(|| {
                out.push((*mat, Mesh::default()));
                out.len() - 1
            });
            merge::lay(mesh, placed, plan, &mut out[i].1);
        }
    }
    out
}
