//! The design being edited: its parts, the selection, undo history, and the drawn craft
//! rebuilt after every change. Picking selects the part under the cursor; markers show the
//! centre of mass (yellow), centre of lift (blue) and the thrust line (orange).

use engine::prelude::*;
use engine_vehicles::craft::catalog::PartKind;
use engine_vehicles::craft::geometry::{self, Form};
use engine_vehicles::craft::{
    self, Attach, CraftDesign, CraftKind, CraftStats, Part, Placed, Symmetry, mesh, presets,
};

/// Where designs are saved.
pub const DESIGN_DIR: &str = "designs";

/// Undo steps kept.
const HISTORY: usize = 200;

#[derive(Resource)]
pub struct Editor {
    pub design: CraftDesign,
    /// The selected part: the Part tab shows it, new parts go on it.
    pub selected: Option<u32>,
    /// More parts selected with it (shift-click, a branch, a group, the whole craft).
    pub extra: Vec<u32>,
    /// Parts copied or cut, with everything on them: the tops have no parent.
    pub clipboard: Vec<Part>,
    /// The symmetry new surface parts get.
    pub symmetry: Symmetry,
    /// Bumped by every change; the craft is redrawn when it moves on.
    pub version: u64,
    pub built: u64,
    pub body: Option<Entity>,
    pub placed: Vec<Placed>,
    pub stats: CraftStats,
    undo: Vec<CraftDesign>,
    redo: Vec<CraftDesign>,
    /// What the last save, load or edit said.
    pub note: String,
    pub show_markers: bool,
    /// The selected part's free attach nodes (green dots).
    pub show_nodes: bool,
    /// Bumped when the view should frame the craft again (a new, opened or example design).
    pub frames: u64,
    /// The craft stands with its lowest point on the apron: this lift, metres.
    pub lift: f32,
    /// Shaping a fuselage in the view.
    pub shape: crate::shape::ShapeTool,
    /// An engine part shown by itself on a stand, opened up (the engine designer's view).
    pub bench: Option<u32>,
    /// The bench's one-part design, resolved (or the entry body in the entry view).
    pub bench_placed: Vec<Placed>,
    /// The entry view: the entry body by itself, high up in its plasma (the Entry tab).
    pub entry_view: bool,
    /// The thermal camera: every part painted with its temperature at orbit noon (`true`) or
    /// at the end of the night (the Orbit tab).
    pub thermal: Option<bool>,
    /// Habitats sliced open toward the camera ([`crate::cutaway`]).
    pub cutaway: bool,
    /// The wiring view: the craft see-through, its cables drawn ([`crate::power`]).
    pub wiring: bool,
    /// The stress camera: every part painted by how hard its joints work under the
    /// Structure tab's load case ([`crate::structure`]).
    pub stress: bool,
    /// The bending view: the craft drawn bent under the Structure tab's load case, over a
    /// ghost of its unloaded shape.
    pub bend: bool,
    /// The marking the next click sticks on the craft (the Part tab's Markings section).
    pub mark: craft::Decal,
    /// The Paint workspace is open: clicks find markings, and the brush paints.
    pub painting: bool,
    /// The livery colour (0..4) each part clicked takes on.
    pub brush: Option<u8>,
    /// The marking being edited: its part and index on it.
    pub mark_sel: Option<(u32, usize)>,
}

impl Editor {
    pub fn new(preset: &str) -> Self {
        let design = presets::by_name(preset)
            .or_else(|| presets::all().into_iter().next().map(|(_, d)| d))
            .unwrap_or_else(|| CraftDesign::new("New craft", CraftKind::Rocket));
        let mut e = Self {
            selected: design.root().map(|r| r.id),
            extra: Vec::new(),
            clipboard: Vec::new(),
            design,
            symmetry: Symmetry::radial(2),
            version: 1,
            built: 0,
            body: None,
            placed: Vec::new(),
            stats: CraftStats::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            note: String::new(),
            show_markers: std::env::args().any(|a| a == "--markers"),
            show_nodes: false,
            frames: 1,
            lift: 0.0,
            shape: Default::default(),
            bench: None,
            bench_placed: Vec::new(),
            entry_view: false,
            thermal: None,
            cutaway: std::env::args().any(|a| a == "--cutaway"),
            wiring: std::env::args().any(|a| a == "--wiring"),
            stress: std::env::args().any(|a| a == "--stress"),
            bend: std::env::args().any(|a| a == "--bend"),
            mark: craft::Decal::text("NORTH", 0.8, craft::DECAL_ACCENT),
            painting: false,
            brush: None,
            mark_sel: None,
        };
        e.focus_shape();
        e.refresh();
        e
    }

    /// Re-resolve the design and its readouts.
    fn refresh(&mut self) {
        self.placed = craft::resolve(&self.design);
        self.stats = craft::stats::stats(&self.design);
        if let Some(b) = self.bench_design() {
            self.bench_placed = craft::resolve(&b);
            let (lo, _) = craft::resolve::bounds(&self.bench_placed);
            let floor = b
                .root()
                .map(|r| craft::mesh::engines::bench_floor(r.part, &r.all_params()))
                .unwrap_or(0.0);
            self.lift = (-lo.y).max(-floor);
            return;
        }
        self.bench = None;
        if let Some(e) = self.entry_design() {
            self.bench_placed = craft::resolve(&e);
            let (lo, hi) = craft::resolve::bounds(&self.bench_placed);
            // High enough that the view looks up at it against the sky.
            self.lift = -lo.y + (6.0 * (hi - lo).length()).max(24.0);
            return;
        }
        self.bench_placed.clear();
        let (lo, _) = craft::resolve::bounds(&self.placed);
        // Airships hang moored a few metres up, clear of the apron.
        let moor = if self.design.kind == craft::CraftKind::Airship {
            5.0
        } else {
            0.0
        };
        self.lift = -lo.y + moor;
    }

