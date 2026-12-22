//! Roads, paths and streams drawn as lines in the Build tool: click to add points, drag a
//! point to move it, Ctrl+click a line to take it out.
//!
//! A line is a scene root named by its kind ("Cobbled street") standing on its first point,
//! with its points as children named "Point" (a `Transform` each, in order) and its meshes
//! after them, rebuilt from the points whenever they change. Like the kit's pieces it holds
//! only engine components, so the game streams it as it is.

use std::collections::HashSet;

use engine::core::scene::EntityDoc;
use engine::prelude::*;
use engine::world::SurfaceId;
use engine::world::physics::{Collider, RigidBody};
use serde_json::{Map, Value};

use crate::editor::{self, Editor};
use crate::kit::{self, Mat, Part};
use crate::scene_ops::{self, EditorOnly, InScene};
use crate::undo::Command;
use crate::view::ViewInfo;

/// A kind of line.
#[derive(Debug, Clone, Copy)]
pub struct LineKind {
    pub key: &'static str,
    /// The line's root name.
    pub label: &'static str,
    pub icon: &'static str,
    /// Across, meters.
    pub width: f32,
    pub tip: &'static str,
}

pub const LINES: &[LineKind] = &[
    LineKind {
        key: "path",
        label: "Footpath",
        icon: "〰",
        width: 1.6,
        tip: "A trodden dirt path 1.6 m wide.",
    },
    LineKind {
        key: "track",
        label: "Cart track",
        icon: "🐎",
        width: 3.4,
        tip: "Two wheel ruts with grass between, 3.4 m wide: the lanes between farms.",
    },
    LineKind {
        key: "street",
        label: "Cobbled street",
        icon: "■",
        width: 4.6,
        tip: "A cobbled street 4.6 m wide with kerb stones.",
    },
    LineKind {
        key: "stream",
        label: "Stream",
        icon: "🌊",
        width: 2.2,
        tip: "A stream 2.2 m wide between muddy banks, stones and reeds. Drawn as a water \
              surface (not a simulated body, so it costs no water budget); put a footbridge \
              over it from Water and bridges.",
    },
];

pub fn find(key: &str) -> Option<&'static LineKind> {
    LINES.iter().find(|l| l.key == key)
}

/// The line a root's name says it is.
pub fn from_name(name: &str) -> Option<&'static LineKind> {
    LINES.iter().find(|l| l.label == name)
}

const POINT: &str = "Point";
/// A new point this close to another line's point (meters) joins it: crossroads and forks.
const JOIN_M: f64 = 1.5;
/// Screen distance (points) to grab a line's point.
const GRAB_PX: f32 = 11.0;

/// The line being drawn and the point being dragged.
#[derive(Default)]
pub struct LineTool {
    /// The kind drawn on click; `None` while the palette has a piece picked.
    pub kind: Option<&'static str>,
    /// Points placed so far (world).
    pub drawing: Vec<DVec3>,
    /// Where the next point would go.
    pub hover: Option<DVec3>,
    /// A line's point under the cursor (line, index).
    pub grab: Option<(Entity, usize)>,
    /// The point being dragged and where it is now.
    pub dragging: Option<(Entity, usize, DVec3)>,
    ghost: Option<(Entity, String)>,
}

// --------------------------------------------------------------------------- geometry

fn seg_rot(d: Vec3) -> Quat {
    let h = (d.x * d.x + d.z * d.z).sqrt();
    Quat::from_rotation_y((-d.z).atan2(d.x)) * Quat::from_rotation_z(d.y.atan2(h))
}

fn slab(name: &'static str, a: Vec3, b: Vec3, width: f32, thick: f32, lift: f32, mat: Mat) -> Part {
    let d = b - a;
    Part {
        name,
        shape: Shape::Cuboid {
            size: [d.length() + 0.01, thick, width],
        },
        mat,
        at: (a + b) * 0.5 + Vec3::Y * (lift - thick * 0.5),
        rot: seg_rot(d),
        solid: false,
    }
}

fn disc(name: &'static str, at: Vec3, radius: f32, thick: f32, lift: f32, mat: Mat) -> Part {
    Part {
        name,
        shape: Shape::Cylinder {
            radius,
            height: thick,
            segments: 0,
        },
        mat,
        at: at + Vec3::Y * (lift - thick * 0.5),
        rot: Quat::IDENTITY,
        solid: false,
    }
}

