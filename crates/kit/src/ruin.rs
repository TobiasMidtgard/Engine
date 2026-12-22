//! Houses, towers and castles fallen to ruin: [`KitPiece::ruin`](crate::KitPiece::ruin).
//!
//! A piece is laid stone by stone, tile by tile and timber by timber, so a ruin is the same
//! piece with some of it gone. What stands follows one height over the whole building (its
//! corners brace each other and stand longest, long walls go first), so a break runs on from
//! one wall piece into the next; big parts (a wall's core, a plastered panel, a roof's boards)
//! are cut along that line, timbers snap at it. Part of what fell lies at the wall's foot, on a
//! heap that grows grass, moss sits on what faces the sky and ivy climbs what still stands.
//!
//! Everything comes from the numbers in [`Ruin`]: a ruined house is moved, saved and made whole
//! again like any other.

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::{Mesh, Vertex};
use serde::{Deserialize, Serialize};

use crate::build::{Builder, Kind, Part, Rng, Solid};
use crate::catalog::{self, CASTLE, ROOFS, WALLS};
use crate::mats::{Dye, Mat};
use crate::pattern::Art;
use crate::{KitPiece, Style};

/// How far a piece has fallen to ruin, and where in its building it stands.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ruin {
    /// How far gone: 0 whole, 0.2 neglected, 0.5 broken, 1 nothing but footings.
    pub how: f32,
    /// How much grows on it: 0 nothing, 1 overgrown.
    pub green: f32,
    /// Which way it fell; the same for every piece of a building.
    pub seed: u32,
    /// Where the piece stands in its building, meters over the ground the building is on.
    pub at: [f32; 3],
    /// Its turn about the building's upright, radians.
    pub turn: f32,
    /// The building: half its width, the height of its walls and half its depth.
    pub of: [f32; 3],
}

impl Ruin {
    /// Nothing is wrong with it.
    pub fn is_none(&self) -> bool {
        self.how <= 0.0 && self.green <= 0.0
    }
}

/// How a part gives way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// Masonry: stands up to the broken line.
    Wall,
    /// Plaster and boards on a frame: comes off in patches, and with the wall behind it.
    Skin,
    /// A wall's timbers: stand a while without the wall.
    Frame,
    /// Tiles and boards: holes that grow.
    Roof,
    /// What the roof lies on.
    Rafter,
    /// Flagpoles, gates and bars of a castle: there while the wall that holds them is.
    Prop,
    /// An upper floor.
    Floor,
    /// The ground floor and the footings: stay.
    Base,
    /// A chimney: the last to stand.
    Stack,
    /// Furniture and goods: rot and are carried off.
    Loose,
    /// Glass, cloth and fire: gone early.
    Gone,
}

fn masonry(mat: Mat) -> bool {
    use Mat::*;
    matches!(
        mat,
        Mortar | Ashlar | Stone | Footing | Brick | Marble | Limestone | Cobbles | Ceramic
    )
}

fn class(p: &KitPiece, mat: Mat) -> Class {
    use Mat::*;
    let mat = mat.whole();
    let fine = matches!(
        mat,
        Glass
            | LitWindow
            | Ember
            | Flame
            | Banner
            | Linen
            | Wool
            | Canvas
            | Stripe
            | Paper
            | AwningRed
            | AwningBlue
            | AwningGold
            | AwningGreen
            | FlowerRed
            | FlowerGold
            | FlowerViolet
            | Drawn(_)
    );
    if fine && !matches!(mat, Drawn(Art::Tower(_))) {
        return Class::Gone;
    }
    let timber = matches!(mat, Beam | LacquerRed);
    let group = catalog::find(&p.piece).map_or("", |c| c.group);
    match p.piece.as_str() {
        "floor" if p.level > 0 => Class::Floor,
        "floor" | "footing" | "door_steps" => Class::Base,
        "chimney" => Class::Stack,
        "gable" if masonry(mat) => Class::Wall,
        "gable" if timber => Class::Frame,
        "gable" => Class::Skin,
        _ if group == WALLS => {
            if masonry(mat) {
                Class::Wall
            } else if timber {
                Class::Frame
            } else {
                Class::Skin
            }
        }
        _ if group == ROOFS => {
            if masonry(mat) {
                Class::Wall
            } else if timber {
                Class::Rafter
            } else {
                Class::Roof
            }
        }
        // A round tower with a cap: its stage and its boards go with the wall they are on.
        "windmill" | "lighthouse" => match mat {
            _ if masonry(mat) || matches!(mat, Drawn(_)) => Class::Wall,
            Beam | Iron | Brass | Rope => Class::Prop,
            Copper | Roof | Shingle | Slate | ClayTile | Thatch => Class::Roof,
            _ => Class::Skin,
        },
        _ if group == CASTLE => match mat {
            _ if masonry(mat) => Class::Wall,
            Beam | Planks | Iron | Brass => Class::Prop,
            _ => Class::Roof,
        },
        _ => Class::Loose,
    }
}

