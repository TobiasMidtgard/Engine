//! Roads, paths and streams drawn as lines in the Build tool: click to add points, drag a
//! point to move it, Ctrl+click a line to take it out.
//!
//! A line is a scene root named by its kind ("Cobbled street") standing on its first point,
//! with its points as children named "Point" (a `Transform` each, in order), and on the root
//! the road itself ([`KitRoad`]): the way the line takes and the lie of the land on both sides
//! of it, felt anew whenever a point moves. The kit builds the road from it, in the editor and
//! in the game alike, so a scene keeps a few numbers a road.

use std::collections::{HashMap, HashSet};

use engine::core::scene::EntityDoc;
use engine::prelude::*;
use engine_kit::KitRoad;
use glam::Vec3Swizzles;
use serde_json::{Map, Value};

use crate::editor::{self, Editor};
use crate::kit;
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
        key: "garden",
        label: "Garden path",
        icon: "🌱",
        width: 1.1,
        tip: "Trodden earth and flat stones 1.1 m wide, from a gate to a door.",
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
        key: "lane",
        label: "Cobbled lane",
        icon: "▪",
        width: 2.8,
        tip: "A cobbled lane 2.8 m wide, for the back rows of a town.",
    },
    LineKind {
        key: "strand",
        label: "Strand",
        icon: "🌊",
        width: 10.0,
        tip: "Sand and pebbles, weed and driftwood 10 m wide. Draw it along the water's edge: \
              half of it lies under the water.",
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
    /// The ground felt for the ghost so far, so that it keeps up with the cursor.
    felt: Felt,
}

/// Heights of the ground on a lattice of points, each asked for once: a landscape answers one
/// question quickly and the thousands a road has slowly.
#[derive(Default)]
struct Felt(HashMap<(i64, i64), Option<f64>>);

/// From one point of the lattice to the next, meters.
const FEEL: f64 = 1.5;

impl Felt {
    /// The ground at `p`, evenly between the points about it.
    fn height(&mut self, land: &engine::world::Ground, p: DVec3) -> Option<f64> {
        let (x, z) = (p.x / FEEL, p.z / FEEL);
        let (i, j) = (x.floor(), z.floor());
        let mut at = |u: f64, v: f64| {
            *self
                .0
                .entry(((i + u) as i64, (j + v) as i64))
                .or_insert_with(|| {
                    land.height(DVec3::new((i + u) * FEEL, p.y + 6.0, (j + v) * FEEL))
                })
        };
        let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let near = mix(at(0.0, 0.0)?, at(1.0, 0.0)?, x - i);
        let far = mix(at(0.0, 1.0)?, at(1.0, 1.0)?, x - i);
        Some(mix(near, far, z - j))
    }
}

// --------------------------------------------------------------------------- geometry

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

/// The land under a road, as `engine_kit` wants it, for a line through `pts`: the ground's
/// own height where the line's points lie on the ground, the line's own where they lie on
/// something else (a floor, a deck).
fn drape(world: &World, kind: &LineKind, pts: &[DVec3], felt: &mut Felt) -> KitRoad {
    let origin = pts.first().copied().unwrap_or_default();
    let land = world.get_resource::<engine::world::Ground>();
    let on_land: Vec<bool> = pts
        .iter()
        .map(|p| {
            land.and_then(|g| g.height(*p + DVec3::Y * 2.0))
                .is_some_and(|y| (y - p.y).abs() < 0.35)
        })
        .collect();
    // Which stretch of the line a point is on: the one it is nearest to.
    let grounded = |p: DVec3| {
        let away = |i: usize| {
            let (a, d) = (pts[i], pts[i + 1] - pts[i]);
            let t = ((p - a).xz().dot(d.xz()) / d.xz().length_squared().max(1e-9)).clamp(0.0, 1.0);
            (a + d * t).xz().distance_squared(p.xz())
        };
        (0..pts.len().saturating_sub(1))
            .min_by(|a, b| away(*a).total_cmp(&away(*b)))
            .is_some_and(|i| on_land[i] && on_land[i + 1])
    };
    let line: Vec<Vec3> = pts.iter().map(|p| (*p - origin).as_vec3()).collect();
    let seed = (origin.x * 7.0 + origin.z * 31.0).abs() as u32 + pts.len() as u32;
    let mut on = (Vec3::MAX, false);
    let mut road = KitRoad::lay(kind.key, kind.width, seed, &line, &mut |p| {
        // (Seven heights are asked for at every step: the stretch is looked for once.)
        if on.0.distance_squared(p) > 9.0 {
            on = (p, grounded(origin + p.as_dvec3()));
        }
        let at = origin + p.as_dvec3();
        let y = land.filter(|_| on.1).and_then(|g| felt.height(g, at));
        y.map_or(p.y, |y| (y - origin.y) as f32)
    });
    road.bare = !on_land.iter().all(|l| *l);
    road
}

