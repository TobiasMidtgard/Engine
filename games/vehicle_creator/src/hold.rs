//! Parts in hand: a part taken from the shelf, or picked up off the craft with everything
//! on it, follows the cursor and shows where it would go. Near a free attach point it snaps
//! there, over the craft's skin it seats itself against the surface, and a click (or letting
//! go) puts it down. Off the craft it floats at the cursor; put down there, a new part is
//! dropped and one that was on the craft goes back. Dropped on the shelf it is taken off.
//!
//! Its copies (mirrored, or spaced round) show while it is held, so what you see is what
//! you get.

use engine::prelude::*;
use engine_vehicles::craft::catalog::PartKind;
use engine_vehicles::craft::geometry::{self, Form};
use engine_vehicles::craft::{self, Attach, CraftDesign, Params, Part, Placed, Symmetry};

use crate::cam::Lens;
use crate::editor::Editor;
use crate::tools::{Snap, Tools, snap_to};

/// A free attach point nearer the cursor than this takes the part, logical pixels.
const NODE_PX: f32 = 46.0;
/// The same for parts that stack (tanks, engines, decouplers).
const STACK_PX: f32 = 120.0;
/// The same for a car's powertrain.
const MOTOR_PX: f32 = 600.0;
/// How far beside a part the cursor may be to still put something on it.
const NEAR_PX: f32 = 22.0;

/// What is in hand.
#[derive(Debug, Clone)]
pub struct Held {
    /// The part and everything on it; the first has no parent.
    pub parts: Vec<Part>,
    /// The craft without it.
    base: CraftDesign,
    /// It was on the craft: the design before it was picked up.
    before: Option<CraftDesign>,
    /// Straight off the shelf: it takes on the size and turn that suit where it goes.
    fresh: bool,
    /// Picked up by dragging (let go to put it down) or by a click (click to put it down).
    pub by_drag: bool,
    /// Turned by hand while held (this part's frame), degrees.
    pub turn: Vec3,
    /// Its other end meets the attach point.
    pub flip: bool,
    /// Where it would go.
    pub spot: Option<Spot>,
    /// Free attach points it could go on: craft frame.
    pub open: Vec<Vec3>,
    /// Where it floats when it is over nothing (craft frame).
    pub float: Vec3,
    /// The craft with it in place, its parts placed, and which of those are in hand.
    pub preview: Option<Preview>,
    /// Bumped when what is shown changes ([`ghost`] redraws).
    pub shown: u64,
}

impl Held {
    /// Does something in hand sit on the end that would meet the attach point `node`?
    fn end_taken(&self, node: &str) -> bool {
        let Some(top) = self.parts.first() else {
            return false;
        };
        let mut end = end_for(top.part, &top.all_params(), node, self.flip);
        if end.is_empty() {
            end = craft::catalog::default_child_node(top.part, node).into();
        }
        self.parts
            .iter()
            .any(|p| p.parent == Some(top.id) && p.attach.node == end)
    }
}

#[derive(Debug, Clone)]
pub struct Preview {
    pub design: CraftDesign,
    pub placed: Vec<Placed>,
    pub ids: Vec<u32>,
    pub top: u32,
}

/// Somewhere a part can go.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub parent: u32,
    pub attach: Attach,
    pub symmetry: Symmetry,
    /// Radius of the face it meets (stack parts from the shelf take it on).
    pub radius: f32,
    /// Craft frame.
    pub at: Vec3,
}

/// Take a new part off the shelf.
pub fn take(ed: &mut Editor, tools: &mut Tools, kind: PartKind, by_drag: bool) {
    put_back(ed, tools);
    let mut part = Part::new(kind);
    if kind.def().stages {
        part.stage = Some(ed.design.last_stage().max(1));
    }
    hold(tools, vec![part], ed.design.clone(), None, by_drag);
    if let Some(h) = tools.held.as_mut() {
        h.fresh = true;
    }
}

/// Hold a copy of `parts` (a pasted or duplicated piece).
pub fn take_parts(ed: &mut Editor, tools: &mut Tools, parts: Vec<Part>, by_drag: bool) {
    if parts.is_empty() {
        return;
    }
    put_back(ed, tools);
    hold(tools, parts, ed.design.clone(), None, by_drag);
}

/// Pick part `id` up off the craft, with what is on it.
pub fn pick_up(ed: &mut Editor, tools: &mut Tools, id: u32) {
    if ed.design.part(id).is_none_or(|p| p.parent.is_none()) {
        ed.note = "The first part carries the craft: it stays put.".into();
        return;
    }
    let before = ed.design.clone();
    let copies = copies_from(&before, id);
    let parts: Vec<Part> = before
        .subtree(id)
        .iter()
        .filter_map(|i| before.part(*i).cloned())
        .map(|mut p| {
            if p.id == id {
                p.parent = None;
                if let Some(s) = copies {
                    p.symmetry = s;
                }
            }
            p
        })
        .collect();
    ed.live(|d| {
        d.remove(id);
    });
    ed.selected = None;
    ed.extra.clear();
    hold(tools, parts, ed.design.clone(), Some(before), true);
}