fn hash(x: i32, y: i32, z: i32, k: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2f)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ (z as u32).wrapping_mul(0x85eb_ca6b)
        ^ k.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    ((h ^ (h >> 16)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth noise from 0 to 1.
fn noise(p: Vec3, k: u32) -> f32 {
    let f = p.floor();
    let t = p - f;
    let t = t * t * (Vec3::splat(3.0) - 2.0 * t);
    let (x, y, z) = (f.x as i32, f.y as i32, f.z as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |j: i32, l: i32| mix(hash(x, y + j, z + l, k), hash(x + 1, y + j, z + l, k), t.x);
    mix(
        mix(row(0, 0), row(1, 0), t.y),
        mix(row(0, 1), row(1, 1), t.y),
        t.z,
    )
}

/// Smooth from 0 at `a` to 1 at `b`.
fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What is left of a building, asked for by place.
struct Wreck {
    how: f32,
    green: f32,
    k: u32,
    /// The building's half width, wall height and half depth.
    of: Vec3,
    at: Vec3,
    turn: Quat,
    /// How high the piece goes: a gable stands on the walls and breaks in a height of its own.
    top: f32,
    /// Half the width of a gate in the middle of the piece, whose arch gives way first.
    gate: f32,
    /// The round towers of the piece, middle and radius: a spire needs all of the ring under it.
    rings: Vec<(Vec2, f32)>,
}

impl Wreck {
    fn new(r: &Ruin, top: f32, gate: f32) -> Self {
        let of = Vec3::from(r.of).max(Vec3::new(1.0, 0.6, 1.0));
        Self {
            top: (r.at[1] + top).max(of.y),
            gate,
            rings: Vec::new(),
            how: r.how.clamp(0.0, 1.0),
            green: r.green.clamp(0.0, 1.0),
            k: r.seed.wrapping_mul(97) + 11,
            of,
            at: Vec3::from(r.at),
            turn: Quat::from_rotation_y(r.turn),
        }
    }

    /// A point of the piece in its building.
    fn place(&self, q: Vec3) -> Vec3 {
        self.at + self.turn * q
    }

    /// The height to which walls still stand over a spot of the building.
    fn stands(&self, w: Vec3) -> f32 {
        let flat = Vec3::new(w.x, 0.0, w.z);
        let edge = |x: f32, half: f32| ramp(half - 2.6, half - 0.2, x.abs());
        let corner = edge(w.x, self.of.x) * edge(w.z, self.of.z);
        let rough = noise(flat / 4.6, self.k) * 0.62
            + noise(flat / 1.5, self.k + 1) * 0.28
            + noise(flat / 0.5, self.k + 2) * 0.1;
        // (Whole and wholly gone are the same everywhere; in between it differs most.)
        let wild = (4.0 * self.how * (1.0 - self.how)).clamp(0.0, 1.0);
        let share = 1.5 - 1.1 * self.how - 0.85 * self.how * self.how
            + wild * ((rough - 0.5) * 1.5 + 0.34 * corner);
        // Something of every wall is left over the ground.
        let stub = 0.22 + 0.5 * rough;
        (self.of.y * share).max(stub)
    }

    /// What is left of a roof over a spot: over 0 it is there, meters from the hole's edge.
    fn roof(&self, w: Vec3) -> f32 {
        let flat = Vec3::new(w.x, 0.0, w.z);
        let rough = noise(flat / 2.7, self.k + 3) * 0.6
            + noise(flat / 0.8, self.k + 4) * 0.3
            + noise(flat / 0.3, self.k + 5) * 0.1;
        let hole = 1.02 - 1.7 * self.how + (rough - 0.5) * (0.5 + 1.4 * ramp(0.12, 0.36, self.how));
        let here = hole.min(self.held(w));
        // (A ridge lies on the rafters of one slope or the other.)
        let long = self.of.x >= self.of.z;
        if (if long { w.z } else { w.x }).abs() > 0.3 {
            return here;
        }
        let slope = |side: f32| {
            self.roof(if long {
                Vec3::new(w.x, w.y, self.of.z * side)
            } else {
                Vec3::new(self.of.x * side, w.y, w.z)
            })
        };
        here.min(slope(0.4).max(slope(-0.4)))
    }

    /// Whether the wall that a roof lies on still stands under a spot of it: over 0 it does.
    /// (Its ridge runs the long way of the house; the plate on the wall spans a small gap.)
    fn held(&self, w: Vec3) -> f32 {
        let (wall, along) = if self.of.x >= self.of.z {
            (Vec3::new(w.x, 0.0, self.of.z * w.z.signum()), Vec3::X * 0.8)
        } else {
            (Vec3::new(self.of.x * w.x.signum(), 0.0, w.z), Vec3::Z * 0.8)
        };
        let high = |at: Vec3| {
            self.stands(at)
                .max(self.stands(at + along).min(self.stands(at - along)))
        };
        // (The rafters of the two slopes lean on each other: one side alone does not stand.)
        let over = if self.of.x >= self.of.z {
            Vec3::new(wall.x, 0.0, -wall.z)
        } else {
            Vec3::new(-wall.x, 0.0, wall.z)
        };
        (high(wall).min(high(over) + self.of.y * 0.05) / self.of.y - 0.94) * 3.0
    }

    /// The height to which a wall stands at a point of it that may be up in a gable.
    fn wall(&self, w: Vec3) -> f32 {
        let high = self.stands(w);
        if w.y <= self.of.y || self.top <= self.of.y + 0.1 {
            return high - w.y;
        }
        // (One height again, so that nothing hangs over a gap: from the walls' own up to the
        // tip, as the wall under it is more or less sound.)
        let sound = (high / self.of.y - 0.97) / 0.22;
        if sound <= 0.0 {
            return high - w.y;
        }
        self.of.y + (self.top - self.of.y) * sound - w.y
    }

    /// Over 0 where a part of this class is left at a point of the piece.
    fn left(&self, class: Class, q: Vec3) -> f32 {
        let w = self.place(q);
        let patch = |much: f32| {
            let rough = noise(w / 1.15, self.k + 6) * 0.68 + noise(w / 0.34, self.k + 7) * 0.32;
            1.12 - much * self.how + (rough - 0.5) * 1.7
        };
        match class {
            Class::Wall | Class::Prop => {
                let over = 1.0 - ramp(self.gate * 0.4, self.gate * 1.7 + 0.01, q.x.abs());
                let gone = over * ramp(0.3, 0.55, self.how) * self.of.y;
                self.wall(w) - if self.gate > 0.0 { gone } else { 0.0 }
            }
            Class::Skin => (self.wall(w) - 0.1).min(patch(1.75)),
            Class::Frame => self.wall(w) + if w.y > self.of.y { 0.1 } else { 0.9 },
            Class::Roof if !self.rings.is_empty() => {
                let flat = Vec2::new(q.x, q.z);
                let near = |r: &(Vec2, f32)| r.0.distance_squared(flat);
                let (mid, r) = self
                    .rings
                    .iter()
                    .copied()
                    .min_by(|a, b| near(a).total_cmp(&near(b)))
                    .unwrap_or_default();
                let low = (0..8)
                    .map(|k| {
                        let at = mid + Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4) * r;
                        self.stands(self.place(Vec3::new(at.x, 0.0, at.y)))
                    })
                    .fold(f32::MAX, f32::min);
                ((low / self.of.y - 0.9) * 3.0).min(patch(1.75))
            }
            Class::Roof => self.roof(w),
            Class::Rafter => (self.roof(w) + 0.55).min(self.held(w) + 0.12),
            Class::Floor => (self.stands(w) + 0.4 - w.y).min(patch(1.55)),
            Class::Base => 1.0,
            Class::Stack => {
                let rough = noise(Vec3::new(w.x, 0.0, w.z) / 0.4, self.k + 8);
                self.of.y * (1.9 - 1.5 * self.how) + (rough - 0.5) * 0.9 - w.y
            }
            Class::Loose => patch(2.2),
            Class::Gone => 0.14 - self.how,
        }
    }

    /// How far an old roof has sunk over a spot (its walls hold its edges up).
    fn sag(&self, w: Vec3) -> f32 {
        let (u, v) = (w.x / self.of.x, w.z / self.of.z);
        let held = (1.0 - u * u).clamp(0.0, 1.0) * (1.0 - v * v).clamp(0.0, 1.0);
        let k = noise(Vec3::new(w.x, 0.0, w.z) / 3.3, self.k + 9);
        self.how.min(0.55) * held * (0.3 + 1.1 * k) * (self.of.min_element() * 0.22).min(0.9)
    }

    /// How high the fallen lie at a wall's foot, over the spot `w` that is `off` meters from
    /// its line; `on` is the nearest spot of that line and `along` one meter of it.
    fn heap(&self, w: Vec3, on: Vec3, along: Vec3, off: f32) -> f32 {
        let stood = [-0.9f32, -0.3, 0.3, 0.9]
            .iter()
            .map(|k| self.stands(on + along * *k))
            .sum::<f32>()
            * 0.25;
        let fell = (self.of.y - stood).max(0.0);
        let high = (fell * 0.15).min(1.25) * ramp(0.02, 0.3, self.how);
        let flat = Vec3::new(w.x, 0.0, w.z);
        let rough =
            0.45 + 0.75 * noise(flat / 0.9, self.k + 10) + 0.35 * noise(flat / 0.33, self.k);
        // (Its rim is as ragged as what rolled there.)
        let off = off.abs() * (0.62 + 0.85 * noise(flat / 1.15, self.k + 11));
        high * rough * (-(off / (0.7 + 0.75 * high)).powf(1.6)).exp()
    }

    /// Green on a spot: from 0 to 1.
    fn moss(&self, w: Vec3) -> f32 {
        let n = noise(w / 0.7, self.k + 12) * 0.7 + noise(w / 0.22, self.k + 13) * 0.3;
        ramp(0.75 - 0.6 * self.green, 1.0 - 0.45 * self.green, n) * ramp(0.0, 0.2, self.green)
    }

    /// Ivy on a wall's face at a point: over 0 it grows there.
    fn ivy(&self, w: Vec3) -> f32 {
        let across = Vec3::new(w.x, 0.0, w.z);
        // A plant here and there along the wall, wider at its foot and ragged at its top.
        let plant = noise(across / 2.4, self.k + 14) * 0.75 + noise(w / 0.7, self.k + 15) * 0.25;
        let up = w.y / (self.of.y * (0.35 + 0.9 * self.green)).max(0.5);
        self.green * 0.95 - 0.62 + plant - 0.42 * up * up
    }
}

/// Lets a freshly built piece fall to ruin. `b` must have kept its parts
/// ([`Builder::keep_parts`]).
pub fn fall(p: &KitPiece, b: Builder) -> Builder {
    let castle = catalog::find(&p.piece).is_some_and(|c| c.group == CASTLE);
    let top = b
        .meshes
        .iter()
        .filter(|(mat, _, _)| !castle || masonry(mat.whole()))
        .flat_map(|(_, _, m)| &m.vertices)
        .fold(0.0f32, |top, v| top.max(v.position[1]));
    let gate = if p.piece == "gatehouse" { 1.8 } else { 0.0 };
    let mut wreck = Wreck::new(&p.ruin, top, gate);
    let s = p.size();
    wreck.rings = match p.piece.as_str() {
        "tower" | "windmill" | "lighthouse" => vec![(Vec2::ZERO, s.x * 0.5)],
        "gatehouse" => {
            let (x, z) = (s.x * 0.5 - 0.3, s.z * 0.5 - 0.6);
            vec![(Vec2::new(-x, z), 2.1), (Vec2::new(x, z), 2.1)]
        }
        _ => Vec::new(),
    };
    let mut out = Builder::new(p.seed.wrapping_mul(31) ^ p.ruin.seed ^ 0x7a1d);
    let rng = Rng::new((p.seed / 25).wrapping_mul(17) ^ p.ruin.seed.wrapping_mul(131) ^ 0x33);
    let roof = p.piece == "roof";
    let mut fell: Vec<(Mat, Dye, usize)> = Vec::new();
    let parts = b.parts.as_deref().unwrap_or_default();
    for (n, part) in parts.iter().enumerate() {
        let (mat, dye, mesh) = &b.meshes[part.mesh];
        let class = class(p, *mat);
        let left = |q: Vec3| wreck.left(class, q);
        let long = part.half.max_element();
        let mut axes = [part.half.x, part.half.y, part.half.z];
        axes.sort_by(f32::total_cmp);
        out.tint = part.tint;
        out.dye = *dye;
        // A big sheet is cut along the break, a long timber snaps at it.
        let sheet = axes[1] > 0.5 && axes[0] < 0.62;
        let whole = !matches!(part.kind, Kind::Other);
        match &part.kind {
            Kind::Drum => {
                drum(&mut out, *mat, part, &left);
                continue;
            }
            _ if class == Class::Base || class == Class::Gone => {}
            // (A pole goes with the wall under its foot, a hanging gate with the one over it.)
            Kind::Box | Kind::Rod if class == Class::Prop => {
                let hangs = matches!(mat.whole(), Mat::Iron | Mat::Brass);
                let end = Vec3::Y * (part.half.y + 0.05);
                let held = left(part.at + if hangs { end } else { -end }) > 0.0;
                if held && rng.f() > wreck.how * 0.6 {
                    copy(&mut out, *mat, mesh, part, Vec3::ZERO, Quat::IDENTITY, 1.0);
                }
                continue;
            }
            Kind::Box if class == Class::Wall && axes[0] >= 0.62 => {
                mass(&mut out, *mat, part, &left, &rng);
                continue;
            }
            Kind::Box | Kind::Slab(_) if sheet && whole => {
                if class == Class::Roof
                    && let Kind::Slab(outline) = &part.kind
                {
                    rafters(&mut out, part, outline, &wreck, &rng);
                    out.tint = part.tint;
                    out.dye = *dye;
                }
                cut(&mut out, *mat, part, &left);
                continue;
            }
            Kind::Box | Kind::Rod if long > 0.55 => {
                // (A timber that has lost its pegs goes whole.)
                let loose = matches!(class, Class::Frame | Class::Rafter | Class::Floor)
                    && rng.f() < wreck.how * wreck.how * 0.55;
                if loose || !snap(&mut out, *mat, mesh, part, &left, &rng) {
                    fell.push((*mat, *dye, n));
                }
                continue;
            }
            _ => {}
        }
        // Tiles go before the boards under them.
        let tile = class == Class::Roof && long < 0.5;
        let bare = if tile {
            0.16 * ramp(0.1, 0.4, wreck.how)
        } else {
            0.0
        };
        let value = left(part.at) - bare + rng.s() * 0.09;
        if value <= 0.0 || tile && rng.f() < 0.12 * wreck.how {
            fell.push((*mat, *dye, n));
            continue;
        }
        let (mut shift, mut turn) = (Vec3::ZERO, Quat::IDENTITY);
        let near = 1.0 - ramp(0.0, 0.5, value);
        match class {
            // A slipped tile, a stone the frost has lifted.
            Class::Roof if tile && rng.f() < 0.08 + wreck.how * 0.5 => {
                let down = part.rot * Vec3::Z;
                shift = down * rng.range(0.0, 0.07) + Vec3::Y * 0.012;
                turn = Quat::from_axis_angle(part.rot * Vec3::Y, rng.s() * 0.22);
            }
            Class::Wall if near > 0.2 => {
                turn = Quat::from_rotation_z(rng.s() * 0.07 * near)
                    * Quat::from_rotation_x(rng.s() * 0.05 * near);
                shift = Vec3::new(rng.s(), 0.0, rng.s()) * (0.025 * near);
            }
            _ => {}
        }
        copy(&mut out, *mat, mesh, part, shift, turn, 1.0);
        // Cushions of moss where the break has let the rain in.
        if class == Class::Wall && near > 0.35 && rng.f() < 0.3 * wreck.green {
            let up = part.at + shift + Vec3::Y * part.half.y;
            let wide = part.half.x.min(0.28) * rng.range(0.7, 1.3);
            out.tinted(Vec3::splat(rng.range(0.9, 1.7)));
            out.soft(
                Mat::Moss,
                Vec3::new(wide * 2.0, 0.07, part.half.z.min(0.2) * 1.7),
                0.03,
                up,
                Quat::from_rotation_y(rng.s() * 0.4),
            );
        }
    }
    if roof {
        for (_, _, mesh) in &mut out.meshes {
            for v in &mut mesh.vertices {
                let w = wreck.place(Vec3::from(v.position));
                v.position[1] -= wreck.sag(w);
            }
        }
    }
    green(&mut out, &wreck, p);
    foot(&mut out, &b, p, &wreck, &fell, &rng);
    ivy(&mut out, p, &wreck, &rng);
    solids(&mut out, &b, p, &wreck);
    out
}

/// A part as it was or `share` its size, moved by `shift` and turned about its middle.
fn copy(
    out: &mut Builder,
    mat: Mat,
    mesh: &Mesh,
    part: &Part,
    shift: Vec3,
    turn: Quat,
    share: f32,
) {
    let mut m = Mesh::default();
    m.vertices
        .extend(mesh.vertices[part.vertices.clone()].iter().map(|v| {
            let mut v = *v;
            v.position =
                (part.at + turn * (Vec3::from(v.position) - part.at) * share + shift).to_array();
            v.normal = (turn * Vec3::from(v.normal)).to_array();
            v
        }));
    let base = part.vertices.start as u32;
    m.indices
        .extend(mesh.indices[part.indices.clone()].iter().map(|i| i - base));
    // (The colours are in the vertices already.)
    let dye = out.dye;
    out.dyed(dye, Vec3::ONE);
    out.add(mat, &m, Vec3::ZERO, Quat::IDENTITY);
}

/// How far a point is inside a convex outline (negative outside).
fn inside(outline: &[Vec2], p: Vec2) -> f32 {
    let mut d = f32::MAX;
    for (i, a) in outline.iter().enumerate() {
        let e = outline[(i + 1) % outline.len()] - *a;
        let n = Vec2::new(-e.y, e.x).normalize_or_zero();
        if n != Vec2::ZERO {
            d = d.min(n.dot(p - *a));
        }
    }
    d
}

/// The two long ways of a sheet and its thin one: the frame its outline lies in (x and y
/// along the sheet), and half its extent in that frame.
fn lie(part: &Part) -> (Quat, Vec3) {
    use std::f32::consts::FRAC_PI_2;
    let h = part.half;
    if h.z <= h.x && h.z <= h.y {
        (part.rot, h)
    } else if h.y <= h.x {
        // Lying flat: its y runs back along -Z.
        (
            part.rot * Quat::from_rotation_x(-FRAC_PI_2),
            Vec3::new(h.x, h.z, h.y),
        )
    } else {
        (
            part.rot * Quat::from_rotation_y(FRAC_PI_2),
            Vec3::new(h.z, h.y, h.x),
        )
    }
}

/// A sheet (a wall's core, a plastered panel, a roof's boards) cut along the break.
fn cut(out: &mut Builder, mat: Mat, part: &Part, left: &dyn Fn(Vec3) -> f32) {
    const STEP: f32 = 0.26;
    let (rot, h) = lie(part);
    let outline = match &part.kind {
        Kind::Slab(o) => Some(o.as_slice()),
        _ => None,
    };
    let (nx, ny) = (
        ((h.x * 2.0 / STEP).ceil() as usize).clamp(1, 90),
        ((h.y * 2.0 / STEP).ceil() as usize).clamp(1, 90),
    );
    let spot = |i: usize, j: usize| {
        Vec2::new(
            -h.x + 2.0 * h.x * i as f32 / nx as f32,
            -h.y + 2.0 * h.y * j as f32 / ny as f32,
        )
    };
    let value = |p: Vec2| {
        let v = left(part.at + rot * p.extend(0.0));
        outline.map_or(v, |o| v.min(inside(o, p) + 1e-4))
    };
    let grid: Vec<f32> = (0..=ny)
        .flat_map(|j| (0..=nx).map(move |i| (i, j)))
        .map(|(i, j)| value(spot(i, j)))
        .collect();
    let at = |i: usize, j: usize| grid[j * (nx + 1) + i];
    let full = |i: usize, j: usize| {
        at(i, j) > 0.0 && at(i + 1, j) > 0.0 && at(i, j + 1) > 0.0 && at(i + 1, j + 1) > 0.0
    };
    // What is whole in it goes in as big as it can: rows of cells, then rows that are alike.
    let mut runs: Vec<(usize, usize, usize, usize)> = Vec::new();
    for j in 0..ny {
        let mut i = 0;
        while i < nx {
            if !full(i, j) {
                i += 1;
                continue;
            }
            let start = i;
            while i < nx && full(i, j) {
                i += 1;
            }
            match runs
                .iter_mut()
                .find(|r| r.0 == start && r.1 == i && r.3 == j)
            {
                Some(r) => r.3 = j + 1,
                None => runs.push((start, i, j, j + 1)),
            }
        }
    }
    for (i0, i1, j0, j1) in runs {
        let (a, c) = (spot(i0, j0), spot(i1, j1));
        out.cube_r(
            mat,
            (c - a).extend(h.z * 2.0),
            part.at + rot * ((a + c) * 0.5).extend(0.0),
            rot,
        );
    }
    // Along the break, cells cut where the line crosses their sides.
    for j in 0..ny {
        for i in 0..nx {
            if full(i, j) {
                continue;
            }
            let ring = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let mut poly: Vec<Vec2> = Vec::with_capacity(6);
            for k in 0..4 {
                let (a, c) = (ring[k], ring[(k + 1) % 4]);
                let (va, vc) = (at(a.0, a.1), at(c.0, c.1));
                if va > 0.0 {
                    poly.push(spot(a.0, a.1));
                }
                if (va > 0.0) != (vc > 0.0) {
                    let t = (va / (va - vc)).clamp(0.04, 0.96);
                    poly.push(spot(a.0, a.1).lerp(spot(c.0, c.1), t));
                }
            }
            if poly.len() >= 3 {
                out.prism(mat, &poly, h.z * 2.0, part.at, rot);
            }
        }
    }
}

/// A timber, broken off where it has lost what held it. False when nothing of it is left.
fn snap(
    out: &mut Builder,
    mat: Mat,
    mesh: &Mesh,
    part: &Part,
    left: &dyn Fn(Vec3) -> f32,
    rng: &Rng,
) -> bool {
    const STEP: f32 = 0.18;
    let h = part.half;
    let axis = if h.x >= h.y && h.x >= h.z {
        Vec3::X
    } else if h.y >= h.z {
        Vec3::Y
    } else {
        Vec3::Z
    };
    let long = h.max_element();
    let n = ((long * 2.0 / STEP).ceil() as usize).max(2);
    let step = long * 2.0 / n as f32;
    let there: Vec<bool> = (0..n)
        .map(|i| {
            let s = -long + step * (i as f32 + 0.5);
            left(part.at + part.rot * (axis * s)) > 0.0
        })
        .collect();
    if there.iter().all(|t| *t) {
        copy(out, mat, mesh, part, Vec3::ZERO, Quat::IDENTITY, 1.0);
        return true;
    }
    let (tint, dye) = (out.tint, out.dye);
    let thick = h * (Vec3::ONE - axis);
    let mut any = false;
    let mut i = 0;
    while i < n {
        if !there[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && there[i] {
            i += 1;
        }
        let (a, c) = (-long + step * start as f32, -long + step * i as f32);
        if c - a < 0.3 {
            continue;
        }
        any = true;
        out.dyed(dye, tint);
        let mid = part.at + part.rot * (axis * ((a + c) * 0.5));
        match part.kind {
            Kind::Rod => out.rod(
                mat,
                part.at + part.rot * (axis * a),
                part.at + part.rot * (axis * c),
                thick.max_element(),
                6,
            ),
            _ => {
                out.bevel(mat, thick * 2.0 + axis * (c - a), mid, part.rot);
            }
        }
        // A broken end is splinters, not a saw cut.
        for (end, way, broken) in [(a, -1.0f32, start > 0), (c, 1.0, i < n)] {
            if !broken || masonry(mat) {
                continue;
            }
            let (u, v) = match axis {
                Vec3::X => (Vec3::Y, Vec3::Z),
                Vec3::Y => (Vec3::X, Vec3::Z),
                _ => (Vec3::X, Vec3::Y),
            };
            let (wu, wv) = ((h * u).length(), (h * v).length());
            for k in 0..3 {
                let far = rng.range(0.05, 0.3);
                let across = u * (wu * (k as f32 - 1.0) * 0.62) + v * (wv * rng.s() * 0.4);
                out.dyed(dye, tint * 1.25);
                out.cube_r(
                    mat,
                    u * (wu * 0.6) + v * (wv * rng.range(0.6, 1.4)) + axis * (far + 0.06),
                    part.at + part.rot * (across + axis * (end + way * (far * 0.5 - 0.03))),
                    part.rot,
                );
            }
        }
    }
    any
}

/// A mass of rubble (the fill of a gatehouse), in columns as high as each still stands.
fn mass(out: &mut Builder, mat: Mat, part: &Part, left: &dyn Fn(Vec3) -> f32, rng: &Rng) {
    let h = part.half;
    let (nx, nz) = (
        ((h.x / 0.3).round() as usize).clamp(1, 24),
        ((h.z / 0.3).round() as usize).clamp(1, 24),
    );
    let (dx, dz) = (h.x * 2.0 / nx as f32, h.z * 2.0 / nz as f32);
    let mut tops = Vec::with_capacity(nx * nz);
    for i in 0..nx {
        for k in 0..nz {
            let (x, z) = (dx * (i as f32 + 0.5) - h.x, dz * (k as f32 + 0.5) - h.z);
            let mut y = 0.0;
            while y < h.y * 2.0 && left(part.at + part.rot * Vec3::new(x, y - h.y, z)) > 0.0 {
                y += 0.15;
            }
            tops.push((x, z, y));
        }
    }
    if tops.iter().all(|t| t.2 >= h.y * 2.0) {
        out.cube_r(mat, h * 2.0, part.at, part.rot);
        return;
    }
    for (x, z, y) in tops {
        if y > 0.0 {
            let y = (y + rng.s() * 0.14).min(h.y * 2.0);
            let at = part.at + part.rot * Vec3::new(x, y * 0.5 - h.y, z);
            out.cube_r(mat, Vec3::new(dx, y, dz), at, part.rot);
        }
    }
}

/// A round tower's core, hollow, as high round its ring as it still stands.
fn drum(out: &mut Builder, mat: Mat, part: &Part, left: &dyn Fn(Vec3) -> f32) {
    use std::f32::consts::TAU;
    const N: usize = 24;
    const THICK: f32 = 0.55;
    let (r, half) = (part.half.x, part.half.y);
    let foot = part.at - Vec3::Y * half;
    let top = |a: f32| {
        let q = foot + Vec3::new(a.cos() * r, 0.0, -a.sin() * r);
        let mut y = 0.0;
        while y < half * 2.0 && left(q + Vec3::Y * y) > 0.0 {
            y += 0.2;
        }
        y.min(half * 2.0)
    };
    for i in 0..N {
        let a = TAU * (i as f32 + 0.5) / N as f32;
        let mid = r - THICK * 0.5;
        let w = 2.0 * r * (TAU / N as f32 * 0.5).tan() + 0.02;
        let (h0, h1) = (top(a - TAU / N as f32 * 0.5), top(a + TAU / N as f32 * 0.5));
        let rot = Quat::from_rotation_y(a + std::f32::consts::FRAC_PI_2);
        // (Seen from outside, the ring runs from h1 on the left to h0 on the right or the
        // other way about: the frame's X runs with the angle.)
        let poly = [
            Vec2::new(-w * 0.5, 0.0),
            Vec2::new(w * 0.5, 0.0),
            Vec2::new(w * 0.5, h1.max(0.05)),
            Vec2::new(-w * 0.5, h0.max(0.05)),
        ];
        out.prism(
            mat,
            &poly,
            THICK,
            foot + Vec3::new(a.cos() * mid, 0.0, -a.sin() * mid),
            rot,
        );
    }
}

/// The rafters and the ridge under a roof's boards, which show once those are gone.
fn rafters(out: &mut Builder, part: &Part, outline: &[Vec2], wreck: &Wreck, rng: &Rng) {
    if part.half.z > 0.12 || wreck.how < 0.08 {
        return;
    }
    let (lo, hi) = outline.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| {
        (lo.min(*p), hi.max(*p))
    });
    let deep = -part.half.z - 0.075;
    let n = ((hi.x - lo.x) / 0.62).round().max(1.0) as usize;
    let mut timbers: Vec<(Vec3, Vec3)> = Vec::new();
    for i in 0..n {
        let x = lo.x + (hi.x - lo.x) * (i as f32 + 0.5) / n as f32;
        // As far up as the slope is wide there.
        let mut top = lo.y;
        while top < hi.y && inside(outline, Vec2::new(x, top + 0.1)) > -0.02 {
            top += 0.1;
        }
        if top - lo.y > 0.4 {
            timbers.push((
                Vec3::new(x, (lo.y + top) * 0.5, deep),
                Vec3::new(0.05, (top - lo.y) * 0.5, 0.07),
            ));
        }
    }
    // Battens across them, where the tiles hung.
    let rows = ((hi.y - lo.y) / 0.95).round().max(1.0) as usize;
    for j in 0..rows {
        let y = lo.y + (hi.y - lo.y) * (j as f32 + 0.5) / rows as f32;
        let mut span = (f32::MAX, f32::MIN);
        for k in 0..=40 {
            let x = lo.x + (hi.x - lo.x) * k as f32 / 40.0;
            if inside(outline, Vec2::new(x, y)) >= -0.01 {
                span = (span.0.min(x), span.1.max(x));
            }
        }
        if span.1 - span.0 > 0.5 {
            timbers.push((
                Vec3::new((span.0 + span.1) * 0.5, y, deep + 0.05),
                Vec3::new((span.1 - span.0) * 0.5, 0.035, 0.03),
            ));
        }
    }
    for (at, half) in timbers {
        if rng.f() < wreck.how * wreck.how * 0.5 {
            continue;
        }
        out.vary(0.16);
        out.tint *= 0.8;
        let beam = Part {
            mesh: 0,
            vertices: 0..0,
            indices: 0..0,
            at: part.at + part.rot * at,
            rot: part.rot,
            half,
            tint: out.tint,
            kind: Kind::Box,
        };
        let rafter = half.y > half.x;
        // A rafter hangs on its foot: above its first break there is nothing left of it. A
        // batten needs rafters to lie on.
        let mut reach = half.y;
        if rafter {
            let up = |y: f32| beam.at + beam.rot * (Vec3::Y * y);
            let steps = (half.y * 2.0 / 0.15).ceil() as usize;
            reach = (0..=steps)
                .map(|k| -half.y + half.y * 2.0 * k as f32 / steps as f32)
                .find(|y| wreck.left(Class::Rafter, up(*y)) <= 0.0)
                .unwrap_or(half.y);
            if reach < -half.y + 0.3 {
                continue;
            }
        }
        let left = |q: Vec3| {
            let up = (beam.rot.inverse() * (q - beam.at)).y;
            if rafter {
                reach - up + 0.01
            } else {
                wreck.left(Class::Roof, q) + 0.12
            }
        };
        // (A whole one has no mesh of its own to be copied from.)
        let whole = {
            let axis = if half.x > half.y { Vec3::X } else { Vec3::Y };
            let long = half.max_element();
            (0..=8).all(|k| {
                let s = long * (k as f32 / 4.0 - 1.0) * 0.98;
                left(beam.at + beam.rot * (axis * s)) > 0.0
            })
        };
        if whole {
            out.cube_r(Mat::Beam, half * 2.0, beam.at, beam.rot);
        } else {
            snap(out, Mat::Beam, &Mesh::default(), &beam, &left, rng);
        }
    }
    out.plain();
}

/// Moss on what faces the sky and damp at the foot of the walls, in the parts' own colours.
fn green(out: &mut Builder, wreck: &Wreck, p: &KitPiece) {
    const MOSS: Vec3 = Vec3::new(0.52, 0.72, 0.26);
    if wreck.green <= 0.0 {
        return;
    }
    let roof = catalog::find(&p.piece).is_some_and(|c| c.group == ROOFS);
    for (mat, _, mesh) in &mut out.meshes {
        if matches!(mat, Mat::Moss | Mat::Glass) {
            continue;
        }
        for v in &mut mesh.vertices {
            let w = wreck.place(Vec3::from(v.position));
            let up = v.normal[1].clamp(0.0, 1.0);
            let damp = 0.75 * (1.0 - ramp(0.1, 1.3, w.y));
            let sky = if roof { up * 0.8 } else { up };
            let much = wreck.moss(w) * (0.12 + sky.max(damp)).min(1.0);
            let c = Vec3::new(v.color[0], v.color[1], v.color[2]);
            let c = c.lerp(c * MOSS, much);
            v.color = [c.x, c.y, c.z, v.color[3]];
        }
    }
}

/// How far a point of the ground is from the line of this piece's walls, for the pieces that
/// have walls standing on the ground.
fn line(p: &KitPiece, wreck: &Wreck) -> Option<(Vec2, bool)> {
    if wreck.at.y > 1.0 {
        return None;
    }
    let s = p.size();
    let group = catalog::find(&p.piece).map_or("", |c| c.group);
    match p.piece.as_str() {
        "tower" => Some((Vec2::splat(s.x * 0.5), true)),
        "curtain" | "gatehouse" => Some((Vec2::new(s.x * 0.5, s.z * 0.5), false)),
        "wall" | "window" | "door" | "shop" | "half" | "arch" if group == WALLS => {
            Some((Vec2::new(s.x * 0.5, p.style.thickness() * 0.5), false))
        }
        _ => None,
    }
}

/// What fell, at the foot of the wall it fell from: a heap, stones and timbers on it and grass.
fn foot(
    out: &mut Builder,
    b: &Builder,
    p: &KitPiece,
    wreck: &Wreck,
    fell: &[(Mat, Dye, usize)],
    rng: &Rng,
) {
    /// How far from a wall its stones roll, meters.
    const REACH: f32 = 3.1;
    let ground = -wreck.at.y;
    let parts = b.parts.as_deref().unwrap_or_default();
    let lies = |out: &mut Builder, t: (Mat, Dye, usize), at: Vec3, turn: Quat, share: f32| {
        let part = &parts[t.2];
        out.dye = t.1;
        let mesh = &b.meshes[part.mesh].2;
        copy(out, t.0, mesh, part, at - part.at, turn, share);
    };
    let tumbled = |much: f32| {
        Quat::from_rotation_y(rng.f() * std::f32::consts::TAU)
            * Quat::from_rotation_x(rng.s() * much)
            * Quat::from_rotation_z(rng.s() * much)
    };
    if p.piece == "roof" {
        // Tiles and rafters lie on the floor under their hole.
        let floor = ground + 0.13;
        let tiles: Vec<_> = fell
            .iter()
            .filter(|(_, _, n)| parts[*n].half.max_element() < 0.5)
            .collect();
        let few = (tiles.len() as f32 * 0.25).min(90.0) as usize;
        for _ in 0..few {
            let t = tiles[rng.pick(tiles.len())];
            let part = &parts[t.2];
            let q = part.at + Vec3::new(rng.s(), 0.0, rng.s()) * 0.6;
            let w = wreck.place(q);
            if w.x.abs() > wreck.of.x - 0.4 || w.z.abs() > wreck.of.z - 0.4 {
                continue;
            }
            // (Laid flat first: its slope comes off.)
            let flat = tumbled(0.22) * part.rot.inverse();
            let at = Vec3::new(q.x, floor + rng.f() * 0.05, q.z);
            lies(out, *t, at, flat, 1.0);
        }
        let s = p.size();
        for _ in 0..(wreck.how * 7.0) as usize {
            let long = rng.range(0.6, 1.5);
            let at = Vec3::new(
                rng.s() * (s.x * 0.5 - 0.9).max(0.1),
                floor,
                rng.s() * (s.z * 0.5 - 0.9).max(0.1),
            );
            let pitch = rng.range(0.03, 0.55);
            let way = Quat::from_rotation_y(rng.f() * std::f32::consts::TAU)
                * Quat::from_rotation_z(pitch);
            out.vary(0.2);
            out.tint *= 0.75;
            out.bevel(
                Mat::Beam,
                Vec3::new(long * 2.0, 0.13, 0.1),
                at + way * (Vec3::X * long) + Vec3::Y * 0.05,
                way,
            );
        }
        out.plain();
        return;
    }
    let Some((size, round)) = line(p, wreck) else {
        return;
    };
    // How far from the wall's line, and the spot on that line nearest to a point.
    let near = |q: Vec2| -> (f32, Vec2) {
        if round {
            let r = q.length();
            let on = q.normalize_or(Vec2::X) * (size.x - 0.3);
            ((r - (size.x - 0.3)).abs() - 0.35, on)
        } else {
            // (Past its ends it falls off as it does before the wall.)
            let x = q.x.clamp(-size.x, size.x);
            let off = Vec2::new(q.x - x, (q.y.abs() - size.y).max(0.0));
            (off.length(), Vec2::new(x, 0.0))
        }
    };
    let heap = |q: Vec2| -> f32 {
        let (off, on) = near(q);
        let along = if round {
            on.perp().normalize_or(Vec2::X)
        } else {
            Vec2::X
        };
        wreck.heap(
            wreck.place(Vec3::new(q.x, 0.0, q.y)),
            wreck.place(Vec3::new(on.x, 0.0, on.y)),
            wreck.turn * Vec3::new(along.x, 0.0, along.y),
            off.max(0.0),
        )
    };
    // A house's floor lies higher than the ground outside.
    let inner = catalog::find(&p.piece).is_some_and(|c| c.group == WALLS);
    let lift = |q: Vec2| if inner && q.y < 0.0 { 0.12 } else { 0.0 };
    if wreck.how > 0.05 {
        let (hx, hz) = if round {
            (size.x + REACH, size.x + REACH)
        } else {
            (size.x + REACH * 0.7, size.y + REACH)
        };
        let (nx, nz) = (
            ((hx * 2.0 / 0.4).ceil() as usize).clamp(4, 40),
            ((hz * 2.0 / 0.4).ceil() as usize).clamp(8, 40),
        );
        let high = |u: f32, v: f32| {
            let q = Vec2::new((u * 2.0 - 1.0) * hx, (v * 2.0 - 1.0) * hz);
            let h = heap(q);
            // (Sunk where nothing lies, so that its rim does not show.)
            Vec3::new(
                q.x,
                ground + lift(q) + h - 0.07 * (1.0 - ramp(0.04, 0.2, h)),
                q.y,
            )
        };
        let shade = |at: Vec3| {
            let w = wreck.place(at);
            let speck = 0.75 + 0.5 * noise(w / 0.16, wreck.k + 20);
            let g = ramp(
                0.3,
                0.75,
                noise(w / 0.9, wreck.k + 21) + 0.6 * wreck.green - 0.25,
            );
            // (Grass has it from the rim inwards.)
            let rim = 1.0 - ramp(0.04, 0.36, at.y - ground - lift(Vec2::new(at.x, at.z)));
            let g = g.max(rim) * wreck.green.max(rim * 0.6);
            Vec3::new(0.78, 0.7, 0.58).lerp(Vec3::new(0.4, 0.72, 0.1), g) * speck
        };
        let any = (0..=nx)
            .flat_map(|i| (0..=nz).map(move |j| (i, j)))
            .any(|(i, j)| {
                let q = Vec2::new(
                    (i as f32 / nx as f32 * 2.0 - 1.0) * hx,
                    (j as f32 / nz as f32 * 2.0 - 1.0) * hz,
                );
                heap(q) > 0.08
            });
        if any {
            out.plain();
            let m = sheet(nx, nz, &high, &shade);
            out.add(Mat::Gravel, &m, Vec3::ZERO, Quat::IDENTITY);
            // Something to stumble over.
            let steps = (size.x * 2.0 / 0.9).ceil().max(1.0) as usize;
            for i in 0..steps {
                let x = -size.x + size.x * 2.0 * (i as f32 + 0.5) / steps as f32;
                for (z, wide) in [(size.y + 0.45, 0.9f32), (-size.y - 0.45, 0.9)] {
                    let q = Vec2::new(x, z);
                    let h = heap(q) * 0.8;
                    if !round && h > 0.12 {
                        out.solid(
                            Mat::Gravel,
                            Vec3::new(size.x * 2.0 / steps as f32, h + 0.3, wide),
                            Vec3::new(x, ground + lift(q) + h * 0.5 - 0.15, z),
                            Quat::IDENTITY,
                        );
                    }
                }
            }
        }
    }
    // Stones and timbers on it.
    let lumps: Vec<_> = fell
        .iter()
        .filter(|(m, _, n)| {
            let h = parts[*n].half;
            let m = m.whole();
            (masonry(m) || matches!(m, Mat::Beam | Mat::Lacquer | Mat::LacquerRed))
                && h.max_element() < 1.3
                && h.min_element() > 0.03
        })
        .collect();
    let most = if round { 150.0 } else { 26.0 * size.x.max(1.0) };
    let few = (lumps.len() as f32 * 0.5).min(most) as usize;
    // Whole stones, and twice as many bits of them.
    for i in 0..few * 3 {
        let t = lumps[rng.pick(lumps.len())];
        let part = &parts[t.2];
        let share = if i < few { 1.0 } else { rng.range(0.22, 0.6) };
        let far = (-(rng.f().max(0.02)).ln() * 0.85).min(REACH - 0.4);
        let side = if rng.f() < 0.6 { 1.0f32 } else { -1.0 };
        let q = if round {
            let way = Vec2::new(part.at.x, part.at.z).normalize_or(Vec2::X);
            let r = if side > 0.0 {
                size.x + far
            } else {
                (size.x - 0.9 - far).max(0.2)
            };
            way * r + Vec2::new(rng.s(), rng.s()) * 0.3
        } else {
            Vec2::new(
                (part.at.x + rng.s() * 0.7).clamp(-size.x, size.x),
                side * (size.y + 0.12 + far),
            )
        };
        // Long ones lie down, small ones lie as they fell.
        let h = part.half;
        let long = h.max_element();
        let turn = if long > 0.45 {
            tumbled(0.25) * part.rot.inverse()
        } else {
            tumbled(1.2) * part.rot.inverse()
        };
        let y = ground + lift(q) + heap(q) + h.min_element() * share * rng.range(0.1, 0.9);
        lies(out, *t, Vec3::new(q.x, y, q.y), turn, share);
    }
    // Grass comes up between them.
    let tufts = (wreck.green * if round { 150.0 } else { 24.0 * size.x }) as usize;
    for _ in 0..tufts {
        let far = rng.f() * rng.f() * 2.7;
        let side = if rng.f() < 0.62 { 1.0f32 } else { -1.0 };
        let q = if round {
            Vec2::from_angle(rng.f() * std::f32::consts::TAU) * (size.x + 0.05 + far)
        } else {
            Vec2::new(rng.s() * size.x, side * (size.y + 0.05 + far))
        };
        let h = heap(q);
        if side < 0.0 && !round && wreck.how < 0.3 && inner {
            continue;
        }
        tuft(
            out,
            Vec3::new(q.x, ground + lift(q) + h - 0.03, q.y),
            rng.range(0.16, 0.5),
            rng,
        );
    }
    out.plain();
}

/// A one-sided sheet of `n` by `m` cells through `at`, coloured by the place.
fn sheet(n: usize, m: usize, at: &dyn Fn(f32, f32) -> Vec3, shade: &dyn Fn(Vec3) -> Vec3) -> Mesh {
    let mut mesh = Mesh::default();
    let e = 0.012;
    for j in 0..=m {
        for i in 0..=n {
            let (u, v) = (i as f32 / n as f32, j as f32 / m as f32);
            let across = at(u + e, v) - at(u - e, v);
            let down = at(u, v + e) - at(u, v - e);
            let p = at(u, v);
            let mut vertex = Vertex::new(
                p,
                down.cross(across).normalize_or(Vec3::Y),
                Vec2::new(p.x, p.z),
            );
            let c = shade(p);
            vertex.color = [c.x, c.y, c.z, 1.0];
            mesh.vertices.push(vertex);
        }
    }
    let row = n as u32 + 1;
    for j in 0..m as u32 {
        for i in 0..n as u32 {
            let a = j * row + i;
            let (b, c, d) = (a + 1, a + row, a + row + 1);
            mesh.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    mesh
}

/// A tuft of grass: a dozen blades from one root, bent over.
fn tuft(out: &mut Builder, at: Vec3, tall: f32, rng: &Rng) {
    let mut m = Mesh::default();
    let ripe = rng.f();
    for _ in 0..11 {
        let a = rng.f() * std::f32::consts::TAU;
        let way = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-a.sin(), 0.0, a.cos());
        let (h, out_by) = (tall * rng.range(0.5, 1.0), tall * rng.range(0.1, 0.55));
        let foot = way * (0.05 * rng.f());
        let wide = rng.range(0.005, 0.011);
        let mid = foot + way * (out_by * 0.35) + Vec3::Y * (h * 0.62);
        let tip = foot + way * out_by + Vec3::Y * h;
        let base = m.vertices.len() as u32;
        let n = (Vec3::Y * 0.6 + way * 0.8).normalize();
        let tone = Vec3::new(0.9, 1.0, 0.7).lerp(Vec3::new(1.5, 1.25, 0.8), ripe * rng.f());
        for (p, dark) in [
            (foot - side * wide, 0.55),
            (foot + side * wide, 0.55),
            (mid - side * (wide * 0.8), 1.0),
            (mid + side * (wide * 0.8), 1.0),
            (tip, 1.25),
        ] {
            let c = tone * dark;
            let mut v = Vertex::new(p, n, Vec2::ZERO);
            v.color = [c.x, c.y, c.z, 1.0];
            m.vertices.push(v);
        }
        for t in [[0u32, 1, 2], [1, 3, 2], [2, 3, 4]] {
            m.indices.extend(t.iter().map(|i| base + i));
            m.indices.extend(t.iter().rev().map(|i| base + i));
        }
    }
    out.plain();
    out.add(Mat::Sedge, &m, at, Quat::IDENTITY);
}

/// Ivy up the walls that stand: clumps of leaves drawn on small bent cards.
fn ivy(out: &mut Builder, p: &KitPiece, wreck: &Wreck, rng: &Rng) {
    const STEP: f32 = 0.33;
    if wreck.green < 0.15 {
        return;
    }
    let s = p.size();
    let group = catalog::find(&p.piece).map_or("", |c| c.group);
    let key = p.piece.as_str();
    // Its faces: where they are, which way they look, how wide and high.
    let mut faces: Vec<(Vec3, f32, f32, f32)> = Vec::new();
    match key {
        "wall" | "window" | "door" | "half" if group == WALLS => {
            let t = p.style.thickness() * 0.5;
            let h = if key == "half" { 1.1 } else { s.y };
            faces.push((Vec3::Z * t, 0.0, s.x, h));
            if wreck.how > 0.35 {
                faces.push((Vec3::NEG_Z * t, std::f32::consts::PI, s.x, h));
            }
        }
        "curtain" | "gatehouse" => {
            faces.push((Vec3::Z * (s.z * 0.5), 0.0, s.x, s.y));
            faces.push((Vec3::NEG_Z * (s.z * 0.5), std::f32::consts::PI, s.x, s.y));
        }
        "tower" => {
            let r = s.x * 0.5;
            let n = 14;
            for i in 0..n {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                let wide = std::f32::consts::TAU * r / n as f32;
                faces.push((Vec3::new(a.sin(), 0.0, a.cos()) * r, a, wide, s.y));
            }
        }
        _ => return,
    }
    let doorway = matches!(key, "door" | "gatehouse");
    for (at, yaw, wide, high) in faces {
        let rot = Quat::from_rotation_y(yaw);
        let (nx, ny) = (
            (wide / STEP).ceil().max(1.0) as usize,
            (high / STEP).ceil().max(1.0) as usize,
        );
        for j in 0..ny {
            for i in 0..nx {
                let x = (i as f32 + 0.5 + rng.s() * 0.45) / nx as f32 * wide - wide * 0.5;
                let y = (j as f32 + 0.5 + rng.s() * 0.45) / ny as f32 * high;
                let q = at + rot * Vec3::new(x, y, 0.0);
                let grows = wreck.ivy(wreck.place(q));
                let (wide, tall) = if key == "door" {
                    (0.95, 2.5)
                } else {
                    (2.0, 5.2)
                };
                if grows <= 0.0 || (doorway && x.abs() < wide && y < tall) {
                    continue;
                }
                if key == "window" && x.abs() < 0.55 && (1.0..2.2).contains(&y) && rng.f() < 0.7 {
                    continue;
                }
                let wall = if p.style == Style::Stone || p.style == Style::Castle {
                    Class::Wall
                } else {
                    Class::Frame
                };
                if wreck.left(wall, q) < 0.05 {
                    continue;
                }
                let size = rng.range(0.34, 0.56) * (0.7 + 0.5 * ramp(0.0, 0.25, grows));
                let turn = rot
                    * Quat::from_rotation_y(rng.s() * 0.42)
                    * Quat::from_rotation_x(rng.range(-0.38, 0.12))
                    * Quat::from_rotation_z(rng.s() * 0.9);
                let off = rot * Vec3::Z * rng.range(0.035, 0.11);
                let light = rng.range(0.75, 1.3) * (0.85 + 0.3 * y / high);
                let art = Art::Ivy(rng.pick(2) as u8);
                out.card(art, q + off, turn, Vec2::splat(size), light);
            }
        }
    }
    out.plain();
}

/// The colliders of what is left: the piece's own boxes, cut in cells of half a meter.
fn solids(out: &mut Builder, b: &Builder, p: &KitPiece, wreck: &Wreck) {
    const STEP: f32 = 0.5;
    for s in &b.solids {
        let class = class(p, s.mat);
        let left = |q: Vec3| wreck.left(class, q);
        if class == Class::Base {
            out.solids.push(*s);
            continue;
        }
        let part = Part {
            mesh: 0,
            vertices: 0..0,
            indices: 0..0,
            at: s.center,
            rot: s.rot,
            half: s.half,
            tint: Vec3::ONE,
            kind: Kind::Box,
        };
        let (rot, h) = lie(&part);
        let (nx, ny) = (
            ((h.x * 2.0 / STEP).round() as usize).clamp(1, 40),
            ((h.y * 2.0 / STEP).round() as usize).clamp(1, 40),
        );
        let (dx, dy) = (h.x * 2.0 / nx as f32, h.y * 2.0 / ny as f32);
        let mut runs: Vec<(usize, usize, usize, usize)> = Vec::new();
        for j in 0..ny {
            let there = |i: usize| {
                let q = Vec3::new(
                    -h.x + dx * (i as f32 + 0.5),
                    -h.y + dy * (j as f32 + 0.5),
                    0.0,
                );
                left(s.center + rot * q) > 0.0
            };
            let mut i = 0;
            while i < nx {
                if !there(i) {
                    i += 1;
                    continue;
                }
                let start = i;
                while i < nx && there(i) {
                    i += 1;
                }
                match runs
                    .iter_mut()
                    .find(|r| r.0 == start && r.1 == i && r.3 == j)
                {
                    Some(r) => r.3 = j + 1,
                    None => runs.push((start, i, j, j + 1)),
                }
            }
        }
        for (i0, i1, j0, j1) in runs {
            let mid = Vec3::new(
                -h.x + dx * (i0 + i1) as f32 * 0.5,
                -h.y + dy * (j0 + j1) as f32 * 0.5,
                0.0,
            );
            out.solids.push(Solid {
                center: s.center + rot * mid,
                rot,
                half: Vec3::new(
                    dx * (i1 - i0) as f32 * 0.5,
                    dy * (j1 - j0) as f32 * 0.5,
                    h.z,
                ),
                mat: s.mat,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::CATALOG;

    fn ruined(key: &str, style: Style, how: f32) -> KitPiece {
        let mut p = KitPiece::new(key, style);
        let s = p.size();
        p.ruin = Ruin {
            how,
            green: 0.8,
            seed: 3,
            at: [0.0; 3],
            turn: 0.0,
            of: [s.x * 0.5, s.y.max(2.0), s.z.max(6.0) * 0.5],
        };
        p
    }

    /// Whatever stands in a house or a castle can fall, as far as it likes: it keeps to its
    /// place, has no broken numbers in it and does not cost many times what it did whole.
    #[test]
    fn everything_in_a_house_can_fall_to_ruin() {
        let groups = [WALLS, ROOFS, CASTLE, catalog::FURNITURE];
        for c in CATALOG.iter().filter(|c| groups.contains(&c.group)) {
            for style in Style::ALL {
                let whole = KitPiece::new(c.key, style).build();
                for how in [0.16, 0.5, 0.95] {
                    let b = ruined(c.key, style, how).build();
                    let most = whole.triangles() * 3 + 16_000;
                    let n = b.triangles();
                    assert!(n <= most, "{} ({style:?}) {how}: {n} triangles", c.key);
                    for (mat, _, mesh) in &b.meshes {
                        for v in &mesh.vertices {
                            let fine = v.position.iter().chain(&v.normal).all(|x| x.is_finite());
                            assert!(fine, "{} ({style:?}) {how}: {mat:?}", c.key);
                        }
                        let n = mesh.vertices.len() as u32;
                        assert!(mesh.indices.iter().all(|i| *i < n));
                    }
                }
            }
        }
    }

    /// The further gone, the lower the walls stand, and nobody walks into a wall that is not
    /// there any more: what is solid falls with what is seen.
    #[test]
    fn walls_come_down_and_what_is_solid_with_them() {
        for (key, style) in [
            ("wall", Style::Stone),
            ("wall", Style::Timber),
            ("curtain", Style::Castle),
            ("tower", Style::Castle),
        ] {
            let stone = |b: &Builder| {
                b.solids
                    .iter()
                    .filter(|s| s.mat != Mat::Gravel)
                    .map(|s| s.half.x * s.half.y * s.half.z)
                    .sum::<f32>()
            };
            let left: Vec<f32> = [0.02, 0.4, 0.7, 1.0]
                .into_iter()
                .map(|how| stone(&ruined(key, style, how).build()))
                .collect();
            assert!(
                left.windows(2).all(|w| w[1] < w[0]),
                "{key} ({style:?}): {left:?}"
            );
            assert!(left[3] < left[0] * 0.35, "{key} ({style:?}): {left:?}");
        }
    }

    /// A break runs on from one wall into the next: two pieces side by side stand as high as
    /// each other where they meet.
    #[test]
    fn a_break_runs_on_into_the_next_wall() {
        let side = |x: f32| {
            let mut r = ruined("wall", Style::Stone, 0.5).ruin;
            r.at = [x, 0.0, 5.0];
            r.of = [8.0, 6.0, 5.0];
            Wreck::new(&r, 3.0, 0.0)
        };
        let (a, b) = (side(-2.0), side(2.0));
        let (qa, qb) = (Vec3::new(2.0, 0.0, 0.0), Vec3::new(-2.0, 0.0, 0.0));
        assert!((a.stands(a.place(qa)) - b.stands(b.place(qb))).abs() < 1e-4);
        let heap = |w: &Wreck, q: Vec3| w.heap(w.place(q), w.place(q), w.turn * Vec3::X, 0.6);
        assert!((heap(&a, qa) - heap(&b, qb)).abs() < 1e-4);
    }

    /// A whole piece is saved without a word of ruin, and one saved before there were ruins
    /// loads whole.
    #[test]
    fn a_whole_piece_says_nothing_of_ruin() {
        let whole = KitPiece::new("wall", Style::Stone);
        let text = serde_json::to_string(&whole).unwrap();
        assert!(!text.contains("ruin"), "{text}");
        assert_eq!(serde_json::from_str::<KitPiece>(&text).unwrap(), whole);
        let fallen = ruined("wall", Style::Stone, 0.5);
        assert_ne!(whole.key(), fallen.key());
        let text = serde_json::to_string(&fallen).unwrap();
        assert_eq!(serde_json::from_str::<KitPiece>(&text).unwrap(), fallen);
    }
}
