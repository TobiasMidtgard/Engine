//! A design's tree and symmetry worked out into parts placed in the craft's frame.
//!
//! Each part is seated against its parent: its node (or its default one) meets the parent's
//! node or a point on the parent's skin, facing it, then turned by `attach.rotation_deg` about
//! the meeting point. Radial symmetry spaces copies around the parent's axis (around its skin
//! for surface attachments); mirror symmetry adds a copy reflected across the craft's X = 0
//! plane, drawn with mirrored geometry so a left wing is the right wing's mirror image. A
//! part's children ride along with every copy.

use engine_core::math::{EulerRot, Quat, Vec3};

use super::catalog::{PartKind, default_child_node};
use super::geometry::{Form, Node, find_node, seat, surface};
use super::{CraftDesign, Params, Part, Symmetry};

/// Copies per design part at most (stable `index` = part id × this + copy).
pub const MAX_COPIES: u32 = 64;

/// One part placed in the craft's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// The design part.
    pub source: u32,
    /// Its symmetry copy (0 = the part itself).
    pub copy: u32,
    /// Stable index: `source × MAX_COPIES + copy`.
    pub index: u32,
    pub kind: PartKind,
    pub params: Params,
    /// Craft local.
    pub position: Vec3,
    pub rotation: Quat,
    /// Geometry is mirrored in the part's own X.
    pub mirrored: bool,
    /// Index into the placed list of the part it hangs on.
    pub parent: Option<usize>,
    pub stage: Option<u32>,
    pub paint: u8,
    /// The part's own colour, over its paint slot's.
    pub color: Option<u32>,
}

impl Placed {
    /// A part-local point in the craft's frame.
    pub fn to_craft(&self, local: Vec3) -> Vec3 {
        let l = if self.mirrored {
            Vec3::new(-local.x, local.y, local.z)
        } else {
            local
        };
        self.position + self.rotation * l
    }

    /// A part-local direction in the craft's frame.
    pub fn dir_to_craft(&self, local: Vec3) -> Vec3 {
        let l = if self.mirrored {
            Vec3::new(-local.x, local.y, local.z)
        } else {
            local
        };
        self.rotation * l
    }

    /// A craft-frame point in the part's own frame.
    pub fn to_local(&self, craft: Vec3) -> Vec3 {
        let l = self.rotation.inverse() * (craft - self.position);
        if self.mirrored {
            Vec3::new(-l.x, l.y, l.z)
        } else {
            l
        }
    }

    pub fn form(&self) -> Form {
        Form::of(self.kind, &self.params)
    }

    /// Bounds of the part in the craft's frame (from its form's corners).
    pub fn craft_bounds(&self) -> (Vec3, Vec3) {
        let (lo, hi) = self.form().bounds();
        let mut a = Vec3::splat(f32::MAX);
        let mut b = Vec3::splat(f32::MIN);
        for k in 0..8 {
            let c = Vec3::new(
                if k & 1 == 0 { lo.x } else { hi.x },
                if k & 2 == 0 { lo.y } else { hi.y },
                if k & 4 == 0 { lo.z } else { hi.z },
            );
            let w = self.to_craft(c);
            a = a.min(w);
            b = b.max(w);
        }
        (a, b)
    }
}

/// Reflect a pose across the craft's X = 0 plane.
fn reflect(p: Vec3, q: Quat) -> (Vec3, Quat) {
    (
        Vec3::new(-p.x, p.y, p.z),
        Quat::from_xyzw(q.x, -q.y, -q.z, q.w),
    )
}

fn euler(deg: Vec3) -> Quat {
    Quat::from_euler(
        EulerRot::XYZ,
        deg.x.to_radians(),
        deg.y.to_radians(),
        deg.z.to_radians(),
    )
}

/// Place every part of `design`. Parts in loops or hanging on missing parents are left out.
pub fn resolve(design: &CraftDesign) -> Vec<Placed> {
    let mut out = Vec::new();
    let mut copies = std::collections::HashMap::new();
    if let Some(root) = design.root() {
        place(design, root, None, false, &mut out, &mut copies, 0);
    }
    out
}

