//! The editor's hands: pick a part, then move, turn or size it by handles in the view.
//!
//! * **Place** (1): click a part to select it, drag the selected part to put it somewhere
//!   else on the craft ([`crate::hold`]).
//! * **Move** (2): arrows along each axis, squares for two axes at once, the middle for the
//!   view's plane.
//! * **Turn** (3): a ring round each axis, the outer ring round the line of sight.
//! * **Size** (4): grips on the part's faces that pull its real dimensions (a tank's length,
//!   a wing's span), the middle for all of them.
//!
//! G, R and S start the same without aiming for a handle, as in modelling tools: move the
//! mouse, X, Y or Z keep to one axis (Shift+axis: all but it), type a number for an exact
//! amount, click or Enter to keep it, Escape or right-click to drop it. Ctrl turns snapping
//! round while held, Shift moves finely. A drag of any kind is one undo step.

use engine::prelude::*;
use engine_vehicles::craft::catalog::ParamSpec;
use engine_vehicles::craft::geometry::{self, Form};
use engine_vehicles::craft::{self, CraftDesign, Part, Placed};

use crate::cam::Lens;
use crate::editor::Editor;

/// Move steps offered, metres, and turn steps, degrees.
pub const MOVE_STEPS: [f32; 6] = [0.01, 0.05, 0.1, 0.25, 0.5, 1.0];
pub const TURN_STEPS: [f32; 7] = [1.0, 5.0, 10.0, 15.0, 30.0, 45.0, 90.0];

/// Handle sizes, logical pixels.
const ARM: f32 = 104.0;
const PICK: f32 = 12.0;

/// Axis colours, sRGB: X red, Y green, Z blue, softened to sit with the panels.
pub const AXIS_HEX: [u32; 3] = [0xff5d5d, 0x7fdc5a, 0x4c9dff];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Place,
    Move,
    Turn,
    Size,
    /// Cross-sections of a shaped fuselage ([`crate::shape`]).
    Shape,
}

impl Tool {
    pub const ALL: [(Tool, &'static str, &'static str, &'static str); 5] = [
        (
            Tool::Place,
            "place",
            "Place",
            "Click to select. Drag the selected part to put it somewhere else.",
        ),
        (
            Tool::Move,
            "move",
            "Move",
            "Arrows slide the part along an axis, squares along two. G moves it straight away.",
        ),
        (
            Tool::Turn,
            "turn",
            "Turn",
            "Rings turn the part round each axis. R turns it straight away.",
        ),
        (
            Tool::Size,
            "size",
            "Size",
            "Pull a face to change that dimension. S sizes it straight away.",
        ),
        (
            Tool::Shape,
            "shape",
            "Shape",
            "Drag the points of a shaped fuselage's cross-sections.",
        ),
    ];

    pub fn id(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|t| t.0 == self)
            .map_or("place", |t| t.1)
    }

    pub fn from_id(id: &str) -> Option<Tool> {
        Self::ALL.iter().find(|t| t.1 == id).map(|t| t.0)
    }
}

/// Where a held part may go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Snap {
    /// Attach points when the cursor is near one, else the skin.
    #[default]
    Auto,
    /// Only attach points.
    Nodes,
    /// Only the skin.
    Skin,
}

/// Something to grab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    /// Slide along axis 0..3.
    Axis(usize),
    /// Slide in the plane square to axis 0..3.
    Plane(usize),
    /// Slide in the view's plane.
    Free,
    /// Turn round axis 0..3.
    Ring(usize),
    /// Turn round the line of sight.
    ViewRing,
    /// Pull the face on the axis' + (`true`) or − side.
    Face(usize, bool),
    /// Every dimension at once.
    All,
}

/// A handle being dragged.
#[derive(Debug, Clone)]
pub struct Drag {
    pub handle: Handle,
    /// The design as the drag found it.
    start: CraftDesign,
    /// The copy the handles stand on, as the drag found it, and the part's first copy.
    copy: Placed,
    first: Placed,
    pub pivot: Vec3,
    pub axes: [Vec3; 3],
    /// Cursor where it began.
    from: Vec2,
    /// Started with a key: follows the mouse with no button held.
    pub modal: bool,
    /// The kind of change (the handle may change on the way: X, Y, Z).
    pub tool: Tool,
    /// A number typed for the exact amount.
    pub typed: String,
    /// The change so far: metres (along the axis, or a vector), degrees.
    pub amount: f32,
    pub shift: Vec3,
    /// What it says beside the handles.
    pub says: String,
    /// The change was put on the undo list.
    noted: bool,
    /// The tool a key took over from: giving up goes back to it.
    was: Option<Tool>,
}

#[derive(Resource, Debug, Default)]
pub struct Tools {
    pub tool: Tool,
    /// Handles follow the part's own axes (else the craft's).
    pub local: bool,
    pub snapping: bool,
    /// Indices into [`MOVE_STEPS`] and [`TURN_STEPS`].
    pub move_step: usize,
    pub turn_step: usize,
    pub snap: Snap,
    /// The handle under the cursor.
    pub hot: Option<Handle>,
    pub drag: Option<Drag>,
    /// The part under the cursor.
    pub hover: Option<u32>,
    /// The copy of the selected part that was clicked: the handles stand there.
    pub copy: u32,
    /// Parts in hand ([`crate::hold`]).
    pub held: Option<crate::hold::Held>,
    /// A marking in hand ([`crate::mark`]), the grip of the one being edited that the cursor
    /// is on, and the marking under the cursor.
    pub mark: Option<crate::mark::Hand>,
    pub grip: Option<crate::mark::Grip>,
    pub mark_hover: Option<(u32, usize)>,
    /// The last skin a marking was tried on.
    pub skin: Option<((u32, u64), std::sync::Arc<Mesh>)>,
    /// A press on the craft, waiting to be a click or a drag: where, and the part.
    press: Option<(Vec2, Option<u32>, u32)>,
    /// The cursor last frame (or a scripted one in picture runs).
    pub cursor: Option<Vec2>,
    /// The parts' real drawn surfaces, for picking.
    pub hulls: Hulls,
}

impl Tools {
    pub fn new() -> Self {
        Self {
            snapping: true,
            move_step: 2,
            turn_step: 3,
            ..Default::default()
        }
    }