fn hash01(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9e37_79b9) ^ 0x7f4a_7c15;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.0
}

/// Things set along both sides of a line every `step` meters, `off` out from its middle and
/// `rough` off the row (0: a mason's, 1: as they fell): (where, which way along, which side, a
/// steady random 0..1).
fn along_sides(
    pts: &[Vec3],
    off: f32,
    step: f32,
    rough: f32,
    mut f: impl FnMut(Vec3, Vec3, f32, f32),
) {
    let mut k = 0u32;
    for w in pts.windows(2) {
        let d = w[1] - w[0];
        let len = d.length();
        if len < 1e-3 {
            continue;
        }
        let dir = d / len;
        let side = Vec3::new(-dir.z, 0.0, dir.x).normalize_or_zero();
        let n = (len / step).floor().max(1.0) as u32;
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            for s in [-1.0f32, 1.0] {
                k += 1;
                let r = hash01(k);
                let jitter = (hash01(k * 3 + 1) - 0.5) * step * 0.5 * rough;
                let at = w[0] + d * t + dir * jitter + side * s * (off + (r - 0.5) * 0.3 * rough);
                f(at, dir, s, r);
            }
        }
    }
}

/// A line's meshes for points in its frame.
pub fn parts(kind: &LineKind, pts: &[Vec3]) -> Vec<Part> {
    let w = kind.width;
    let mut p = Vec::new();
    let strip = |p: &mut Vec<Part>, name, width: f32, thick, lift, mat, solid: bool| {
        for s in pts.windows(2) {
            let mut part = slab(name, s[0], s[1], width, thick, lift, mat);
            part.solid = solid;
            p.push(part);
        }
        for &at in pts {
            p.push(disc(name, at, width * 0.5, thick, lift, mat));
        }
    };
    match kind.key {
        "path" => strip(&mut p, "Path", w, 0.1, 0.035, Mat::Gravel, false),
        "track" => {
            strip(&mut p, "Track", w, 0.1, 0.03, Mat::Gravel, false);
            strip(&mut p, "Verge", 0.7, 0.1, 0.045, Mat::Crop, false);
        }
        "street" => {
            strip(&mut p, "Street", w, 0.14, 0.05, Mat::Cobbles, true);
            along_sides(pts, w * 0.5 - 0.1, 0.86, 0.12, |at, dir, _, r| {
                p.push(Part {
                    name: "Kerb stone",
                    shape: Shape::RoundedCuboid {
                        size: [0.82 + r * 0.06, 0.16, 0.24],
                        radius: 0.025,
                        segments: 2,
                    },
                    mat: Mat::Footing,
                    at: at + Vec3::Y * 0.06,
                    rot: seg_rot(Vec3::new(dir.x, 0.0, dir.z)),
                    solid: false,
                });
            });
        }
        "stream" => {
            strip(&mut p, "Stream bank", w + 1.4, 0.1, 0.025, Mat::Soil, false);
            strip(&mut p, "Stream", w, 0.04, 0.07, Mat::Water, false);
            along_sides(pts, w * 0.5 + 0.15, 0.7, 1.0, |at, dir, _, r| {
                let size = [0.3 + r * 0.45, 0.12 + r * 0.16, 0.26 + r * 0.25];
                p.push(Part {
                    name: "Bank stone",
                    shape: Shape::RoundedCuboid {
                        size,
                        radius: 0.05,
                        segments: 2,
                    },
                    mat: Mat::Stone,
                    at: at + Vec3::Y * (size[1] * 0.4),
                    rot: seg_rot(Vec3::new(dir.x, 0.0, dir.z)) * Quat::from_rotation_y(r * 2.0),
                    solid: false,
                });
            });
            along_sides(pts, w * 0.5 + 0.55, 3.1, 1.0, |at, _, s, r| {
                if r < 0.55 {
                    return;
                }
                for k in 0..4 {
                    let q = hash01((r * 9000.0) as u32 + k);
                    let h = 0.8 + q * 0.6;
                    p.push(Part {
                        name: "Reed",
                        shape: Shape::Cylinder {
                            radius: 0.022,
                            height: h,
                            segments: 0,
                        },
                        mat: Mat::Crop,
                        at: at + Vec3::new((q - 0.5) * 0.4, h * 0.5, (r - 0.5) * 0.4 * s),
                        rot: Quat::from_rotation_z((q - 0.5) * 0.35),
                        solid: false,
                    });
                }
            });
        }
        _ => {}
    }
    p
}