    /// Make a change (undoable).
    pub fn edit(&mut self, f: impl FnOnce(&mut CraftDesign)) {
        let before = self.design.clone();
        f(&mut self.design);
        if self.design != before {
            self.undo.push(before);
            if self.undo.len() > HISTORY {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.changed();
        }
    }

    /// When a shaped fuselage is selected, shape its biggest section first.
    pub fn focus_shape(&mut self) {
        if let Some(p) = self.selected_part()
            && p.part == PartKind::Fuselage
        {
            let l = p.loft();
            self.shape.station = l
                .stations
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.area().total_cmp(&b.1.area()))
                .map_or(0, |(i, _)| i);
        }
    }

    /// Start a change made over many frames (a handle drag): one undo step for all of it.
    pub fn begin_live(&mut self) {
        self.undo.push(self.design.clone());
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// A step of a change begun with [`Editor::begin_live`] (not undoable on its own).
    pub fn live(&mut self, f: impl FnOnce(&mut CraftDesign)) {
        let before = self.design.clone();
        f(&mut self.design);
        if self.design != before {
            self.changed();
        }
    }

    /// Put a change made with [`Editor::live`] on the undo list, `before` being the design it
    /// started from.
    pub fn commit_from(&mut self, before: CraftDesign) {
        if before != self.design {
            self.undo.push(before);
            if self.undo.len() > HISTORY {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    /// Take back a change begun with [`Editor::begin_live`] as if it never was.
    pub fn undo_quietly(&mut self) {
        if let Some(d) = self.undo.pop() {
            self.design = d;
            self.changed();
        }
    }

    /// How many steps back and forward there are.
    pub fn steps(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    /// Replace the whole design (preset, load).
    pub fn replace(&mut self, d: CraftDesign) {
        self.bench = None;
        let before = std::mem::replace(&mut self.design, d);
        self.undo.push(before);
        self.redo.clear();
        self.selected = self.design.root().map(|r| r.id);
        self.extra.clear();
        self.focus_shape();
        self.frames += 1;
        // New parts come in pairs on what is built in pairs. A bare rocket starts with single
        // ones: two tanks on a capsule's sides are not what anyone means first.
        self.symmetry = if !self.design.kind.vertical() {
            Symmetry::MIRROR
        } else if self.design.parts.iter().any(|p| p.symmetry.count > 1) {
            Symmetry::radial(2)
        } else {
            Symmetry::radial(1)
        };
        self.changed();
    }

    fn changed(&mut self) {
        if let Some(s) = self.selected
            && self.design.part(s).is_none()
        {
            self.selected = None;
        }
        let d = &self.design;
        self.extra
            .retain(|id| d.part(*id).is_some() && Some(*id) != self.selected);
        self.version += 1;
        self.refresh();
    }

    /// Start with `d`, the craft of the last sitting: nothing to undo yet.
    pub fn come_back(&mut self, d: CraftDesign) {
        self.replace(d);
        self.undo.clear();
        self.note = "Your last craft is back. New and Open are at the top left.".into();
    }

    pub fn undo(&mut self) {
        if let Some(d) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.design, d));
            self.changed();
        }
    }

    pub fn redo(&mut self) {
        if let Some(d) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.design, d));
            self.changed();
        }
    }

    /// The craft's bounds where it stands on the apron (world).
    pub fn world_bounds(&self) -> (Vec3, Vec3) {
        if let Some(b) = self.bench_design()
            && let Some(r) = b.root()
        {
            let (lo, hi) = craft::mesh::engines::bench_bounds(r.part, &r.all_params());
            let up = Vec3::Y * self.lift;
            return (lo + up, hi + up);
        }
        if self.entry_view && !self.bench_placed.is_empty() {
            return crate::entry::view_bounds(&self.bench_placed, self.lift);
        }
        let shown = if self.bench.is_some() {
            &self.bench_placed
        } else {
            &self.placed
        };
        let (lo, hi) = craft::resolve::bounds(shown);
        if lo.x > hi.x {
            return (Vec3::splat(-1.0), Vec3::splat(1.0));
        }
        let up = Vec3::Y * self.lift;
        (lo + up, hi + up)
    }

    /// Add a part of `kind` to the selected part (or as the root of an empty design), where
    /// it most likely goes: stack parts under (or on top of) the selection when that node is
    /// free, wheels on a car body's wheel nodes, everything else on the skin with the
    /// current symmetry. Stack parts take the radius of the face they meet.
    pub fn add_part(&mut self, kind: PartKind) {
        let sym = self.symmetry;
        let sel = self.selected.or_else(|| self.design.root().map(|r| r.id));
        let mut new_id = None;
        self.edit(|d| {
            let mut part = Part::new(kind);
            let Some(parent_id) = sel else {
                new_id = Some(d.add(part, None));
                return;
            };
            let Some(parent) = d.part(parent_id).cloned() else {
                return;
            };
            let pp = parent.all_params();
            let taken = |node: &str| d.children(parent_id).any(|c| c.attach.node == node);
            let nodes = geometry::nodes(parent.part, &pp);
            let stack = kind.def().stack;
            let pick_node = |name: &str| {
                nodes
                    .iter()
                    .find(|n| n.name == name && !taken(name))
                    .map(|n| (n.name, n.radius))
            };
            let tops_first = matches!(
                kind,
                PartKind::Nose | PartKind::Parachute | PartKind::Seeker | PartKind::Capsule
            );
            let node = if stack {
                if tops_first {
                    pick_node("top").or_else(|| pick_node("bottom"))
                } else {
                    pick_node("bottom").or_else(|| pick_node("top"))
                }
            } else if kind == PartKind::Wheel && parent.part == PartKind::CarBody {
                pick_node("wheel_front").or_else(|| pick_node("wheel_rear"))
            } else if kind == PartKind::Motor && parent.part == PartKind::CarBody {
                pick_node("engine")
            } else {
                None
            };
            match node {
                Some((name, radius)) => {
                    part.attach = Attach::node(name);
                    if radius > 0.01 {
                        for key in ["radius", "radius_top", "radius_bottom"] {
                            if kind.def().param(key).is_some() {
                                part.set(key, radius);
                            }
                        }
                    }
                    if name.starts_with("wheel") {
                        part.symmetry = Symmetry::MIRROR;
                    }
                }
                None => {
                    part.attach = Attach::surface(0.5, 0.0);
                    part.symmetry = sym;
                }
            }
            if kind.def().stages {
                part.stage = Some(d.last_stage().max(1));
            }
            new_id = Some(d.add(part, Some(parent_id)));
        });
        if new_id.is_some() {
            self.selected = new_id;
            self.extra.clear();
        }
    }

    /// Every selected part, the main one first.
    pub fn selection(&self) -> Vec<u32> {
        let mut out: Vec<u32> = self.selected.into_iter().collect();
        for id in &self.extra {
            if !out.contains(id) && self.design.part(*id).is_some() {
                out.push(*id);
            }
        }
        out
    }

    /// A fingerprint of the selection (the panels rebuild when it changes).
    pub fn selection_key(&self) -> u64 {
        self.selection()
            .iter()
            .fold(1469598103934665603u64, |h, id| {
                (h ^ *id as u64).wrapping_mul(1099511628211)
            })
    }

    /// Select `id`; with `add`, add it to the selection or take it out again.
    pub fn select(&mut self, id: u32, add: bool) {
        if self.design.part(id).is_none() {
            return;
        }
        if !add && self.mark_sel.is_some_and(|(m, _)| m != id) {
            self.mark_sel = None;
        }
        if !add {
            self.selected = Some(id);
            self.extra.clear();
        } else if self.selected == Some(id) {
            // Taking the main part out: the next one becomes the main.
            if !self.extra.is_empty() {
                self.selected = Some(self.extra.remove(0));
            }
        } else if let Some(i) = self.extra.iter().position(|e| *e == id) {
            self.extra.remove(i);
        } else if self.selected.is_none() {
            self.selected = Some(id);
        } else {
            self.extra.push(id);
        }
        self.focus_shape();
    }

    /// Widen the selection: `part` (just the main part), `branch` (it and everything on
    /// it), `kind` (every part of its kind), `craft` (every part).
    pub fn select_scope(&mut self, scope: &str) {
        let Some(main) = self.selected.or_else(|| self.design.root().map(|r| r.id)) else {
            return;
        };
        let kind = self.design.part(main).map(|p| p.part);
        self.selected = Some(main);
        self.extra = match scope {
            "branch" => self.design.subtree(main),
            "kind" => self
                .design
                .parts
                .iter()
                .filter(|p| Some(p.part) == kind)
                .map(|p| p.id)
                .collect(),
            "craft" => {
                self.selected = self.design.root().map(|r| r.id);
                self.design.parts.iter().map(|p| p.id).collect()
            }
            _ => Vec::new(),
        };
        let m = self.selected;
        self.extra.retain(|id| Some(*id) != m);
    }

    /// Select group `i` of the design.
    pub fn select_group(&mut self, i: usize) {
        let Some(g) = self.design.groups.get(i) else {
            return;
        };
        let ids: Vec<u32> = g
            .parts
            .iter()
            .copied()
            .filter(|id| self.design.part(*id).is_some())
            .collect();
        if let Some((first, rest)) = ids.split_first() {
            self.selected = Some(*first);
            self.extra = rest.to_vec();
        }
    }

    /// The selected parts nothing else selected hangs above: what moves, copies and goes.
    pub fn tops(&self) -> Vec<u32> {
        let sel = self.selection();
        sel.iter()
            .copied()
            .filter(|id| {
                let mut at = self.design.part(*id).and_then(|p| p.parent);
                let mut steps = 0;
                while let Some(a) = at {
                    if sel.contains(&a) {
                        return false;
                    }
                    steps += 1;
                    if steps > self.design.parts.len() {
                        break;
                    }
                    at = self.design.part(a).and_then(|p| p.parent);
                }
                true
            })
            .collect()
    }

    fn is_root(&self, id: u32) -> bool {
        self.design.part(id).is_some_and(|p| p.parent.is_none())
    }

    /// The selection's parts with everything on them, tops without parents.
    pub fn gather(&self) -> Vec<Part> {
        let mut out = Vec::new();
        for top in self.tops() {
            for id in self.design.subtree(top) {
                if let Some(mut p) = self.design.part(id).cloned() {
                    if id == top {
                        p.parent = None;
                    }
                    out.push(p);
                }
            }
        }
        out
    }

    /// Copy the selection (with everything on it).
    pub fn copy_sel(&mut self) {
        self.clipboard = self.gather();
        let n = self.clipboard.len();
        self.note = format!("Copied {n} part{}", if n == 1 { "" } else { "s" });
    }

    /// Copy the selection and take it off the craft (the root part stays).
    pub fn cut_sel(&mut self) {
        self.copy_sel();
        self.delete_sel();
        let n = self.clipboard.len();
        self.note = format!("Cut {n} part{}", if n == 1 { "" } else { "s" });
    }

    /// Put `parts` (tops without parents) onto `target`: on the same node when it is free,
    /// else on its skin. Returns the new tops.
    fn insert(d: &mut CraftDesign, parts: &[Part], target: Option<u32>, beside: bool) -> Vec<u32> {
        let mut map = std::collections::HashMap::new();
        let mut tops = Vec::new();
        // Parents come before their children in the gathered list.
        for p in parts {
            let mut q = p.clone();
            let parent = match p.parent {
                Some(old) => match map.get(&old) {
                    Some(new) => Some(*new),
                    None => continue,
                },
                None => {
                    let Some(t) = target else {
                        if d.parts.is_empty() {
                            let id = d.add(q, None);
                            map.insert(p.id, id);
                            tops.push(id);
                        }
                        continue;
                    };
                    let free = |node: &str| {
                        !d.children(t).any(|c| c.attach.node == node)
                            && d.part(t).is_some_and(|tp| {
                                geometry::nodes(tp.part, &tp.all_params())
                                    .iter()
                                    .any(|n| n.name == node)
                            })
                    };
                    if q.attach.node == "surface" {
                        if beside {
                            let step = 360.0 / (2.0 * q.symmetry.copies().max(1) as f32);
                            q.attach.around_deg = (q.attach.around_deg + step).rem_euclid(360.0);
                        }
                    } else if q.attach.node.is_empty() || !free(&q.attach.node) {
                        q.attach = Attach::surface(0.5, if beside { 90.0 } else { 0.0 });
                    }
                    Some(t)
                }
            };
            let id = d.add(q, parent);
            map.insert(p.id, id);
            if p.parent.is_none() {
                tops.push(id);
            }
        }
        tops
    }

    /// Paste the clipboard onto the selected part (or the root).
    pub fn paste(&mut self) {
        if self.clipboard.is_empty() {
            self.note = "Nothing copied yet".into();
            return;
        }
        let target = self.selected.or_else(|| self.design.root().map(|r| r.id));
        let clip = self.clipboard.clone();
        let mut tops = Vec::new();
        self.edit(|d| tops = Self::insert(d, &clip, target, false));
        if let Some((first, rest)) = tops.split_first() {
            self.selected = Some(*first);
            self.extra = rest.to_vec();
            self.note = format!(
                "Pasted {} part{}",
                clip.len(),
                if clip.len() == 1 { "" } else { "s" }
            );
        }
    }

    /// Copy the selection onto the same parents, beside the originals.
    pub fn duplicate(&mut self) {
        let tops = self.tops();
        let mut news = Vec::new();
        let mut skipped_root = false;
        let parts: Vec<(Option<u32>, Vec<Part>)> = tops
            .iter()
            .filter_map(|t| {
                if self.is_root(*t) {
                    skipped_root = true;
                    return None;
                }
                let parent = self.design.part(*t)?.parent;
                let mut v: Vec<Part> = self
                    .design
                    .subtree(*t)
                    .iter()
                    .filter_map(|id| self.design.part(*id).cloned())
                    .collect();
                if let Some(first) = v.first_mut() {
                    first.parent = None;
                }
                Some((parent, v))
            })
            .collect();
        self.edit(|d| {
            for (parent, v) in &parts {
                news.extend(Self::insert(d, v, *parent, true));
            }
        });
        if let Some((first, rest)) = news.split_first() {
            self.selected = Some(*first);
            self.extra = rest.to_vec();
        }
        self.note = if skipped_root {
            "The root part has nothing to hang a copy on: copy it and paste onto a part".into()
        } else {
            format!(
                "Duplicated {} part{}",
                news.len(),
                if news.len() == 1 { "" } else { "s" }
            )
        };
    }

    /// Take the selection off the craft with everything on it. The root part stays (with
    /// nothing on it when it is selected).
    pub fn delete_sel(&mut self) {
        let tops = self.tops();
        let parent = self
            .selected
            .and_then(|id| self.design.part(id))
            .and_then(|p| p.parent);
        let roots: Vec<u32> = tops.iter().copied().filter(|t| self.is_root(*t)).collect();
        self.edit(|d| {
            for t in &tops {
                if roots.contains(t) {
                    let kids: Vec<u32> = d.children(*t).map(|c| c.id).collect();
                    for k in kids {
                        d.remove(k);
                    }
                } else {
                    d.remove(*t);
                }
            }
        });
        self.extra.clear();
        self.selected = parent
            .filter(|p| self.design.part(*p).is_some())
            .or_else(|| self.design.root().map(|r| r.id));
    }

    /// Move the selection by `delta` metres in the craft's frame (the root stays put).
    pub fn nudge(&mut self, delta: Vec3) {
        let tops: Vec<u32> = self
            .tops()
            .into_iter()
            .filter(|t| !self.is_root(*t))
            .collect();
        if tops.is_empty() {
            self.note = "The root part stays where it is: select the parts on it".into();
            return;
        }
        let turns: Vec<(u32, Quat)> = tops
            .iter()
            .map(|t| {
                let parent = self.design.part(*t).and_then(|p| p.parent);
                let rot = self
                    .placed
                    .iter()
                    .find(|p| Some(p.source) == parent && p.copy == 0)
                    .map_or(Quat::IDENTITY, |p| p.rotation);
                (*t, rot)
            })
            .collect();
        self.edit(|d| {
            for (t, rot) in &turns {
                if let Some(p) = d.part_mut(*t) {
                    p.attach.offset += rot.inverse() * delta;
                }
            }
        });
    }

    /// Turn the selection `deg` degrees about its own axis `axis` (0 pitch, 1 yaw, 2 roll).
    pub fn turn(&mut self, axis: usize, deg: f32) {
        let tops: Vec<u32> = self
            .tops()
            .into_iter()
            .filter(|t| !self.is_root(*t))
            .collect();
        self.edit(|d| {
            for t in &tops {
                if let Some(p) = d.part_mut(*t) {
                    let r = &mut p.attach.rotation_deg[axis.min(2)];
                    *r = (*r + deg + 180.0).rem_euclid(360.0) - 180.0;
                }
            }
        });
    }

    /// Stick the marking where a craft-frame ray first meets a part, upright along `up`;
    /// it becomes the marking being edited. Whether it landed.
    pub fn stick_mark(&mut self, origin: Vec3, dir: Vec3, up: Vec3) -> bool {
        let mut hits: Vec<(f32, usize)> = self
            .placed
            .iter()
            .enumerate()
            .filter_map(|(i, p)| hit_part(p, origin, dir).map(|d| (d, i)))
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The nearest box may be empty space (a wing's): try the next.
        for (_, i) in hits {
            let p = self.placed[i].clone();
            let mut design = self.design.clone();
            if design.stick_on(&p, origin, dir, up, &self.mark) {
                let n = design.part(p.source).map_or(0, |q| q.decals.len());
                self.edit(|d| *d = design);
                self.select(p.source, false);
                self.mark_sel = Some((p.source, n.saturating_sub(1)));
                self.note = format!(
                    "Stuck {} on the {}.",
                    self.mark.name(),
                    p.kind.def().name.to_lowercase()
                );
                return true;
            }
        }
        false
    }

    /// Change the marking draft, and the marking being edited with it.
    pub fn set_mark(&mut self, f: impl Fn(&mut craft::Decal)) {
        f(&mut self.mark);
        if let Some((id, i)) = self.mark_sel {
            self.edit(|d| {
                if let Some(dc) = d.part_mut(id).and_then(|p| p.decals.get_mut(i)) {
                    f(dc);
                }
            });
        }
    }

    /// Edit marking `i` of part `id` (its look becomes the draft's).
    pub fn pick_mark(&mut self, id: u32, i: usize) {
        if let Some(dc) = self.design.part(id).and_then(|p| p.decals.get(i)).cloned() {
            self.select(id, false);
            self.mark = dc;
            self.mark_sel = Some((id, i));
        }
    }

    /// Paint part `id` in livery colour `slot`, with everything on it when `all`.
    pub fn paint(&mut self, id: u32, slot: u8, all: bool) {
        let ids = if all {
            self.design.subtree(id)
        } else {
            vec![id]
        };
        self.edit(|d| {
            for i in ids {
                if let Some(p) = d.part_mut(i) {
                    p.paint = slot.min(3);
                    p.color = None;
                }
            }
        });
    }

    /// Take the marking being edited off.
    pub fn drop_mark(&mut self) {
        if let Some((id, i)) = self.mark_sel.take() {
            self.edit(|d| {
                if let Some(p) = d.part_mut(id)
                    && i < p.decals.len()
                {
                    p.decals.remove(i);
                }
            });
        }
    }

    /// Change every selected part.
    pub fn edit_sel(&mut self, f: impl Fn(&mut Part)) {
        let sel = self.selection();
        self.edit(|d| {
            for id in &sel {
                if let Some(p) = d.part_mut(*id) {
                    f(p);
                }
            }
        });
    }

    /// Change the selection's tops (copies, where they sit).
    pub fn edit_tops(&mut self, f: impl Fn(&mut Part)) {
        let tops = self.tops();
        self.edit(|d| {
            for id in &tops {
                if let Some(p) = d.part_mut(*id) {
                    f(p);
                }
            }
        });
    }

    /// Make a named group of the selection.
    pub fn group_sel(&mut self) {
        let parts = self.selection();
        if parts.len() < 2 {
            self.note = "Pick two or more parts to group them: hold Shift or Ctrl and click".into();
            return;
        }
        let n = parts.len();
        let first = parts.first().copied();
        // Named after its main part.
        let name = |d: &CraftDesign| {
            let main = first
                .and_then(|i| d.part(i))
                .map_or("Group", |p| p.part.def().name);
            let same = d.groups.iter().filter(|g| g.name.starts_with(main)).count();
            match same {
                0 => format!("{main} group"),
                k => format!("{main} group {}", k + 1),
            }
        };
        self.note =
            format!("Grouped {n} parts. Click the group in This craft to pick them all again.");
        self.edit(|d| {
            let name = name(d);
            d.groups.push(craft::PartGroup { name, parts });
        });
    }

    /// Undo group `i` (the parts stay).
    pub fn ungroup(&mut self, i: usize) {
        self.edit(|d| {
            if i < d.groups.len() {
                d.groups.remove(i);
            }
        });
    }

    /// Split the selected stage's bottom (or the selected plate's stage) into engine mounts
    /// of layout `layout`.
    pub fn engine_mounts(&mut self, layout: usize) {
        let Some(sel) = self.selected_part() else {
            return;
        };
        let stage = if sel.part == PartKind::EngineMount {
            sel.parent
        } else if sel.part == PartKind::RocketEngine
            && let Some(par) = sel.parent.and_then(|p| self.design.part(p))
        {
            if par.part == PartKind::EngineMount {
                par.parent
            } else {
                Some(par.id)
            }
        } else {
            Some(sel.id)
        };
        let Some(stage) = stage else {
            return;
        };
        let mut plate = None;
        self.edit(|d| plate = craft::mounts::subdivide(d, stage, layout));
        match plate {
            Some(p) => {
                self.selected = Some(p);
                self.extra.clear();
                let n = craft::mounts::LAYOUTS[layout.min(craft::mounts::LAYOUTS.len() - 1)]
                    .1
                    .iter()
                    .map(|c| *c as usize)
                    .sum::<usize>();
                self.note = format!("{n} engine mounts: an engine on each ring fills it");
            }
            None => {
                self.note =
                    "Its bottom is taken by something other than engines (a decoupler?)".into()
            }
        }
    }

    pub fn selected_part(&self) -> Option<&Part> {
        self.selected.and_then(|id| self.design.part(id))
    }

    /// The engine on the stand as a design of its own (`None` when the stand is off or the
    /// part is gone or no engine).
    pub fn bench_design(&self) -> Option<CraftDesign> {
        let p = self.design.part(self.bench?)?;
        if !matches!(
            p.part,
            PartKind::Motor | PartKind::Propeller | PartKind::Jet | PartKind::Screw
        ) {
            return None;
        }
        let mut one = p.clone();
        one.attach = Default::default();
        one.symmetry = Default::default();
        let kind = one.part;
        let mut d = CraftDesign::new(&self.design.name, self.design.kind);
        d.livery = self.design.livery;
        let id = d.add(one, None);
        // Propeller engines, jets and ship drives lie down, thrust forward, engine up.
        if kind != PartKind::Motor {
            let mut best = (f32::MIN, Vec3::ZERO);
            for k in 0..64 {
                let deg = Vec3::new((k % 4) as f32, ((k / 4) % 4) as f32, (k / 16) as f32) * 90.0;
                if let Some(p) = d.part_mut(id) {
                    p.attach.rotation_deg = deg;
                }
                if let Some(pl) = craft::resolve(&d).first() {
                    let score = pl.dir_to_craft(Vec3::Y).dot(Vec3::NEG_Z)
                        + pl.dir_to_craft(Vec3::Z).dot(Vec3::Y);
                    if score > best.0 + 1e-4 {
                        best = (score, deg);
                    }
                }
            }
            if let Some(p) = d.part_mut(id) {
                p.attach.rotation_deg = best.1;
            }
        }
        Some(d)
    }

    /// The entry body (the root's parts down to the first decoupler) as a design of its own,
    /// while the entry view is on.
    pub fn entry_design(&self) -> Option<CraftDesign> {
        if !self.entry_view {
            return None;
        }
        let keep = craft::reentry::entry_parts(&self.design);
        if keep.is_empty() {
            return None;
        }
        let mut d = self.design.clone();
        d.parts.retain(|p| keep.contains(&p.id));
        d.groups.clear();
        d.aero = None;
        Some(d)
    }

    /// The design the view shows instead of the craft: the engine on its stand or the entry
    /// body.
    pub fn solo_design(&self) -> Option<CraftDesign> {
        self.bench_design().or_else(|| self.entry_design())
    }

    /// The view shows one engine or the entry body, not the craft.
    pub fn solo(&self) -> bool {
        self.bench.is_some() || self.entry_view
    }

    /// Slice the habitats open, or close them again.
    pub fn set_cutaway(&mut self, on: bool) {
        if self.cutaway != on {
            self.cutaway = on;
            self.version += 1;
        }
    }

    /// Show the craft bent under its load, or straight again.
    pub fn set_bend(&mut self, on: bool) {
        if self.bend != on {
            self.bend = on;
            self.version += 1;
        }
    }

    /// Turn the stress camera on or off.
    pub fn set_stress(&mut self, on: bool) {
        if self.stress != on {
            self.stress = on;
            self.version += 1;
        }
    }

    /// Show the wiring through a see-through craft, or the craft again.
    pub fn set_wiring(&mut self, on: bool) {
        if self.wiring != on {
            self.wiring = on;
            self.version += 1;
        }
    }

    /// Turn the thermal camera on (noon or the end of the night) or off.
    pub fn set_thermal(&mut self, t: Option<bool>) {
        if self.thermal != t {
            self.thermal = t;
            // Redraw: the craft's own paint comes back, or is painted over again.
            self.version += 1;
        }
    }

    /// Show the entry body by itself, or the craft again.
    pub fn set_entry_view(&mut self, on: bool) {
        if on {
            self.bench = None;
        }
        if self.entry_view != on {
            self.entry_view = on;
            self.version += 1;
            self.refresh();
        }
    }

    /// Put the selected engine on the stand, or take it off.
    pub fn toggle_bench(&mut self) {
        self.bench = if self.bench.is_some() {
            None
        } else {
            self.selected
        };
        if self.bench.is_some() {
            self.entry_view = false;
        }
        self.version += 1;
        self.refresh();
    }

    pub fn save(&mut self) {
        let name: String = self
            .design
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let path = std::path::Path::new(DESIGN_DIR).join(format!("{name}.json"));
        let r = std::fs::create_dir_all(DESIGN_DIR)
            .and_then(|_| std::fs::write(&path, self.design.to_json()));
        self.note = match r {
            Ok(_) => format!("Saved {}", path.display()),
            Err(e) => format!("Not saved: {e}"),
        };
    }

    /// Load `designs/<name>.json` (or a path).
    pub fn load(&mut self, name: &str) {
        let path = if name.ends_with(".json") {
            std::path::PathBuf::from(name)
        } else {
            std::path::Path::new(DESIGN_DIR).join(format!("{name}.json"))
        };
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| CraftDesign::from_json(&t))
        {
            Ok(d) => {
                self.replace(d);
                self.note = format!("Loaded {}", path.display());
            }
            Err(e) => self.note = format!("Not loaded: {e}"),
        }
    }
}