/// A line as a scene document: its road on a root at the first point, with its points.
fn doc(kind: &LineKind, pts: &[DVec3], road: &KitRoad) -> EntityDoc {
    let origin = pts.first().copied().unwrap_or_default();
    let mut root = named(kind.label, Transform::from_translation(origin));
    root.components.insert("KitRoad".into(), to_value(road));
    for p in pts {
        root.children
            .push(named(POINT, Transform::from_translation(*p - origin)));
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

/// Lays a new line down, for a bigger step to take in.
pub fn lay(world: &mut World, kind: &LineKind, pts: &[DVec3]) -> Option<Command> {
    if pts.len() < 2 {
        return None;
    }
    let d = doc(kind, pts, &drape(world, kind, pts, &mut Felt::default()));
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
    let d = doc(kind, pts, &drape(world, kind, pts, &mut Felt::default()));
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
    if pts.len() < 2 {
        clear_ghost(world, tool);
        return;
    }
    let road = drape(world, kind, pts, &mut tool.felt);
    let at = Transform::from_translation(pts[0] + DVec3::Y * 0.02);
    let root = match tool.ghost.take() {
        Some((e, _)) if world.get_entity(e).is_ok() => e,
        _ => world
            .spawn((EditorOnly, Name::new("Line ghost"), engine_kit::KitGhost))
            .id(),
    };
    world.entity_mut(root).insert((at, road));
    tool.ghost = Some((root, key));
}

pub fn clear_ghost(world: &mut World, tool: &mut LineTool) {
    tool.felt.0.clear();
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
    let grass = crate::town::growth(world);
    let skips = |e: Entity| skip.contains(&e) || grass.contains(&e);
    crate::picking::surface_and_normal(world, origin, dir, &skips)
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
        let picked = crate::town::pick(world, origin, dir)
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
    fn a_line_keeps_its_points_and_lies_on_the_land() {
        struct Hill;
        impl engine::world::GroundQuery for Hill {
            fn sample(&self, p: DVec3) -> Option<engine::world::GroundSample> {
                Some(engine::world::GroundSample {
                    height: p.x * 0.1 + (p.z * 0.3).sin(),
                    normal: Vec3::Y,
                    surface: Default::default(),
                })
            }
        }
        let mut world = World::new();
        world.insert_resource(engine::world::Ground(std::sync::Arc::new(Hill)));
        let on = |x: f64, z: f64, up: f64| DVec3::new(x, x * 0.1 + (z * 0.3).sin() + up, z);
        let pts = [on(2.0, 2.0, 0.0), on(12.0, 2.0, 0.0), on(12.0, 14.0, 0.0)];
        for k in LINES {
            let road = drape(&world, k, &pts, &mut Felt::default());
            assert!(
                !road.bare && road.rows.len() > 20,
                "{}: {} rows",
                k.key,
                road.rows.len()
            );
            for r in &road.rows {
                let mid = on(pts[0].x + f64::from(r[0]), pts[0].z + f64::from(r[1]), 0.0);
                let y = pts[0].y + f64::from(r[2 + engine_kit::road::ACROSS / 2]);
                assert!((mid.y - y).abs() < 0.04, "{}: {y} on {}", k.key, mid.y);
            }
            let d = doc(k, &pts, &road);
            assert_eq!(d.name.as_deref(), Some(k.label));
            assert_eq!(d.children.len(), 3);
            assert!(d.children.iter().all(|c| c.name.as_deref() == Some(POINT)));
            assert_eq!(from_name(k.label).unwrap().key, k.key);
        }
        // On a deck two meters up it keeps to the deck.
        let deck = [on(2.0, 2.0, 2.0), on(12.0, 2.0, 2.0)];
        let road = drape(&world, &LINES[2], &deck, &mut Felt::default());
        let last = road.rows.last().unwrap();
        assert!(last[2..].iter().all(|h| (h - 1.0).abs() < 0.02), "{last:?}");
        assert!(road.bare);
    }

    #[test]
    fn a_line_is_as_long_as_its_way() {
        let pts = [
            DVec3::new(2.0, 0.0, 2.0),
            DVec3::new(12.0, 0.0, 2.0),
            DVec3::new(12.0, 1.0, 12.0),
        ];
        assert!((length(&pts) - (10.0 + 101f64.sqrt())).abs() < 1e-9);
    }
}