/// The node of `kind` named `name`, or its first one.
fn child_node(kind: PartKind, params: &Params, name: &str) -> Node {
    find_node(kind, params, name)
        .or_else(|| super::geometry::nodes(kind, params).into_iter().next())
        .unwrap_or(Node {
            name: "origin",
            pos: Vec3::ZERO,
            normal: Vec3::NEG_Y,
            radius: 0.0,
        })
}

/// Where `part` meets its parent, in the parent's frame, for radial copy `k` of `n`:
/// position and rotation of the part.
pub fn seat_on_parent(
    part: &Part,
    params: &Params,
    parent_kind: PartKind,
    parent_params: &Params,
    k: u32,
    n: u32,
) -> (Vec3, Quat) {
    let a = &part.attach;
    let turn = k as f32 / n.max(1) as f32 * 360.0;
    // Copy 0 is seated on its own; the others are copy 0 turned about the parent's axis, so
    // every copy sits the same way round (seating each against a slanted normal would pick
    // its own shortest arc and could flip a fin's chord).
    let (pt, normal, n0) = if a.node == "surface" {
        let (_, n0) = surface(parent_kind, parent_params, a.along, a.around_deg);
        let (pt, normal) = surface(parent_kind, parent_params, a.along, a.around_deg + turn);
        (pt, normal, n0)
    } else {
        let node = find_node(parent_kind, parent_params, &a.node).unwrap_or(Node {
            name: "origin",
            pos: Vec3::ZERO,
            normal: Vec3::Y,
            radius: 0.0,
        });
        let r = Quat::from_rotation_y(turn.to_radians());
        (r * node.pos, r * node.normal, node.normal)
    };
    let turn_q = [turn, -turn]
        .map(|t| Quat::from_rotation_y(t.to_radians()))
        .into_iter()
        .max_by(|x, y| (*x * n0).dot(normal).total_cmp(&(*y * n0).dot(normal)))
        .unwrap_or(Quat::IDENTITY);
    let name = if a.child_node.is_empty() {
        default_child_node(part.part, &a.node)
    } else {
        a.child_node.as_str()
    };
    let cn = child_node(part.part, params, name);
    // Flying surfaces stand square to the parent's axis even on a tapering skin: leaned
    // with the slope, a tailplane's chord would toe in and the pair fly with a few
    // degrees of crossed incidence. Sweep belongs to the panel, not the seat.
    let axial = matches!(
        Form::of(parent_kind, parent_params),
        Form::Lathe { .. } | Form::Loft(_)
    );
    let flat = Vec3::new(n0.x, 0.0, n0.z);
    let n0 = if axial
        && matches!(part.part, PartKind::Wing | PartKind::Fin | PartKind::Rudder)
        && flat.length() > 0.3
    {
        flat.normalize()
    } else {
        n0
    };
    let q = turn_q * seat(&cn, n0, euler(a.rotation_deg), axial);
    // The shift turns with the copy: fins round a stage all move out, not all to one side.
    let p = pt + normal * a.out_m - q * cn.pos + turn_q * a.offset;
    (p, q)
}

/// The point a part attaches at on its parent and the outward normal there (parent frame).
fn attach_point(part: &Part, parent_kind: PartKind, parent_params: &Params) -> (Vec3, Vec3) {
    let a = &part.attach;
    if a.node == "surface" {
        surface(parent_kind, parent_params, a.along, a.around_deg)
    } else {
        find_node(parent_kind, parent_params, &a.node)
            .map(|n| (n.pos, n.normal))
            .unwrap_or((Vec3::ZERO, Vec3::Y))
    }
}

/// The symmetry a part is placed with: its own, or on an engine mount's ring node the ring's
/// mounts (as many copies as the ring has, on its radius).
pub fn effective_symmetry(
    part: &Part,
    parent_kind: Option<PartKind>,
    parent_params: &Params,
) -> Symmetry {
    if parent_kind == Some(PartKind::EngineMount)
        && let Some(ring) = super::mounts::ring_index(&part.attach.node)
        && let Some(r) = super::mounts::rings(parent_params).get(ring)
    {
        return Symmetry {
            mirror: false,
            ..Symmetry::ring(r.count, r.radius, false)
        };
    }
    part.symmetry
}