    /// The left button belongs to a handle or a held part, not to the camera.
    pub fn owns_mouse(&self) -> bool {
        self.hot.is_some()
            || self.drag.is_some()
            || self.held.is_some()
            || self.mark.is_some()
            || self.grip.is_some()
            || self.press.is_some_and(|p| p.1.is_some())
    }

    pub fn move_m(&self) -> f32 {
        MOVE_STEPS[self.move_step.min(MOVE_STEPS.len() - 1)]
    }

    pub fn turn_deg(&self) -> f32 {
        TURN_STEPS[self.turn_step.min(TURN_STEPS.len() - 1)]
    }
}

/// A part's drawn triangles in its own frame, and their box.
#[derive(Debug, Clone)]
pub struct Hull {
    pub tris: std::sync::Arc<Vec<[Vec3; 3]>>,
    pub lo: Vec3,
    pub hi: Vec3,
}

/// Drawn surfaces by part kind and parameters.
#[derive(Debug, Default)]
pub struct Hulls(std::collections::HashMap<(u32, u64), Hull>);

/// What a ray met first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Index into the placed list.
    pub placed: usize,
    pub t: f32,
    /// Craft frame.
    pub at: Vec3,
    pub normal: Vec3,
}

impl Hulls {
    /// The drawn surface of a placed part (worked out once per shape).
    pub fn of(&mut self, p: &Placed) -> Hull {
        let key = (p.kind as u32, p.params.hash());
        if self.0.len() > 4000 {
            self.0.clear();
        }
        self.0
            .entry(key)
            .or_insert_with(|| {
                let one = Placed {
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    mirrored: false,
                    parent: None,
                    ..p.clone()
                };
                let tris = craft::tunnel::triangles(std::slice::from_ref(&one));
                let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                for v in tris.iter().flatten() {
                    lo = lo.min(*v);
                    hi = hi.max(*v);
                }
                if tris.is_empty() {
                    // Nothing drawn as triangles (a bare propeller): its form's box.
                    (lo, hi) = Form::of(p.kind, &p.params).bounds();
                }
                Hull {
                    tris: std::sync::Arc::new(tris),
                    lo,
                    hi,
                }
            })
            .clone()
    }

    /// The first part a craft-frame ray meets, on what is really drawn. `skip` leaves
    /// parts out.
    pub fn cast(
        &mut self,
        placed: &[Placed],
        o: Vec3,
        d: Vec3,
        skip: impl Fn(&Placed) -> bool,
    ) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        for (i, p) in placed.iter().enumerate() {
            if skip(p) {
                continue;
            }
            let h = self.of(p);
            let lo = p.to_local(o);
            let ld = p.to_local(o + d) - lo;
            let Some(enter) = ray_box(lo, ld, h.lo, h.hi) else {
                continue;
            };
            if best.is_some_and(|b| b.t < enter) {
                continue;
            }
            if h.tris.is_empty() {
                best = Some(Hit {
                    placed: i,
                    t: enter,
                    at: o + d * enter,
                    normal: -d,
                });
                continue;
            }
            for tri in h.tris.iter() {
                if let Some(t) = crate::shape::ray_triangle(lo, ld, *tri)
                    && best.is_none_or(|b| t < b.t)
                {
                    let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
                    let n = p.dir_to_craft(n).normalize_or(-d);
                    best = Some(Hit {
                        placed: i,
                        t,
                        at: o + d * t,
                        normal: if n.dot(d) > 0.0 { -n } else { n },
                    });
                }
            }
        }
        best
    }
}