/// Length across the ground, meters.
pub fn length(pts: &[DVec3]) -> f64 {
    pts.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

fn to_value(v: &impl serde::Serialize) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

fn named(name: &str, t: Transform) -> EntityDoc {
    let mut c = Map::new();
    c.insert("Transform".into(), to_value(&t));
    EntityDoc {
        name: Some(name.into()),
        components: c,
        children: Vec::new(),
    }
}

/// A line as a scene document: root on the first point, points, then meshes.
pub fn doc(kind: &LineKind, pts: &[DVec3], surface_id: &dyn Fn(&str) -> SurfaceId) -> EntityDoc {
    let origin = pts.first().copied().unwrap_or_default();
    let mut root = named(kind.label, Transform::from_translation(origin));
    let local: Vec<Vec3> = pts.iter().map(|p| (*p - origin).as_vec3()).collect();
    for p in &local {
        root.children
            .push(named(POINT, Transform::from_translation(p.as_dvec3())));
    }
    for part in parts(kind, &local) {
        let mut d = named(
            part.name,
            Transform::from_translation(part.at.as_dvec3()).with_rotation(part.rot),
        );
        let mut r = MeshRenderer::new(part.shape, kit::material(part.mat));
        r.cast_shadows = !matches!(
            part.mat,
            Mat::Water | Mat::Soil | Mat::Gravel | Mat::Cobbles
        );
        d.components.insert("MeshRenderer".into(), to_value(&r));
        if part.solid
            && let Shape::Cuboid { size } | Shape::RoundedCuboid { size, .. } = part.shape
        {
            d.components
                .insert("RigidBody".into(), to_value(&RigidBody::fixed()));
            let mut c = Collider::cuboid(Vec3::from(size) * 0.5);
            c.surface = surface_id(kit::surface(part.mat));
            d.components.insert("Collider".into(), to_value(&c));
        }
        root.children.push(d);
    }
    root
}

// --------------------------------------------------------------------------- the scene

/// The scene's lines: (root, kind, points in the world).
pub fn lines(world: &mut World) -> Vec<(Entity, &'static LineKind, Vec<DVec3>)> {
    let mut q =
        world.query_filtered::<(Entity, &Name, &Transform), (With<InScene>, Without<ChildOf>)>();
    let roots: Vec<(Entity, &'static LineKind, DVec3)> = q
        .iter(world)
        .filter_map(|(e, n, t)| from_name(n.as_str()).map(|k| (e, k, t.translation)))
        .collect();
    roots
        .into_iter()
        .map(|(e, k, origin)| {
            let pts = world
                .get::<Children>(e)
                .map(|c| {
                    c.iter()
                        .filter(|c| world.get::<Name>(*c).is_some_and(|n| n.as_str() == POINT))
                        .filter_map(|c| world.get::<Transform>(c).map(|t| origin + t.translation))
                        .collect()
                })
                .unwrap_or_default();
            (e, k, pts)
        })
        .collect()
}

fn surfaces(world: &World) -> engine::world::SurfaceMaterials {
    world
        .get_resource::<engine::world::SurfaceMaterials>()
        .cloned()
        .unwrap_or_default()
}

/// Lays a new line down, for a bigger step to take in.
pub fn lay(world: &mut World, kind: &LineKind, pts: &[DVec3]) -> Option<Command> {
    if pts.len() < 2 {
        return None;
    }
    let s = surfaces(world);
    let d = doc(kind, pts, &|n| s.id_or_default(n));
    let e = scene_ops::spawn_doc_tree(world, &d, None);
    Some(Command::Spawned {
        saved: scene_ops::save_entity(world, e),
        parent: None,
    })
}

/// Lay a new line down, as one undo step.
pub fn add(
    world: &mut World,
    editor: &mut Editor,
    kind: &LineKind,
    pts: &[DVec3],
) -> Option<Entity> {
    let cmd = lay(world, kind, pts)?;
    let Command::Spawned { saved, .. } = &cmd else {
        return None;
    };
    let e = saved.old;
    let t = editor::now(world);
    editor.history.record(
        world,
        Command::Group(
            format!("Draw {} ({:.0} m)", kind.label.to_lowercase(), length(pts)),
            vec![cmd],
        ),
        t,
    );
    editor.info(
        t,
        format!(
            "Drew a {} {:.0} m long",
            kind.label.to_lowercase(),
            length(pts)
        ),
    );
    Some(e)
}

/// Lay a line again through new points (a point moved), as one undo step. Returns the new
/// root.
pub fn relay(world: &mut World, editor: &mut Editor, e: Entity, pts: &[DVec3]) -> Option<Entity> {
    let kind = from_name(world.get::<Name>(e)?.as_str())?;
    let saved = scene_ops::save_entity(world, e);
    world.entity_mut(e).despawn();
    let s = surfaces(world);
    let d = doc(kind, pts, &|n| s.id_or_default(n));
    let new = scene_ops::spawn_doc_tree(world, &d, None);
    let cmds = vec![
        Command::Despawned {
            saved,
            parent: None,
        },
        Command::Spawned {
            saved: scene_ops::save_entity(world, new),
            parent: None,
        },
    ];
    let t = editor::now(world);
    editor.history.record(
        world,
        Command::Group(
            format!("Move a point of the {}", kind.label.to_lowercase()),
            cmds,
        ),
        t,
    );
    editor.selection.retain(|&s| s != e);
    Some(new)
}

/// Where a point goes for a cursor on `hit`: onto another line's point when close (a
/// junction), else on the fine grid unless `exact`.
pub fn snap_point(world: &mut World, hit: DVec3, exact: bool, skip: Option<Entity>) -> DVec3 {
    let mut best: Option<(f64, DVec3)> = None;
    for (e, _, pts) in lines(world) {
        if Some(e) == skip {
            continue;
        }
        for p in pts {
            let d = (p - hit).length();
            if d < JOIN_M && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, p));
            }
        }
    }
    if let Some((_, p)) = best {
        return p;
    }
    if exact {
        return hit;
    }
    let f = kit::FINE * 2.0;
    DVec3::new((hit.x / f).round() * f, hit.y, (hit.z / f).round() * f)
}