/// Where copy `k` of `part` meets its parent (parent frame) under symmetry `sym`: turned
/// about the parent's axis, or set on a ring around the attach point, and moved along the
/// row.
pub fn seat_copy(
    part: &Part,
    params: &Params,
    parent_kind: PartKind,
    parent_params: &Params,
    sym: &Symmetry,
    k: u32,
) -> (Vec3, Quat) {
    let slot = sym.slot(k);
    let n = sym.count.max(1) as u32;
    let (mut p, q) = if sym.ring_m > 0.0 || slot.center {
        let (p0, q0) = seat_on_parent(part, params, parent_kind, parent_params, 0, 1);
        if slot.center {
            (p0, q0)
        } else {
            let (pt, normal) = attach_point(part, parent_kind, parent_params);
            let normal = normal.try_normalize().unwrap_or(Vec3::Y);
            let start = if normal.y.abs() > 0.9 {
                Vec3::X
            } else {
                Vec3::Y.cross(normal).normalize()
            };
            let r = Quat::from_axis_angle(
                normal,
                slot.radial as f32 / n as f32 * std::f32::consts::TAU,
            );
            (pt + r * (p0 - pt) + r * start * sym.ring_m, r * q0)
        }
    } else {
        seat_on_parent(part, params, parent_kind, parent_params, slot.radial, n)
    };
    if sym.row > 1 {
        let axis = [Vec3::X, Vec3::Y, Vec3::Z][sym.row_axis.min(2) as usize];
        p += axis * sym.row_offset(slot.row);
    }
    (p, q)
}

fn place(
    design: &CraftDesign,
    part: &Part,
    parent: Option<(usize, Vec3, Quat)>,
    mirrored_in: bool,
    out: &mut Vec<Placed>,
    copies: &mut std::collections::HashMap<u32, u32>,
    depth: usize,
) {
    if depth > design.parts.len() {
        return;
    }
    let params = part.all_params();
    let sym = match parent {
        Some((pi, _, _)) => effective_symmetry(part, Some(out[pi].kind), &out[pi].params),
        None => Symmetry::NONE,
    };
    let n = sym.per_side() as u32;
    let mirrors: &[bool] = if sym.mirror { &[false, true] } else { &[false] };
    for k in 0..n {
        for &m in mirrors {
            let (p_local, q_local) = match parent {
                None => (part.attach.offset, euler(part.attach.rotation_deg)),
                Some((pi, _, _)) => {
                    let pp: &Placed = &out[pi];
                    seat_copy(part, &params, pp.kind, &pp.params.clone(), &sym, k)
                }
            };
            // The unmirrored chain's pose.
            let (pos, rot) = match parent {
                None => (p_local, q_local),
                Some((_, ppos, prot)) => (ppos + prot * p_local, prot * q_local),
            };
            let mirrored = mirrored_in ^ m;
            let (wp, wq) = if mirrored {
                reflect(pos, rot)
            } else {
                (pos, rot)
            };
            let idx = out.len();
            // Copies count over every placement of the part (a part under a radial parent
            // is placed once per parent copy).
            let count = copies.entry(part.id).or_insert(0);
            let copy = *count;
            *count += 1;
            out.push(Placed {
                source: part.id,
                copy,
                index: part.id * MAX_COPIES + copy.min(MAX_COPIES - 1),
                kind: part.part,
                params: params.clone(),
                position: wp,
                rotation: wq.normalize(),
                mirrored,
                parent: parent.map(|p| p.0),
                stage: part.stage,
                paint: part.paint,
                color: part.color,
            });
            for child in design.children(part.id) {
                place(
                    design,
                    child,
                    Some((idx, pos, rot)),
                    mirrored,
                    out,
                    copies,
                    depth + 1,
                );
            }
        }
    }
}