/// Where a ray enters a box (0 from inside).
fn ray_box(o: Vec3, d: Vec3, lo: Vec3, hi: Vec3) -> Option<f32> {
    let (mut t0, mut t1) = (0.0f32, f32::MAX);
    for k in 0..3 {
        if d[k].abs() < 1e-9 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

/// A dimension a part can be pulled along: how its drawn box answers each parameter.
#[derive(Debug, Clone)]
pub struct Pull {
    pub spec: &'static ParamSpec,
    /// Share of the box's length along the axis this parameter carries.
    pub share: f32,
    /// Both faces move when it changes.
    pub both: bool,
}

/// The parameters that stretch a part along its axis `k`, strongest first.
pub fn pulls(part: &Part, k: usize) -> Vec<Pull> {
    let base = part.all_params();
    let (lo, hi) = Form::of(part.part, &base).bounds();
    let ext = (hi[k] - lo[k]).max(1e-3);
    let mut out: Vec<Pull> = Vec::new();
    for spec in part.part.def().params {
        if spec.is_choice() || spec.unit != "m" {
            continue;
        }
        let v = part.param(spec.key);
        if v.abs() < 1e-4 {
            continue;
        }
        // A tenth more of it (or less, at the top of its range).
        let up = spec.clamp(v * 1.1);
        let to = if (up - v).abs() > v.abs() * 0.02 {
            up
        } else {
            spec.clamp(v * 0.9)
        };
        let rel = (to - v) / v;
        if rel.abs() < 1e-3 {
            continue;
        }
        let mut q = part.clone();
        q.params.insert(spec.key.into(), to);
        let (a, b) = Form::of(part.part, &q.all_params()).bounds();
        let share = ((b[k] - a[k]) - (hi[k] - lo[k])) / ext / rel;
        if share > 0.08 {
            let (dl, dh) = ((a[k] - lo[k]).abs(), (b[k] - hi[k]).abs());
            out.push(Pull {
                spec,
                share,
                both: dl.min(dh) > 0.25 * dl.max(dh),
            });
        }
    }
    out.sort_by(|a, b| b.share.total_cmp(&a.share));
    out
}

/// The handles' place, axes and reach for the current tool and selection.
#[derive(Debug, Clone)]
pub struct Rig {
    pub pivot: Vec3,
    pub axes: [Vec3; 3],
    /// Metres per logical pixel at the pivot.
    pub m: f32,
    /// The face grips of the Size tool: axis, side, place.
    pub faces: Vec<(usize, bool, Vec3)>,
    /// The copy they stand on.
    pub copy: Placed,
    pub first: Placed,
}

/// The copy of the selected part the handles stand on, and its first copy.
fn stand(ed: &Editor, tools: &Tools) -> Option<(Placed, Placed)> {
    let id = ed.selected?;
    let first = ed.placed.iter().find(|p| p.source == id && p.copy == 0)?;
    let copy = ed
        .placed
        .iter()
        .find(|p| p.source == id && p.copy == tools.copy)
        .unwrap_or(first);
    Some((copy.clone(), first.clone()))
}

/// The middle of a part's drawn box.
fn middle(p: &Placed) -> Vec3 {
    let (lo, hi) = Form::of(p.kind, &p.params).bounds();
    p.to_craft((lo + hi) * 0.5)
}

/// Where a part meets its parent (what it turns about).
fn hinge(ed: &Editor, p: &Placed) -> Vec3 {
    let Some(part) = ed.design.part(p.source) else {
        return p.position;
    };
    let a = &part.attach;
    let name = if a.child_node.is_empty() {
        craft::catalog::default_child_node(part.part, &a.node)
    } else {
        a.child_node.as_str()
    };
    let nodes = geometry::nodes(p.kind, &p.params);
    nodes
        .iter()
        .find(|n| n.name == name)
        .or(nodes.first())
        .map_or(p.position, |n| p.to_craft(n.pos))
}

pub fn rig(ed: &Editor, tools: &Tools, lens: &Lens, scale: f32) -> Option<Rig> {
    let (copy, first) = stand(ed, tools)?;
    let tool = tools.drag.as_ref().map_or(tools.tool, |d| d.tool);
    let is_root = ed
        .design
        .part(copy.source)
        .is_some_and(|p| p.parent.is_none());
    // The root part carries the craft: it is sized, never moved.
    if matches!(tool, Tool::Move | Tool::Turn) && is_root {
        return None;
    }
    let own = |k: usize| copy.dir_to_craft([Vec3::X, Vec3::Y, Vec3::Z][k]);
    let (pivot, axes) = match tool {
        Tool::Move => (
            middle(&copy),
            if tools.local {
                [own(0), own(1), own(2)]
            } else {
                [Vec3::X, Vec3::Y, Vec3::Z]
            },
        ),
        Tool::Turn => (
            hinge(ed, &copy),
            if tools.local {
                [own(0), own(1), own(2)]
            } else {
                [Vec3::X, Vec3::Y, Vec3::Z]
            },
        ),
        Tool::Size => (middle(&copy), [own(0), own(1), own(2)]),
        _ => return None,
    };
    let m = lens.metres(pivot) * scale;
    let mut faces = Vec::new();
    if tool == Tool::Size
        && let Some(part) = ed.design.part(copy.source)
    {
        let (lo, hi) = Form::of(copy.kind, &copy.params).bounds();
        let mid = (lo + hi) * 0.5;
        for k in 0..3 {
            if pulls(part, k).is_empty() {
                continue;
            }
            for side in [true, false] {
                let mut l = mid;
                l[k] = if side { hi[k] } else { lo[k] };
                let mut at = copy.to_craft(l);
                // A little off the face, so it shows.
                let out = own(k) * if side { 1.0 } else { -1.0 };
                at += out * m * 16.0;
                faces.push((k, side, at));
            }
        }
    }
    Some(Rig {
        pivot,
        axes,
        m,
        faces,
        copy,
        first,
    })
}

/// A ring's points (craft frame), and whether each stands on the near side.
pub fn ring_points(rig: &Rig, k: usize, lens: &Lens) -> Vec<(Vec3, bool)> {
    let n = rig.axes[k].normalize_or(Vec3::Y);
    let u = n.any_orthonormal_vector();
    let v = n.cross(u);
    let r = ARM * rig.m;
    let see = (lens.at - rig.pivot).normalize_or(Vec3::Y);
    (0..=72)
        .map(|i| {
            let a = i as f32 / 72.0 * std::f32::consts::TAU;
            let out = u * a.cos() + v * a.sin();
            (rig.pivot + out * r, out.dot(see) > -0.06)
        })
        .collect()
}

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Plane squares sit this far out along their two axes, share of the arm.
pub const SQUARE: f32 = 0.42;
/// The view ring's radius, share of the arm.
pub const VIEW_RING: f32 = 1.2;

/// An axis seen end on has no length to drag along.
pub fn end_on(rig: &Rig, k: usize, lens: &Lens) -> bool {
    let see = (rig.pivot - lens.at).normalize_or(Vec3::NEG_Z);
    rig.axes[k].dot(see).abs() > 0.975
}

/// A plane seen edge on has no room to drag in.
pub fn edge_on(rig: &Rig, k: usize, lens: &Lens) -> bool {
    let see = (rig.pivot - lens.at).normalize_or(Vec3::NEG_Z);
    rig.axes[k].dot(see).abs() < 0.2
}

/// The handle under pixel `px`.
pub fn handle_at(rig: &Rig, tool: Tool, lens: &Lens, px: Vec2, scale: f32) -> Option<Handle> {
    let c = lens.px(rig.pivot)?;
    let reach = PICK * scale;
    let mut best: Option<(f32, Handle)> = None;
    let mut offer = |d: f32, h: Handle| {
        if d < reach && best.is_none_or(|b| d < b.0) {
            best = Some((d, h));
        }
    };
    let arm = ARM * rig.m;
    match tool {
        Tool::Move => {
            offer(px.distance(c) - 2.0 * scale, Handle::Free);
            for k in 0..3 {
                if !end_on(rig, k, lens)
                    && let (Some(a), Some(b)) = (
                        lens.px(rig.pivot + rig.axes[k] * arm * 0.22),
                        lens.px(rig.pivot + rig.axes[k] * arm * 1.08),
                    )
                {
                    offer(seg_dist(px, a, b), Handle::Axis(k));
                }
                if !edge_on(rig, k, lens) {
                    let (a, b) = (rig.axes[(k + 1) % 3], rig.axes[(k + 2) % 3]);
                    if let Some(p) = lens.px(rig.pivot + (a + b) * arm * SQUARE) {
                        offer(px.distance(p) - 3.0 * scale, Handle::Plane(k));
                    }
                }
            }
        }
        Tool::Turn => {
            for k in 0..3 {
                let pts = ring_points(rig, k, lens);
                for w in pts.windows(2) {
                    if !(w[0].1 && w[1].1) {
                        continue;
                    }
                    if let (Some(a), Some(b)) = (lens.px(w[0].0), lens.px(w[1].0)) {
                        offer(seg_dist(px, a, b), Handle::Ring(k));
                    }
                }
            }
            offer(
                (px.distance(c) - ARM * VIEW_RING * scale).abs() + 1.0,
                Handle::ViewRing,
            );
        }
        Tool::Size => {
            offer(px.distance(c), Handle::All);
            for (k, side, at) in &rig.faces {
                if let Some(p) = lens.px(*at) {
                    offer(px.distance(p) - 2.0 * scale, Handle::Face(*k, *side));
                }
            }
        }
        _ => {}
    }
    best.map(|b| b.1)
}

/// Where a ray meets a plane.
fn on_plane(o: Vec3, d: Vec3, at: Vec3, n: Vec3) -> Option<Vec3> {
    let den = d.dot(n);
    if den.abs() < 1e-4 {
        return None;
    }
    let t = (at - o).dot(n) / den;
    (t > 0.0).then_some(o + d * t)
}

/// How far along the line (`at`, unit `a`) a ray passes nearest it.
fn on_line(o: Vec3, d: Vec3, at: Vec3, a: Vec3) -> Option<f32> {
    let w = at - o;
    let b = a.dot(d);
    let den = 1.0 - b * b;
    (den > 1e-5).then(|| (b * d.dot(w) - a.dot(w)) / den)
}

pub fn snap_to(v: f32, step: f32) -> f32 {
    if step > 0.0 {
        (v / step).round() * step
    } else {
        v
    }
}

/// Names of the craft's directions, for the − and + side of X, Y and Z.
const WAYS: [[&str; 2]; 3] = [["Left", "Right"], ["Down", "Up"], ["Forward", "Back"]];

fn metres(v: f32) -> String {
    if v.abs() < 0.995 {
        format!("{:.0} cm", v * 100.0)
    } else {
        format!("{v:.2} m")
    }
}

/// Begin dragging `handle`.
pub fn begin(ed: &Editor, tools: &mut Tools, rig: &Rig, handle: Handle, px: Vec2, modal: bool) {
    let tool = match handle {
        Handle::Axis(_) | Handle::Plane(_) | Handle::Free => Tool::Move,
        Handle::Ring(_) | Handle::ViewRing => Tool::Turn,
        Handle::Face(..) | Handle::All => Tool::Size,
    };
    tools.drag = Some(Drag {
        handle,
        start: ed.design.clone(),
        copy: rig.copy.clone(),
        first: rig.first.clone(),
        pivot: rig.pivot,
        axes: rig.axes,
        from: px,
        modal,
        tool,
        typed: String::new(),
        amount: 0.0,
        shift: Vec3::ZERO,
        says: String::new(),
        noted: false,
        was: None,
    });
}

/// How finely and how snapped the drag goes this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Feel {
    pub fine: bool,
    /// Snapping turned round (Ctrl held).
    pub flip: bool,
}

/// Follow the cursor (or the typed number) with the drag under way.
pub fn drag_to(ed: &mut Editor, tools: &mut Tools, lens: &Lens, px: Vec2, feel: Feel) {
    let (move_step, turn_step) = (tools.move_m(), tools.turn_deg());
    let snapping = tools.snapping != feel.flip;
    let local = tools.local;
    let Some(drag) = tools.drag.as_mut() else {
        return;
    };
    // Fine: the hand moves a tenth as far.
    let px = if feel.fine {
        drag.from + (px - drag.from) * 0.1
    } else {
        px
    };
    let typed: Option<f32> = drag.typed.parse().ok();
    let (o0, d0) = lens.ray(drag.from);
    let (o1, d1) = lens.ray(px);
    let step = if !snapping {
        0.0
    } else if feel.fine {
        move_step * 0.1
    } else {
        move_step
    };
    let mut next = drag.start.clone();
    let tops: Vec<u32> = tops_of(ed, &drag.start);
    match drag.handle {
        Handle::Axis(k) => {
            let a = drag.axes[k].normalize_or(Vec3::Y);
            let run = match typed {
                Some(v) => v,
                None => {
                    let (Some(t0), Some(t1)) = (
                        on_line(o0, d0, drag.pivot, a),
                        on_line(o1, d1, drag.pivot, a),
                    ) else {
                        return;
                    };
                    snap_to(t1 - t0, step)
                }
            };
            drag.amount = run;
            drag.shift = a * run;
            drag.says = if local {
                format!("{} {}", ["X", "Y", "Z"][k], metres(run))
            } else {
                format!("{} {}", WAYS[k][(run >= 0.0) as usize], metres(run.abs()))
            };
        }
        Handle::Plane(_) | Handle::Free => {
            let n = match drag.handle {
                Handle::Plane(k) => drag.axes[k].normalize_or(Vec3::Y),
                _ => -lens.forward(),
            };
            let (Some(a), Some(b)) = (
                on_plane(o0, d0, drag.pivot, n),
                on_plane(o1, d1, drag.pivot, n),
            ) else {
                return;
            };
            let mut s = b - a;
            if step > 0.0 {
                let mut q = Vec3::ZERO;
                for ax in drag.axes {
                    let ax = ax.normalize_or_zero();
                    q += ax * snap_to(s.dot(ax), step);
                }
                s = q;
            }
            drag.shift = s;
            drag.amount = s.length();
            drag.says = metres(s.length());
        }
        Handle::Ring(_) | Handle::ViewRing => {
            let axis = match drag.handle {
                Handle::Ring(k) => drag.axes[k].normalize_or(Vec3::Y),
                _ => -lens.forward(),
            };
            let deg = match typed {
                Some(v) => v,
                None => {
                    let edge = axis.dot(lens.forward()).abs() < 0.12;
                    let raw = match (
                        on_plane(o0, d0, drag.pivot, axis),
                        on_plane(o1, d1, drag.pivot, axis),
                    ) {
                        (Some(a), Some(b)) if !edge => {
                            let (a, b) = (a - drag.pivot, b - drag.pivot);
                            axis.dot(a.cross(b)).atan2(a.dot(b)).to_degrees()
                        }
                        // Edge on: across the ring, as if rolling it.
                        _ => {
                            let across = lens.forward().cross(axis).normalize_or(Vec3::X);
                            let m = lens.metres(drag.pivot);
                            let r = m * ARM;
                            let s =
                                lens.turn * Vec3::new(px.x - drag.from.x, drag.from.y - px.y, 0.0);
                            (-s.dot(across) * m / r).to_degrees()
                        }
                    };
                    let step = if !snapping {
                        0.0
                    } else if feel.fine {
                        turn_step * 0.2
                    } else {
                        turn_step
                    };
                    snap_to(raw, step)
                }
            };
            drag.amount = deg;
            drag.shift = axis;
            drag.says = format!("{deg:+.1}°").replace(".0°", "°");
        }
        Handle::Face(k, side) => {
            let Some(part) = drag.start.part(drag.copy.source) else {
                return;
            };
            let ps = pulls(part, k);
            let Some(lead) = ps.first() else {
                return;
            };
            let a = drag.axes[k].normalize_or(Vec3::Y) * if side { 1.0 } else { -1.0 };
            let was = part.param(lead.spec.key);
            let to = match typed {
                Some(v) => v,
                None => {
                    let (Some(t0), Some(t1)) = (
                        on_line(o0, d0, drag.pivot, a),
                        on_line(o1, d1, drag.pivot, a),
                    ) else {
                        return;
                    };
                    let (lo, hi) = Form::of(drag.copy.kind, &drag.copy.params).bounds();
                    let ext = (hi[k] - lo[k]).max(1e-3);
                    let run = (t1 - t0) * if lead.both { 2.0 } else { 1.0 };
                    // The box follows the face; the parameter carries its share of it.
                    let f = 1.0 + run / ext / lead.share.max(0.2);
                    snap_to(was * f.max(0.02), step.min(was * 0.5))
                }
            };
            let to = lead.spec.clamp(to);
            let f = to / was.max(1e-6);
            for id in same_kind(ed, &drag.start, drag.copy.source) {
                if let Some(p) = next.part_mut(id) {
                    for q in &ps {
                        // The ones that carry the same dimension go together (a tube's two
                        // radii), a side effect of another (sweep's reach) stays.
                        if q.share > lead.share * 0.6 || q.spec.key == lead.spec.key {
                            let v = p.param(q.spec.key) * f;
                            p.set(q.spec.key, v);
                        }
                    }
                }
            }
            drag.amount = to;
            drag.says = format!("{} {}", lead.spec.label, metres(to));
        }
        Handle::All => {
            let f = match typed {
                Some(v) => v.max(0.02),
                None => {
                    // Away from the middle grows, toward it shrinks.
                    let run = (px - drag.from).dot(Vec2::new(1.0, -1.0).normalize());
                    let f = (run / 260.0).exp();
                    if snapping {
                        snap_to(f, 0.05).max(0.05)
                    } else {
                        f
                    }
                }
            };
            for id in same_kind(ed, &drag.start, drag.copy.source) {
                if let Some(p) = next.part_mut(id) {
                    for spec in p.part.def().params {
                        if !spec.is_choice() && spec.unit == "m" {
                            let v = p.param(spec.key) * f;
                            p.set(spec.key, v);
                        }
                    }
                }
            }
            drag.amount = f;
            drag.says = format!("× {f:.2}");
        }
    }
    if drag.tool != Tool::Size {
        // Into the part's own frame on the copy in hand, out of it on the first copy: every
        // copy moves the way the one in hand does.
        let through = |v: Vec3| -> Vec3 {
            let l = drag.copy.to_local(drag.copy.position + v);
            drag.first.dir_to_craft(l)
        };
        let shift = through(drag.shift);
        let hand = if drag.copy.mirrored != drag.first.mirrored {
            -1.0
        } else {
            1.0
        };
        for id in tops {
            let parent = drag.start.part(id).and_then(|p| p.parent);
            let Some(parent) = parent else { continue };
            let at = |s: u32| ed.placed.iter().find(|p| p.source == s && p.copy == 0);
            let turn = at(parent).map_or(Quat::IDENTITY, |p| p.rotation);
            // The placed list follows the drag, but a parent outside it stands still.
            if drag.tool == Tool::Move {
                if let Some(p) = next.part_mut(id) {
                    p.attach.offset += turn.inverse() * shift;
                }
            } else {
                let q = if id == drag.first.source {
                    drag.first.rotation
                } else {
                    match drag.start_turn(id) {
                        Some(q) => q,
                        None => continue,
                    }
                };
                if let Some(p) = next.part_mut(id) {
                    let r = Quat::from_axis_angle(
                        shift.normalize_or(Vec3::Y),
                        (drag.amount * hand).to_radians(),
                    );
                    p.attach.rotation_deg = turned(p.attach.rotation_deg, q, r);
                }
            }
        }
    }
    if next != ed.design {
        if !drag.noted {
            drag.noted = true;
            ed.begin_live();
        }
        ed.live(|d| *d = next);
    }
}

impl Drag {
    /// How part `id` stood when the drag began.
    fn start_turn(&self, id: u32) -> Option<Quat> {
        craft::resolve(&self.start)
            .iter()
            .find(|p| p.source == id && p.copy == 0)
            .map(|p| p.rotation)
    }
}

/// A part's extra turn after turning it by `r` (craft frame) from where it stood, `q`.
///
/// A seated part stands at `parent · align · extra`, so `extra' = extra · q⁻¹ · r · q`.
pub fn turned(extra_deg: Vec3, q: Quat, r: Quat) -> Vec3 {
    let e = Quat::from_euler(
        EulerRot::XYZ,
        extra_deg.x.to_radians(),
        extra_deg.y.to_radians(),
        extra_deg.z.to_radians(),
    );
    let (x, y, z) = (e * q.inverse() * r * q)
        .normalize()
        .to_euler(EulerRot::XYZ);
    // Clean numbers: a hundredth of a degree is below what a part shows.
    let tidy = |v: f32| (v.to_degrees() * 100.0).round() / 100.0 + 0.0;
    Vec3::new(tidy(x), tidy(y), tidy(z))
}

/// The selected parts that move by themselves.
fn tops_of(ed: &Editor, start: &CraftDesign) -> Vec<u32> {
    ed.tops()
        .into_iter()
        .filter(|t| start.part(*t).is_some_and(|p| p.parent.is_some()))
        .collect()
}

/// The selected parts of the main one's kind: sizing sizes them together.
fn same_kind(ed: &Editor, start: &CraftDesign, main: u32) -> Vec<u32> {
    let kind = start.part(main).map(|p| p.part);
    let mut v: Vec<u32> = ed
        .selection()
        .into_iter()
        .filter(|i| start.part(*i).map(|p| p.part) == kind)
        .collect();
    if !v.contains(&main) {
        v.push(main);
    }
    v
}

/// Keep the drag's change.
pub fn keep(tools: &mut Tools) {
    tools.drag = None;
}

/// Put everything back as the drag found it.
pub fn drop_drag(ed: &mut Editor, tools: &mut Tools) {
    if let Some(d) = tools.drag.take() {
        if d.noted {
            ed.undo_quietly();
        }
        if let Some(t) = d.was {
            tools.tool = t;
        }
    }
}

/// Start G, R or S: the handle a key starts with.
pub fn modal(ed: &Editor, tools: &mut Tools, lens: &Lens, scale: f32, tool: Tool, px: Vec2) {
    let was = tools.tool;
    tools.tool = tool;
    let Some(r) = rig(ed, tools, lens, scale) else {
        tools.tool = was;
        return;
    };
    let h = match tool {
        Tool::Turn => Handle::ViewRing,
        Tool::Size => Handle::All,
        _ => Handle::Free,
    };
    begin(ed, tools, &r, h, px, true);
    if let Some(d) = tools.drag.as_mut() {
        d.was = Some(was);
    }
}

/// Keep a drag to axis `k` (or, with `not`, to the plane square to it).
pub fn to_axis(tools: &mut Tools, k: usize, not: bool) {
    if let Some(d) = tools.drag.as_mut() {
        let h = match d.tool {
            Tool::Turn => Handle::Ring(k),
            Tool::Size => Handle::Face(k, true),
            _ if not => Handle::Plane(k),
            _ => Handle::Axis(k),
        };
        // The same key again lets go of the axis.
        d.handle = if d.handle == h {
            match d.tool {
                Tool::Turn => Handle::ViewRing,
                Tool::Size => Handle::All,
                _ => Handle::Free,
            }
        } else {
            h
        };
    }
}

/// The mouse at work in the view: hover, handles, clicks, drags and parts in hand.
#[allow(clippy::too_many_arguments)]
pub fn hands(
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<Mouse>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Res<engine::core::window::Window>,
    ui: Option<Res<engine_ui::input::UiInputState>>,
    view: Option<Res<engine_ui::layout::UiViewport>>,
    cams: Query<(&Transform, &Camera), With<crate::hangar::Orbit>>,
    flight: Res<crate::flight::Flight>,
    mut ed: ResMut<Editor>,
    mut tools: ResMut<Tools>,
) {
    if flight.active() {
        tools.hot = None;
        tools.hover = None;
        tools.press = None;
        return;
    }
    let Ok((t, cam)) = cams.single() else {
        return;
    };
    let lens = Lens::of(t, cam, &window, ed.lift);
    let scale = view.map_or(1.0, |v| v.scale);
    let over_ui = ui.as_ref().is_some_and(|u| u.hit.is_some());
    let (ed, tools) = (&mut *ed, &mut *tools);
    let Some(px) = motion.position else {
        tools.hot = None;
        tools.hover = None;
        return;
    };
    tools.cursor = Some(px);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let feel = Feel {
        fine: shift,
        flip: ctrl,
    };
    let (left, left_up) = (
        mouse.just_pressed(MouseButton::Left),
        mouse.just_released(MouseButton::Left),
    );

    // A part in hand goes with the cursor until it is put down.
    if tools.held.is_some() {
        tools.hot = None;
        crate::hold::carry(ed, tools, &lens, scale, px, over_ui, ctrl);
        let by_drag = tools.held.as_ref().is_some_and(|h| h.by_drag);
        if mouse.just_pressed(MouseButton::Right) {
            crate::hold::put_back(ed, tools);
        } else if (by_drag && left_up) || (!by_drag && left) {
            crate::hold::put_down(ed, tools, over_ui, shift);
        }
        return;
    }

    // A marking in hand goes with it too.
    if let Some(h) = &tools.mark {
        let by_drag = h.by_drag();
        tools.hot = None;
        crate::mark::carry(ed, tools, &lens, px, over_ui, ctrl);
        if mouse.just_pressed(MouseButton::Right) {
            crate::mark::put_back(ed, tools);
            ed.note.clear();
        } else if by_drag && !mouse.pressed(MouseButton::Left) || !by_drag && left && !over_ui {
            crate::mark::put_down(ed, tools, over_ui, shift);
        }
        return;
    }

    // A drag under way.
    if tools.drag.is_some() {
        drag_to(ed, tools, &lens, px, feel);
        let modal = tools.drag.as_ref().is_some_and(|d| d.modal);
        if modal {
            if mouse.just_pressed(MouseButton::Right) {
                drop_drag(ed, tools);
            } else if left {
                keep(tools);
            }
        } else if mouse.just_pressed(MouseButton::Right) {
            drop_drag(ed, tools);
        } else if !mouse.pressed(MouseButton::Left) {
            keep(tools);
        }
        return;
    }

    if over_ui || ed.solo() {
        tools.hot = None;
        tools.hover = None;
        tools.grip = None;
        tools.mark_hover = None;
        if left {
            tools.press = None;
        }
        return;
    }

    // What the cursor is on.
    let r = rig(ed, tools, &lens, scale);
    if tools.press.is_none() {
        tools.hot = r
            .as_ref()
            .and_then(|r| handle_at(r, tools.tool, &lens, px, scale));
    }
    let (o, d) = lens.ray(px);
    let busy = mouse.pressed(MouseButton::Left)
        || mouse.pressed(MouseButton::Right)
        || mouse.pressed(MouseButton::Middle);
    if !busy || left {
        let hit = tools.hulls.cast(&ed.placed, o, d, |_| false);
        tools.hover = hit.map(|h| ed.placed[h.placed].source);
        (tools.grip, tools.mark_hover) = (None, None);
        if ed.painting && ed.brush.is_none() {
            use crate::mark::{self, Grip};
            tools.mark_hover = hit.and_then(|h| mark::mark_at(ed, h.placed, h.at));
            tools.grip = mark::grip_at(ed, &lens, px, scale)
                .or_else(|| tools.mark_hover.map(|_| Grip::Body));
            if left && let Some(grip) = tools.grip {
                tools.press = None;
                if grip == Grip::Body
                    && let Some(m) = tools.mark_hover
                {
                    ed.pick_mark(m.0, m.1);
                    tools.copy = hit.map_or(0, |h| ed.placed[h.placed].copy);
                }
                mark::grab(ed, tools, &lens, grip, px);
                return;
            }
        }
        if left {
            if let (Some(h), Some(r)) = (tools.hot, r.as_ref()) {
                begin(ed, tools, r, h, px, false);
                tools.press = None;
                return;
            }
            if ed.shape.took_press {
                tools.press = None;
                return;
            }
            // Only the part already selected can be dragged off: the view turns otherwise.
            let on = hit.map(|h| (ed.placed[h.placed].source, ed.placed[h.placed].copy));
            let own = tools.tool == Tool::Place
                && on.is_some_and(|(s, _)| {
                    ed.selected == Some(s) && ed.design.part(s).is_some_and(|p| p.parent.is_some())
                });
            tools.press = Some((
                px,
                own.then(|| on.map(|o| o.0)).flatten(),
                on.map_or(0, |o| o.1),
            ));
        }
    }
    let Some((from, own, _)) = tools.press else {
        return;
    };
    if mouse.pressed(MouseButton::Left)
        && px.distance(from) > 7.0 * scale
        && let Some(id) = own
    {
        tools.press = None;
        crate::hold::pick_up(ed, tools, id);
        return;
    }
    if left_up {
        tools.press = None;
        if px.distance(from) > 5.0 * scale {
            return;
        }
        click(ed, tools, &lens, px, shift || ctrl);
    }
}

/// Rest the cursor at `px` (picture runs): hover, and carry what is in hand.
pub fn point(ed: &mut Editor, tools: &mut Tools, lens: &Lens, scale: f32, px: Vec2) {
    tools.cursor = Some(px);
    if tools.held.is_some() {
        crate::hold::carry(ed, tools, lens, scale, px, false, false);
        return;
    }
    if tools.mark.is_some() {
        crate::mark::carry(ed, tools, lens, px, false, false);
        return;
    }
    let (o, d) = lens.ray(px);
    tools.hot =
        rig(ed, tools, lens, scale).and_then(|r| handle_at(&r, tools.tool, lens, px, scale));
    tools.hover = tools
        .hulls
        .cast(&ed.placed, o, d, |_| false)
        .map(|h| ed.placed[h.placed].source);
}

/// Take hold of a handle by name (`x`, `y`, `z`) and pull it by `by` pixels, still held
/// (picture runs).
pub fn tug(ed: &mut Editor, tools: &mut Tools, lens: &Lens, scale: f32, name: &str, by: Vec2) {
    let Some(r) = rig(ed, tools, lens, scale) else {
        return;
    };
    let k = match name {
        "x" => 0,
        "z" => 2,
        _ => 1,
    };
    let h = match tools.tool {
        Tool::Turn => Handle::Ring(k),
        Tool::Size => Handle::Face(k, true),
        _ => Handle::Axis(k),
    };
    let at = match h {
        Handle::Ring(_) => ring_points(&r, k, lens).iter().find(|p| p.1).map(|p| p.0),
        Handle::Face(..) => r.faces.iter().find(|f| f.0 == k && f.1).map(|f| f.2),
        _ => Some(r.pivot + r.axes[k] * r.m * 70.0),
    };
    let Some(px) = at.and_then(|p| lens.px(p)) else {
        return;
    };
    begin(ed, tools, &r, h, px, true);
    drag_to(ed, tools, lens, px + by, Feel::default());
}

/// A click in the view: paint the part with the brush, or select what is there (nothing: the craft).
pub fn click(ed: &mut Editor, tools: &mut Tools, lens: &Lens, px: Vec2, add: bool) {
    let (o, d) = lens.ray(px);
    match tools.hulls.cast(&ed.placed, o, d, |_| false) {
        Some(h) => {
            let (id, copy) = (ed.placed[h.placed].source, ed.placed[h.placed].copy);
            if let Some(slot) = ed.brush.filter(|_| ed.painting) {
                ed.paint(id, slot, add);
                return;
            }
            ed.mark_sel = None;
            ed.select(id, add);
            if ed.selected == Some(id) {
                tools.copy = copy;
            }
        }
        None if !add => {
            ed.mark_sel = None;
            ed.selected = None;
            ed.extra.clear();
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_vehicles::craft::catalog::PartKind;

    fn lens(from: DVec3) -> Lens {
        let t = Transform::from_translation(from).looking_at(DVec3::ZERO, Vec3::Y);
        Lens {
            at: t.translation.as_vec3(),
            turn: t.rotation,
            tan: 0.28,
            size: Vec2::new(2560.0, 1440.0),
        }
    }

    fn wing(ed: &mut Editor, tools: &mut Tools, tool: Tool) -> u32 {
        let id = ed
            .design
            .parts
            .iter()
            .find(|p| p.part == PartKind::Wing && p.symmetry.mirror)
            .unwrap()
            .id;
        ed.select(id, false);
        tools.tool = tool;
        id
    }

    fn at(ed: &Editor, id: u32, copy: u32) -> Placed {
        ed.placed
            .iter()
            .find(|p| p.source == id && p.copy == copy)
            .unwrap()
            .clone()
    }

    /// Dragging the up arrow lifts the part by what the cursor moved, on both sides, as one
    /// undo step; Escape puts it back.
    #[test]
    fn an_arrow_slides_the_part_and_its_mirror_along_one_axis() {
        let mut ed = Editor::new("twin_jet");
        let mut tools = Tools::new();
        let id = wing(&mut ed, &mut tools, Tool::Move);
        let l = lens(DVec3::new(40.0, 14.0, -40.0));
        for copy in [0, 1] {
            tools.copy = copy;
            let before = [at(&ed, id, 0).position, at(&ed, id, 1).position];
            let r = rig(&ed, &tools, &l, 1.0).unwrap();
            let grab = l.px(r.pivot + Vec3::Y * r.m * 70.0).unwrap();
            assert_eq!(
                handle_at(&r, Tool::Move, &l, grab, 1.0),
                Some(Handle::Axis(1))
            );
            begin(&ed, &mut tools, &r, Handle::Axis(1), grab, false);
            tools.snapping = false;
            let to = l.px(r.pivot + Vec3::Y * (r.m * 70.0 + 1.0)).unwrap();
            for k in 1..=4 {
                let p = grab.lerp(to, k as f32 / 4.0);
                drag_to(&mut ed, &mut tools, &l, p, Feel::default());
            }
            for c in 0..2 {
                let d = at(&ed, id, c).position - before[c as usize];
                assert!((d - Vec3::Y).length() < 0.02, "copy {c}: {d}");
            }
            drop_drag(&mut ed, &mut tools);
            assert!((at(&ed, id, 0).position - before[0]).length() < 1e-4);
        }
        // Sideways on the mirrored side moves both out.
        tools.copy = 1;
        let was = [at(&ed, id, 0).position, at(&ed, id, 1).position];
        let r = rig(&ed, &tools, &l, 1.0).unwrap();
        begin(&ed, &mut tools, &r, Handle::Axis(0), Vec2::ZERO, true);
        tools.drag.as_mut().unwrap().typed = "-0.5".into();
        drag_to(&mut ed, &mut tools, &l, Vec2::ZERO, Feel::default());
        keep(&mut tools);
        let now = [at(&ed, id, 0).position, at(&ed, id, 1).position];
        assert!((now[1].x - was[1].x + 0.5).abs() < 1e-3, "{now:?} {was:?}");
        assert!((now[0].x - was[0].x - 0.5).abs() < 1e-3, "{now:?} {was:?}");
        ed.undo();
        assert!((at(&ed, id, 1).position - was[1]).length() < 1e-4);
    }

    /// A ring turns the part about where it is fixed, by the angle asked for.
    #[test]
    fn a_ring_turns_the_part_about_its_joint() {
        let mut ed = Editor::new("twin_jet");
        let mut tools = Tools::new();
        let id = wing(&mut ed, &mut tools, Tool::Turn);
        let l = lens(DVec3::new(40.0, 14.0, -40.0));
        for (copy, k) in [(0, 0), (0, 2), (1, 2), (1, 1)] {
            tools.copy = copy;
            let was = at(&ed, id, copy);
            let r = rig(&ed, &tools, &l, 1.0).unwrap();
            begin(&ed, &mut tools, &r, Handle::Ring(k), Vec2::ZERO, true);
            tools.drag.as_mut().unwrap().typed = "10".into();
            drag_to(&mut ed, &mut tools, &l, Vec2::ZERO, Feel::default());
            let now = at(&ed, id, copy);
            let want = Quat::from_axis_angle(r.axes[k], 10f32.to_radians());
            for v in [Vec3::X, Vec3::Y, Vec3::Z] {
                let (a, b) = (want * was.dir_to_craft(v), now.dir_to_craft(v));
                assert!((a - b).length() < 1e-3, "copy {copy} axis {k}: {a} {b}");
            }
            assert!((hinge(&ed, &now) - hinge(&ed, &was)).length() < 1e-3);
            drop_drag(&mut ed, &mut tools);
        }
    }

    /// The Size grips pull real dimensions: a tank's top its length, its side both its radii.
    #[test]
    fn a_face_pulls_the_dimension_behind_it() {
        let mut ed = Editor::new("heavy_launcher");
        let mut tools = Tools::new();
        let tank = ed
            .design
            .parts
            .iter()
            .find(|p| p.part == PartKind::Tank)
            .unwrap()
            .clone();
        let long = pulls(&tank, 1);
        assert_eq!(long[0].spec.key, "length");
        let wide = pulls(&tank, 0);
        assert!(wide[0].spec.key.starts_with("radius"), "{wide:?}");
        assert!(wide[0].both);
        ed.select(tank.id, false);
        tools.tool = Tool::Size;
        let l = lens(DVec3::new(90.0, 20.0, 90.0));
        let r = rig(&ed, &tools, &l, 1.0).unwrap();
        assert!(r.faces.len() >= 4);
        begin(&ed, &mut tools, &r, Handle::Face(1, true), Vec2::ZERO, true);
        tools.drag.as_mut().unwrap().typed = "9.5".into();
        drag_to(&mut ed, &mut tools, &l, Vec2::ZERO, Feel::default());
        assert!((ed.design.part(tank.id).unwrap().param("length") - 9.5).abs() < 1e-3);
        assert!(tools.drag.as_ref().unwrap().says.contains("9.50 m"));
    }

    /// Clicking goes by what is drawn: just off a wing's edge, inside its box, is no hit.
    #[test]
    fn picking_uses_the_drawn_surface() {
        let ed = Editor::new("twin_jet");
        let mut hulls = Hulls::default();
        let w = ed
            .placed
            .iter()
            .position(|p| p.kind == PartKind::Wing)
            .unwrap();
        let p = &ed.placed[w];
        let (lo, hi) = Form::of(p.kind, &p.params).bounds();
        // Straight down through the box's corner a swept wing leaves empty.
        let mut empty = 0;
        for k in 0..4 {
            let c = Vec3::new(
                if k & 1 == 0 { lo.x + 0.1 } else { hi.x - 0.1 },
                hi.y,
                if k & 2 == 0 { lo.z + 0.1 } else { hi.z - 0.1 },
            );
            let o = p.to_craft(c) + Vec3::Y * 20.0;
            let only = [p.clone()];
            if hulls.cast(&only, o, Vec3::NEG_Y, |_| false).is_none() {
                empty += 1;
            }
        }
        assert!(empty >= 1);
        let o = middle(p) + Vec3::Y * 20.0;
        assert!(hulls.cast(&ed.placed, o, Vec3::NEG_Y, |_| false).is_some());
    }
}