/// The craft's body entity (drawn parts hang under it).
#[derive(Component)]
pub struct CraftBody;

/// What [`rebuild`] drew last.
#[derive(Default)]
pub struct Drawn {
    kind: Option<CraftKind>,
    livery: Option<craft::Livery>,
    body: Option<Entity>,
    /// A view that repaints or cuts what is drawn: always drawn afresh.
    special: bool,
    placed: Vec<Placed>,
}

/// Redraw the craft after a change.
pub fn rebuild(world: &mut World, mut last: Local<Drawn>) {
    let (version, built, body) = {
        let e = world.resource::<Editor>();
        (e.version, e.built, e.body)
    };
    let body = match body.filter(|b| world.get_entity(*b).is_ok()) {
        Some(b) => b,
        None => {
            let b = world
                .spawn((Name::new("craft"), CraftBody, Transform::default()))
                .id();
            world.resource_mut::<Editor>().body = Some(b);
            world.resource_mut::<Editor>().built = 0;
            b
        }
    };
    if version == built && built != 0 {
        return;
    }
    let special = {
        let e = world.resource::<Editor>();
        e.solo() || e.thermal.is_some() || e.cutaway || e.wiring || e.stress || e.bend
    };
    let (design, placed, lift, pose) = {
        let e = world.resource::<Editor>();
        let pose = if e.entry_view && e.bench.is_none() {
            crate::entry::pose()
        } else {
            Quat::IDENTITY
        };
        match e.solo_design() {
            Some(b) => (b, e.bench_placed.clone(), e.lift, pose),
            None => (e.design.clone(), e.placed.clone(), e.lift, pose),
        }
    };
    let t = std::time::Instant::now();
    // A part moved, turned or sized: draw only the parts that changed.
    let same = built != 0
        && last.kind == Some(design.kind)
        && last.livery == Some(design.livery)
        && last.body == Some(body)
        && !last.special
        && !special
        && last.placed.len() == placed.len()
        && last
            .placed
            .iter()
            .zip(&placed)
            .all(|(a, b)| a.source == b.source && a.kind == b.kind);
    if same {
        let which: Vec<bool> = last
            .placed
            .iter()
            .zip(&placed)
            .map(|(a, b)| a != b)
            .collect();
        mesh::despawn_some(world, body, &which);
        mesh::spawn_some(world, body, &design, &placed, &which);
    } else {
        mesh::despawn_visuals(world, body);
        mesh::spawn_now(world, body, &design, &placed);
    }
    *last = Drawn {
        kind: Some(design.kind),
        livery: Some(design.livery),
        body: Some(body),
        special,
        placed: placed.clone(),
    };
    if let Some(mut tf) = world.get_mut::<Transform>(body) {
        tf.translation = DVec3::new(0.0, lift as f64, 0.0);
        tf.rotation = pose;
    }
    tracing::info!(
        "{}: {} parts drawn in {:.0} ms",
        design.name,
        placed.len(),
        t.elapsed().as_secs_f32() * 1000.0
    );
    world.resource_mut::<Editor>().built = version;
}