// ------------------------------------------------------------------------------ the tool

fn ghost_key(kind: &LineKind, pts: &[DVec3]) -> String {
    let mut s = kind.key.to_string();
    for p in pts {
        s.push_str(&format!(":{:.2},{:.2},{:.2}", p.x, p.y, p.z));
    }
    s
}

fn update_ghost(world: &mut World, tool: &mut LineTool, kind: &LineKind, pts: &[DVec3]) {
    let key = ghost_key(kind, pts);
    if tool.ghost.as_ref().is_some_and(|(_, k)| *k == key) {
        return;
    }
    clear_ghost(world, tool);
    if pts.len() < 2 {
        return;
    }
    let origin = pts[0];
    let local: Vec<Vec3> = pts.iter().map(|p| (*p - origin).as_vec3()).collect();
    let root = world
        .spawn((
            EditorOnly,
            Transform::from_translation(origin),
            Name::new("Line ghost"),
        ))
        .id();
    let tint = StandardMaterial::hex(0x8fd3ff)
        .with_alpha(0.5)
        .with_emissive([0.25, 0.55, 0.9], 0.8);
    for part in parts(kind, &local) {
        let mut r = MeshRenderer::new(part.shape, tint);
        r.cast_shadows = false;
        world.spawn((
            EditorOnly,
            Transform::from_translation(part.at.as_dvec3() + DVec3::Y * 0.02)
                .with_rotation(part.rot),
            r,
            ChildOf(root),
        ));
    }
    tool.ghost = Some((root, key));
}

pub fn clear_ghost(world: &mut World, tool: &mut LineTool) {
    if let Some((g, _)) = tool.ghost.take()
        && world.get_entity(g).is_ok()
    {
        world.entity_mut(g).despawn();
    }
}

fn ghost_set(world: &World, tool: &LineTool) -> HashSet<Entity> {
    let mut out = HashSet::new();
    if let Some((g, _)) = tool.ghost {
        out.insert(g);
        if let Some(c) = world.get::<Children>(g) {
            out.extend(c.iter());
        }
    }
    out
}

