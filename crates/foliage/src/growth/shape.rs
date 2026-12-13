//! Drawing a developed plant at any age: every organ alive that day, each grown along its own
//! smooth curve (Hermite for lengths, logistic for fruit), so a plant drawn a moment later has
//! moved on a little and nothing pops in (organs start at size zero where they attach).
//!
//! Stems are tubes along their internodes (bending toward the light, wandering, sagging under
//! what they carry, runners lying along the ground); leaves are real blades, unfolding about the
//! midrib as they grow, toothed, drooping at the tip and yellowing with age; flowers swell from
//! a closed bud, open their petals and drop them; fruit swells from the flower's center and
//! ripens tip first, with seeds on the skin.

use engine_core::math::{Quat, Rng, Vec2, Vec3, Vec4, smoothstep};

use super::develop::{Organ, Skeleton};
use super::graph::{Axis, AxisKind, Flower, Fruit, Leaf, LeafKind, Node, PlantGraph, Tree};
use super::organs;
use super::roots;
use crate::meshgen::MeshBuilder;

pub(super) const UP: Vec3 = Vec3::Y;

/// The meshes of a plant at one age, by material (stems, leaves and sepals, petals, fruit, and
/// a tree's leaf sprays, drawn with its species' spray atlas).
#[derive(Default)]
pub struct GrownMeshes {
    pub stems: MeshBuilder,
    pub leaves: MeshBuilder,
    pub petals: MeshBuilder,
    pub fruit: MeshBuilder,
    pub sprays: MeshBuilder,
    /// Parts that shine (`glow` generators), drawn with the graph's glow material.
    pub glow: MeshBuilder,
    /// Sprays placed while the plant is walked, drawn once its crown's extent is known.
    pending: Vec<Spray>,
}

impl GrownMeshes {
    pub fn triangles(&self) -> usize {
        (self.stems.indices.len()
            + self.leaves.indices.len()
            + self.petals.indices.len()
            + self.fruit.indices.len()
            + self.sprays.indices.len()
            + self.glow.indices.len())
            / 3
    }
}

/// One leaf spray card: from `base` along `dir`, its face toward `up`.
#[derive(Debug, Clone, Copy)]
struct Spray {
    base: Vec3,
    dir: Vec3,
    up: Vec3,
    length: f32,
    color: [f32; 3],
    seed: u64,
}

/// Leaf sprays on a crown's outside face out from it: each card's normal leans toward the
/// direction out of the crown (an ellipsoid round its leaves), so the crown shades as one
/// mass, lit on its sunny side and dark inside, as the library trees' cards are.
const SPRAY_CROWN_NORMAL: f32 = 0.65;
/// Width of a spray card over its length.
const SPRAY_ASPECT: f32 = 0.8;
/// Share of a spray card's cell the painted leaves cover.
const SPRAY_COVER: f32 = 0.22;
/// The atlas cells holding twig sprays (the third holds a rosette seen end on).
const SPRAY_CELLS: [usize; 3] = [0, 1, 3];