/// A marker sphere or arrow.
#[derive(Component)]
pub struct Marker;

/// Centre of mass, centre of lift and thrust markers, and the cross-sections of a shaped
/// fuselage while the Shape tool is in use, redrawn when the design or selection changes.
pub fn markers(
    mut commands: Commands,
    editor: Res<Editor>,
    old: Query<Entity, With<Marker>>,
    flight: Res<crate::flight::Flight>,
    tools: Res<crate::tools::Tools>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut last: Local<(u64, Option<u32>, bool, bool, usize, u64)>,
) {
    // None while a test flight is out (the editor's craft is hidden).
    let flying = flight.active();
    let key = (
        editor.version,
        editor.selected,
        editor.show_markers && !flying,
        editor.show_nodes && !flying && tools.tool == crate::tools::Tool::Shape,
        editor.shape.station,
        editor.selection_key(),
    );
    if *last == key {
        return;
    }
    *last = key;
    for e in &old {
        commands.entity(e).despawn();
    }
    let up = Vec3::Y * editor.lift;
    let s = &editor.stats;
    let size = (editor.stats.size.length() * 0.012).clamp(0.05, 1.5);
    let unlit = |hex: u32| {
        let mut m = StandardMaterial::hex(hex);
        m.unlit = true;
        m
    };
    let ball = |c: &mut Commands, at: Vec3, r: f32, hex: u32| {
        let mut mr = MeshRenderer::new(
            Shape::Sphere {
                radius: r,
                segments: 24,
            },
            unlit(hex),
        );
        mr.cast_shadows = false;
        c.spawn((
            Marker,
            Transform::from_translation((at + up).as_dvec3()),
            mr,
        ));
    };
    let rod = |c: &mut Commands, from: Vec3, to: Vec3, r: f32, hex: u32| {
        let d = to - from;
        let len = d.length();
        if len < 1e-4 {
            return;
        }
        let mut mr = MeshRenderer::new(
            Shape::Cylinder {
                radius: r,
                height: len,
                segments: 12,
            },
            unlit(hex),
        );
        mr.cast_shadows = false;
        let q = Quat::from_rotation_arc(Vec3::Y, d / len);
        c.spawn((
            Marker,
            Transform::from_translation((from + d * 0.5 + up).as_dvec3()).with_rotation(q),
            mr,
        ));
    };
    if flying || editor.entry_view {
        return;
    }
    if key.3 && !editor.wiring && !editor.stress && !editor.bend {
        crate::shape::draw(&mut commands, &mut meshes, &editor, &unlit);
    }
    if editor.show_markers {
        // Each marker sits inside the hull, so a pin carries it out: up above a plane, car
        // or boat (its fore-and-aft place is what matters), out to the side of a rocket.
        let (lo, hi) = engine_vehicles::craft::resolve::bounds(&editor.placed);
        let vertical = editor.design.kind.vertical();
        let pin = |c: &mut Commands, at: Vec3, slot: f32, r: f32, hex: u32| {
            let tip = if vertical {
                Vec3::new(hi.x + size * (5.0 + 3.0 * slot), at.y, at.z)
            } else {
                Vec3::new(at.x, hi.y + size * (5.0 + 3.0 * slot), at.z)
            };
            ball(c, at, r * 0.6, hex);
            rod(c, at, tip, r * 0.12, hex);
            ball(c, tip, r, hex);
        };
        let _ = lo;
        pin(&mut commands, s.com, 0.0, size, 0xffd21f);
        if let Some(col) = s.col {
            pin(&mut commands, col, 1.0, size * 0.85, 0x2f8cff);
        }
        if let Some(at) = s.cot {
            let dir = if vertical { Vec3::Y } else { Vec3::NEG_Z };
            pin(&mut commands, at, 2.0, size * 0.7, 0xff7a1a);
            // The thrust line, drawn out of the exhaust side so it shows.
            rod(
                &mut commands,
                at,
                at - dir * size * 10.0,
                size * 0.18,
                0xff7a1a,
            );
        }
    }
}