/// Finish the line being drawn (Enter, double-click, or a click on its last point).
pub fn finish(world: &mut World, editor: &mut Editor) {
    let pts = std::mem::take(&mut editor.build.lines.drawing);
    clear_ghost(world, &mut editor.build.lines);
    if let Some(kind) = editor.build.lines.kind.and_then(find) {
        add(world, editor, kind, &pts);
    }
}

/// The ground under a screen point (scene surfaces, else the y = 0 plane), skipping `skip`.
fn ground_hit(
    world: &mut World,
    view: &ViewInfo,
    pos: egui::Pos2,
    skip: &HashSet<Entity>,
) -> Option<DVec3> {
    let (origin, dir) = view.ray(pos);
    crate::picking::surface_and_normal(world, origin, dir, &|e| skip.contains(&e))
        .map(|(p, _)| p)
        .or_else(|| {
            (dir.y < -1e-3).then(|| {
                let t = -origin.y / dir.y as f64;
                origin + dir.as_dvec3() * t
            })
        })
}

/// The line tool in the scene view.
pub fn brush(
    ui: &egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    view: &ViewInfo,
    response: &egui::Response,
) {
    let Some(kind) = editor.build.lines.kind.and_then(find) else {
        return;
    };
    let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
    let (enter, esc, back) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Escape),
            i.key_pressed(egui::Key::Backspace),
        )
    });
    if response.hovered() || !editor.build.lines.drawing.is_empty() {
        if esc {
            editor.build.lines.drawing.clear();
        }
        if back {
            editor.build.lines.drawing.pop();
        }
        if enter {
            finish(world, editor);
            return;
        }
    }
    // Dragging a point of a line already laid.
    if let Some((e, i, _)) = editor.build.lines.dragging {
        let skip: HashSet<Entity> = world
            .get::<Children>(e)
            .map(|c| c.iter().chain([e]).collect())
            .unwrap_or_default();
        if let Some(pos) = response
            .hover_pos()
            .or(ui.input(|i| i.pointer.latest_pos()))
            && let Some(hit) = ground_hit(world, view, pos, &skip)
        {
            let to = snap_point(world, hit, shift, Some(e));
            editor.build.lines.dragging = Some((e, i, to));
        }
        let pts = lines(world)
            .into_iter()
            .find(|(l, _, _)| *l == e)
            .map(|(_, _, p)| p);
        if let (Some(mut pts), Some((_, _, to))) = (pts, editor.build.lines.dragging) {
            if i < pts.len() {
                pts[i] = to;
            }
            if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                editor.build.lines.dragging = None;
                clear_ghost(world, &mut editor.build.lines);
                relay(world, editor, e, &pts);
            } else {
                update_ghost(
                    world,
                    &mut editor.build.lines,
                    kind_of(world, e).unwrap_or(kind),
                    &pts,
                );
            }
        }
        return;
    }
    let Some(pos) = response.hover_pos() else {
        editor.build.lines.hover = None;
        editor.build.lines.grab = None;
        if editor.build.lines.drawing.is_empty() {
            clear_ghost(world, &mut editor.build.lines);
        }
        return;
    };
    if ctrl {
        clear_ghost(world, &mut editor.build.lines);
        let (origin, dir) = view.ray(pos);
        let picked = crate::picking::pick_mesh(world, origin, dir)
            .and_then(|(e, _)| crate::town::piece_of(world, e));
        editor.build.doomed = picked;
        if let Some(e) = picked
            && response.clicked()
        {
            crate::town::remove(world, editor, e);
        }
        return;
    }
    editor.build.doomed = None;
    // A laid line's point under the cursor: drag to move it.
    editor.build.lines.grab = None;
    if editor.build.lines.drawing.is_empty() {
        let mut best: Option<(f32, Entity, usize)> = None;
        for (e, _, pts) in lines(world) {
            for (i, p) in pts.iter().enumerate() {
                if let Some(s) = view.project(*p) {
                    let d = s.distance(pos);
                    if d < GRAB_PX && best.is_none_or(|(b, _, _)| d < b) {
                        best = Some((d, e, i));
                    }
                }
            }
        }
        if let Some((_, e, i)) = best {
            editor.build.lines.grab = Some((e, i));
            if response.drag_started() {
                let at = lines(world)
                    .into_iter()
                    .find(|(l, _, _)| *l == e)
                    .and_then(|(_, _, p)| p.get(i).copied())
                    .unwrap_or_default();
                editor.build.lines.dragging = Some((e, i, at));
            }
            editor.build.lines.hover = None;
            return;
        }
    }
    let skip = ghost_set(world, &editor.build.lines);
    let Some(hit) = ground_hit(world, view, pos, &skip) else {
        editor.build.lines.hover = None;
        return;
    };
    let at = snap_point(world, hit, shift, None);
    editor.build.lines.hover = Some(at);
    let mut pts = editor.build.lines.drawing.clone();
    pts.push(at);
    update_ghost(world, &mut editor.build.lines, kind, &pts);
    if response.double_clicked() {
        finish(world, editor);
    } else if response.clicked() {
        let last = editor.build.lines.drawing.last().copied();
        if last.is_some_and(|l| (l - at).length() < 0.3) {
            finish(world, editor);
        } else {
            editor.build.lines.drawing.push(at);
        }
    }
}