/// Bounds of every placed part, craft frame.
pub fn bounds(placed: &[Placed]) -> (Vec3, Vec3) {
    let mut a = Vec3::splat(f32::MAX);
    let mut b = Vec3::splat(f32::MIN);
    for p in placed {
        let (lo, hi) = p.craft_bounds();
        a = a.min(lo);
        b = b.max(hi);
    }
    if a.x > b.x {
        (Vec3::ZERO, Vec3::ZERO)
    } else {
        (a, b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Attach, CraftKind, Symmetry};

    fn stack() -> CraftDesign {
        let mut d = CraftDesign::new("t", CraftKind::Rocket);
        let tank = d.add(
            Part::new(PartKind::Tank)
                .with("length", 10.0)
                .with("radius", 2.0),
            None,
        );
        let mut eng = Part::new(PartKind::RocketEngine);
        eng.attach = Attach::node("bottom");
        d.add(eng, Some(tank));
        let mut nose = Part::new(PartKind::Nose).with("radius", 2.0);
        nose.attach = Attach::node("top");
        d.add(nose, Some(tank));
        let mut fin = Part::new(PartKind::Fin);
        fin.attach = Attach::surface(0.1, 0.0);
        fin.symmetry = Symmetry::radial(4);
        d.add(fin, Some(tank));
        d
    }

    #[test]
    fn stacked_parts_meet_at_their_nodes() {
        let placed = resolve(&stack());
        assert_eq!(placed.len(), 1 + 1 + 1 + 4);
        let eng = placed
            .iter()
            .find(|p| p.kind == PartKind::RocketEngine)
            .unwrap();
        // The engine's top node (its origin) sits at the tank's bottom, pointing up.
        assert!(
            (eng.position - Vec3::new(0.0, -5.0, 0.0)).length() < 1e-4,
            "{}",
            eng.position
        );
        assert!((eng.rotation * Vec3::Y - Vec3::Y).length() < 1e-4);
        let nose = placed.iter().find(|p| p.kind == PartKind::Nose).unwrap();
        assert!((nose.position.y - 5.0).abs() < 1e-4);
        assert!((nose.rotation * Vec3::Y - Vec3::Y).length() < 1e-4);
    }

    #[test]
    fn radial_copies_go_round_the_parent() {
        let placed = resolve(&stack());
        let fins: Vec<&Placed> = placed.iter().filter(|p| p.kind == PartKind::Fin).collect();
        assert_eq!(fins.len(), 4);
        let mut indices: Vec<u32> = fins.iter().map(|f| f.index).collect();
        indices.dedup();
        assert_eq!(indices.len(), 4);
        for f in &fins {
            // On the skin (radius 2) and spanning outward.
            let r = Vec3::new(f.position.x, 0.0, f.position.z).length();
            assert!((r - 2.0).abs() < 0.05, "{r}");
            let out = f.rotation * Vec3::X;
            let radial = Vec3::new(f.position.x, 0.0, f.position.z).normalize();
            assert!(out.dot(radial) > 0.99, "{out} {radial}");
        }
        let sum: Vec3 = fins.iter().map(|f| f.position).sum();
        assert!(Vec3::new(sum.x, 0.0, sum.z).length() < 1e-3);
    }

    #[test]
    fn mirror_copies_reflect_and_carry_children() {
        let mut d = CraftDesign::new("p", CraftKind::Plane);
        let body = d.add(
            Part::new(PartKind::Tube)
                .with("length", 8.0)
                .with("radius_top", 0.8)
                .with("radius_bottom", 0.8),
            None,
        );
        let mut wing = Part::new(PartKind::Wing);
        wing.attach = Attach::surface(0.5, 0.0);
        wing.symmetry = Symmetry::MIRROR;
        let w = d.add(wing, Some(body));
        let mut gear = Part::new(PartKind::Gear);
        gear.attach = Attach::surface(0.3, 270.0);
        d.add(gear, Some(w));
        let placed = resolve(&d);
        let wings: Vec<&Placed> = placed.iter().filter(|p| p.kind == PartKind::Wing).collect();
        assert_eq!(wings.len(), 2);
        assert!((wings[0].position.x + wings[1].position.x).abs() < 1e-4);
        assert!(wings[0].mirrored != wings[1].mirrored);
        // The tips point away from each other.
        let tip0 = wings[0].to_craft(Vec3::X * 5.0);
        let tip1 = wings[1].to_craft(Vec3::X * 5.0);
        assert!(tip0.x * tip1.x < 0.0, "{tip0} {tip1}");
        let gears: Vec<&Placed> = placed.iter().filter(|p| p.kind == PartKind::Gear).collect();
        assert_eq!(gears.len(), 2);
        assert!((gears[0].position.x + gears[1].position.x).abs() < 1e-3);
        assert!((gears[0].position.y - gears[1].position.y).abs() < 1e-3);
    }
}