fn hold(
    tools: &mut Tools,
    parts: Vec<Part>,
    base: CraftDesign,
    before: Option<CraftDesign>,
    by_drag: bool,
) {
    let turn = parts.first().map_or(Vec3::ZERO, |p| {
        // A copy off a skin lies on the next one as it did on the first.
        if before.is_some() || p.attach.node == "surface" {
            p.attach.rotation_deg
        } else {
            Vec3::ZERO
        }
    });
    let flip = false;
    tools.drag = None;
    tools.hover = None;
    tools.held = Some(Held {
        parts,
        base,
        before,
        fresh: false,
        by_drag,
        turn,
        flip,
        spot: None,
        open: Vec::new(),
        float: Vec3::ZERO,
        preview: None,
        shown: 0,
    });
}

/// May a part of `kind` go on `parent`'s node `name`?
fn fits(kind: PartKind, parent: PartKind, name: &str) -> bool {
    if name.starts_with("wheel") {
        return kind == PartKind::Wheel;
    }
    if name == "engine" {
        return kind == PartKind::Motor;
    }
    if name.starts_with("ring") && parent == PartKind::EngineMount {
        return matches!(
            kind,
            PartKind::RocketEngine | PartKind::Booster | PartKind::Jet
        );
    }
    // Propellers go on the side of an airship's car, not through its floor.
    if parent == PartKind::Gondola && kind == PartKind::Propeller {
        return false;
    }
    matches!(name, "top" | "bottom") && kind.def().stack
}

/// The part's end that meets a node: the usual one, or the other when flipped.
fn end_for(kind: PartKind, params: &Params, node: &str, flip: bool) -> String {
    if !flip {
        return String::new();
    }
    let usual = craft::catalog::default_child_node(kind, node);
    let other = if usual == "top" { "bottom" } else { "top" };
    if geometry::nodes(kind, params)
        .iter()
        .any(|n| n.name == other)
    {
        other.into()
    } else {
        String::new()
    }
}

/// Does the part or anything it hangs on come in copies already?
fn copied(d: &CraftDesign, id: u32) -> bool {
    let mut at = Some(id);
    let mut steps = 0;
    while let Some(i) = at {
        let Some(p) = d.part(i) else { break };
        if p.symmetry.copies() > 1 {
            return true;
        }
        at = p.parent;
        steps += 1;
        if steps > d.parts.len() {
            break;
        }
    }
    false
}

/// The copies part `id` comes in only because something it hangs on does: a booster on one of
/// two decouplers. In hand it keeps them, or its twin would be gone.
fn copies_from(d: &CraftDesign, id: u32) -> Option<Symmetry> {
    let own = d.part(id)?;
    if own.symmetry.copies() > 1 {
        return None;
    }
    let mut at = own.parent;
    for _ in 0..d.parts.len() {
        let p = d.part(at?)?;
        if p.symmetry.copies() > 1 {
            return Some(Symmetry {
                count: p.symmetry.count,
                mirror: p.symmetry.mirror,
                ..Symmetry::NONE
            });
        }
        at = p.parent;
    }
    None
}

/// `along` and `around_deg` on a part's skin nearest a point of its frame, and that point of
/// the skin.
pub fn locate(kind: PartKind, params: &Params, p: Vec3) -> (f32, f32, Vec3) {
    let form = Form::of(kind, params);
    let near = |along: f32, around: f32| {
        let (q, _) = geometry::surface(kind, params, along, around);
        (q.distance_squared(p), q)
    };
    match &form {
        Form::Lathe { stations, .. } => {
            let (y0, y1) = (stations[0].0, stations[stations.len() - 1].0);
            let along = ((p.y - y0) / (y1 - y0).abs().max(1e-4)).clamp(0.0, 1.0);
            let around = (-p.z).atan2(p.x).to_degrees().rem_euclid(360.0);
            (along, around, near(along, around).1)
        }
        Form::Box { center, half } => {
            let along = ((p.z - center.z + half.z) / (2.0 * half.z).max(1e-4)).clamp(0.0, 1.0);
            let around = (p.y - center.y)
                .atan2(p.x - center.x)
                .to_degrees()
                .rem_euclid(360.0);
            (along, around, near(along, around).1)
        }
        _ => {
            // Any other skin: a coarse look all over it, then closer and closer.
            let mut best = (f32::MAX, 0.5f32, 0.0f32);
            for i in 0..=16 {
                for j in 0..24 {
                    let (a, r) = (i as f32 / 16.0, j as f32 * 15.0);
                    let (d, _) = near(a, r);
                    if d < best.0 {
                        best = (d, a, r);
                    }
                }
            }
            let (mut da, mut dr) = (1.0 / 16.0, 15.0);
            for _ in 0..7 {
                da *= 0.5;
                dr *= 0.5;
                let (_, a0, r0) = best;
                for (i, j) in [
                    (-1.0, 0.0),
                    (1.0, 0.0),
                    (0.0, -1.0),
                    (0.0, 1.0),
                    (-1.0, -1.0),
                    (1.0, 1.0),
                    (-1.0, 1.0),
                    (1.0, -1.0),
                ] {
                    let (a, r) = ((a0 + i * da).clamp(0.0, 1.0), r0 + j * dr);
                    let (d, _) = near(a, r);
                    if d < best.0 {
                        best = (d, a, r);
                    }
                }
            }
            let r = best.2.rem_euclid(360.0);
            (best.1, r, near(best.1, r).1)
        }
    }
}