fn kind_of(world: &World, e: Entity) -> Option<&'static LineKind> {
    from_name(world.get::<Name>(e)?.as_str())
}

/// Dots on the points of laid lines and the one being drawn, the grabbed one larger.
pub fn handles(painter: &egui::Painter, world: &mut World, editor: &Editor, view: &ViewInfo) {
    let tool = &editor.build.lines;
    if tool.kind.is_none() {
        return;
    }
    for (e, _, pts) in lines(world) {
        for (i, p) in pts.iter().enumerate() {
            if (*p - view.origin).length() > 120.0 {
                continue;
            }
            let Some(s) = view.project(*p) else { continue };
            let hot = tool.grab == Some((e, i))
                || tool.dragging.is_some_and(|(d, j, _)| d == e && j == i);
            painter.circle(
                s,
                if hot { 6.5 } else { 4.0 },
                if hot {
                    crate::theme::ACCENT
                } else {
                    egui::Color32::from_rgb(235, 235, 240)
                },
                egui::Stroke::new(1.5, egui::Color32::from_rgb(20, 22, 26)),
            );
        }
    }
    for p in tool.drawing.iter().chain(tool.hover.iter()) {
        if let Some(s) = view.project(*p) {
            painter.circle(
                s,
                5.0,
                crate::theme::ACCENT,
                egui::Stroke::new(1.5, egui::Color32::from_rgb(20, 22, 26)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_have_their_points_and_meshes() {
        let pts = [
            DVec3::new(2.0, 0.0, 2.0),
            DVec3::new(12.0, 0.0, 2.0),
            DVec3::new(12.0, 1.0, 12.0),
        ];
        for k in LINES {
            let d = doc(k, &pts, &|_| SurfaceId::default());
            assert_eq!(d.name.as_deref(), Some(k.label));
            let points: Vec<_> = d
                .children
                .iter()
                .filter(|c| c.name.as_deref() == Some(POINT))
                .collect();
            assert_eq!(points.len(), 3);
            assert!(d.children.len() > 3 + 2, "{}: meshes", k.key);
            assert_eq!(from_name(k.label).unwrap().key, k.key);
        }
        assert!((length(&pts) - (10.0 + 101f64.sqrt())).abs() < 1e-9);
    }

    #[test]
    fn slabs_run_along_their_segment() {
        let s = slab(
            "x",
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 10.0),
            2.0,
            0.1,
            0.05,
            Mat::Soil,
        );
        // Local X (the slab's length) points along +Z.
        let along = s.rot * Vec3::X;
        assert!((along - Vec3::Z).length() < 1e-5, "{along}");
        let s = slab(
            "x",
            Vec3::ZERO,
            Vec3::new(10.0, 10.0, 0.0),
            2.0,
            0.1,
            0.05,
            Mat::Soil,
        );
        let along = s.rot * Vec3::X;
        assert!(
            (along - Vec3::new(1.0, 1.0, 0.0).normalize()).length() < 1e-5,
            "{along}"
        );
        // Its width stays level.
        assert!((s.rot * Vec3::Z).y.abs() < 1e-5);
    }
}