/// Ray against a part's bounds box (part frame): distance along the ray.
fn hit_part(p: &Placed, origin: Vec3, dir: Vec3) -> Option<f32> {
    let (lo, hi) = Form::of(p.kind, &p.params).bounds();
    let o = p.to_local(origin);
    let d = p.to_local(origin + dir) - o;
    let mut t0 = 0.0f32;
    let mut t1 = f32::MAX;
    for k in 0..3 {
        let (a, b, oo, dd) = (lo[k], hi[k], o[k], d[k]);
        if dd.abs() < 1e-8 {
            if oo < a || oo > b {
                return None;
            }
            continue;
        }
        let (mut ta, mut tb) = ((a - oo) / dd, (b - oo) / dd);
        if ta > tb {
            std::mem::swap(&mut ta, &mut tb);
        }
        t0 = t0.max(ta);
        t1 = t1.min(tb);
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_count(e: &Editor, k: PartKind) -> usize {
        e.placed.iter().filter(|p| p.kind == k).count()
    }

    #[test]
    fn copy_paste_and_duplicate_take_what_is_on_a_part() {
        let mut e = Editor::new("heavy_launcher");
        let boosters = kind_count(&e, PartKind::Booster);
        let booster = e
            .design
            .parts
            .iter()
            .find(|p| p.part == PartKind::Booster)
            .unwrap()
            .id;
        // The booster hangs on a radial decoupler: take the decoupler with it.
        let dec = e.design.part(booster).unwrap().parent.unwrap();
        e.select(dec, false);
        e.select_scope("branch");
        let branch = e.design.subtree(dec).len();
        assert!(branch >= 2);
        assert_eq!(e.selection().len(), branch);
        assert_eq!(e.tops(), vec![dec]);
        e.duplicate();
        assert_eq!(kind_count(&e, PartKind::Booster), boosters * 2);
        assert!(e.design.problems().is_empty());
        // Copy, cut and paste back: the craft ends as it was.
        e.undo();
        e.select(dec, false);
        e.cut_sel();
        assert_eq!(kind_count(&e, PartKind::Booster), 0);
        assert_eq!(e.clipboard.len(), branch);
        let core = e.design.part(dec).map(|p| p.id);
        assert!(core.is_none());
        let root = e.design.root().unwrap().id;
        let tank = e
            .design
            .parts
            .iter()
            .filter(|p| p.part == PartKind::Tank)
            .nth(1)
            .unwrap()
            .id;
        e.select(tank, false);
        e.paste();
        assert_eq!(kind_count(&e, PartKind::Booster), boosters);
        assert!(e.design.problems().is_empty());
        let _ = root;
    }

    #[test]
    fn the_whole_craft_selects_moves_and_groups() {
        let mut e = Editor::new("heavy_launcher");
        e.select_scope("craft");
        assert_eq!(e.selection().len(), e.design.parts.len());
        assert_eq!(e.tops().len(), 1);
        // Shift-click takes one out again.
        let some = e.design.parts[3].id;
        e.select(some, true);
        assert_eq!(e.selection().len(), e.design.parts.len() - 1);
        // Group two parts, select the group back.
        e.select(e.design.parts[1].id, false);
        e.select(e.design.parts[2].id, true);
        e.group_sel();
        assert_eq!(e.design.groups.len(), 1);
        e.select_scope("part");
        e.select_group(0);
        assert_eq!(e.selection().len(), 2);
        // Move a part up a metre: its placed copy moves a metre in the craft.
        let id = e.design.parts[2].id;
        e.select(id, false);
        let before = e.placed.iter().find(|p| p.source == id).unwrap().position;
        e.nudge(Vec3::Y);
        let after = e.placed.iter().find(|p| p.source == id).unwrap().position;
        assert!(
            ((after - before) - Vec3::Y).length() < 1e-3,
            "{before} {after}"
        );
        // Delete the root: the root stays, bare; the group goes with its parts.
        e.select_scope("craft");
        e.delete_sel();
        assert_eq!(e.design.parts.len(), 1);
        assert!(e.design.groups.is_empty());
    }

    #[test]
    fn a_row_and_a_ring_place_their_copies() {
        let mut e = Editor::new("heavy_launcher");
        let fin = e
            .design
            .parts
            .iter()
            .find(|p| p.symmetry.count > 1)
            .unwrap()
            .id;
        e.select(fin, false);
        let base = e.placed.iter().filter(|p| p.source == fin).count();
        e.edit_tops(|p| p.symmetry = Symmetry::row(4, 1.5, 1));
        assert_eq!(e.placed.iter().filter(|p| p.source == fin).count(), 4);
        let ys: Vec<f32> = e
            .placed
            .iter()
            .filter(|p| p.source == fin)
            .map(|p| p.position.y)
            .collect();
        let spread = ys.iter().cloned().fold(f32::MIN, f32::max)
            - ys.iter().cloned().fold(f32::MAX, f32::min);
        assert!((spread - 4.5).abs() < 0.05, "{ys:?}");
        e.edit_tops(|p| p.symmetry = Symmetry::ring(6, 1.0, true));
        assert_eq!(e.placed.iter().filter(|p| p.source == fin).count(), 7);
        let _ = base;
    }
}