/// The radius of the face an attach point is on: rounded ends (a capsule's heat shield)
/// count as wide as the body gets right behind them.
fn face(p: &Placed, n: &geometry::Node) -> f32 {
    if n.radius > 0.01 || !matches!(n.name, "top" | "bottom") {
        return n.radius;
    }
    let Form::Lathe { stations, .. } = Form::of(p.kind, &p.params) else {
        return n.radius;
    };
    let len = stations.last().map_or(0.0, |s| s.0) - stations.first().map_or(0.0, |s| s.0);
    stations
        .iter()
        .filter(|s| (s.0 - n.pos.y).abs() <= len.abs() * 0.25)
        .map(|s| s.1)
        .fold(0.0, f32::max)
}

/// Where the part in hand would go with the cursor at `px`.
fn find_spot(ed: &Editor, tools: &mut Tools, lens: &Lens, scale: f32, px: Vec2, free: bool) {
    let snapping = tools.snapping != free;
    let (angle, step) = (tools.turn_deg(), tools.move_m());
    let mode = tools.snap;
    let sym = ed.symmetry;
    let Some(mut held) = tools.held.take() else {
        return;
    };
    let base = &held.base;
    let placed = &ed.placed;
    let Some(top) = held.parts.first().cloned() else {
        return;
    };
    let kind = top.part;
    let mut open = Vec::new();
    let mut spot: Option<Spot> = None;
    // What stacks is nearly always meant for an end: it jumps there from further off.
    let mut near = scale
        * if snapping && kind == PartKind::Motor {
            // A powertrain has one place in a car, wherever on the body it is dropped.
            MOTOR_PX
        } else if snapping && kind.def().stack && kind != PartKind::Booster {
            STACK_PX
        } else {
            NODE_PX
        };
    if mode != Snap::Skin {
        // Two attach points at one place are a joint already.
        let points: Vec<(u32, u32, &'static str, Vec3)> = placed
            .iter()
            .flat_map(|p| {
                geometry::nodes(p.kind, &p.params)
                    .into_iter()
                    .map(|n| (p.source, p.copy, n.name, p.to_craft(n.pos)))
            })
            .collect();
        for p in placed {
            for n in geometry::nodes(p.kind, &p.params) {
                let at = p.to_craft(n.pos);
                if !fits(kind, p.kind, n.name)
                    || base.children(p.source).any(|c| c.attach.node == n.name)
                    || points
                        .iter()
                        .any(|q| (q.0, q.1) != (p.source, p.copy) && q.3.distance(at) < 0.01)
                    // The end that would meet it carries a nose or an engine already.
                    || held.end_taken(n.name)
                {
                    continue;
                }
                open.push(at);
                let Some(s) = lens.px(at) else { continue };
                let d = s.distance(px);
                if d < near {
                    near = d;
                    let mut attach = Attach::node(n.name);
                    attach.child_node = end_for(kind, &top.all_params(), n.name, held.flip);
                    attach.rotation_deg = held.turn;
                    spot = Some(Spot {
                        parent: p.source,
                        attach,
                        symmetry: if n.name.starts_with("wheel") {
                            Symmetry::MIRROR
                        } else {
                            Symmetry::NONE
                        },
                        radius: face(p, &n),
                        at,
                    });
                }
            }
        }
    }
    if spot.is_none() && mode != Snap::Nodes {
        // Just beside a thin wing or strut counts as on it.
        let ring = (0..8).map(|i| {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            px + Vec2::new(a.cos(), a.sin()) * NEAR_PX * scale
        });
        let hit = std::iter::once(px)
            .chain(ring.take(if snapping { 8 } else { 0 }))
            .find_map(|px| {
                let (o, d) = lens.ray(px);
                tools.hulls.cast(placed, o, d, |_| false)
            });
        if let Some(hit) = hit {
            let p = &placed[hit.placed];
            let local = p.to_local(hit.at);
            let (mut along, mut around, _) = locate(p.kind, &p.params, local);
            let (lo, hi) = Form::of(p.kind, &p.params).bounds();
            let round = matches!(
                Form::of(p.kind, &p.params),
                Form::Lathe { .. } | Form::Loft(_)
            );
            if snapping {
                // Round the body in even turns, along it in even steps from its end, and
                // onto its middle and ends when near them.
                if round {
                    // A wing goes straight out, up or down unless the cursor is well between.
                    let square = snap_to(around, 90.0);
                    around = if kind == PartKind::Wing && (around - square).abs() < 36.0 {
                        square
                    } else {
                        snap_to(around, angle)
                    }
                    .rem_euclid(360.0);
                }
                let len = if round {
                    hi.y - lo.y
                } else {
                    (hi - lo).max_element()
                }
                .max(1e-3);
                let pull = (step / len * 0.75).max(0.015);
                let mark = [0.0, 0.5, 1.0]
                    .into_iter()
                    .find(|m: &f32| (along - m).abs() < pull);
                along = mark
                    .unwrap_or_else(|| snap_to(along * len, step) / len)
                    .clamp(0.0, 1.0);
            }
            let (skin, _) = geometry::surface(p.kind, &p.params, along, around);
            let mut attach = Attach::surface(along, around);
            // Shapes whose skin the numbers only follow roughly (a car's body, a wing's
            // chord) get the rest as a shift, so the part lands where the cursor is.
            let miss = local - skin;
            if !round && miss.length() > 0.02 {
                attach.offset = if snapping {
                    Vec3::new(
                        snap_to(miss.x, step),
                        snap_to(miss.y, 0.01),
                        snap_to(miss.z, step),
                    )
                } else {
                    miss
                };
            }
            attach.rotation_deg = held.turn;
            if held.before.is_some() {
                attach.out_m = top.attach.out_m;
            }
            let alone = copied(base, p.source);
            // A mirrored part on the middle line would sit on its own copy.
            let on_line = hit.at.x.abs() < 0.02
                || (around - 90.0).abs() < 0.5
                || (around - 270.0).abs() < 0.5;
            let mut symmetry = if held.before.is_some() {
                top.symmetry
            } else {
                sym
            };
            if alone || (on_line && symmetry.mirror && symmetry.count <= 1) {
                symmetry = Symmetry::NONE;
            }
            spot = Some(Spot {
                parent: p.source,
                attach,
                symmetry,
                radius: 0.0,
                at: hit.at,
            });
        }
    }
    // Over nothing: at the depth of the craft's middle.
    let (o, d) = lens.ray(px);
    let (lo, hi) = craft::resolve::bounds(placed);
    let mid = if lo.x <= hi.x {
        (lo + hi) * 0.5
    } else {
        Vec3::ZERO
    };
    let depth = (mid - lens.at).dot(lens.forward()).max(1.0);
    let float = o + d * (depth / d.dot(lens.forward()).max(0.1));
    let moved = spot.is_none() && float.distance(held.float) > 1e-3;
    held.float = float;
    held.open = open;
    if spot != held.spot || held.preview.is_none() || moved {
        held.spot = spot;
        held.preview = preview(&held, ed);
        held.shown += 1;
    }
    tools.held = Some(held);
}

/// The craft with the part where it would go (or the part by itself, floating).
fn preview(held: &Held, ed: &Editor) -> Option<Preview> {
    let mut parts = held.parts.clone();
    let top = parts.first_mut()?;
    let (mut design, parent) = match &held.spot {
        Some(s) => {
            top.attach = s.attach.clone();
            top.symmetry = s.symmetry;
            if held.fresh && s.radius > 0.01 {
                for key in ["radius", "radius_top", "radius_bottom"] {
                    if top.part.def().param(key).is_some() {
                        top.set(key, s.radius);
                    }
                }
            }
            if held.fresh {
                crate::tailor::fit(top, s, ed);
            }
            (held.base.clone(), Some(s.parent))
        }
        None if held.base.parts.is_empty() => {
            // The first part of a craft: it stands where a craft stands.
            top.attach = Attach::default();
            if !ed.design.kind.vertical() && top.part.def().stack {
                // What stands in a rocket lies in a plane, nose forward.
                top.attach.rotation_deg = Vec3::new(-90.0, 0.0, 0.0);
            }
            top.symmetry = Symmetry::NONE;
            (held.base.clone(), None)
        }
        None => {
            top.attach = Attach {
                offset: held.float,
                rotation_deg: held.turn,
                ..Default::default()
            };
            top.symmetry = Symmetry::NONE;
            let mut d = CraftDesign::new("in hand", ed.design.kind);
            d.livery = ed.design.livery;
            (d, None)
        }
    };
    let mut ids = Vec::new();
    let mut map = std::collections::HashMap::new();
    for p in &parts {
        let on = match p.parent {
            Some(old) => match map.get(&old) {
                Some(n) => Some(*n),
                None => continue,
            },
            None => parent,
        };
        let id = design.add(p.clone(), on);
        map.insert(p.id, id);
        ids.push(id);
    }
    // A part that hangs under wings lies along the craft while it floats.
    let mut placed = craft::resolve(&design);
    let top = *ids.first()?;
    if held.fresh && held.spot.is_some() {
        crate::tailor::settle(&mut design, &mut placed, top, held.turn);
    }
    Some(Preview {
        design,
        placed,
        ids,
        top,
    })
}

/// Follow the cursor.
pub fn carry(
    ed: &mut Editor,
    tools: &mut Tools,
    lens: &Lens,
    scale: f32,
    px: Vec2,
    over_ui: bool,
    free: bool,
) {
    if over_ui {
        if let Some(h) = tools.held.as_mut()
            && (h.spot.is_some() || h.preview.is_some())
        {
            h.spot = None;
            h.preview = None;
            h.shown += 1;
        }
        return;
    }
    find_spot(ed, tools, lens, scale, px, free);
}

/// Turn the part in hand by `deg` about its own axis `k`.
pub fn turn(tools: &mut Tools, k: usize, deg: f32) {
    if let Some(h) = tools.held.as_mut() {
        let axis = [Vec3::X, Vec3::Y, Vec3::Z][k.min(2)];
        h.turn = crate::tools::turned(
            h.turn,
            Quat::IDENTITY,
            Quat::from_axis_angle(axis, deg.to_radians()),
        );
        h.spot = None;
        h.preview = None;
    }
}

/// Turn the part in hand end for end.
pub fn flip(tools: &mut Tools) {
    if let Some(h) = tools.held.as_mut() {
        h.flip = !h.flip;
        h.spot = None;
        h.preview = None;
    }
}

/// Put it down where it shows. With `again` (Shift) a new part stays in hand too.
pub fn put_down(ed: &mut Editor, tools: &mut Tools, over_ui: bool, again: bool) {
    let Some(held) = tools.held.take() else {
        return;
    };
    let name = held
        .parts
        .first()
        .map_or("part", |p| p.part.def().name)
        .to_lowercase();
    if over_ui {
        // Dropped on the panels: a new part goes back on the shelf, one off the craft goes.
        match held.before {
            Some(before) => {
                ed.commit_from(before);
                ed.note = format!("Took the {name} off. Ctrl+Z brings it back.");
            }
            None => ed.note = String::new(),
        }
        return;
    }
    let first = held.base.parts.is_empty();
    let placed = (held.spot.is_some() || first)
        .then(|| held.preview.clone())
        .flatten();
    match placed {
        Some(pv) => {
            let before = held.before.clone().unwrap_or_else(|| held.base.clone());
            ed.live(|d| *d = pv.design.clone());
            ed.commit_from(before);
            ed.select(pv.top, false);
            tools.copy = 0;
            ed.note = format!("Put the {name} on.");
            if held.fresh
                && let Some(p) = ed.selected_part()
                && p.part == PartKind::RocketEngine
                && p.attach.node == "bottom"
            {
                ed.note = format!(
                    "Put the {name} on. It pushes {:.0} kN, enough for what stands on it now.",
                    p.param("thrust_kn")
                );
            }
            if first {
                ed.frames += 1;
            }
            if again && held.before.is_none() {
                let base = ed.design.clone();
                hold(tools, held.parts, base, None, false);
                if let Some(h) = tools.held.as_mut() {
                    h.turn = held.turn;
                    h.fresh = held.fresh;
                    h.flip = held.flip;
                }
            }
        }
        None => {
            // Over nothing: back where it was.
            if let Some(before) = held.before {
                let id = held.parts.first().map(|p| p.id);
                ed.live(|d| *d = before);
                if let Some(id) = id {
                    ed.select(id, false);
                }
                ed.note = format!(
                    "The {name} went back: put it on the craft, or on the parts shelf to take it off."
                );
            } else {
                ed.note = format!("The {name} needs a place on the craft: click it again to try.");
            }
        }
    }
}

/// Let go without changing anything.
pub fn put_back(ed: &mut Editor, tools: &mut Tools) {
    if let Some(held) = tools.held.take()
        && let Some(before) = held.before
    {
        let id = held.parts.first().map(|p| p.id);
        ed.live(|d| *d = before);
        if let Some(id) = id {
            ed.select(id, false);
        }
    }
}

/// The body the parts in hand are drawn under.
#[derive(Component)]
pub struct Ghost;

/// Draw the parts in hand where they would go.
pub fn ghost(world: &mut World, mut last: Local<(Option<Entity>, u64, u64)>) {
    let want = world
        .resource::<Tools>()
        .held
        .as_ref()
        .and_then(|h| h.preview.as_ref().map(|p| (h.shown, p.clone())));
    let lift = world.resource::<Editor>().lift;
    let Some((shown, pv)) = want else {
        if let Some(e) = last.0.take()
            && let Ok(e) = world.get_entity_mut(e)
        {
            e.despawn();
        }
        last.1 = u64::MAX;
        return;
    };
    let stamp = shown ^ (pv.placed.len() as u64) << 40 ^ (lift.to_bits() as u64) << 20;
    if last.0.is_some() && last.1 == stamp {
        return;
    }
    let body = match last.0.filter(|e| world.get_entity(*e).is_ok()) {
        Some(e) => e,
        None => world
            .spawn((Name::new("part in hand"), Ghost, Transform::default()))
            .id(),
    };
    if let Some(mut t) = world.get_mut::<Transform>(body) {
        t.translation = DVec3::Y * lift as f64;
    }
    craft::mesh::despawn_visuals(world, body);
    let which: Vec<bool> = pv
        .placed
        .iter()
        .map(|p| pv.ids.contains(&p.source))
        .collect();
    craft::mesh::spawn_some(world, body, &pv.design, &pv.placed, &which);
    *last = (Some(body), stamp, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens(from: DVec3, to: DVec3) -> Lens {
        let t = Transform::from_translation(from).looking_at(to, Vec3::Y);
        Lens {
            at: t.translation.as_vec3(),
            turn: t.rotation,
            tan: 0.28,
            size: Vec2::new(2560.0, 1440.0),
        }
    }

    /// A tank from the shelf snaps under a capsule, takes its width, and Ctrl+Z takes it off.
    #[test]
    fn a_new_part_snaps_to_a_free_end_and_takes_its_width() {
        let mut ed = Editor::new("heavy_launcher");
        let mut d = CraftDesign::new("t", craft::CraftKind::Rocket);
        d.add(Part::new(PartKind::Capsule), None);
        ed.replace(d);
        let mut tools = Tools::new();
        take(&mut ed, &mut tools, PartKind::Tank, false);
        let l = lens(DVec3::new(14.0, 2.0, 14.0), DVec3::ZERO);
        let cap = ed.placed[0].clone();
        let node = geometry::nodes(cap.kind, &cap.params)
            .into_iter()
            .find(|n| n.name == "bottom")
            .unwrap();
        let px = l.px(cap.to_craft(node.pos)).unwrap() + Vec2::new(9.0, 14.0);
        carry(&mut ed, &mut tools, &l, 1.0, px, false, false);
        let h = tools.held.as_ref().unwrap();
        assert_eq!(h.spot.as_ref().unwrap().attach.node, "bottom");
        assert!(!h.open.is_empty());
        assert_eq!(
            ed.design.parts.len(),
            1,
            "nothing changes until it is put down"
        );
        put_down(&mut ed, &mut tools, false, false);
        assert_eq!(ed.design.parts.len(), 2);
        let tank = ed.selected_part().unwrap();
        assert_eq!(tank.part, PartKind::Tank);
        let want = ed.design.root().unwrap().param("radius");
        let r = tank.param("radius");
        assert!((r - want).abs() < 0.02, "{r} for {want}");
        // An engine under it lifts it, tank and all.
        assert!(ed.stats.warnings.iter().any(|w| w.starts_with("No engine")));
        let foot = ed.placed.iter().find(|p| p.kind == PartKind::Tank).unwrap();
        let end = geometry::nodes(foot.kind, &foot.params)
            .into_iter()
            .find(|n| n.name == "bottom")
            .unwrap();
        let px = l.px(foot.to_craft(end.pos)).unwrap();
        take(&mut ed, &mut tools, PartKind::RocketEngine, false);
        carry(&mut ed, &mut tools, &l, 1.0, px, false, false);
        put_down(&mut ed, &mut tools, false, false);
        let twr = ed.stats.stages[0].twr_sl;
        assert!((1.3..1.7).contains(&twr), "{twr}");
        assert!(ed.stats.warnings.is_empty(), "{:?}", ed.stats.warnings);
        ed.undo();
        ed.undo();
        assert_eq!(ed.design.parts.len(), 1);
    }

    /// A kept booster keeps its size, and its nose keeps it off the end of a stack: it goes on
    /// the side instead.
    #[test]
    fn a_piece_with_a_nose_goes_on_the_side() {
        let mut ed = Editor::new("heavy_launcher");
        let booster = ed
            .design
            .parts
            .iter()
            .find(|p| p.part == PartKind::Booster)
            .unwrap()
            .clone();
        ed.select(booster.id, false);
        let parts = ed.gather();
        assert!(parts.len() > 1, "the booster has a nose");
        let mut d = CraftDesign::new("t", craft::CraftKind::Rocket);
        d.add(Part::new(PartKind::Tank).with("length", 20.0), None);
        ed.replace(d);
        let mut tools = Tools::new();
        take_parts(&mut ed, &mut tools, parts, false);
        let l = lens(DVec3::new(0.0, 0.0, 60.0), DVec3::ZERO);
        let tank = ed.placed[0].clone();
        let end = geometry::nodes(tank.kind, &tank.params)
            .into_iter()
            .find(|n| n.name == "bottom")
            .unwrap();
        let px = l.px(tank.to_craft(end.pos) + Vec3::Y * 0.5).unwrap();
        carry(&mut ed, &mut tools, &l, 1.0, px, false, false);
        let s = tools.held.as_ref().unwrap().spot.clone().unwrap();
        assert_eq!(s.attach.node, "surface");
        put_down(&mut ed, &mut tools, false, false);
        let now = ed.selected_part().unwrap();
        assert_eq!(now.param("radius"), booster.param("radius"));
    }

    /// Held over a tank's side, a fin seats itself where the cursor is, in even turns, with
    /// its copies; picked up and dropped off the craft it goes back; dropped on the shelf it
    /// is taken off.
    #[test]
    fn a_part_seats_on_the_skin_and_can_be_picked_up_again() {
        let mut ed = Editor::new("heavy_launcher");
        let mut d = CraftDesign::new("t", craft::CraftKind::Rocket);
        d.add(Part::new(PartKind::Tank).with("length", 8.0), None);
        ed.replace(d);
        ed.symmetry = Symmetry::radial(4);
        let mut tools = Tools::new();
        take(&mut ed, &mut tools, PartKind::Fin, false);
        let l = lens(DVec3::new(30.0, 0.0, 0.0), DVec3::ZERO);
        let tank = ed.placed[0].clone();
        let (skin, _) = geometry::surface(tank.kind, &tank.params, 0.3, 7.0);
        let px = l.px(tank.to_craft(skin)).unwrap();
        carry(&mut ed, &mut tools, &l, 1.0, px, false, false);
        let s = tools.held.as_ref().unwrap().spot.clone().unwrap();
        assert_eq!(s.attach.node, "surface");
        assert!(s.attach.around_deg.abs() < 0.01, "even turns: {s:?}");
        assert!((s.attach.along - 0.3).abs() < 0.02, "{s:?}");
        put_down(&mut ed, &mut tools, false, false);
        let id = ed.selected.unwrap();
        assert_eq!(ed.placed.iter().filter(|p| p.source == id).count(), 4);

        let whole = ed.design.clone();
        pick_up(&mut ed, &mut tools, id);
        assert_eq!(ed.design.parts.len(), 1);
        carry(
            &mut ed,
            &mut tools,
            &l,
            1.0,
            Vec2::new(30.0, 30.0),
            false,
            false,
        );
        assert!(tools.held.as_ref().unwrap().spot.is_none());
        put_down(&mut ed, &mut tools, false, false);
        assert_eq!(ed.design, whole, "back where it was");

        pick_up(&mut ed, &mut tools, id);
        put_down(&mut ed, &mut tools, true, false);
        assert_eq!(ed.design.parts.len(), 1);
        ed.undo();
        assert_eq!(ed.design, whole);
    }

    /// A plane from a bare body: each part dropped from the shelf comes made for its place, and
    /// what comes out has nothing left to warn about.
    #[test]
    fn a_plane_built_from_the_shelf_flies() {
        use engine_vehicles::craft::presets;
        let mut ed = Editor::new("heavy_launcher");
        let mut d = CraftDesign::new("t", craft::CraftKind::Plane);
        d.add(presets::prop_plane().root().unwrap().clone(), None);
        ed.replace(d);
        let body = ed.placed[0].clone();
        let mut tools = Tools::new();
        let mut drop = |ed: &mut Editor, kind, eye: DVec3, at: Vec3| {
            take(ed, &mut tools, kind, false);
            let l = lens(eye, DVec3::ZERO);
            let px = l.px(at).unwrap();
            carry(ed, &mut tools, &l, 1.0, px, false, false);
            assert!(tools.held.as_ref().unwrap().spot.is_some(), "{kind:?}");
            put_down(ed, &mut tools, false, false);
            ed.selected.unwrap()
        };
        let skin = |along: f32, around: f32| {
            body.to_craft(geometry::surface(body.kind, &body.params, along, around).0)
        };
        let (above, below) = (DVec3::new(14.0, 9.0, 3.0), DVec3::new(14.0, -9.0, 3.0));
        let wing = drop(&mut ed, PartKind::Wing, above, skin(0.8, 0.0));
        let tail = drop(&mut ed, PartKind::Wing, above, skin(0.1, 0.0));
        let fin = drop(&mut ed, PartKind::Wing, above, skin(0.1, 270.0));
        let nose = drop(&mut ed, PartKind::Propeller, above, skin(1.0, 0.0));
        let front = drop(&mut ed, PartKind::Gear, below, skin(0.9, 90.0));
        let q = ed.placed.iter().find(|q| q.source == wing).unwrap().clone();
        let root = q.to_craft(Vec3::new(1.2, 0.0, 0.3));
        let main = drop(&mut ed, PartKind::Gear, above, root);
        let get = |id: u32| ed.design.part(id).unwrap().clone();
        for (id, control, copies) in [(wing, 1.0, 2), (tail, 2.0, 2), (fin, 3.0, 1)] {
            let p = get(id);
            assert_eq!(p.param("control"), control, "{p:?}");
            assert_eq!(p.symmetry.copies(), copies, "{p:?}");
        }
        assert_eq!(get(nose).attach.node, "top");
        assert_eq!(get(front).param("steer"), 1.0);
        assert_eq!(get(main).param("steer"), 0.0);
        let feet: Vec<f32> = ed
            .placed
            .iter()
            .filter(|q| q.kind == PartKind::Gear)
            .map(|q| q.craft_bounds().0.y)
            .collect();
        assert_eq!(feet.len(), 3);
        assert!(feet.iter().all(|y| (y - feet[0]).abs() < 0.03), "{feet:?}");
        let (lo, _) = craft::resolve::bounds(&ed.placed);
        assert!((lo.y - feet[0]).abs() < 0.05, "stands on its wheels: {lo}");
        assert!(
            ed.stats.warnings.is_empty(),
            "{:?} {:?}",
            ed.stats.warnings,
            ed.stats.lines
        );
    }

    /// Propellers and a rudder dropped anywhere on a hull's stern go under it and push ahead;
    /// an airship's fins make a cross at its tail and its gondola hangs below.
    #[test]
    fn boats_and_airships_come_together_from_the_shelf() {
        use engine_vehicles::craft::presets;
        for boat in [true, false] {
            let mut ed = Editor::new("heavy_launcher");
            let (like, kind) = if boat {
                (presets::speedboat(), craft::CraftKind::Boat)
            } else {
                (presets::airship(), craft::CraftKind::Airship)
            };
            let mut d = CraftDesign::new("t", kind);
            d.add(like.root().unwrap().clone(), None);
            ed.replace(d);
            let body = ed.placed[0].clone();
            let mut tools = Tools::new();
            let k = if boat { 1.0 } else { 9.0 };
            let l = lens(DVec3::new(14.0 * k, 6.0 * k, 9.0 * k), DVec3::ZERO);
            let mut drop = |ed: &mut Editor, kind, at: Vec3| -> Part {
                take(ed, &mut tools, kind, false);
                let px = l.px(at).unwrap();
                carry(ed, &mut tools, &l, 1.0, px, false, false);
                assert!(tools.held.as_ref().unwrap().spot.is_some(), "{kind:?}");
                put_down(ed, &mut tools, false, false);
                ed.selected_part().unwrap().clone()
            };
            let at = |along, around| {
                body.to_craft(geometry::surface(body.kind, &body.params, along, around).0)
            };
            let push = if boat {
                let screw = drop(&mut ed, PartKind::Screw, at(0.95, 0.0));
                let rudder = drop(&mut ed, PartKind::Rudder, at(0.95, 0.0));
                assert_eq!(rudder.symmetry.copies(), 1);
                let (lo, _) = body.craft_bounds();
                for q in ed.placed.iter().filter(|q| q.source == rudder.id) {
                    assert!(q.craft_bounds().0.y < lo.y, "the rudder reaches down");
                }
                screw
            } else {
                let fin = drop(&mut ed, PartKind::Fin, at(0.1, 0.0));
                assert_eq!(fin.symmetry.copies(), 4);
                let car = drop(&mut ed, PartKind::Gondola, at(0.6, 0.0));
                let q = ed
                    .placed
                    .iter()
                    .find(|q| q.source == car.id)
                    .unwrap()
                    .clone();
                let (lo, hi) = q.craft_bounds();
                assert!(hi.y < 0.0 && (lo.x + hi.x).abs() < 0.1, "{lo} {hi}");
                drop(
                    &mut ed,
                    PartKind::Propeller,
                    Vec3::new(hi.x, (lo.y + hi.y) * 0.5, lo.z + 4.0),
                )
            };
            for q in ed.placed.iter().filter(|q| q.source == push.id) {
                assert!(q.dir_to_craft(Vec3::Y).z < -0.95, "{:?}", push.part);
            }
            assert!(ed.stats.warnings.is_empty(), "{:?}", ed.stats.warnings);
        }
    }

    /// A booster picked off one of two decouplers stays two wherever it goes, and is one
    /// part on each decoupler again when it goes back.
    #[test]
    fn a_part_keeps_the_copies_it_had_from_its_parent() {
        let mut ed = Editor::new("heavy_launcher");
        let id = ed
            .design
            .parts
            .iter()
            .find(|p| p.part == PartKind::Booster)
            .unwrap()
            .id;
        let holder = ed.design.part(id).unwrap().parent.unwrap();
        let count = |ed: &Editor, id: u32| ed.placed.iter().filter(|p| p.source == id).count();
        assert_eq!(count(&ed, id), 2);
        assert_eq!(ed.design.part(id).unwrap().symmetry.copies(), 1);
        let mut tools = Tools::new();
        pick_up(&mut ed, &mut tools, id);
        let s = tools.held.as_ref().unwrap().parts[0].symmetry;
        assert_eq!(s.copies(), 2);
        // On the decoupler, which comes twice itself, there is one on each.
        assert!(copied(&ed.design, holder));
        put_back(&mut ed, &mut tools);
        assert_eq!(count(&ed, id), 2);
        assert_eq!(ed.design.part(id).unwrap().symmetry.copies(), 1);
    }

    /// Every kind of skin gives back the place asked for.
    #[test]
    fn a_point_on_a_skin_is_found_again() {
        for kind in [
            PartKind::Tank,
            PartKind::Capsule,
            PartKind::Hull,
            PartKind::Wing,
            PartKind::Fuselage,
            PartKind::CarBody,
        ] {
            let p = Part::new(kind).all_params();
            for (a, r) in [(0.3, 20.0), (0.6, 100.0), (0.8, 200.0)] {
                let (at, _) = geometry::surface(kind, &p, a, r);
                let (_, _, got) = locate(kind, &p, at);
                assert!(got.distance(at) < 0.06, "{kind:?} {a} {r}: {got} for {at}");
            }
        }
    }
}