/// Draw the sprays `out` collected, shaded against the crown they make up.
fn draw_sprays(out: &mut GrownMeshes, near: bool) {
    let sprays = std::mem::take(&mut out.pending);
    if sprays.is_empty() {
        return;
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for s in &sprays {
        let tip = s.base + s.dir * s.length;
        lo = lo.min(s.base.min(tip));
        hi = hi.max(s.base.max(tip));
    }
    let center = (lo + hi) * 0.5;
    let half = ((hi - lo) * 0.5).max(Vec3::splat(0.3));
    let kind = crate::meshgen::textures::LeafKind::Lobed;
    // Near: folded across (three columns) and drooping (a bend at the middle row's ends).
    let (cols, rows) = if near { (3u32, 2u32) } else { (2, 2) };
    for s in &sprays {
        let g = s.dir.normalize_or(UP);
        let face = (s.up - g * s.up.dot(g)).normalize_or(perpendicular(g));
        let u = g.cross(face);
        let w = s.length * SPRAY_ASPECT;
        let cell = SPRAY_CELLS[(s.seed >> 20) as usize % SPRAY_CELLS.len()];
        let (uv0, uv1) = crate::meshgen::textures::atlas_cell(kind, cell);
        let mirror = (s.seed >> 30) & 1 == 1;
        // A gentle fold along the twig and droop toward the tip, near.
        let (fold, droop) = (0.18 * w, 0.12 * s.length);
        let mut pts = Vec::with_capacity((cols * rows) as usize);
        for r in 0..rows {
            let t = r as f32 / (rows - 1) as f32;
            for k in 0..cols {
                let x = k as f32 / (cols - 1) as f32 - 0.5;
                let bend = if near {
                    droop * t * t + fold * x.abs()
                } else {
                    0.0
                };
                let p = s.base + g * (s.length * (t - 0.06)) + u * (w * x) - face * bend;
                let su = if mirror { 0.5 - x } else { x + 0.5 };
                let uv = Vec2::new(
                    uv0.x + (uv1.x - uv0.x) * su,
                    uv0.y + (uv1.y - uv0.y) * (1.0 - t),
                );
                let out_dir = ((p - center) / half).normalize_or(UP);
                // The twig end sits deeper in the foliage than the tip.
                let shade = 0.82 + 0.2 * t;
                pts.push((p, uv, out_dir, shade));
            }
        }
        let color = Vec3::from(s.color);
        for side in [face, -face] {
            let first = out.sprays.vertices.len() as u32;
            for &(p, uv, out_dir, shade) in &pts {
                let mut n = (side * (1.0 - SPRAY_CROWN_NORMAL) + out_dir * SPRAY_CROWN_NORMAL)
                    .normalize_or(side);
                // Never facing away from whoever sees this side.
                let d = n.dot(side);
                if d < 0.25 {
                    n = (n + side * (0.25 - d)).normalize_or(side);
                }
                out.sprays.vertex(p, n, uv, (color * shade).extend(1.0));
            }
            let front = side == face;
            for r in 0..rows - 1 {
                for k in 0..cols - 1 {
                    let a = first + r * cols + k;
                    let (b, c, d) = (a + 1, a + cols + 1, a + cols);
                    if front {
                        out.sprays.tri(a, b, c);
                        out.sprays.tri(a, c, d);
                    } else {
                        out.sprays.tri(a, c, b);
                        out.sprays.tri(a, d, c);
                    }
                }
            }
        }
    }
}

/// Smooth start and finish: 0 before 0, 1 after 1, no jump in size or speed at either end.
pub fn hermite(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Logistic swelling, 0 at 0 and 1 at 1, fastest in the middle (fruit).
pub fn logistic(u: f32) -> f32 {
    let l = |x: f32| 1.0 / (1.0 + (-9.0 * (x - 0.5)).exp());
    ((l(u.clamp(0.0, 1.0)) - l(0.0)) / (l(1.0) - l(0.0))).clamp(0.0, 1.0)
}

/// An axis as grown on the day drawn: its node points with their direction, a normal carried
/// along it (for turning children around it) and radii.
#[derive(Debug, Clone, Default)]
pub(super) struct Grown {
    pub(super) points: Vec<Vec3>,
    pub(super) tangents: Vec<Vec3>,
    pub(super) normals: Vec<Vec3>,
    pub(super) radii: Vec<f32>,
    /// Which way is out of what the axis lies on (a climber's support, the ground under a
    /// creeper), per point; empty for a free axis. What grows on it stands out that way.
    pub(super) outward: Vec<Vec3>,
}

impl Grown {
    fn at(&self, node: u32) -> (Vec3, Vec3, Vec3, f32) {
        let i = (node as usize).min(self.points.len().saturating_sub(1));
        (
            self.points[i],
            self.tangents[i],
            self.normals[i],
            self.radii[i],
        )
    }

    /// As [`Self::at`], `back` of the way down the internode below the node.
    fn at_back(&self, node: u32, back: f32) -> (Vec3, Vec3, Vec3, f32) {
        let i = (node as usize).min(self.points.len().saturating_sub(1));
        if back <= 0.0 || i == 0 {
            return self.at(node);
        }
        let (j, t) = (i - 1, back.min(1.0));
        let n = self.normals[i].lerp(self.normals[j], t);
        (
            self.points[i].lerp(self.points[j], t),
            self.tangents[i]
                .lerp(self.tangents[j], t)
                .normalize_or(self.tangents[i]),
            n.normalize_or(self.normals[i]),
            self.radii[i] + (self.radii[j] - self.radii[i]) * t,
        )
    }
}

/// Any vector at right angles to `v`.
pub(super) fn perpendicular(v: Vec3) -> Vec3 {
    let a = if v.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
    v.cross(a).normalize()
}

pub(super) fn rotate(v: Vec3, axis: Vec3, angle: f32) -> Vec3 {
    if axis.length_squared() < 1e-12 {
        return v;
    }
    Quat::from_axis_angle(axis.normalize(), angle) * v
}

pub(super) fn rgba(c: [f32; 3], a: f32) -> Vec4 {
    Vec4::new(c[0], c[1], c[2], a)
}

pub(super) fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Below this detail a tree is drawn light: fewer, larger leaves of two triangles each, and no
/// twigs thinner than [`LIGHT_TWIG_M`] (a grown oak of 24 years in sprays: 647k triangles at
/// full detail, 192k at 0.3).
pub const LIGHT_TREE: f32 = 0.4;
/// Twigs thinner than this (radius at their base, meters) are left out of a light tree at
/// [`LIGHT_TREE`] (thicker ones further off): under a pixel from where it is drawn light, and its
/// leaves hide them.
pub const LIGHT_TWIG_M: f32 = 0.004;

/// A tree with more leaves than this, drawn leaf by leaf, draws each as a card at any detail.
pub const CROWDED_LEAVES: f32 = 20_000.0;

/// Below this detail a plant is far off, a few pixels of it on screen: strips for fronds, a
/// handful of sides on a body, half the points along a stem.
pub const DISTANT: f32 = 0.18;

/// Whether a stem `r0` thick at its base is too thin to be seen at `detail` (under a pixel
/// across from where that detail is drawn).
pub(super) fn too_thin(r0: f32, detail: f32) -> bool {
    r0 < if detail < DISTANT {
        0.005
    } else if detail < 0.55 {
        0.002
    } else {
        0.0
    }
}

/// The points of a stem kept at `detail`, of `n`: all of them near, every other or third one
/// of a long trailing stem further off, a handful of an upright one from far (the last always).
pub(super) fn kept_points(n: usize, detail: f32, trailing: bool) -> Vec<usize> {
    let stride = if detail < DISTANT {
        if trailing {
            5
        } else {
            n.saturating_sub(1).div_ceil(4).max(1)
        }
    } else if detail < 0.55 && trailing && n > 8 {
        if detail < 0.3 { 3 } else { 2 }
    } else {
        1
    };
    (0..n).filter(|k| k % stride == 0 || k + 1 == n).collect()
}

/// Share of a tree's leaves drawn at `detail`: all of them at `LIGHT_TREE` and up, down to 0.3.
/// Survivors are scaled up so the crown covers as much.
pub fn light_leaf_keep(detail: f32) -> f32 {
    (detail / LIGHT_TREE).clamp(0.3, 1.0)
}

/// How one leaf is drawn: blade detail, the share of leaves kept, whether as a plain card,
/// and, for a tree with [`Tree::leaf_sprays`], how many leaves each spray card stands for.
#[derive(Clone, Copy)]
struct LeafLod {
    detail: f32,
    keep: f32,
    plain: bool,
    spray: u32,
}

/// The plant drawn on day `t` (from 0, the seed). `detail` scales tube sides and blade rows
/// (1 near; 0.5 halves them; trees under [`LIGHT_TREE`] are drawn light).
pub fn grow_meshes(graph: &PlantGraph, sk: &Skeleton, t: f32, detail: f32) -> GrownMeshes {
    let mut out = GrownMeshes::default();
    let n = sk.organs.len();
    let node_of = |o: &Organ| graph.nodes.get(&sk.names[o.node]);
    // Shown: alive, on a shown parent.
    let mut shown = vec![false; n];
    for (i, o) in sk.organs.iter().enumerate() {
        let alive = o.age_at(t).is_some();
        shown[i] = alive && o.parent.is_none_or(|p| shown[p as usize]);
    }
    // What each organ carries (leaves, flowers and fruit at their size today), for sagging.
    let mut load = vec![0.0f32; n];
    for i in (0..n).rev() {
        if !shown[i] {
            continue;
        }
        let o = &sk.organs[i];
        let age = o.age_at(t).unwrap_or(0.0);
        load[i] += match node_of(o) {
            Some(Node::Fruit(f)) => 1.0 * logistic(age / f.swell_days.max(0.1)),
            Some(Node::Flower(f)) => 0.25 * hermite(age / f.bud_days.max(0.1)),
            Some(Node::Leaf(l)) => 0.12 * hermite(age / l.grow_days.max(0.1)),
            _ => 0.0,
        };
        if let Some(p) = o.parent {
            let l = load[i];
            load[p as usize] += l;
        }
    }

    let pipes = tree_radii(graph, sk, t);
    // A tree's thousands of leaves are drawn plainer (lobes and teeth in the texture alone),
    // and a light tree (detail under `LIGHT_TREE`) draws fewer, larger ones.
    let is_tree = matches!(graph.nodes.get(&graph.root), Some(Node::Tree(_)));
    let spray = match graph.nodes.get(&graph.root) {
        Some(Node::Tree(tr)) => tr.leaf_sprays,
        _ => 0,
    };
    // A plant of very many leaves or flowers (a climber, a lupin) draws each one plainer: the
    // eye takes in the mass, not the one leaf.
    let count_of = |is: &dyn Fn(&Node) -> bool| {
        sk.organs
            .iter()
            .filter(|o| node_of(o).is_some_and(is))
            .count() as f32
    };
    let busy = |limit: f32, count: f32| (limit / count.max(1.0)).sqrt().clamp(0.45, 1.0);
    let leaf_detail = if is_tree {
        detail.min(0.25)
    } else {
        detail * busy(300.0, count_of(&|n| matches!(n, Node::Leaf(_))))
    };
    let flowers = count_of(&|n| matches!(n, Node::Flower(_)));
    let flower_detail = if is_tree {
        // A tree's hundreds of flowers are drawn light, its thousands as a few triangles
        // each: nobody stands a hand's width from a crown.
        detail * (24.0 / flowers.max(1.0)).sqrt().clamp(0.25, 1.0)
    } else {
        detail * busy(36.0, flowers)
    };
    let body_detail = detail * busy(24.0, count_of(&|n| matches!(n, Node::Body(_))));
    // Far off, a plant of many leaves or flowers (a climber, an umbel) keeps a share of them,
    // each drawn larger, as a light tree does.
    let massed = |limit: f32, is: &dyn Fn(&Node) -> bool| {
        if detail >= 0.55 {
            return 1.0;
        }
        // From the middle distance, three times what is kept from far.
        let limit = if detail >= 0.3 { limit * 3.0 } else { limit };
        let count = count_of(is);
        let limit = if detail < DISTANT { limit * 0.5 } else { limit };
        if count > limit {
            (limit / count).max(0.1)
        } else {
            1.0
        }
    };
    // A tree drawn leaf by leaf with tens of thousands of them draws each as a folded card
    // from near too: the eye takes in the crown.
    let crowded =
        is_tree && spray == 0 && count_of(&|n| matches!(n, Node::Leaf(_))) > CROWDED_LEAVES;
    let leaf_keep = if is_tree && spray == 0 {
        // A tree drawn leaf by leaf: a few large leaves stand for its crown from far off.
        (detail / LIGHT_TREE).powi(2).clamp(0.012, 1.0)
    } else if is_tree {
        light_leaf_keep(detail)
    } else if graph.support.is_some() {
        // A climber's leaves are all there is to see of it up a trunk: more of them kept.
        massed(420.0, &|n| matches!(n, Node::Leaf(_)))
    } else {
        massed(140.0, &|n| matches!(n, Node::Leaf(_)))
    };
    // A tree's blossom and fruit, seen from the middle distance, are a few hundred of them
    // and from far a few dozen, each larger: color in the crown, not geometry.
    let tree_keep = |is: &dyn Fn(&Node) -> bool, share: f32| {
        if detail >= 0.55 {
            return 1.0;
        }
        let most = share * if detail >= 0.1 { 240.0 } else { 24.0 };
        (most / count_of(is).max(1.0)).clamp(0.002, 1.0)
    };
    let flower_keep = if is_tree {
        tree_keep(&|n| matches!(n, Node::Flower(_) | Node::Head(_)), 1.0)
    } else {
        massed(60.0, &|n| matches!(n, Node::Flower(_)))
    };
    let fruits = count_of(&|n| matches!(n, Node::Fruit(_)));
    let fruit_detail = if is_tree && fruits > 800.0 {
        // A crown of a thousand berries or pods: two dozen triangles each from near.
        detail * 0.3
    } else {
        detail * busy(40.0, fruits)
    };
    let fruit_keep = if is_tree {
        tree_keep(&|n| matches!(n, Node::Fruit(_)), 1.0)
    } else {
        1.0
    };
    // The stalks of a tree's blossom are too thin to see from there: they are grown (what
    // hangs on them needs its place) and not drawn.
    let mut unseen = MeshBuilder::default();
    let stalks = count_of(&|n| matches!(n, Node::Axis(_)));
    let stalks_unseen = is_tree && (detail < 0.55 || stalks > 600.0);
    let body_keep = if is_tree {
        // A lantern is a body of dozens of triangles even from far: a third as many.
        tree_keep(&|n| matches!(n, Node::Body(_)), 0.33)
    } else {
        massed(60.0, &|n| matches!(n, Node::Body(_)))
    };

    let mut grown: Vec<Option<Grown>> = vec![None; n];
    for i in 0..n {
        if !shown[i] {
            continue;
        }
        let o = &sk.organs[i];
        let age = o.age_at(t).unwrap_or(0.0);
        // Where it grows from and which way; on a standing support (a climber on its trunk),
        // which way is out of it.
        let mut facing = None;
        let (base, dir, side, surface) = match o.parent {
            None => (Vec3::ZERO, UP, Vec3::X, 0.0),
            Some(p) => {
                let Some(g) = &grown[p as usize] else {
                    continue;
                };
                let (pos, tangent, normal, radius) = g.at_back(o.at_node, o.back);
                let binormal = tangent.cross(normal);
                let mut side = normal * o.roll.cos() + binormal * o.roll.sin();
                // On a support, nothing grows into it: sides are folded out of it.
                let at = (o.at_node as usize).min(g.outward.len().saturating_sub(1));
                if let Some(&outward) = g.outward.get(at) {
                    let into = side.dot(outward);
                    if into < 0.0 {
                        side -= outward * (2.0 * into);
                    }
                    side = (side + outward * 0.6).normalize_or(outward);
                    // (A clinger's: a twiner holds its leaves out from its winding.)
                    let clinging = matches!(
                        node_of(&sk.organs[p as usize]),
                        Some(Node::Axis(a)) if a.twine == 0.0
                    );
                    if clinging && outward.y.abs() < 0.5 {
                        facing = Some(outward);
                    }
                }
                // What carries straight on along its parent sits on its axis, not its skin.
                let radius = if o.angle.abs() < 0.02 { 0.0 } else { radius };
                if o.upright {
                    (pos, UP, side, 0.0)
                } else {
                    let dir = (tangent * o.angle.cos() + side * o.angle.sin()).normalize();
                    (pos, dir, side, radius)
                }
            }
        };
        let base = base + side * surface * 0.8;
        match node_of(o) {
            Some(Node::Axis(a)) => {
                let stems = if stalks_unseen {
                    unseen.vertices.clear();
                    unseen.indices.clear();
                    &mut unseen
                } else if a.glow {
                    &mut out.glow
                } else {
                    &mut out.stems
                };
                let g = match a.kind {
                    AxisKind::Vine | AxisKind::Hanging | AxisKind::Root => organs::grow_trailing(
                        a,
                        o,
                        age,
                        base,
                        dir,
                        side,
                        graph.support,
                        detail,
                        stems,
                    ),
                    _ => grow_axis(a, o, age, base, dir, side, load[i], detail, stems),
                };
                grown[i] = Some(g);
            }
            Some(Node::Tree(tr)) => {
                let g = grow_shoot(tr, o, t, base, dir, side, &pipes[i], detail, &mut out.stems);
                grown[i] = Some(g);
            }
            Some(Node::Leaf(l)) => {
                let lod = LeafLod {
                    detail: leaf_detail,
                    keep: leaf_keep,
                    plain: is_tree && (detail < LIGHT_TREE || crowded),
                    spray,
                };
                leaf(l, o, age, base, dir, side, facing, lod, &mut out)
            }
            Some(Node::Flower(f)) => flower(
                f,
                o,
                age,
                base,
                dir,
                side,
                flower_detail,
                flower_keep,
                &mut out,
            ),
            Some(Node::Fruit(f)) => fruit(
                f,
                o,
                age,
                base,
                dir,
                side,
                fruit_detail,
                fruit_keep,
                &mut out,
            ),
            Some(Node::Frond(f)) => organs::frond(f, o, age, base, dir, side, detail, &mut out),
            Some(Node::Body(b)) => {
                // Far off, a mass of beads or caps keeps a share of them, each larger.
                let h =
                    (o.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f32 / (1u64 << 24) as f32;
                if h < body_keep {
                    let mut o = o.clone();
                    o.scale /= body_keep.sqrt();
                    let g = organs::body(b, &o, age, base, dir, side, body_detail, &mut out);
                    grown[i] = Some(g);
                }
            }
            Some(Node::Head(h)) => organs::head(h, o, age, base, dir, detail, &mut out),
            None => {}
        }
    }
    // The roots a tree shows above the ground, under its limbs as they stand.
    if let Some(Node::Tree(tr)) = graph.nodes.get(&graph.root)
        && tr.roots.any()
    {
        let tree_node = sk.names.iter().position(|m| *m == graph.root);
        let mut seed = 0;
        let mut limbs = Vec::new();
        for (i, o) in sk.organs.iter().enumerate() {
            if Some(o.node) != tree_node {
                continue;
            }
            let Some(g) = &grown[i] else {
                continue;
            };
            if o.parent.is_none() {
                seed = o.seed;
            }
            limbs.push(roots::Limb {
                points: &g.points,
                radii: &g.radii,
                trunk: o.parent.is_none(),
            });
        }
        roots::draw(tr, &limbs, seed, detail, &mut out.stems, &mut out.glow);
    }
    draw_sprays(&mut out, detail >= LIGHT_TREE);
    out
}

#[allow(clippy::too_many_arguments)]
fn grow_axis(
    a: &Axis,
    o: &Organ,
    age: f32,
    base: Vec3,
    dir: Vec3,
    side: Vec3,
    load: f32,
    detail: f32,
    stems: &mut MeshBuilder,
) -> Grown {
    let total = o.internodes.len() as u32;
    let laid = ((age / a.plastochron_days.max(1e-3)).floor() as u32 + 1).min(total);
    let mut g = Grown::default();
    let mut p = base;
    let mut d = dir.normalize();
    let mut normal = (side - d * side.dot(d)).normalize_or(perpendicular(d));
    let full: f32 = o.internodes.iter().sum::<f32>().max(1e-3);
    let sag = a.sag * (load / (1.0 + 0.5 * load)).min(1.5);
    let mut ages = Vec::with_capacity(laid as usize + 1);
    g.points.push(p);
    g.tangents.push(d);
    g.normals.push(normal);
    ages.push(age);
    for k in 0..laid {
        let node_age = age - k as f32 * a.plastochron_days;
        let full_len = o.internodes[k as usize];
        let len = full_len * hermite(node_age / a.internode_days.max(1e-3));
        // Bend: the node's own wander, toward the sky, toward horizontal, under the load.
        let (b0, b1) = o.bends[k as usize];
        let binormal = d.cross(normal);
        d = rotate(rotate(d, normal, b0), binormal, b1);
        let f = full_len.max(1e-4);
        d = (d + UP * (a.gravitropism * f)).normalize_or(d);
        if a.plagiotropism != 0.0 {
            let flat = Vec3::new(d.x, 0.0, d.z).normalize_or(side);
            d = (d + (flat - d) * (a.plagiotropism * f * 6.0).min(1.0)).normalize_or(d);
        }
        if sag > 0.0 {
            d = (d - UP * (sag * f / full * 2.0)).normalize_or(d);
        }
        // Carry the normal along (parallel transport).
        normal = (normal - d * normal.dot(d)).normalize_or(perpendicular(d));
        p += d * len;
        if a.kind == AxisKind::Stolon {
            // Runners lie along the ground once they reach it.
            p.y = p.y.max(0.004 * o.scale);
        }
        g.points.push(p);
        g.tangents.push(d);
        g.normals.push(normal);
        ages.push(node_age);
    }
    // Radii: thicker where more has grown above (the pipe model's stand-in), thin while young.
    let grown_nodes = laid as f32;
    let young = hermite(age / a.internode_days.max(1e-3));
    for k in 0..g.points.len() {
        let above = (grown_nodes - k as f32).max(0.0);
        g.radii.push(
            (a.tip_radius_m + a.thickening_m * above.powf(0.7)) * o.scale * (0.3 + 0.7 * young),
        );
    }
    // A rosette is a squat crown, not a stem.
    if a.kind == AxisKind::Rosette {
        // Under its leaves: not seen from far off.
        if detail < DISTANT {
            return g;
        }
        let r = g.radii[0] * 2.5 + 0.004 * o.scale;
        let path = [base - UP * 0.004, base + UP * (0.01 * o.scale * young)];
        let color = rgba(mix3(a.color, a.wood_color, 0.6), 0.3);
        stems.tube(
            &path,
            &[r, r * 0.6],
            6,
            1.0,
            &|_, _| color,
            None,
            Some(&|_| color),
        );
        return g;
    }
    if g.points.len() >= 2 {
        let r0 = g.radii[0];
        // Hair-thin stalks are not worth a triangle from far off.
        if too_thin(r0, detail) {
            return g;
        }
        let sides = if r0 > 0.03 {
            10
        } else if r0 > 0.006 {
            7
        } else if r0 > 0.0012 {
            5
        } else {
            3
        };
        let sides = ((sides as f32 * detail).round() as u32).max(3);
        let colors: Vec<Vec4> = ages
            .iter()
            .enumerate()
            .map(|(k, &na)| {
                let woody = if a.lignify_days > 0.0 {
                    smoothstep(0.0, a.lignify_days, na)
                } else {
                    0.0
                };
                // Still near the ground, swaying higher up.
                let sway = (g.points[k].y / 0.25).clamp(0.15, 1.0);
                rgba(mix3(a.color, a.wood_color, woody), sway)
            })
            .collect();
        let keep = kept_points(g.points.len(), detail, false);
        let points: Vec<Vec3> = keep.iter().map(|&k| g.points[k]).collect();
        let radii: Vec<f32> = keep.iter().map(|&k| g.radii[k]).collect();
        let colors: Vec<Vec4> = keep.iter().map(|&k| colors[k]).collect();
        stems.tube(
            &points,
            &radii,
            sides,
            1.0,
            &|k, _| colors[k],
            None,
            Some(&|_| colors[colors.len() - 1]),
        );
    }
    g
}

/// Radii along every tree shoot on day `t` (empty for other organs), by the pipe model: a
/// node's cross section is the sum of the shoot tips it carries, each pipe `tip_radius_m`
/// across, so the trunk thickens year by year as the crown grows. Wood stays when a branch is
/// shed. A tip fades in over its first internode's growth, so nothing thickens in a jump.
fn tree_radii(graph: &PlantGraph, sk: &Skeleton, t: f32) -> Vec<Vec<f32>> {
    let n = sk.organs.len();
    let mut out = vec![Vec::new(); n];
    let Some(Node::Tree(tr)) = graph.nodes.get(&graph.root) else {
        return out;
    };
    let tree_node = sk.names.iter().position(|m| *m == graph.root);
    let is_shoot = |o: &Organ| Some(o.node) == tree_node;
    let grow = |o: &Organ| {
        o.node_days
            .first()
            .map_or(0.0, |&d| hermite((t - d) / tr.internode_days.max(1e-3)))
    };
    // Each shoot's pipes at its base, children first (they come later in the list).
    let mut base = vec![0.0f32; n];
    for i in (0..n).rev() {
        let o = &sk.organs[i];
        if !is_shoot(o) || o.birth > t {
            continue;
        }
        let laid = o.node_days.iter().filter(|&&d| d <= t).count();
        let mut at_node = vec![0.0f32; laid + 1];
        for &c in &sk.children[i] {
            let c = c as usize;
            if is_shoot(&sk.organs[c]) && sk.organs[c].birth <= t {
                let k = (sk.organs[c].at_node as usize).min(laid);
                at_node[k] += base[c];
            }
        }
        // From the tip down: the tip's own pipe, then each branch's pipes where it joins.
        let mut pipes = grow(o);
        let mut radii = vec![0.0f32; laid + 1];
        for k in (0..=laid).rev() {
            pipes += at_node[k];
            radii[k] = tr.tip_radius_m * pipes.max(1e-4).powf(1.0 / tr.pipe_exponent.max(1.0));
        }
        // The trunk's foot flares into the ground.
        if tr.flare > 0.0 && o.parent.is_none() {
            let mut h = 0.0;
            for (k, r) in radii.iter_mut().enumerate() {
                let up = 1.0 - (h / tr.flare_m.max(0.05)).min(1.0);
                *r *= 1.0 + tr.flare * up * up * up;
                h += o.internodes.get(k).copied().unwrap_or(0.0);
            }
        }
        // Under its stilt roots the trunk narrows to the ground: it stands on them.
        if tr.roots.stilts > 0 && tr.roots.foot < 1.0 && o.parent.is_none() {
            let under = (tr.roots.stilt_height_m * 0.6).max(0.05);
            let mut h = 0.0;
            for (k, r) in radii.iter_mut().enumerate() {
                let f = smoothstep(0.0, under, h);
                *r *= tr.roots.foot + (1.0 - tr.roots.foot) * f;
                h += o.internodes.get(k).copied().unwrap_or(0.0);
            }
        }
        base[i] = pipes;
        out[i] = radii;
    }
    out
}

/// A tree shoot as grown on day `t`: its metamers in the directions they grew, each
/// lengthening after the day its node was laid.
#[allow(clippy::too_many_arguments)]
fn grow_shoot(
    tr: &Tree,
    o: &Organ,
    t: f32,
    base: Vec3,
    dir: Vec3,
    side: Vec3,
    radii: &[f32],
    detail: f32,
    stems: &mut MeshBuilder,
) -> Grown {
    let laid = o.node_days.iter().filter(|&&d| d <= t).count();
    let mut g = Grown::default();
    let mut p = base;
    let mut d = o.dirs.first().copied().unwrap_or(dir);
    let mut normal = (side - d * side.dot(d)).normalize_or(perpendicular(d));
    g.points.push(p);
    g.tangents.push(d);
    g.normals.push(normal);
    let mut ages = vec![t - o.node_days.first().copied().unwrap_or(o.birth)];
    for k in 0..laid {
        let node_age = t - o.node_days[k];
        d = o.dirs[k];
        normal = (normal - d * normal.dot(d)).normalize_or(perpendicular(d));
        p += d * o.internodes[k] * hermite(node_age / tr.internode_days.max(1e-3));
        g.points.push(p);
        g.tangents.push(d);
        g.normals.push(normal);
        ages.push(node_age);
    }
    g.radii = (0..g.points.len())
        .map(|k| radii.get(k).copied().unwrap_or(tr.tip_radius_m))
        .collect();
    let light = detail < LIGHT_TREE;
    // Light: the thinnest twigs go (more of them the further off), and thin limbs keep every
    // other node of their tube (their branches still grow from every node). A tree drawn leaf
    // by leaf stands far off as its trunk and limbs under a few large leaves.
    let twig = if tr.leaf_sprays == 0 {
        // Never its limbs, though: they are its shape.
        (LIGHT_TWIG_M * (LIGHT_TREE / detail.max(0.03)).powf(1.6)).min(0.035)
    } else {
        LIGHT_TWIG_M * (LIGHT_TREE / detail.max(0.05)).sqrt()
    };
    if g.points.len() >= 2 && !(light && g.radii[0] < twig) {
        let r0 = g.radii[0];
        let sides = if r0 > 0.05 {
            12
        } else if r0 > 0.015 {
            8
        } else if r0 > 0.006 {
            5
        } else {
            3
        };
        let sides = ((sides as f32 * detail).round() as u32).max(3);
        let colors: Vec<Vec4> = ages
            .iter()
            .enumerate()
            .map(|(k, &na)| {
                let woody = smoothstep(0.0, tr.lignify_days.max(1.0), na);
                // Still at the trunk's foot, swaying in the crown.
                let sway = (g.points[k].y / 3.0).clamp(0.05, 1.0);
                rgba(mix3(tr.color, tr.wood_color, woody), sway)
            })
            .collect();
        let last = g.points.len() - 1;
        let keep: Vec<usize> = if tr.leaf_sprays == 0 && detail < DISTANT {
            // Far off, a limb is a few straight pieces.
            (0..last).step_by(3).chain([last]).collect()
        } else if light && r0 < 0.02 {
            (0..last).step_by(2).chain([last]).collect()
        } else {
            (0..=last).collect()
        };
        let path: Vec<Vec3> = keep.iter().map(|&k| g.points[k]).collect();
        let radii: Vec<f32> = keep.iter().map(|&k| g.radii[k]).collect();
        stems.tube(
            &path,
            &radii,
            sides,
            1.0,
            &|k, _| colors[keep[k]],
            None,
            Some(&|_| colors[last]),
        );
    }
    g
}

/// The outline of a blade: half-width (fraction of its widest) at `s` along it.
fn outline(l: &Leaf, s: f32) -> f32 {
    let widest = l.widest.clamp(0.1, 0.9);
    let p = 0.5f32.ln() / widest.ln();
    let mut w = (std::f32::consts::PI * s.clamp(0.0, 1.0).powf(p))
        .sin()
        .max(0.0);
    if l.lobes > 0 {
        // Sinuses cut in between the lobes, none at the base or the very tip.
        let x = s * l.lobes as f32;
        let sinus = (0.5 + 0.5 * (std::f32::consts::TAU * x).cos()).powf(1.5);
        w *= 1.0 - l.lobe_depth.clamp(0.0, 0.95) * sinus * smoothstep(0.03, 0.15, s);
    }
    if l.teeth > 0 && s > 0.12 {
        let x = s * l.teeth as f32;
        let saw = x - x.floor();
        w * (1.0 - l.tooth_depth * saw * smoothstep(0.12, 0.3, s))
    } else {
        w
    }
}

/// One blade from `base` toward `dir`, `length` long, opened flat to `fold` (radians each half
/// stands up from flat), with `up` its upper side.
#[allow(clippy::too_many_arguments)]
fn blade(
    b: &mut MeshBuilder,
    l: &Leaf,
    base: Vec3,
    dir: Vec3,
    up: Vec3,
    length: f32,
    fold: f32,
    color: [f32; 3],
    detail: f32,
) {
    if length < 1e-4 {
        return;
    }
    if l.palmate_lobes {
        palmate_blade(b, l, base, dir, up, length, color, detail);
        return;
    }
    // Rows along the blade: fewer on small blades, teeth cut in only at full detail (a far or
    // busy plant has its teeth in the texture alone).
    let small = (length / 0.12).clamp(0.3, 1.0);
    let teeth = if detail >= 0.75 {
        2 * l.teeth.min(8) as usize
    } else {
        0
    };
    let lobes = if detail >= 0.55 {
        4 * l.lobes.min(8) as usize
    } else {
        0
    };
    let rows = ((14.0 * detail * small).round() as usize).max(if detail < DISTANT { 2 } else { 3 })
        + teeth
        + lobes;
    // Vertices each side of the midrib, plus the midrib (one: a tree's plain far leaves).
    let cols = if detail < 0.3 || detail < 0.55 && length < 0.06 {
        1usize
    } else {
        2
    };
    let side = dir.cross(up).normalize_or(perpendicular(dir));
    let up = side.cross(dir).normalize();
    let half_w = 0.5 * l.width * length;
    let first = b.vertices.len() as u32;
    for i in 0..=rows {
        let s = i as f32 / rows as f32;
        let w = outline(l, s) * half_w;
        // The midrib arches up a little then droops toward the tip.
        let mid = base + dir * (s * length) + up * (length * (0.08 * s * (1.0 - s)))
            - UP * (l.droop * 0.35 * length * s * s);
        for c in 0..=2 * cols {
            let x = c as f32 / cols as f32 - 1.0; // -1 .. 1
            let sign = x.signum();
            let lateral = side * (fold.cos() * sign) + up * fold.sin();
            // Each half curves gently (cupped), more toward its edge.
            let pos = mid + lateral * (x.abs() * w) + up * (0.12 * w * x * x);
            let n = (up * fold.cos() - side * (sign * fold.sin()) * 0.8 + up * 0.3).normalize();
            // Darker along the midrib, lighter at the edges, yellower toward the tip when young.
            let shade = 0.82 + 0.22 * x.abs();
            let c = Vec4::new(color[0] * shade, color[1] * shade, color[2] * shade, 1.0);
            b.vertex(pos, n, Vec2::new(x * 0.5 + 0.5, 1.0 - s), c);
        }
    }
    let row = (2 * cols + 1) as u32;
    // The blade comes to a point at its base and tip: there half of each quad is a sliver of no
    // area (a third of a plain leaf's triangles), so it is left out.
    let (pointed_base, pointed_tip) = (outline(l, 0.0) < 1e-4, outline(l, 1.0) < 1e-4);
    for i in 0..rows as u32 {
        for c in 0..row - 1 {
            let a = first + i * row + c;
            if !(i == 0 && pointed_base) {
                b.tri(a, a + 1, a + row + 1);
            }
            if !(i + 1 == rows as u32 && pointed_tip) {
                b.tri(a, a + row + 1, a + row);
            }
        }
    }
    // A fleshy leaf: the upper side swells, and a belly is drawn under it (edges shared in
    // place, so it reads as one solid).
    if l.thickness > 0.0 {
        let n = b.vertices.len() as u32 - first;
        for k in 0..n {
            let i = (k / row) as usize;
            let c = k % row;
            let x = c as f32 / cols as f32 - 1.0;
            let s = i as f32 / rows as f32;
            let swell = l.thickness * outline(l, s) * half_w * (1.0 - x * x);
            let mut v = b.vertices[(first + k) as usize];
            let top = Vec3::from(v.position);
            v.position = (top - up * (2.0 * swell)).into();
            let nn = Vec3::from(v.normal);
            v.normal = (nn - up * (2.0 * nn.dot(up))).into();
            b.vertices[(first + k) as usize].position = (top + up * swell * 0.6).into();
            b.vertices.push(v);
        }
        let under = first + n;
        for i in 0..rows as u32 {
            for c in 0..row - 1 {
                let a = under + i * row + c;
                b.tri(a, a + row + 1, a + 1);
                b.tri(a, a + row, a + row + 1);
            }
        }
    }
}

/// Lobes of a palmately lobed blade: angle from the midrib (radians), length (share of the
/// blade's), half width (radians). Ivy, maple and plane leaves have three main lobes and two
/// small ones at the base, all running out from where the stalk meets the blade.
const PALMATE_LOBES: [(f32, f32, f32); 5] = [
    (0.0, 0.8, 0.9),
    (1.047, 0.62, 0.85),
    (-1.047, 0.62, 0.85),
    (2.094, 0.38, 0.7),
    (-2.094, 0.38, 0.7),
];

/// How far the rim of a palmately lobed blade reaches from its vein centre toward `theta`
/// (radians from the midrib), as a share of the blade's length: pointed lobes over a rounded
/// body, notched where the stalk comes in.
fn palmate_reach(theta: f32, width: f32) -> f32 {
    let a = theta.abs();
    let body = 0.26 - 0.16 * smoothstep(2.7, std::f32::consts::PI, a);
    PALMATE_LOBES
        .iter()
        .enumerate()
        .map(|(i, &(at, len, half))| {
            let d = (theta - at).abs();
            // The side lobes spread with the leaf's width; the middle one sets its length.
            let len = if i == 0 { len } else { len * width };
            len * (1.0 - d / half).max(0.0).powf(0.9)
        })
        .fold(body, f32::max)
}

/// A palmately lobed blade (ivy): a fan round the point where its veins meet, out to a rim of
/// five pointed lobes, the veins pale streaks running out to each lobe's tip.
#[allow(clippy::too_many_arguments)]
fn palmate_blade(
    b: &mut MeshBuilder,
    l: &Leaf,
    base: Vec3,
    dir: Vec3,
    up: Vec3,
    length: f32,
    color: [f32; 3],
    detail: f32,
) {
    use std::f32::consts::TAU;
    let side = dir.cross(up).normalize_or(perpendicular(dir));
    let up = side.cross(dir).normalize();
    // Rim points every 10, 15, 30 or 60 degrees: each lobe's tip (every 60) is one of them.
    // From far off the lobes' tips alone (no sinuses between them) are enough.
    let n: usize = if detail >= 0.75 {
        36
    } else if detail >= 0.4 {
        24
    } else if detail >= 0.1 {
        12
    } else {
        6
    };
    let rings = if detail >= 0.4 { 2 } else { 1 };
    // Width as a share of the plain ivy leaf's (0.95 its length).
    let width = (l.width / 0.95).clamp(0.6, 1.3);
    let centre = base + dir * (0.06 * length);
    let tint = |k: f32| Vec4::new(color[0] * k, color[1] * k, color[2] * k, 1.0);
    // Pale, a little grey, as the veins of a dark evergreen leaf are.
    let vein = Vec4::new(
        color[0] * 1.15 + 0.035,
        color[1] * 1.1 + 0.04,
        color[2] * 1.15 + 0.03,
        1.0,
    );
    let point = |theta: f32, f: f32| -> (Vec3, Vec2) {
        let r = palmate_reach(theta, width) * f * length;
        let (s, c) = theta.sin_cos();
        let radial = dir * c + side * s;
        let ahead = (0.06 * length + r * c).max(0.0) / length;
        // Cupped a little toward the rim, each lobe waved, the forward lobe drooping.
        let lift = 0.09 * r * r / length + 0.02 * length * f * (theta * 2.5).sin();
        let pos = centre + radial * r + up * lift - UP * (l.droop * 0.35 * length * ahead * ahead);
        let (x, y) = (r * s, r * c + 0.06 * length);
        let uv = Vec2::new(
            (0.5 + 0.5 * x / (0.75 * length)).clamp(0.0, 1.0),
            (1.0 - (y + 0.3 * length) / (1.15 * length)).clamp(0.0, 1.0),
        );
        (pos, uv)
    };
    let normal = |theta: f32, f: f32| {
        let (s, c) = theta.sin_cos();
        (up - (dir * c + side * s) * (0.18 * f)).normalize()
    };
    let first = b.vertices.len() as u32;
    b.vertex(centre, up, point(0.0, 0.0).1, vein);
    for ring in 1..=rings {
        let f = ring as f32 / rings as f32;
        for i in 0..n {
            let theta = (i as f32 / n as f32) * TAU - std::f32::consts::PI;
            let (pos, uv) = point(theta, f);
            // On a lobe's axis the vein runs out to its tip; between them the blade.
            let on_vein = {
                let k = (theta + std::f32::consts::PI) / (TAU / 6.0);
                (k - k.round()).abs() < 1e-3 && theta.abs() < 2.5
            };
            let c = if ring < rings {
                if on_vein { vein } else { tint(0.9) }
            } else if on_vein {
                tint(0.97)
            } else {
                tint(1.06)
            };
            b.vertex(pos, normal(theta, f), uv, c);
        }
    }
    // Wound so each triangle faces `up`, as the plain blade's do.
    let tri = |b: &mut MeshBuilder, i: u32, j: u32, k: u32| {
        let p = |v: u32| Vec3::from(b.vertices[v as usize].position);
        let (a, bb, c) = (p(i), p(j), p(k));
        if (bb - a).cross(c - a).dot(up) >= 0.0 {
            b.tri(i, j, k);
        } else {
            b.tri(i, k, j);
        }
    };
    let ring_at = |ring: u32, i: usize| first + 1 + (ring - 1) * n as u32 + (i % n) as u32;
    for i in 0..n {
        tri(b, first, ring_at(1, i), ring_at(1, i + 1));
    }
    for ring in 2..=rings as u32 {
        for i in 0..n {
            let (a, a1) = (ring_at(ring - 1, i), ring_at(ring - 1, i + 1));
            let (o, o1) = (ring_at(ring, i), ring_at(ring, i + 1));
            tri(b, a, o, o1);
            tri(b, a, o1, a1);
        }
    }
}

/// A light tree's leaf: two triangles from the base to the tip through its widest point,
/// folded along the midrib (the outline and veins left to the texture).
#[allow(clippy::too_many_arguments)]
fn card(
    b: &mut MeshBuilder,
    l: &Leaf,
    base: Vec3,
    dir: Vec3,
    up: Vec3,
    length: f32,
    fold: f32,
    color: [f32; 3],
) {
    if length < 1e-4 {
        return;
    }
    let side = dir.cross(up).normalize_or(perpendicular(dir));
    let up = side.cross(dir).normalize();
    let widest = l.widest.clamp(0.1, 0.9);
    // As much area as the blade: a diamond is half its box, a blade the mean of its outline.
    let mean: f32 = (0..16)
        .map(|i| outline(l, (i as f32 + 0.5) / 16.0))
        .sum::<f32>()
        / 16.0;
    let w = l.width * length * mean;
    let droop = UP * (l.droop * 0.35 * length);
    let mid = base + dir * (widest * length) + up * (length * 0.08 * widest * (1.0 - widest))
        - droop * (widest * widest);
    let tip = base + dir * length - droop;
    // Darker along the midrib, lighter at the edges, as the full blade.
    let (c0, c1) = (Vec3::from(color) * 0.82, Vec3::from(color) * 1.04);
    let first = b.vertices.len() as u32;
    b.vertex(base, up, Vec2::new(0.5, 1.0), c0.extend(1.0));
    b.vertex(tip, up, Vec2::new(0.5, 0.0), c0.extend(1.0));
    for sign in [-1.0f32, 1.0] {
        let lateral = side * (fold.cos() * sign) + up * fold.sin();
        let n = (up * fold.cos() - side * (sign * fold.sin()) * 0.8 + up * 0.3).normalize();
        b.vertex(
            mid + lateral * w,
            n,
            Vec2::new(0.5 + 0.5 * sign, 1.0 - widest),
            c1.extend(1.0),
        );
    }
    b.tri(first, first + 1, first + 2);
    b.tri(first, first + 3, first + 1);
}

#[allow(clippy::too_many_arguments)]
fn leaf(
    l: &Leaf,
    o: &Organ,
    age: f32,
    base: Vec3,
    dir: Vec3,
    side: Vec3,
    facing: Option<Vec3>,
    lod: LeafLod,
    out: &mut GrownMeshes,
) {
    let detail = lod.detail;
    let u = age / l.grow_days.max(0.1);
    let g = hermite(u);
    if g < 0.01 {
        return;
    }
    // A light tree keeps a share of its leaves (the same ones every rebuild), each larger.
    if lod.keep < 1.0 {
        let h = (o.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f32 / (1u64 << 24) as f32;
        if h >= lod.keep {
            return;
        }
    }
    let mut rng = Rng::new(o.seed);
    let s = o.scale * g / lod.keep.sqrt();
    let petiole = rng.range(l.petiole_m.0, l.petiole_m.1.max(l.petiole_m.0)) * s;
    let blade_len = rng.range(l.blade_m.0, l.blade_m.1.max(l.blade_m.0)) * s;
    // Unfolds about the midrib early, then lies open.
    let open = smoothstep(0.0, l.unfold.max(0.05), u);
    let fold = (1.45 - 1.25 * open).max(0.12);
    // Yellows, then browns before it drops.
    let old = if l.senesce_days > 0.0 {
        smoothstep(l.senesce_days, l.senesce_days + l.fade_days.max(0.1), age)
    } else {
        0.0
    };
    let young = [0.17, 0.30, 0.05];
    let color = mix3(
        mix3(young, l.color, smoothstep(0.0, 0.7, u)),
        l.old_color,
        old,
    );
    // Petiole: arches out from the stem, bending over by `droop` (and more as it ages).
    let flat = Vec3::new(dir.x, 0.0, dir.z).normalize_or(side);
    let droop = l.droop * (1.0 + 0.6 * old);
    let mut end_dir = (flat + UP * (0.5 - droop)).normalize();
    // On a trunk or a wall a climber holds its leaves out from the bark into the light and
    // lays them over each other like shingles: each blade hangs nearly flat to the bark, its
    // face looking out, its tip down and to one side (ivy). Not as shelves standing out.
    let shingle = facing.map(|out| {
        let lateral = out.cross(UP).normalize_or(side);
        let lateral = if lateral.dot(side) < 0.0 {
            -lateral
        } else {
            lateral
        };
        let across = rng.range(0.15, 0.75);
        let lean = rng.range(0.12, 0.4);
        let blade = (-UP * (1.0 - across * 0.5) + lateral * across + out * lean).normalize();
        // The petiole's own way: out of the bark, a little down.
        end_dir = (out * 0.85 - UP * 0.25 + lateral * 0.2).normalize();
        let face = (out + UP * 0.25 - blade * (out + UP * 0.25).dot(blade)).normalize_or(out);
        // Overlapping leaves of one mantle are each a shade apart (age, light, wear).
        (blade, face, rng.range(0.78, 1.18))
    });
    let color = color.map(|c| c * shingle.map_or(1.0, |s| s.2));
    let shingle = shingle.map(|(blade, face, _)| (blade, face));
    let mid_dir = (dir + end_dir).normalize();
    let mut path = vec![base];
    let mut radius = vec![l.petiole_radius_m * o.scale * (0.4 + 0.6 * g)];
    let segs = if detail >= 0.75 { 5 } else { 3 };
    for k in 1..=segs {
        let f = k as f32 / segs as f32;
        let d = if f < 0.5 {
            dir.lerp(mid_dir, f * 2.0)
        } else {
            mid_dir.lerp(end_dir, f * 2.0 - 1.0)
        };
        let p = path[k - 1] + d.normalize() * (petiole / segs as f32);
        path.push(p);
        radius.push(radius[0] * (1.0 - 0.35 * f));
    }
    let stalk = rgba(mix3([0.20, 0.28, 0.07], color, 0.3), 1.0);
    let sides = if detail >= 0.75 { 4 } else { 3 };
    // A short stalk on a plain leaf is too small to see.
    if lod.spray == 0 && !lod.plain && petiole > 0.002 && (detail >= 0.75 || petiole > 0.012) {
        if detail >= 0.55 {
            out.stems
                .tube(&path, &radius, sides, 1.0, &|_, _| stalk, None, None);
        } else if !too_thin(radius[0], detail) {
            // From the middle distance: one straight piece, base to blade.
            let ends = [path[0], path[segs]];
            let radii = [radius[0], radius[segs]];
            out.stems
                .tube(&ends, &radii, 3, 1.0, &|_, _| stalk, None, None);
        }
    }
    let tip = *path.last().unwrap();
    let up = (UP - end_dir * UP.dot(end_dir)).normalize_or(UP);
    // A shingled leaf's blade runs its own way from the petiole's end, facing out.
    let (end_dir, up) = shingle.unwrap_or((end_dir, up));
    let blades: Vec<(Vec3, f32, f32)> = match l.kind {
        LeafKind::Simple => vec![(end_dir, 1.0, 0.0)],
        LeafKind::Trifoliate => vec![
            (end_dir, 1.0, 0.0),
            (end_dir, 0.92, 0.95),
            (end_dir, 0.92, -0.95),
        ],
        LeafKind::Palmate(n) => {
            let n = n.max(3);
            (0..n)
                .map(|i| {
                    let x = i as f32 / (n - 1) as f32 * 2.0 - 1.0;
                    (end_dir, 1.0 - 0.35 * x.abs(), x * 1.3)
                })
                .collect()
        }
        LeafKind::Pinnate(n) => {
            let mut v = vec![(end_dir, 1.0, 0.0)];
            for _ in 0..n {
                v.push((end_dir, 0.8, 1.1));
                v.push((end_dir, 0.8, -1.1));
            }
            v
        }
    };
    let rachis = match l.kind {
        LeafKind::Pinnate(n) => blade_len * 0.55 * n as f32,
        _ => 0.0,
    };
    // From far off a leaf of many leaflets is three of them, each larger.
    let few = detail < DISTANT && blades.len() > 3;
    let middle = (blades.len() / 2).max(1) | 1;
    for (k, &(d0, scale, turn)) in blades.iter().enumerate() {
        if few && k != 0 && k != middle && k != middle + 1 {
            continue;
        }
        let scale = if few { scale * 1.5 } else { scale };
        let d = rotate(d0, up, turn * (0.55 + 0.45 * open)).normalize();
        let start = match l.kind {
            LeafKind::Pinnate(n) if k > 0 => {
                let pair = ((k - 1) / 2) as f32 / n.max(1) as f32;
                tip + end_dir * (rachis * pair)
            }
            LeafKind::Pinnate(_) => tip + end_dir * rachis,
            _ => tip,
        };
        let jitter = rng.range(0.92, 1.06);
        let length = blade_len * scale * jitter;
        if lod.spray > 0 {
            // A card as big as the leaves it stands for, over the share of it they cover.
            let mean: f32 = (0..16)
                .map(|i| outline(l, (i as f32 + 0.5) / 16.0))
                .sum::<f32>()
                / 16.0;
            let area = lod.spray as f32 * l.width * length * length * mean / SPRAY_COVER;
            out.pending.push(Spray {
                base: start,
                dir: d,
                up,
                length: (area / SPRAY_ASPECT).sqrt(),
                // The atlas is painted in summer green: the card is tinted by how far the
                // leaf has turned from it (young, yellowing, brown).
                color: std::array::from_fn(|i| color[i] / l.color[i].max(0.01)),
                seed: o.seed,
            });
        } else if lod.plain {
            // A shining leaf shines as a card too (a lantern willow's curtains).
            let into = if l.glow {
                &mut out.glow
            } else {
                &mut out.leaves
            };
            card(into, l, start, d, up, length, fold, color);
        } else {
            blade(
                if l.glow {
                    &mut out.glow
                } else {
                    &mut out.leaves
                },
                l,
                start,
                d,
                up,
                length,
                fold,
                color,
                detail,
            );
        }
    }
    if rachis > 0.0 && detail >= DISTANT {
        out.stems.tube(
            &[tip, tip + end_dir * rachis],
            &[radius[segs] * 0.8, radius[segs] * 0.4],
            3,
            1.0,
            &|_, _| stalk,
            None,
            None,
        );
    }
}

/// A small pointed sepal or a rounded petal: a cupped strip from `base` along `dir`.
#[allow(clippy::too_many_arguments)]
pub(super) fn petal(
    b: &mut MeshBuilder,
    base: Vec3,
    dir: Vec3,
    up: Vec3,
    length: f32,
    width: f32,
    cup: f32,
    pointed: bool,
    root_color: [f32; 3],
    color: [f32; 3],
) {
    petal_ruffled(
        b, base, dir, up, length, width, cup, pointed, root_color, color, 0.0,
    )
}

/// [`petal_ruffled`] in fewer triangles: `rows` along it (5 at full detail), two columns.
#[allow(clippy::too_many_arguments)]
pub(super) fn petal_light(
    b: &mut MeshBuilder,
    base: Vec3,
    dir: Vec3,
    up: Vec3,
    length: f32,
    width: f32,
    cup: f32,
    pointed: bool,
    root_color: [f32; 3],
    color: [f32; 3],
    rows: u32,
) {
    if length < 1e-4 {
        return;
    }
    let side = dir.cross(up).normalize_or(perpendicular(dir));
    let up = side.cross(dir).normalize();
    let first = b.vertices.len() as u32;
    for i in 0..=rows {
        let s = i as f32 / rows as f32;
        let w = if rows == 1 {
            // One quad: a wedge, widest at its tip.
            0.35 + 0.65 * s
        } else if pointed {
            (std::f32::consts::PI * s.powf(0.7)).sin()
        } else {
            (s * 1.6).min(1.0).powf(0.6) * (1.0 - s.powf(4.0)).max(0.0).sqrt()
        } * 0.5
            * width;
        let mid = base + dir * (s * length) + up * (cup * length * s * s * 0.5);
        let c = mix3(root_color, color, smoothstep(0.0, 0.45, s));
        for x in [-1.0f32, 0.0, 1.0] {
            let pos = mid + side * (x * w) + up * (cup * w * x * x * 0.6);
            let n = (up - side * (x * cup * 0.8)).normalize();
            b.vertex(pos, n, Vec2::new(x * 0.5 + 0.5, s), rgba(c, 1.0));
        }
    }
    for i in 0..rows {
        for c in 0..2u32 {
            let a = first + i * 3 + c;
            b.tri(a, a + 1, a + 4);
            b.tri(a, a + 4, a + 3);
        }
    }
}

/// [`petal`] with its edges waved by `ruffle` (0 smooth .. 1 a poppy's crumpled silk).
#[allow(clippy::too_many_arguments)]
pub(super) fn petal_ruffled(
    b: &mut MeshBuilder,
    base: Vec3,
    dir: Vec3,
    up: Vec3,
    length: f32,
    width: f32,
    cup: f32,
    pointed: bool,
    root_color: [f32; 3],
    color: [f32; 3],
    ruffle: f32,
) {
    if length < 1e-4 {
        return;
    }
    let side = dir.cross(up).normalize_or(perpendicular(dir));
    let up = side.cross(dir).normalize();
    let rows = 5;
    let first = b.vertices.len() as u32;
    for i in 0..=rows {
        let s = i as f32 / rows as f32;
        let w = if pointed {
            (std::f32::consts::PI * s.powf(0.7)).sin()
        } else {
            // Obovate: narrow claw at the base, round at the end.
            (s * 1.6).min(1.0).powf(0.6) * (1.0 - s.powf(4.0)).max(0.0).sqrt()
        } * 0.5
            * width;
        let mid = base + dir * (s * length) + up * (cup * length * s * s * 0.5);
        let c = mix3(root_color, color, smoothstep(0.0, 0.45, s));
        for x in [-1.0f32, -0.5, 0.0, 0.5, 1.0] {
            let wave = if ruffle > 0.0 {
                ruffle * w * 0.45 * x.abs() * s * (s * 11.0 + x * 4.0).sin()
            } else {
                0.0
            };
            let pos = mid + side * (x * w) + up * (cup * w * x * x * 0.6 + wave);
            let n = (up - side * (x * cup * 0.8)).normalize();
            b.vertex(pos, n, Vec2::new(x * 0.5 + 0.5, s), rgba(c, 1.0));
        }
    }
    for i in 0..rows as u32 {
        for c in 0..4u32 {
            let a = first + i * 5 + c;
            b.tri(a, a + 1, a + 6);
            b.tri(a, a + 6, a + 5);
        }
    }
}

/// A small ball (flower centers, stamen tips).
pub(super) fn ball(b: &mut MeshBuilder, center: Vec3, r: f32, color: Vec4) {
    ball_of(b, center, r, color, 4, 6)
}

/// [`ball`] of `rings` by `sides` (2 by 4: an octahedron, for grains).
pub(super) fn ball_of(
    b: &mut MeshBuilder,
    center: Vec3,
    r: f32,
    color: Vec4,
    rings: u32,
    sides: u32,
) {
    if r < 1e-5 {
        return;
    }
    let first = b.vertices.len() as u32;
    for i in 0..=rings {
        let phi = std::f32::consts::PI * i as f32 / rings as f32;
        for k in 0..=sides {
            let th = std::f32::consts::TAU * k as f32 / sides as f32;
            let n = Vec3::new(phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin());
            b.vertex(center + n * r, n, Vec2::ZERO, color);
        }
    }
    for i in 0..rings {
        for k in 0..sides {
            let a = first + i * (sides + 1) + k;
            let c = a + sides + 1;
            b.tri(a, c, a + 1);
            b.tri(a + 1, c, c + 1);
        }
    }
}

/// Which way a flower or fruit faces: out from its stalk, turned up toward the light (a
/// flower) or hanging under its weight (a fruit, `hang` 0..1).
pub(super) fn facing(dir: Vec3, hang: f32) -> Vec3 {
    let up_a_bit = (dir + UP * 0.6).normalize();
    up_a_bit
        .lerp(-UP, hang.clamp(0.0, 1.0) * 0.85)
        .normalize_or(dir)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sepals(
    b: &mut MeshBuilder,
    base: Vec3,
    face: Vec3,
    count: u32,
    length: f32,
    spread: f32,
    color: [f32; 3],
    seed: u64,
) {
    sepals_of(b, base, face, count, length, spread, color, seed, 5)
}

/// [`sepals`] with `rows` along each (5 at full detail; fewer: lighter).
#[allow(clippy::too_many_arguments)]
pub(super) fn sepals_of(
    b: &mut MeshBuilder,
    base: Vec3,
    face: Vec3,
    count: u32,
    length: f32,
    spread: f32,
    color: [f32; 3],
    seed: u64,
    rows: u32,
) {
    let side0 = perpendicular(face);
    let mut rng = Rng::new(seed);
    for k in 0..count {
        let roll = k as f32 / count as f32 * std::f32::consts::TAU + rng.range(-0.15, 0.15);
        let out = rotate(side0, face, roll);
        let d = (face * spread.cos() + out * spread.sin()).normalize();
        let up = face;
        let len = length * rng.range(0.85, 1.1);
        if rows >= 5 {
            petal(b, base, d, up, len, length * 0.42, 0.15, true, color, color);
        } else {
            petal_light(
                b,
                base,
                d,
                up,
                len,
                length * 0.42,
                0.15,
                true,
                color,
                color,
                rows,
            );
        }
    }
}

/// Petals joined into a tube that flares into lobes at its mouth: bells, trumpets, foxglove
/// thimbles. `spread` is how far the lobes have opened (radians out of the flower's axis).
#[allow(clippy::too_many_arguments)]
fn corolla(
    b: &mut MeshBuilder,
    f: &Flower,
    base: Vec3,
    face: Vec3,
    side0: Vec3,
    length: f32,
    width: f32,
    spread: f32,
    root_color: [f32; 3],
    color: [f32; 3],
    detail: f32,
) {
    if length < 1e-4 {
        return;
    }
    let side1 = face.cross(side0);
    let lobes = f.petals.max(3);
    // Up close every lobe is rounded; further off a lobe is a point and a notch.
    let (cols, rows) = if detail >= 0.75 {
        (lobes * 4, 7u32)
    } else if detail >= 0.55 {
        (lobes * 2, 4)
    } else {
        (lobes * 2, 3)
    };
    let tube = f.tube.clamp(0.05, 0.95);
    let (r0, throat) = (0.12 * width, f.throat.max(0.05) * width);
    let first = b.vertices.len() as u32;
    for i in 0..=rows {
        let v = i as f32 / rows as f32;
        for k in 0..=cols {
            let a = k as f32 / cols as f32 * std::f32::consts::TAU;
            let radial = side0 * a.cos() + side1 * a.sin();
            // Up the tube, then out along the limb, shorter in the notches between lobes.
            let (along, r) = if v <= tube {
                let t = v / tube;
                (v * length, r0 + (throat - r0) * t.powf(0.7))
            } else {
                let q = (v - tube) / (1.0 - tube);
                let notch = 1.0 - (0.5 * lobes as f32 * a).cos().abs().powf(0.6);
                let reach = (1.0 - tube) * length * q * (1.0 - 0.45 * notch * q);
                let wave = f.ruffle * 0.25 * reach * (a * lobes as f32 * 2.0).sin() * q;
                (
                    tube * length + reach * spread.cos() + wave,
                    throat + reach * spread.sin(),
                )
            };
            let p = base + face * along + radial * r;
            let c = mix3(root_color, color, smoothstep(0.0, 0.5, v));
            // The outer side's normal (the material is two-sided): out from the tube, and
            // turned under the limb where it flares open.
            let n = if v <= tube {
                (radial + face * 0.2).normalize()
            } else {
                let q = (v - tube) / (1.0 - tube);
                let flare = spread * smoothstep(0.0, 0.5, q);
                (radial * flare.cos() - face * flare.sin() + face * 0.2).normalize_or(radial)
            };
            b.vertex(p, n, Vec2::new(k as f32 / cols as f32, v), rgba(c, 1.0));
        }
    }
    for i in 0..rows {
        for k in 0..cols {
            let a = first + i * (cols + 1) + k;
            let c = a + cols + 1;
            // Wound so the outer side is the front, where the normals point.
            b.tri(a, a + 1, c);
            b.tri(a + 1, c + 1, c);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn flower(
    f: &Flower,
    o: &Organ,
    age: f32,
    base: Vec3,
    dir: Vec3,
    _side: Vec3,
    detail: f32,
    keep: f32,
    out: &mut GrownMeshes,
) {
    let bud = hermite(age / f.bud_days.max(0.1));
    if bud < 0.01 {
        return;
    }
    // Far off, a mass of flowers keeps a share of them (the same ones), each larger.
    if keep < 1.0 {
        let h = (o.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f32 / (1u64 << 24) as f32;
        if h >= keep {
            return;
        }
    }
    let open = hermite((age - f.bud_days) / f.open_days.max(0.1));
    // Petals wither in the last day before they drop.
    let wilt = smoothstep(
        f.bloom_days * 0.6,
        f.bloom_days,
        age - f.bud_days - f.open_days,
    );
    let s = o.scale / keep.clamp(0.05, 1.0).sqrt();
    let face = facing(dir, 0.15 * (1.0 - open) + 0.95 * f.nod);
    let (pl, pw) = (
        f.petal_m.0 * s * (0.35 + 0.65 * bud),
        f.petal_m.1 * s * (0.35 + 0.65 * bud),
    );
    // Petals: tucked into the bud (greenish-white), then opening out flat-ish.
    let spread = 0.12 + (1.25 - 0.3 * f.cup) * open - 0.3 * wilt;
    let petal_color = mix3([0.55, 0.62, 0.40], f.petal_color, smoothstep(0.4, 1.0, bud));
    let petal_color = mix3(petal_color, [0.55, 0.48, 0.38], wilt * 0.6);
    let side0 = perpendicular(face);
    let root_color = mix3(f.petal_color, f.center_color, 0.25);
    // Far off, or a grain of a flower in a mass of them (an umbel's, a panicle's): a few
    // triangles, a funnel for a bell and a fan for the rest.
    if detail < 0.3 || pl < 0.0045 {
        let petals = if f.glow {
            &mut out.glow
        } else {
            &mut out.petals
        };
        let (c0, c1) = (rgba(root_color, 1.0), rgba(petal_color, 1.0));
        let hub = petals.vertex(base, face, Vec2::ZERO, c0);
        if f.tube > 0.0 {
            let mouth = base + face * (pl * (0.5 + 0.4 * open));
            let r = pw * (0.3 + 0.5 * open);
            let ring: Vec<u32> = (0..4)
                .map(|k| {
                    let out_k = rotate(side0, face, k as f32 * std::f32::consts::FRAC_PI_2);
                    petals.vertex(mouth + out_k * r, out_k, Vec2::ZERO, c1)
                })
                .collect();
            for k in 0..4 {
                petals.tri(hub, ring[k], ring[(k + 1) % 4]);
            }
        } else {
            let all = f.petals.max(1) * f.whorls.max(1);
            let n = all.min(6);
            // Each stands for all the petals in its sixth (a powder puff's stamens, an
            // aster's rays), as wide as they are together.
            let wide = (pw * 0.45 * all as f32 / n as f32).min(pl * 0.5);
            for k in 0..n {
                let outward = rotate(
                    side0,
                    face,
                    (k as f32 + 0.5) / n as f32 * std::f32::consts::TAU,
                );
                let d = (face * spread.cos() + outward * spread.sin()).normalize();
                let across = face.cross(outward).normalize_or(side0) * wide;
                let tip = base + d * pl;
                let a = petals.vertex(tip - across, face, Vec2::ZERO, c1);
                let b = petals.vertex(tip + across, face, Vec2::ZERO, c1);
                petals.tri(hub, a, b);
            }
        }
        return;
    }
    // Full detail up close on flowers big enough to show it; otherwise lighter petals, a
    // plain center and no stamens.
    let full = detail >= 0.75 && pl >= 0.008;
    // Sepals: hold the bud closed, then fold back.
    let sepal_spread = 0.25 + (1.45 - 1.1 * f.tube.min(1.0)) * open;
    sepals_of(
        &mut out.leaves,
        base,
        face,
        if full { f.sepals.max(3) } else { 3 },
        pl * 0.75 * (1.0 - 0.5 * f.tube.min(1.0)),
        sepal_spread,
        f.sepal_color,
        o.seed,
        if full { 5 } else { 2 },
    );
    let petals = if f.glow {
        &mut out.glow
    } else {
        &mut out.petals
    };
    if f.tube > 0.0 {
        corolla(
            petals,
            f,
            base + face * (0.001 * s),
            face,
            side0,
            pl,
            pw,
            spread,
            root_color,
            petal_color,
            detail,
        );
    } else {
        // The lowest petal is the lip.
        let n = f.petals.max(1);
        let outward_of = |k: u32, turn: f32| {
            let roll = (k as f32 + 0.5 + turn) / n as f32 * std::f32::consts::TAU;
            rotate(side0, face, roll)
        };
        let lowest = (0..n)
            .min_by(|&a, &b| outward_of(a, 0.0).y.total_cmp(&outward_of(b, 0.0).y))
            .unwrap_or(0);
        for w in 0..f.whorls.max(1) {
            // Inner rows: smaller, more upright, set in the gaps of the row outside.
            let inner = w as f32;
            let (len, wid) = (
                pl * (1.0 - 0.2 * inner).max(0.3),
                pw * (1.0 - 0.15 * inner).max(0.3),
            );
            let spread = spread * (1.0 - 0.28 * inner).max(0.15);
            for k in 0..n {
                let outward = outward_of(k, 0.5 * inner);
                let d = (face * spread.cos() + outward * spread.sin()).normalize();
                let lip = if w > 0 || f.lip == 0.0 {
                    1.0
                } else if k == lowest {
                    1.0 + f.lip
                } else {
                    1.0 - 0.3 * f.lip.min(1.0)
                };
                let at = base + face * ((0.001 + 0.0015 * inner) * s);
                let cup = f.cup * (0.4 + 0.6 * open);
                if full || f.ruffle > 0.0 {
                    petal_ruffled(
                        petals,
                        at,
                        d,
                        face,
                        len * lip,
                        wid * lip.max(1.0),
                        cup,
                        false,
                        root_color,
                        petal_color,
                        f.ruffle,
                    );
                } else {
                    petal_light(
                        petals,
                        at,
                        d,
                        face,
                        len * lip,
                        wid * lip.max(1.0),
                        cup,
                        false,
                        root_color,
                        petal_color,
                        if detail >= 0.55 { 3 } else { 2 },
                    );
                }
            }
        }
    }
    // The center: a dome of pistils ringed by stamens, once open.
    if open > 0.05 {
        let c = rgba(f.center_color, 1.0);
        // Sized to the flower (a strawberry's 11 mm petals: the sizes as written).
        let k = s * (f.petal_m.0 / 0.011).clamp(0.4, 4.0);
        if !full {
            ball_of(
                &mut out.petals,
                base + face * (0.002 * k),
                0.0035 * k * open,
                c,
                2,
                4,
            );
            return;
        }
        ball(
            &mut out.petals,
            base + face * (0.002 * k),
            0.0035 * k * open,
            c,
        );
        let anther = rgba([0.85, 0.65, 0.05], 1.0);
        for j in 0..f.stamens {
            let roll = j as f32 / f.stamens.max(1) as f32 * std::f32::consts::TAU;
            let p = base + face * (0.003 * k) + rotate(side0, face, roll) * (0.0048 * k * open);
            ball_of(&mut out.petals, p, 0.0009 * k * open, anther, 2, 4);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fruit(
    f: &Fruit,
    o: &Organ,
    age: f32,
    base: Vec3,
    dir: Vec3,
    _side: Vec3,
    detail: f32,
    keep: f32,
    out: &mut GrownMeshes,
) {
    // Far off, a tree's fruit keeps a share of them (the same ones), each larger.
    if keep < 1.0 {
        let h = (o.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f32 / (1u64 << 24) as f32;
        if h >= keep {
            return;
        }
    }
    let swell = logistic(age / f.swell_days.max(0.1));
    let ripe = age / f.ripe_days.max(0.1);
    let s = o.scale * (0.12 + 0.88 * swell) / keep.clamp(0.05, 1.0).sqrt();
    let (len, wid) = (f.length_m * s, f.width_m * s);
    let face = facing(dir, 0.25 + 0.75 * swell);
    let side0 = perpendicular(face);
    let side1 = face.cross(side0);
    // The calyx stays on top, its sepals turned back (seen from near).
    if detail >= 0.55 {
        sepals(
            &mut out.leaves,
            base,
            face,
            10,
            (0.008 + 0.004 * swell) * o.scale,
            1.75,
            [0.10, 0.24, 0.05],
            o.seed ^ 0xca1,
        );
    }
    let color_at = |v: f32| {
        // The tip ripens first.
        let r = (ripe + 0.18 * (v - 0.5)).clamp(0.0, 1.2);
        let mut c = f.colors.first().map_or([0.5; 3], |c| c.1);
        for w in f.colors.windows(2) {
            if r >= w[0].0 {
                let k = ((r - w[0].0) / (w[1].0 - w[0].0).max(1e-4)).clamp(0.0, 1.0);
                c = mix3(w[0].1, w[1].1, smoothstep(0.0, 1.0, k));
            }
        }
        c
    };
    // Lathe: round shoulders under the calyx, narrowing to a point.
    let profile = |v: f32| {
        let shoulder = (std::f32::consts::FRAC_PI_2 * (v / 0.22).min(1.0))
            .sin()
            .powf(0.6);
        let hip = shoulder * (1.0 - v * v).max(0.0).powf(0.35 + f.point);
        let ball = (1.0 - (2.0 * v - 1.0).powi(2)).max(0.0).sqrt();
        hip + (ball - hip) * f.round.clamp(0.0, 1.0)
    };
    let mut rng = Rng::new(o.seed);
    // Uneven pollination dents a berry here and there.
    let dents: Vec<(f32, f32, f32)> = (0..3)
        .map(|_| {
            (
                rng.range(0.0, std::f32::consts::TAU),
                rng.range(0.3, 0.8),
                rng.range(0.0, 0.12),
            )
        })
        .collect();
    let dent = |a: f32, v: f32| {
        dents.iter().fold(1.0, |acc, &(da, dv, depth)| {
            let d = ((a - da).sin().abs() * 2.0).min(1.0) + (v - dv).abs() * 3.0;
            acc - depth * (1.0 - d.min(1.0))
        })
    };
    // A lathe of 336 triangles near (96 each where there are hundreds), 24 from the middle
    // distance, 12 from far.
    let (rings, sides) = if detail >= 0.55 {
        (12u32, 14u32)
    } else if detail >= 0.3 {
        (6, 8)
    } else if detail >= 0.07 {
        (3, 4)
    } else {
        (2, 3)
    };
    let first = out.fruit.vertices.len() as u32;
    let top = base + face * (0.002 * o.scale);
    for i in 0..=rings {
        let v = i as f32 / rings as f32;
        let r = 0.5 * wid * profile(v);
        let c = color_at(v);
        for k in 0..=sides {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            let radial = side0 * a.cos() + side1 * a.sin();
            let rr = r * dent(a, v);
            let p = top + face * (v * len) + radial * rr;
            // Normal from the profile's slope.
            let slope = (0.5 * wid * (profile((v + 0.02).min(1.0)) - profile((v - 0.02).max(0.0))))
                / (0.04 * len.max(1e-5));
            let n = (radial - face * slope).normalize_or(radial);
            out.fruit
                .vertex(p, n, Vec2::new(k as f32 / sides as f32, v), rgba(c, 1.0));
        }
    }
    for i in 0..rings {
        for k in 0..sides {
            let a = first + i * (sides + 1) + k;
            let c = a + sides + 1;
            out.fruit.tri(a, c, a + 1);
            out.fruit.tri(a + 1, c, c + 1);
        }
    }
    // Seeds in a golden spiral over the skin, sitting in little pits.
    if f.seeds > 0 && swell > 0.05 && detail >= 0.55 {
        let seed_c = mix3(f.seed_color, [0.75, 0.55, 0.12], smoothstep(0.6, 1.0, ripe));
        let size = 0.0011 * o.scale * (0.6 + 0.4 * swell);
        let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
        for k in 0..f.seeds {
            let v = 0.12 + 0.83 * (k as f32 + 0.5) / f.seeds as f32;
            let a = k as f32 * golden;
            let radial = side0 * a.cos() + side1 * a.sin();
            let r = 0.5 * wid * profile(v) * dent(a, v);
            let p = top + face * (v * len) + radial * (r + 0.0002);
            let along = face;
            let across = radial.cross(along).normalize();
            let c = rgba(seed_c, 1.0);
            let q = [
                p + along * size,
                p + across * (size * 0.6),
                p - along * size,
                p - across * (size * 0.6),
            ];
            let i0 = out.fruit.vertex(q[0], radial, Vec2::ZERO, c);
            let i1 = out.fruit.vertex(q[1], radial, Vec2::ZERO, c);
            let i2 = out.fruit.vertex(q[2], radial, Vec2::ZERO, c);
            let i3 = out.fruit.vertex(q[3], radial, Vec2::ZERO, c);
            out.fruit.tri(i0, i1, i2);
            out.fruit.tri(i0, i2, i3);
        }
    }
}
