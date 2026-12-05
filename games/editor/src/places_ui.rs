//! The Places page of the Records tab: the story's places on a map of the Valley painted from
//! its real ground (the showcase landscape the RPG plays on: height, slope, cover, the lake),
//! each a ring at its radius. Drag a ring to move it, its edge to resize it; double-click the
//! ground for a new place. People stand where their records put them and a person's day is a
//! route through their places; a quest's stages are numbered pins in the order they are
//! played. The checks name places quests or people use that no places file has, places nobody
//! uses and outdoor places that float above or sink below the ground. Sums in
//! [`crate::places`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::thread::JoinHandle;

use egui::{
    Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, TextureHandle, pos2, vec2,
};
use engine::prelude::*;
use serde_json::{Map, Value, json};

use crate::places::{self, Places, Use};
use crate::records::{self, Catalog};
use crate::records_ui::{Act, CONFLICT, DRAFT, RecordsTab};
use crate::theme;

/// World X/Z bounds: min x, min z, max x, max z.
type Bounds = [f64; 4];

/// A place by id with its fields.
type Named = (String, Map<String, Value>);

/// A painted map: RGB pixels, size and the ground they cover.
type Painted = (Vec<u8>, [usize; 2], Bounds);

/// What a drag on the map is doing.
#[derive(Debug, Clone, PartialEq)]
enum Drag {
    Pan,
    Move(String, [f64; 2]),
    Radius(String),
}

pub struct PlacesState {
    /// The places files as last read, and the catalog generation they were checked against.
    pub places: Option<Places>,
    /// What the RPG builds (assets/rpg/footprints.json, `rpg --footprints`).
    pub footprints: Vec<Footprint>,
    read_at: u64,
    /// Edited and new places by id, unsaved.
    pub drafts: BTreeMap<String, Map<String, Value>>,
    pub new_ids: BTreeSet<String>,
    pub removed: BTreeSet<String>,
    pub selected: Option<String>,
    /// The person whose day is drawn, and the quest whose stages are.
    pub person: Option<String>,
    pub quest: Option<String>,
    pub show_people: bool,
    /// The clock: people where their day puts them at this hour (None: at their record's place).
    pub hour: Option<f32>,
    /// The clock runs (a game hour a second).
    pub playing: bool,
    /// Map centre (world X, Z) and scale (points a meter); None until fitted.
    pub center: Option<[f64; 2]>,
    pub zoom: f32,
    pub search: String,
    /// An id quests use that no file has, to put down with the next click.
    pub placing: Option<String>,
    map: Option<(TextureHandle, Bounds)>,
    job: Option<JoinHandle<Painted>>,
    /// A sharper map of the view when zoomed in, and the view it was asked for.
    detail: Option<(TextureHandle, Bounds)>,
    detail_job: Option<JoinHandle<Painted>>,
    view_seen: Option<(Bounds, f64)>,
    drag: Option<Drag>,
    pub status: Option<(String, bool)>,
}

impl Default for PlacesState {
    fn default() -> Self {
        Self {
            places: None,
            footprints: Vec::new(),
            read_at: u64::MAX,
            drafts: BTreeMap::new(),
            new_ids: BTreeSet::new(),
            removed: BTreeSet::new(),
            selected: None,
            person: None,
            quest: None,
            show_people: true,
            hour: None,
            playing: false,
            center: None,
            zoom: 1.0,
            search: String::new(),
            placing: None,
            map: None,
            job: None,
            detail: None,
            detail_job: None,
            view_seen: None,
            drag: None,
            status: None,
        }
    }
}

impl PlacesState {
    /// A place as it is now (draft over file), None when removed or unknown.
    pub fn data(&self, id: &str) -> Option<Map<String, Value>> {
        if self.removed.contains(id) {
            return None;
        }
        if let Some(d) = self.drafts.get(id) {
            return Some(d.clone());
        }
        self.places.as_ref()?.get(id).map(|p| p.data.clone())
    }

    /// Reads the places files (and the RPG's footprints) again if the records were reloaded.
    pub fn read(&mut self, root: &std::path::Path, generation: u64) {
        if self.places.is_none() || self.read_at != generation {
            self.places = Some(places::load(root));
            self.footprints = footprints(root);
            self.read_at = generation;
        }
    }

    /// Every place as it is now, in file order then new ones.
    pub fn all(&self) -> Vec<(String, Map<String, Value>)> {
        let mut out: Vec<(String, Map<String, Value>)> = Vec::new();
        if let Some(ps) = &self.places {
            for p in &ps.places {
                let id = p.id().to_string();
                if self.removed.contains(&id) {
                    continue;
                }
                let d = self
                    .drafts
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| p.data.clone());
                out.push((id, d));
            }
        }
        for id in &self.new_ids {
            if let Some(d) = self.drafts.get(id) {
                out.push((id.clone(), d.clone()));
            }
        }
        out
    }

    pub fn unsaved(&self) -> usize {
        self.drafts.len() + self.removed.len()
    }

    fn set(&mut self, id: &str, data: Map<String, Value>) {
        let saved = self
            .places
            .as_ref()
            .and_then(|p| p.get(id))
            .map(|p| &p.data);
        if !self.new_ids.contains(id) && saved == Some(&data) {
            self.drafts.remove(id);
        } else {
            self.drafts.insert(id.to_string(), data);
        }
    }

    /// Blocks until the map is painted (shot scripts).
    pub fn wait_for_map(&mut self) {
        if let Some(j) = self.job.take()
            && let Ok(p) = j.join()
        {
            self.job = Some(std::thread::spawn(move || p));
        }
        if let Some(j) = self.detail_job.take()
            && let Ok(p) = j.join()
        {
            self.detail_job = Some(std::thread::spawn(move || p));
        }
    }

    /// Centres the map on a place at a scale (shot scripts).
    pub fn look_at(&mut self, at: [f64; 2], zoom: f32) {
        self.center = Some(at);
        self.zoom = zoom;
        self.view_seen = None;
    }
}

// ------------------------------------------------------------------------- the ground

/// The Valley's ground, the landscape the RPG plays on.
fn land() -> &'static Arc<showcase::landscape::Landscape> {
    showcase::landscape::shared()
}

/// Ground height at world X/Z, m.
pub fn ground(x: f64, z: f64) -> f64 {
    land().height(x, z)
}

/// Stands on the lake's water (a jetty, a boat), not on its bed.
fn on_the_lake(p: [f64; 3]) -> bool {
    let land = land();
    let lake = &land.lake;
    let dl = ((p[0] - lake.center.x).powi(2) + (p[2] - lake.center.y).powi(2)).sqrt();
    land.lake_depth(p[0], p[2]) > 0.0
        && dl < lake.radius * 1.4
        && (p[1] - showcase::landscape::LAKE_LEVEL).abs() < 1.0
}

/// Paints the ground over `b` at `ppm` pixels a meter: cover colours, light from the
/// north-west, contours every 5 m, the lake, built pads lighter.
fn paint(b: Bounds, ppm: f64) -> Painted {
    let land = land();
    let w = (((b[2] - b[0]) * ppm).ceil() as usize).clamp(2, 4096);
    let h = (((b[3] - b[1]) * ppm).ceil() as usize).clamp(2, 4096);
    let px = |i: usize, j: usize| (b[0] + (i as f64 + 0.5) / ppm, b[1] + (j as f64 + 0.5) / ppm);
    let mut heights = vec![0.0f64; w * h];
    for j in 0..h {
        for i in 0..w {
            let (x, z) = px(i, j);
            heights[j * w + i] = land.height(x, z);
        }
    }
    let sun = glam::Vec3::new(-0.5, 0.75, -0.45).normalize();
    let lake = &land.lake;
    let step = (0.6 / ppm).max(0.3);
    let mut rgb = vec![0u8; w * h * 3];
    for j in 0..h {
        for i in 0..w {
            let (x, z) = px(i, j);
            let hh = heights[j * w + i];
            let n = land.normal(x, z, step);
            let (_, c) = land.cover_and_color(x, z, hh, n);
            let shade = (n.dot(sun).max(0.0) * 1.6 - 0.25).clamp(0.35, 1.4);
            let mut c = c * shade;
            let pad = land.pad_weight(x, z) as f32;
            c = c.lerp(glam::Vec3::new(0.30, 0.27, 0.22), pad * 0.15);
            let dl = ((x - lake.center.x).powi(2) + (z - lake.center.y).powi(2)).sqrt();
            let wet = land.lake_depth(x, z) > 0.0 && dl < lake.radius * 1.4;
            if wet {
                let d = land.lake_depth(x, z).min(8.0) as f32 / 8.0;
                c = glam::Vec3::new(0.10, 0.22, 0.30).lerp(glam::Vec3::new(0.03, 0.09, 0.15), d);
            } else {
                // A contour where the 5 m band changes from the pixel left or above.
                let band = (hh / 5.0).floor();
                let left = if i > 0 { heights[j * w + i - 1] } else { hh };
                let up = if j > 0 { heights[(j - 1) * w + i] } else { hh };
                if (left / 5.0).floor() != band || (up / 5.0).floor() != band {
                    c *= 0.72;
                }
            }
            let g = |v: f32| (v.max(0.0).powf(1.0 / 2.2) * 255.0).min(255.0) as u8;
            let k = (j * w + i) * 3;
            rgb[k] = g(c.x);
            rgb[k + 1] = g(c.y);
            rgb[k + 2] = g(c.z);
        }
    }
    (rgb, [w, h], b)
}

/// The ground the places stand on, with a margin.
fn bounds_of(all: &[(String, Map<String, Value>)]) -> Bounds {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for (_, d) in all {
        if let Some(p) = places::position(d) {
            let r = places::radius(d).min(60.0);
            b[0] = b[0].min(p[0] - r);
            b[1] = b[1].min(p[2] - r);
            b[2] = b[2].max(p[0] + r);
            b[3] = b[3].max(p[2] + r);
        }
    }
    if b[0] > b[2] {
        return [-200.0, -200.0, 200.0, 200.0];
    }
    let m = 60.0;
    [b[0] - m, b[1] - m, b[2] + m, b[3] + m]
}

fn texture(ctx: &egui::Context, name: &str, p: &Painted) -> TextureHandle {
    let img = egui::ColorImage::from_rgb(p.1, &p.0);
    ctx.load_texture(name, img, egui::TextureOptions::LINEAR)
}

// ------------------------------------------------------------------------- buildings

/// A building, path, field or yard the RPG builds, in world meters.
#[derive(Debug, Clone, PartialEq)]
pub struct Footprint {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub center: [f64; 2],
    pub half: [f64; 2],
    pub yaw_deg: f64,
}

impl Footprint {
    /// Its corners in world X/Z (yaw about +Y as Quat::from_rotation_y: local +X goes to
    /// (cos, -sin), local +Z to (sin, cos)).
    pub fn corners(&self) -> [[f64; 2]; 4] {
        let (s, c) = self.yaw_deg.to_radians().sin_cos();
        let ax = [c * self.half[0], -s * self.half[0]];
        let az = [s * self.half[1], c * self.half[1]];
        let at = |i: f64, j: f64| {
            [
                self.center[0] + ax[0] * i + az[0] * j,
                self.center[1] + ax[1] * i + az[1] * j,
            ]
        };
        [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)]
    }
}

/// The RPG's footprints file under the records root (none when it is missing).
pub fn footprints(root: &std::path::Path) -> Vec<Footprint> {
    let Ok(text) = std::fs::read_to_string(root.join("rpg/footprints.json")) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let pair = |v: Option<&Value>| -> Option<[f64; 2]> {
        let a = v?.as_array()?;
        Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
    };
    v.get("buildings")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let text = |f: &str| b.get(f).and_then(Value::as_str).unwrap_or("").to_string();
            Some(Footprint {
                id: text("id"),
                name: text("name"),
                kind: text("kind"),
                center: pair(b.get("center"))?,
                half: pair(b.get("half"))?,
                yaw_deg: b.get("yaw_deg").and_then(Value::as_f64).unwrap_or(0.0),
            })
        })
        .collect()
}

fn footprint_colors(kind: &str) -> (Color32, Color32) {
    match kind {
        "building" => (
            Color32::from_rgb(0x5a, 0x4a, 0x3c),
            Color32::from_rgb(0xd8, 0xc8, 0xa8),
        ),
        "well" => (
            Color32::from_rgb(0x50, 0x5c, 0x66),
            Color32::from_rgb(0xb8, 0xc8, 0xd8),
        ),
        "path" => (Color32::from_rgb(0x9a, 0x86, 0x66), Color32::TRANSPARENT),
        "field" => (
            Color32::from_rgb(0x6a, 0x5a, 0x34),
            Color32::from_rgb(0x9a, 0x8a, 0x54),
        ),
        "yard" => (
            Color32::from_rgba_unmultiplied(0xc8, 0xb8, 0x90, 70),
            Color32::from_rgb(0xc8, 0xb8, 0x90),
        ),
        _ => (
            Color32::from_rgba_unmultiplied(0xd8, 0xc8, 0xa8, 36),
            Color32::from_rgb(0xd8, 0xc8, 0xa8),
        ),
    }
}

// ------------------------------------------------------------------------- colours

/// A colour for each kind of place.
fn kind_color(kind: &str) -> Color32 {
    match kind {
        "town" | "inn" | "yard" => Color32::from_rgb(0xf0, 0xa8, 0x4a),
        "room" | "cellar" | "store" | "hearth" | "door" | "stable" | "kitchen" => {
            Color32::from_rgb(0xb4, 0x8c, 0xf0)
        }
        "farm" | "fold" | "field" => Color32::from_rgb(0x8c, 0xd2, 0x5a),
        "woods" | "den" => Color32::from_rgb(0xe0, 0x5a, 0x4e),
        "road" | "ditch" | "bank" | "jetty" | "beach" | "well" | "trough" => {
            Color32::from_rgb(0x5a, 0xb4, 0xf0)
        }
        "ruin" | "arena" => Color32::from_rgb(0xe8, 0x7a, 0x5a),
        _ => Color32::from_rgb(0xc8, 0xc8, 0xc8),
    }
}

const PERSON: Color32 = Color32::from_rgb(0x4a, 0xe0, 0xc8);
const ROUTE: Color32 = Color32::from_rgb(0xff, 0xd8, 0x5a);

// ------------------------------------------------------------------------- the page

/// What the checks found.
#[derive(Debug, Default)]
struct Checks {
    /// Ids used that no places file has, with who uses them.
    missing: Vec<(String, Vec<Use>)>,
    unused: Vec<String>,
    /// Outdoor places off the ground: id and how far above (+) or below.
    off_ground: Vec<(String, f64)>,
}

fn checks(st: &PlacesState, used: &BTreeMap<String, Vec<Use>>) -> Checks {
    let all = st.all();
    let ids: BTreeSet<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
    let mut c = Checks::default();
    for (id, users) in used {
        if !ids.contains(id.as_str()) {
            c.missing.push((id.clone(), users.clone()));
        }
    }
    for (id, d) in &all {
        if !used.contains_key(id) {
            c.unused.push(id.clone());
        }
        if let Some(p) = places::position(d)
            && !places::indoors(d)
            && !on_the_lake(p)
        {
            let off = p[1] - ground(p[0], p[2]);
            if off.abs() > 3.0 {
                c.off_ground.push((id.clone(), off));
            }
        }
    }
    c
}

pub fn panel(
    ui: &mut egui::Ui,
    world: &World,
    catalog: &Catalog,
    tab: &mut RecordsTab,
    acts: &mut Vec<Act>,
) {
    let root = records::records_root(world);
    let generation = tab.generation;
    let st = &mut tab.places_map;
    st.read(&root, generation);
    let used = {
        let ps = st.places.as_ref().expect("read above");
        let mut u = places::uses(catalog, ps);
        // Places drafted here count as known for the quests' id-like names too.
        u.retain(|id, _| !id.is_empty());
        u
    };
    let found = checks(st, &used);

    ui.horizontal(|ui| {
        ui.label(RichText::new("⛺  Places").size(17.0).strong());
        ui.add_space(12.0);
        ui.checkbox(&mut st.show_people, "People");
        ui.add_space(8.0);
        let mut on = st.hour.is_some();
        if ui
            .checkbox(&mut on, "🕑 Clock")
            .on_hover_text("Everyone where their day puts them at the hour")
            .changed()
        {
            st.hour = on.then_some(8.0);
            st.playing = false;
        }
        if let Some(mut h) = st.hour {
            // Dragged in five-minute steps, but only a drag snaps: the running clock (and a
            // script's 18:06) keep their minutes.
            let mut dragged = h;
            if ui
                .add(
                    egui::Slider::new(&mut dragged, 0.0..=23.99)
                        .show_value(false)
                        .step_by(1.0 / 12.0),
                )
                .changed()
            {
                h = dragged;
                st.playing = false;
            }
            ui.label(RichText::new(clock(f64::from(h))).monospace().strong());
            let label = if st.playing { "⏸" } else { "▶" };
            if ui
                .button(label)
                .on_hover_text("Run the clock, an hour a second")
                .clicked()
            {
                st.playing = !st.playing;
            }
            if st.playing {
                let dt = ui.input(|i| i.stable_dt).min(0.1);
                h = (h + dt).rem_euclid(24.0);
                ui.ctx().request_repaint();
            }
            st.hour = Some(h);
        }
        ui.add_space(8.0);
        ui.label("Quest route");
        let quests: Vec<(String, String)> = catalog
            .of_kind("quest")
            .map(|r| (r.id.clone(), r.label()))
            .collect();
        let shown = st
            .quest
            .as_ref()
            .and_then(|q| quests.iter().find(|(id, _)| id == q))
            .map_or("none".to_string(), |(_, l)| l.clone());
        egui::ComboBox::from_id_salt("places quest")
            .selected_text(shown)
            .width(200.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut st.quest, None, "none");
                for (id, label) in &quests {
                    ui.selectable_value(&mut st.quest, Some(id.clone()), label);
                }
            });
        ui.add_space(12.0);
        let n = st.unsaved();
        ui.add_enabled_ui(n > 0, |ui| {
            if ui
                .button(format!("💾 Save places ({n})"))
                .on_hover_text("Writes each changed place back on its own line of its file")
                .clicked()
            {
                match save(st) {
                    Ok(m) => st.status = Some((format!("✔ Saved {m} places"), false)),
                    Err(e) => st.status = Some((e, true)),
                }
                st.places = Some(places::load(&root));
            }
            if ui.button("↺ Revert").clicked() {
                st.drafts.clear();
                st.new_ids.clear();
                st.removed.clear();
            }
        });
        if n > 0 {
            ui.label(RichText::new(format!("⏺ {n} unsaved")).color(DRAFT));
        }
        if let Some((msg, err)) = &st.status {
            ui.label(RichText::new(msg).color(if *err { CONFLICT } else { theme::PLAY }));
        }
    });
    ui.add_space(4.0);

    let full = ui.available_rect_before_wrap();
    let list_w = 290.0;
    let side_w = 360.0;
    let list = Rect::from_min_size(full.min, vec2(list_w, full.height()));
    let side = Rect::from_min_max(pos2(full.max.x - side_w, full.min.y), full.max);
    let map = Rect::from_min_max(
        pos2(list.max.x + 8.0, full.min.y),
        pos2(side.min.x - 8.0, full.max.y),
    );
    ui.allocate_rect(full, Sense::hover());

    let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
    place_list(&mut list_ui, st, &used, &found);
    map_view(ui, map, catalog, st, &used);
    let mut side_ui = ui.new_child(egui::UiBuilder::new().max_rect(side));
    egui::ScrollArea::vertical()
        .id_salt("places side")
        .auto_shrink([false, false])
        .show(&mut side_ui, |ui| side_panel(ui, catalog, st, &used, acts));
}

fn place_list(
    ui: &mut egui::Ui,
    st: &mut PlacesState,
    used: &BTreeMap<String, Vec<Use>>,
    found: &Checks,
) {
    ui.add(
        egui::TextEdit::singleline(&mut st.search)
            .hint_text("🔍 Find a place")
            .desired_width(f32::INFINITY),
    );
    ui.add_space(4.0);
    let all = st.all();
    let q = st.search.to_lowercase();
    let mut regions: BTreeMap<String, Vec<Named>> = BTreeMap::new();
    for (id, d) in all {
        let name = places::name_of(&d);
        if !q.is_empty() && !id.contains(&q) && !name.to_lowercase().contains(&q) {
            continue;
        }
        let region = places::text_of(&d, "region");
        let region = if region.is_empty() {
            "No region"
        } else {
            region
        };
        regions.entry(region.to_string()).or_default().push((id, d));
    }
    egui::ScrollArea::vertical()
        .id_salt("places list")
        .max_height(ui.available_height() * 0.62)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (region, list) in &regions {
                ui.label(
                    RichText::new(region.to_uppercase())
                        .size(11.0)
                        .color(theme::TEXT_DIM),
                );
                for (id, d) in list {
                    let n = used.get(id).map_or(0, Vec::len);
                    let edited = st.drafts.contains_key(id);
                    let mut text = RichText::new(places::name_of(d));
                    if edited {
                        text = text.color(DRAFT);
                    }
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
                        ui.painter().circle_filled(
                            dot.center(),
                            4.0,
                            kind_color(places::text_of(d, "kind")),
                        );
                        let sel = st.selected.as_deref() == Some(id.as_str());
                        let r = ui.selectable_label(sel, text);
                        let r = r.on_hover_text(format!("{id} · used {n} times"));
                        if r.clicked() {
                            st.selected = Some(id.clone());
                            if let Some(p) = places::position(d) {
                                st.center = Some([p[0], p[2]]);
                                st.zoom = st.zoom.max(2.0);
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let c = if n == 0 { CONFLICT } else { theme::TEXT_DIM };
                            ui.label(RichText::new(n.to_string()).size(12.0).color(c));
                        });
                    });
                }
                ui.add_space(6.0);
            }
        });
    ui.separator();
    let total = found.missing.len() + found.unused.len() + found.off_ground.len();
    ui.label(
        RichText::new(format!("⚠  CHECKS  {total}"))
            .size(12.0)
            .color(if total > 0 {
                theme::WARN
            } else {
                theme::TEXT_DIM
            }),
    );
    egui::ScrollArea::vertical()
        .id_salt("places checks")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (id, users) in &found.missing {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(id).color(CONFLICT).strong());
                    let who: BTreeSet<&str> = users.iter().map(|u| u.id.as_str()).collect();
                    ui.label(
                        RichText::new(format!(
                            "is used by {} but no places file has it",
                            who.into_iter().collect::<Vec<_>>().join(", ")
                        ))
                        .size(12.5),
                    );
                    let placing = st.placing.as_deref() == Some(id.as_str());
                    if ui
                        .selectable_label(placing, "➕ Place it")
                        .on_hover_text("Then click the map where it is")
                        .clicked()
                    {
                        st.placing = if placing { None } else { Some(id.clone()) };
                    }
                });
            }
            for (id, off) in &found.off_ground {
                ui.horizontal_wrapped(|ui| {
                    if ui.link(RichText::new(id).color(theme::WARN)).clicked() {
                        st.selected = Some(id.clone());
                    }
                    let way = if *off > 0.0 { "above" } else { "below" };
                    ui.label(
                        RichText::new(format!("stands {:.1} m {way} the ground", off.abs()))
                            .size(12.5),
                    );
                });
            }
            if !found.unused.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "No quest or person uses: {}",
                        found.unused.join(", ")
                    ))
                    .size(12.5)
                    .color(theme::TEXT_DIM),
                );
            }
        });
}

/// Map space: world X/Z to the screen and back.
#[derive(Clone, Copy)]
struct View {
    rect: Rect,
    center: [f64; 2],
    zoom: f32,
}

impl View {
    fn to_screen(self, x: f64, z: f64) -> Pos2 {
        pos2(
            self.rect.center().x + ((x - self.center[0]) as f32) * self.zoom,
            self.rect.center().y + ((z - self.center[1]) as f32) * self.zoom,
        )
    }

    fn to_world(self, p: Pos2) -> [f64; 2] {
        [
            self.center[0] + f64::from((p.x - self.rect.center().x) / self.zoom),
            self.center[1] + f64::from((p.y - self.rect.center().y) / self.zoom),
        ]
    }

    fn bounds(self) -> Bounds {
        let a = self.to_world(self.rect.min);
        let b = self.to_world(self.rect.max);
        [a[0], a[1], b[0], b[1]]
    }
}

/// A person on the map now: id, name, where (world X/Z) and what they're doing.
pub struct Placed {
    pub id: String,
    pub name: String,
    pub at: [f64; 2],
    pub doing: String,
    pub place: String,
    /// On the way to `place` (the clock is in the first quarter hour of its block).
    pub walking: bool,
}

/// The place a person's day puts them at hour `h`, and what they do there (sleep at home,
/// work at work when a block names no room).
fn place_at(data: &Map<String, Value>, h: f32) -> Option<(String, String)> {
    let field = |f: &str| {
        data.get(f)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let (act, room) = crate::people_ui::doing_at(data.get("day"), h)?;
    let base = act.split(' ').next().unwrap_or("").to_string();
    let place = if !room.is_empty() {
        room
    } else {
        match base.as_str() {
            "sleep" => field("home"),
            "work" => field("work"),
            _ => field("at"),
        }
    };
    let place = if place.is_empty() { field("at") } else { place };
    Some((place, act))
}

/// Everyone on the map: at their record's place and spot, or with the clock at the place
/// their day gives for the hour, walking there over the first quarter hour of a block, spread
/// round the place so people in one room don't stand on each other.
pub fn people_now(catalog: &Catalog, st: &PlacesState) -> Vec<Placed> {
    let mut out: Vec<Placed> = Vec::new();
    let pos = |id: &str| {
        st.data(id)
            .and_then(|d| places::position(&d))
            .map(|p| [p[0], p[2]])
    };
    for kind in records::PEOPLE_KINDS {
        for r in catalog.of_kind(kind) {
            let name = r.label();
            match st.hour {
                None => {
                    if let Some(at) = person_at(st, &r.data) {
                        out.push(Placed {
                            id: r.id.clone(),
                            name,
                            at,
                            doing: String::new(),
                            walking: false,
                            place: r
                                .data
                                .get("at")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .into(),
                        });
                    }
                }
                Some(h) => {
                    // People only the quests bring in aren't about on an ordinary day.
                    if r.data.get("spawn").and_then(Value::as_str) == Some("story") {
                        continue;
                    }
                    let Some((place, doing)) = place_at(&r.data, h) else {
                        continue;
                    };
                    let Some(to) = pos(&place) else {
                        continue;
                    };
                    // Walking from the place before over the block's first quarter hour:
                    // how long ago the place changed says how far along the walk is.
                    let mut at = to;
                    let mut walking = false;
                    for step in 1..=10 {
                        let ago = step as f32 * 0.025;
                        if let Some((prev, _)) = place_at(&r.data, (h - ago).rem_euclid(24.0))
                            && prev != place
                        {
                            if let Some(from) = pos(&prev) {
                                walking = ago < 0.25;
                                let along = f64::from(ago / 0.25).clamp(0.0, 1.0);
                                at = [
                                    from[0] + (to[0] - from[0]) * along,
                                    from[1] + (to[1] - from[1]) * along,
                                ];
                            }
                            break;
                        }
                    }
                    out.push(Placed {
                        id: r.id.clone(),
                        name,
                        at,
                        doing,
                        place,
                        walking,
                    });
                }
            }
        }
    }
    if st.hour.is_some() {
        // Spread those who share a place on a small ring round it.
        let mut by_place: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, p) in out.iter().enumerate() {
            by_place.entry(p.place.clone()).or_default().push(i);
        }
        for list in by_place.values() {
            if list.len() < 2 {
                continue;
            }
            let r = st
                .data(&out[list[0]].place)
                .map_or(2.0, |d| (places::radius(&d) * 0.4).clamp(0.8, 4.0));
            for (k, &i) in list.iter().enumerate() {
                let a = k as f64 / list.len() as f64 * std::f64::consts::TAU;
                out[i].at[0] += a.cos() * r;
                out[i].at[1] += a.sin() * r;
            }
        }
    }
    out
}

/// Where a person stands: their place (`at`) plus their spot in it.
fn person_at(st: &PlacesState, data: &Map<String, Value>) -> Option<[f64; 2]> {
    let at = data.get("at").and_then(Value::as_str)?;
    let p = places::position(&st.data(at)?)?;
    let spot = data.get("spot").and_then(Value::as_array);
    let s = |i: usize| {
        spot.and_then(|a| a.get(i))
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
    };
    Some([p[0] + s(0), p[2] + s(2)])
}

/// A person's day as (from hour, what, place id), in hour order, places from their record
/// where a block names none (sleep at home, work at work).
fn day_route(data: &Map<String, Value>) -> Vec<(f64, String, String)> {
    let field = |f: &str| {
        data.get(f)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let mut out: Vec<(f64, String, String)> = data
        .get("day")
        .and_then(|d| d.get("blocks"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let from = b.get("from").and_then(Value::as_f64)?;
            let act = b
                .get("activity")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let room = b.get("room").and_then(Value::as_str).map(str::to_string);
            let place = room.unwrap_or_else(|| match act.as_str() {
                "sleep" => field("home"),
                "work" => field("work"),
                _ => field("at"),
            });
            (!place.is_empty()).then_some((from, act, place))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn clock(h: f64) -> String {
    let m = (h.rem_euclid(24.0) * 60.0).round() as i64;
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn arrow(painter: &egui::Painter, a: Pos2, b: Pos2, color: Color32, width: f32) {
    painter.line_segment([a, b], Stroke::new(width, color));
    let d = b - a;
    let len = d.length();
    if len < 12.0 {
        return;
    }
    let dir = d / len;
    let tip = a + d * 0.55;
    let side = vec2(-dir.y, dir.x);
    painter.add(Shape::convex_polygon(
        vec![
            tip + dir * 7.0,
            tip - dir * 5.0 + side * 5.0,
            tip - dir * 5.0 - side * 5.0,
        ],
        color,
        Stroke::NONE,
    ));
}

fn map_view(
    ui: &mut egui::Ui,
    rect: Rect,
    catalog: &Catalog,
    st: &mut PlacesState,
    used: &BTreeMap<String, Vec<Use>>,
) {
    let all = st.all();
    let ctx = ui.ctx().clone();
    // The whole map, painted once on a thread.
    if st.map.is_none() && st.job.is_none() {
        let b = bounds_of(&all);
        let ppm = (1400.0 / (b[2] - b[0]).max(b[3] - b[1])).clamp(0.5, 2.0);
        st.job = Some(std::thread::spawn(move || paint(b, ppm)));
    }
    if st.job.as_ref().is_some_and(JoinHandle::is_finished)
        && let Some(Ok(p)) = st.job.take().map(JoinHandle::join)
    {
        st.map = Some((texture(&ctx, "places map", &p), p.2));
    }
    if st.center.is_none() {
        let b = bounds_of(&all);
        st.center = Some([(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5]);
        st.zoom = (rect.width() / (b[2] - b[0]) as f32)
            .min(rect.height() / (b[3] - b[1]) as f32)
            .max(0.05);
    }
    let resp = ui.interact(rect, ui.id().with("places map"), Sense::click_and_drag());
    let mut view = View {
        rect,
        center: st.center.unwrap_or([0.0, 0.0]),
        zoom: st.zoom,
    };
    // Zoom about the pointer.
    if let Some(hp) = resp.hover_pos() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let before = view.to_world(hp);
            view.zoom = (view.zoom * (scroll * 0.0025).exp()).clamp(0.05, 40.0);
            let after = view.to_world(hp);
            view.center[0] += before[0] - after[0];
            view.center[1] += before[1] - after[1];
        }
    }

    // A sharper map of the view once zoomed past the whole map's pixels.
    let base_ppm = st
        .map
        .as_ref()
        .map_or(1.0, |(t, b)| t.size()[0] as f64 / (b[2] - b[0]));
    let vb = view.bounds();
    let wanted = f64::from(view.zoom) > base_ppm * 1.6;
    let settled = st
        .view_seen
        .is_some_and(|(b, z)| b == vb && z == f64::from(view.zoom));
    if wanted && settled && st.detail_job.is_none() && st.detail.as_ref().is_none_or(|d| d.1 != vb)
    {
        let area = ((vb[2] - vb[0]) * (vb[3] - vb[1])).max(1.0);
        let ppm = f64::from(view.zoom).min((1.5e6 / area).sqrt()).min(12.0);
        st.detail_job = Some(std::thread::spawn(move || paint(vb, ppm)));
    }
    st.view_seen = Some((vb, f64::from(view.zoom)));
    if st.detail_job.as_ref().is_some_and(JoinHandle::is_finished)
        && let Some(Ok(p)) = st.detail_job.take().map(JoinHandle::join)
    {
        st.detail = Some((texture(&ctx, "places detail", &p), p.2));
    }

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(0x22, 0x26, 0x22));
    let draw_tex = |t: &TextureHandle, b: &Bounds| {
        let r = Rect::from_min_max(view.to_screen(b[0], b[1]), view.to_screen(b[2], b[3]));
        painter.image(
            t.id(),
            r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    };
    match &st.map {
        Some((t, b)) => draw_tex(t, b),
        None => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Painting the Valley's ground…",
                FontId::proportional(15.0),
                theme::TEXT_DIM,
            );
            ctx.request_repaint();
        }
    }
    if wanted && let Some((t, b)) = &st.detail {
        draw_tex(t, b);
    }

    // Interaction: what is under the pointer.
    let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
    let v0 = view;
    let hit = |p: Pos2| -> Option<(String, bool)> {
        let mut best: Option<(String, bool, f32)> = None;
        for (id, d) in &all {
            let Some(at) = places::position(d) else {
                continue;
            };
            let c = v0.to_screen(at[0], at[2]);
            let r = (places::radius(d) as f32 * v0.zoom).max(5.0);
            let dist = c.distance(p);
            let edge = (dist - r).abs() < 6.0 && r > 14.0;
            if dist <= r + 3.0 || edge {
                // Smaller rings win: they sit on top.
                if best.as_ref().is_none_or(|b| r < b.2) {
                    best = Some((id.clone(), edge, r));
                }
            }
        }
        best.map(|(id, edge, _)| (id, edge))
    };
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(p) = pointer
    {
        st.drag = Some(match hit(p) {
            Some((id, true)) => Drag::Radius(id),
            Some((id, false)) => {
                let w = view.to_world(p);
                let at = st
                    .data(&id)
                    .and_then(|d| places::position(&d))
                    .unwrap_or([0.0; 3]);
                st.selected = Some(id.clone());
                Drag::Move(id, [at[0] - w[0], at[2] - w[1]])
            }
            None => Drag::Pan,
        });
    }
    if resp.dragged_by(egui::PointerButton::Secondary)
        || resp.dragged_by(egui::PointerButton::Middle)
    {
        let d = resp.drag_delta();
        view.center[0] -= f64::from(d.x / view.zoom);
        view.center[1] -= f64::from(d.y / view.zoom);
    }
    if resp.dragged_by(egui::PointerButton::Primary)
        && let Some(p) = pointer
    {
        match st.drag.clone() {
            Some(Drag::Pan) => {
                let d = resp.drag_delta();
                view.center[0] -= f64::from(d.x / view.zoom);
                view.center[1] -= f64::from(d.y / view.zoom);
            }
            Some(Drag::Move(id, off)) => {
                if let Some(mut d) = st.data(&id) {
                    let w = view.to_world(p);
                    let y = places::position(&d).map_or(0.0, |a| a[1]);
                    d.insert(
                        "at".into(),
                        json!([
                            places::coord(w[0] + off[0]),
                            places::coord(y),
                            places::coord(w[1] + off[1])
                        ]),
                    );
                    st.set(&id, d);
                }
            }
            Some(Drag::Radius(id)) => {
                if let Some(mut d) = st.data(&id)
                    && let Some(at) = places::position(&d)
                {
                    let c = view.to_screen(at[0], at[2]);
                    let r = f64::from(c.distance(p) / view.zoom).max(0.5);
                    d.insert("radius".into(), places::coord(r));
                    st.set(&id, d);
                }
            }
            None => {}
        }
    }
    if resp.drag_stopped() {
        st.drag = None;
    }
    if resp.clicked()
        && let Some(p) = pointer
    {
        let w = view.to_world(p);
        if let Some(id) = st.placing.take() {
            new_place(st, &id, w);
        } else {
            st.selected = hit(p).map(|h| h.0);
            if st.selected.is_none() && st.show_people {
                st.person = person_hit(catalog, st, &view, p);
            }
        }
    }
    if resp.double_clicked()
        && let Some(p) = pointer
        && hit(p).is_none()
    {
        let w = view.to_world(p);
        let mut n = 1;
        while st.data(&format!("new_place_{n}")).is_some() {
            n += 1;
        }
        new_place(st, &format!("new_place_{n}"), w);
    }
    st.center = Some(view.center);
    st.zoom = view.zoom;

    // What the RPG builds, under the rings.
    for f in &st.footprints {
        let pts: Vec<Pos2> = f
            .corners()
            .iter()
            .map(|c| view.to_screen(c[0], c[1]))
            .collect();
        let (fill, edge) = footprint_colors(&f.kind);
        if f.kind == "compound" {
            let mut ring = pts.clone();
            ring.push(pts[0]);
            painter.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
            painter.extend(Shape::dashed_line(&ring, Stroke::new(1.5, edge), 7.0, 5.0));
        } else {
            painter.add(Shape::convex_polygon(
                pts.clone(),
                fill,
                Stroke::new(1.2, edge),
            ));
        }
        if f.kind == "building" || f.kind == "compound" {
            let c = view.to_screen(f.center[0], f.center[1]);
            let size = (f.half[0].min(f.half[1]) as f32 * view.zoom).max(1.0);
            if size > 14.0 {
                painter.text(
                    c,
                    Align2::CENTER_CENTER,
                    &f.name,
                    FontId::proportional(12.0),
                    Color32::from_rgb(0xf0, 0xe4, 0xc8),
                );
            }
        }
    }

    // Rings, biggest first so the small ones sit on top.
    let all = st.all();
    let mut order: Vec<&(String, Map<String, Value>)> = all
        .iter()
        .filter(|(_, d)| places::position(d).is_some())
        .collect();
    order.sort_by(|a, b| places::radius(&b.1).total_cmp(&places::radius(&a.1)));
    let hovered = resp.hover_pos().and_then(hit);
    let font = FontId::proportional(13.0);
    let mut labels: Vec<Rect> = Vec::new();
    for (id, d) in &order {
        let at = places::position(d).expect("filtered");
        let c = view.to_screen(at[0], at[2]);
        let r = places::radius(d) as f32 * view.zoom;
        let kind = places::text_of(d, "kind");
        let col = kind_color(kind);
        let sel = st.selected.as_deref() == Some(id.as_str());
        let hot = hovered.as_ref().is_some_and(|h| &h.0 == id);
        let edited = st.drafts.contains_key(id.as_str());
        let missing_users = !used.contains_key(id.as_str());
        let stroke_col = if sel {
            DRAFT
        } else if edited {
            DRAFT.gamma_multiply(0.8)
        } else {
            col
        };
        if r >= 4.0 {
            painter.circle_filled(c, r, col.gamma_multiply(if sel { 0.28 } else { 0.14 }));
            let width = if sel || hot { 2.5 } else { 1.5 };
            if missing_users && !sel {
                painter.extend(Shape::dashed_line(
                    &ring(c, r),
                    Stroke::new(width, col),
                    6.0,
                    4.0,
                ));
            } else {
                painter.circle_stroke(c, r, Stroke::new(width, stroke_col));
            }
            if sel {
                // The radius handle.
                let h = c + vec2(r, 0.0);
                painter.circle(h, 5.0, DRAFT, Stroke::new(1.5, Color32::BLACK));
                painter.text(
                    h + vec2(8.0, 0.0),
                    Align2::LEFT_CENTER,
                    format!("{} m", places::radius(d)),
                    FontId::proportional(12.0),
                    DRAFT,
                );
            }
        }
        painter.circle(
            c,
            if sel { 4.5 } else { 3.0 },
            stroke_col,
            Stroke::new(1.0, Color32::BLACK),
        );
        // A label when there's room for it.
        let name = places::name_of(d);
        let show = sel || hot || r > 26.0 || view.zoom > 3.0;
        if show {
            let galley = painter.layout_no_wrap(name.clone(), font.clone(), Color32::WHITE);
            let pos = c + vec2(
                -galley.size().x * 0.5,
                if r > 26.0 && !sel { -r - 18.0 } else { 7.0 },
            );
            let lr = Rect::from_min_size(pos, galley.size()).expand(2.0);
            if sel || hot || !labels.iter().any(|l| l.intersects(lr)) {
                painter.rect_filled(lr, 3.0, Color32::from_black_alpha(150));
                painter.galley(pos, galley, if sel { DRAFT } else { Color32::WHITE });
                labels.push(lr);
            }
        }
    }

    // People where they stand, and the chosen one's day.
    if st.show_people {
        for p in people_now(catalog, st) {
            let c = view.to_screen(p.at[0], p.at[1]);
            let sel = st.person.as_deref() == Some(p.id.as_str());
            let base = p.doing.split(' ').next().unwrap_or("");
            let fill = if p.doing.is_empty() {
                PERSON
            } else {
                crate::people_ui::activity_color(base)
            };
            painter.circle(
                c,
                if sel { 8.0 } else { 6.5 },
                fill,
                Stroke::new(
                    if sel { 2.5 } else { 1.5 },
                    if sel { DRAFT } else { Color32::WHITE },
                ),
            );
            if sel || view.zoom > 1.2 {
                let text = if p.doing.is_empty() {
                    p.name.clone()
                } else if p.walking {
                    format!("{} · on the way to {}", p.name, p.doing)
                } else {
                    format!("{} · {}", p.name, p.doing)
                };
                let galley =
                    painter.layout_no_wrap(text, FontId::proportional(12.5), Color32::WHITE);
                let pos = c + vec2(10.0, -galley.size().y * 0.5);
                let lr = Rect::from_min_size(pos, galley.size()).expand(2.0);
                if sel || !labels.iter().any(|l| l.intersects(lr)) {
                    painter.rect_filled(lr, 3.0, Color32::from_black_alpha(170));
                    painter.galley(
                        pos,
                        galley,
                        if p.doing.is_empty() {
                            PERSON
                        } else {
                            Color32::WHITE
                        },
                    );
                    labels.push(lr);
                }
            }
        }
        if let Some(id) = &st.person
            && let Some(r) = records::PEOPLE_KINDS
                .iter()
                .find_map(|k| catalog.get(k, id))
        {
            let route = day_route(&r.data);
            let pts: Vec<(Pos2, String)> = route
                .iter()
                .filter_map(|(h, act, place)| {
                    let at = places::position(&st.data(place)?)?;
                    Some((view.to_screen(at[0], at[2]), format!("{} {act}", clock(*h))))
                })
                .collect();
            for w in pts.windows(2) {
                if w[0].0.distance(w[1].0) > 2.0 {
                    arrow(&painter, w[0].0, w[1].0, PERSON, 2.5);
                }
            }
            // One box of hours a stop (stops that share a place share it), moved down off
            // other labels.
            let mut stops: Vec<(Pos2, Vec<String>)> = Vec::new();
            for (p, text) in &pts {
                match stops.iter_mut().find(|(q, _)| q.distance(*p) < 4.0) {
                    Some((_, lines)) => lines.push(text.clone()),
                    None => stops.push((*p, vec![text.clone()])),
                }
            }
            for (p, lines) in stops {
                let g =
                    painter.layout_no_wrap(lines.join("\n"), FontId::proportional(12.0), PERSON);
                let mut lr = Rect::from_min_size(p + vec2(12.0, 8.0), g.size()).expand(3.0);
                for _ in 0..6 {
                    if !labels.iter().any(|l| l.intersects(lr)) {
                        break;
                    }
                    lr = lr.translate(vec2(0.0, 18.0));
                }
                painter.line_segment(
                    [p, lr.left_top()],
                    Stroke::new(1.0, PERSON.gamma_multiply(0.6)),
                );
                painter.rect_filled(lr, 3.0, Color32::from_black_alpha(200));
                painter.galley(lr.min + vec2(3.0, 3.0), g, PERSON);
                labels.push(lr);
            }
        }
    }

    // The chosen quest's stages, numbered in the order they are played.
    if let Some(q) = &st.quest
        && let Some(rec) = catalog.get("quest", q)
    {
        let known: BTreeSet<String> = st.all().into_iter().map(|(id, _)| id).collect();
        let route = places::quest_route(&rec.data, &known);
        let mut pins: Vec<(Pos2, String)> = Vec::new();
        for (stage, ids) in &route {
            if let Some(first) = ids.first()
                && let Some(at) = st.data(first).and_then(|d| places::position(&d))
            {
                pins.push((view.to_screen(at[0], at[2]), stage.clone()));
            }
        }
        for w in pins.windows(2) {
            if w[0].0.distance(w[1].0) > 2.0 {
                arrow(&painter, w[0].0, w[1].0, ROUTE, 3.0);
            }
        }
        let mut stacked: Vec<Pos2> = Vec::new();
        for (i, (p, stage)) in pins.iter().enumerate() {
            let n = stacked.iter().filter(|q| q.distance(*p) < 4.0).count();
            stacked.push(*p);
            let at = *p + vec2(14.0 + n as f32 * 26.0, -14.0);
            painter.circle(at, 10.0, ROUTE, Stroke::new(1.5, Color32::BLACK));
            painter.text(
                at,
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                FontId::proportional(12.0),
                Color32::BLACK,
            );
            if n == 0 {
                let g = painter.layout_no_wrap(stage.clone(), FontId::proportional(12.0), ROUTE);
                let pos = at + vec2(13.0, -g.size().y * 0.5);
                let lr = Rect::from_min_size(pos, g.size()).expand(2.0);
                painter.rect_filled(lr, 3.0, Color32::from_black_alpha(190));
                painter.galley(pos, g, ROUTE);
            }
        }
    }

    // Scale bar and the hint.
    let m = nice_meters(120.0 / view.zoom);
    let len = m as f32 * view.zoom;
    let base = rect.left_bottom() + vec2(16.0, -18.0);
    painter.line_segment(
        [base, base + vec2(len, 0.0)],
        Stroke::new(3.0, Color32::WHITE),
    );
    painter.text(
        base + vec2(len + 8.0, 0.0),
        Align2::LEFT_CENTER,
        format!("{m} m"),
        FontId::proportional(12.5),
        Color32::WHITE,
    );
    let hint = match &st.placing {
        Some(id) => format!("Click where {id} is"),
        None => "Drag a ring to move it, its edge to resize it · double-click for a new place · right-drag or scroll to look round".into(),
    };
    painter.text(
        rect.right_bottom() + vec2(-12.0, -12.0),
        Align2::RIGHT_BOTTOM,
        hint,
        FontId::proportional(12.5),
        if st.placing.is_some() {
            DRAFT
        } else {
            Color32::from_white_alpha(200)
        },
    );
    if let Some(p) = resp.hover_pos() {
        let w = view.to_world(p);
        painter.text(
            rect.right_top() + vec2(-12.0, 10.0),
            Align2::RIGHT_TOP,
            format!(
                "x {:.0}  z {:.0}  ground {:.1} m",
                w[0],
                w[1],
                ground(w[0], w[1])
            ),
            FontId::proportional(12.5),
            Color32::from_white_alpha(220),
        );
    }
    if st.job.is_some() || st.detail_job.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

fn ring(c: Pos2, r: f32) -> Vec<Pos2> {
    let n = ((r * 0.6) as usize).clamp(24, 256);
    (0..=n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect()
}

fn nice_meters(m: f32) -> u32 {
    for s in [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000] {
        if s as f32 >= m * 0.6 {
            return s;
        }
    }
    1000
}

fn person_hit(catalog: &Catalog, st: &PlacesState, view: &View, p: Pos2) -> Option<String> {
    people_now(catalog, st)
        .into_iter()
        .filter_map(|q| {
            let d = view.to_screen(q.at[0], q.at[1]).distance(p);
            (d < 9.0).then_some((q.id, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// A new place at `w`, on the ground, in the region of the nearest place.
pub fn new_place(st: &mut PlacesState, id: &str, w: [f64; 2]) {
    let near = st
        .all()
        .into_iter()
        .filter_map(|(_, d)| {
            let p = places::position(&d)?;
            Some(((p[0] - w[0]).hypot(p[2] - w[1]), d))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, d)| d);
    let region = near
        .as_ref()
        .map(|d| places::text_of(d, "region").to_string())
        .unwrap_or_default();
    let name = id.replace(['_', '.'], " ");
    let mut d = Map::new();
    d.insert("id".into(), json!(id));
    d.insert("name".into(), json!(format!("the {name}")));
    d.insert("kind".into(), json!("place"));
    if !region.is_empty() {
        d.insert("region".into(), json!(region));
    }
    d.insert(
        "at".into(),
        json!([
            places::coord(w[0]),
            places::coord(ground(w[0], w[1])),
            places::coord(w[1])
        ]),
    );
    d.insert("radius".into(), json!(5));
    st.new_ids.insert(id.to_string());
    st.drafts.insert(id.to_string(), d);
    st.selected = Some(id.to_string());
}

fn side_panel(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    st: &mut PlacesState,
    used: &BTreeMap<String, Vec<Use>>,
    acts: &mut Vec<Act>,
) {
    let Some(id) = st.selected.clone() else {
        if st.quest.is_some() && st.person.is_none() {
            quest_panel(ui, catalog, st, acts);
        } else {
            person_panel(ui, catalog, st, acts);
        }
        return;
    };
    let Some(mut d) = st.data(&id) else {
        st.selected = None;
        return;
    };
    let before = d.clone();
    let is_new = st.new_ids.contains(&id);
    ui.label(RichText::new(places::name_of(&d)).size(18.0).strong());
    let file = st
        .places
        .as_ref()
        .and_then(|ps| ps.get(&id).map(|p| ps.files[p.file].rel.clone()))
        .unwrap_or_else(|| "new: saved into the region's places file".into());
    ui.label(
        RichText::new(format!("{id} · {file}"))
            .size(12.0)
            .color(theme::TEXT_DIM),
    );
    ui.add_space(6.0);
    let mut new_id = id.clone();
    egui::Grid::new("place fields")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            if is_new {
                ui.label("Id");
                ui.text_edit_singleline(&mut new_id);
                ui.end_row();
            }
            for f in ["name", "kind", "region"] {
                ui.label(f);
                let mut s = places::text_of(&d, f).to_string();
                if ui.text_edit_singleline(&mut s).changed() {
                    d.insert(f.into(), json!(s));
                }
                ui.end_row();
            }
            ui.label("keywords");
            let mut kw = d
                .get("keywords")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            if ui.text_edit_singleline(&mut kw).changed() {
                let list: Vec<Value> = kw
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| json!(s))
                    .collect();
                if list.is_empty() {
                    d.remove("keywords");
                } else {
                    d.insert("keywords".into(), Value::Array(list));
                }
            }
            ui.end_row();
            ui.label("at");
            match places::position(&d) {
                Some(mut p) => {
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        for (i, axis) in ["x", "y", "z"].iter().enumerate() {
                            ui.label(*axis);
                            changed |= ui
                                .add(egui::DragValue::new(&mut p[i]).speed(0.1).max_decimals(1))
                                .changed();
                        }
                    });
                    if changed {
                        d.insert(
                            "at".into(),
                            json!([
                                places::coord(p[0]),
                                places::coord(p[1]),
                                places::coord(p[2])
                            ]),
                        );
                    }
                    ui.end_row();
                    ui.label("");
                    let g = ground(p[0], p[2]);
                    ui.horizontal(|ui| {
                        let off = p[1] - g;
                        let text = format!("ground here {g:.1} m ({off:+.1})");
                        let warn = off.abs() > 3.0 && !places::indoors(&d);
                        ui.label(RichText::new(text).size(12.5).color(if warn {
                            theme::WARN
                        } else {
                            theme::TEXT_DIM
                        }));
                        if ui
                            .small_button("On the ground")
                            .on_hover_text("Sets y to the ground's height here")
                            .clicked()
                        {
                            d.insert(
                                "at".into(),
                                json!([places::coord(p[0]), places::coord(g), places::coord(p[2])]),
                            );
                        }
                    });
                }
                None => {
                    let mut s = places::text_of(&d, "at").to_string();
                    if ui
                        .text_edit_singleline(&mut s)
                        .on_hover_text("An entity's name: the place is wherever it stands")
                        .changed()
                    {
                        d.insert("at".into(), json!(s));
                    }
                }
            }
            ui.end_row();
            ui.label("radius");
            let mut r = places::radius(&d);
            if ui
                .add(
                    egui::DragValue::new(&mut r)
                        .speed(0.1)
                        .range(0.5..=500.0)
                        .suffix(" m"),
                )
                .changed()
            {
                d.insert("radius".into(), places::coord(r));
            }
            ui.end_row();
            ui.label("height");
            let mut has = d.contains_key("height");
            ui.horizontal(|ui| {
                if ui.checkbox(&mut has, "").changed() {
                    if has {
                        d.insert("height".into(), json!(1.5));
                    } else {
                        d.remove("height");
                    }
                }
                if let Some(mut h) = d.get("height").and_then(Value::as_f64)
                    && ui
                        .add(
                            egui::DragValue::new(&mut h)
                                .speed(0.05)
                                .range(0.1..=50.0)
                                .suffix(" m"),
                        )
                        .on_hover_text("A room's height above its floor")
                        .changed()
                {
                    d.insert("height".into(), places::coord(h));
                }
            });
            ui.end_row();
        });
    if d != before {
        st.set(&id, d.clone());
    }
    if is_new && new_id != id && places::id_like(&new_id) && st.data(&new_id).is_none() {
        st.drafts.remove(&id);
        st.new_ids.remove(&id);
        d.insert("id".into(), json!(new_id));
        st.new_ids.insert(new_id.clone());
        st.drafts.insert(new_id.clone(), d);
        st.selected = Some(new_id);
        return;
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui
            .button(RichText::new("▶ Play here").color(theme::PLAY))
            .on_hover_text(format!(
                "Starts the game at {id} (saves first): rpg --at {id}"
            ))
            .clicked()
        {
            acts.push(Act::PlayAt(id.clone(), None));
        }
        if let Some(q) = &st.quest {
            let known: BTreeSet<String> = st.all().into_iter().map(|(i, _)| i).collect();
            let stage = catalog
                .get("quest", q)
                .map(|r| places::quest_route(&r.data, &known))
                .and_then(|route| route.into_iter().find(|(_, ids)| ids.contains(&id)))
                .map(|(s, _)| s);
            if let Some(stage) = stage
                && ui
                    .button(format!("▶ at {stage} of {q}"))
                    .on_hover_text("Starts the quest at that stage, here")
                    .clicked()
            {
                acts.push(Act::PlayAt(id.clone(), Some((q.clone(), stage))));
            }
        }
    });
    ui.add_space(10.0);
    let users = used.get(&id).cloned().unwrap_or_default();
    ui.label(
        RichText::new(format!("USED BY  {}", users.len()))
            .size(12.0)
            .color(theme::TEXT_DIM),
    );
    if users.is_empty() {
        ui.label(RichText::new("No quest or person names it.").color(theme::TEXT_DIM));
    }
    for u in &users {
        ui.horizontal_wrapped(|ui| {
            let label = catalog
                .get(&u.kind, &u.id)
                .map_or_else(|| u.id.clone(), |r| r.label());
            let icon = crate::records_ui::kind_icon(&u.kind);
            if ui.link(format!("{icon} {label}")).clicked() {
                if u.kind == "quest" {
                    st.quest = Some(u.id.clone());
                } else {
                    st.person = Some(u.id.clone());
                }
                acts.push(Act::Select(u.kind.clone(), u.id.clone()));
            }
            ui.label(RichText::new(&u.what).size(12.0).color(theme::TEXT_DIM));
        });
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if st.drafts.contains_key(&id) && !is_new && ui.button("↺ Revert this place").clicked() {
            st.drafts.remove(&id);
        }
        let label = if users.is_empty() {
            "✖ Remove place"
        } else {
            "✖ Remove (still used)"
        };
        if ui.button(label).clicked() {
            if is_new {
                st.new_ids.remove(&id);
                st.drafts.remove(&id);
            } else {
                st.drafts.remove(&id);
                st.removed.insert(id.clone());
            }
            st.selected = None;
        }
    });
    if !st.removed.is_empty() {
        ui.label(
            RichText::new(format!(
                "Removed on Save: {}",
                st.removed.iter().cloned().collect::<Vec<_>>().join(", ")
            ))
            .size(12.0)
            .color(CONFLICT),
        );
    }
}

/// Who a quest's stage puts in the world (its `do` list's spawns), with how many.
fn stage_spawns(quest: &Map<String, Value>, stage: &str) -> Vec<String> {
    quest
        .get("stages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s.get("id").and_then(Value::as_str) == Some(stage))
        .flat_map(|s| {
            s.get("do")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|d| {
            let who = d.get("spawn")?.as_str()?.to_string();
            let n = d.get("count").and_then(Value::as_u64).unwrap_or(1);
            Some(if n > 1 { format!("{who} ×{n}") } else { who })
        })
        .collect()
}

/// The chosen quest's stages in play order, each with its place and a way to start there.
fn quest_panel(ui: &mut egui::Ui, catalog: &Catalog, st: &mut PlacesState, acts: &mut Vec<Act>) {
    let Some(q) = st.quest.clone() else {
        return;
    };
    let Some(rec) = catalog.get("quest", &q) else {
        st.quest = None;
        return;
    };
    ui.label(RichText::new(rec.label()).size(18.0).strong().color(ROUTE));
    ui.label(
        RichText::new(format!(
            "quest.{q} · its stages in the order they are played"
        ))
        .size(12.0)
        .color(theme::TEXT_DIM),
    );
    ui.add_space(6.0);
    let known: BTreeSet<String> = st.all().into_iter().map(|(i, _)| i).collect();
    let route = places::quest_route(&rec.data, &known);
    let mut n = 0;
    // Number, stage (its place and who it brings in under it), play button.
    let wide = (ui.available_width() - 70.0).max(160.0);
    egui::Grid::new(("quest stages", &q))
        .striped(true)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            for (stage, ids) in &route {
                match ids.first() {
                    Some(place) => {
                        n += 1;
                        ui.label(RichText::new(n.to_string()).strong().color(ROUTE));
                        ui.vertical(|ui| {
                            ui.set_min_width(wide);
                            ui.set_max_width(wide);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(stage).strong());
                                ui.label(theme::dim("at"));
                                if ui.link(place).clicked() {
                                    st.selected = Some(place.clone());
                                }
                            });
                            let who = stage_spawns(&rec.data, stage);
                            if !who.is_empty() {
                                ui.label(
                                    RichText::new(format!("brings in {}", who.join(", ")))
                                        .size(12.0)
                                        .color(PERSON),
                                );
                            }
                        });
                        if ui
                            .small_button("▶")
                            .on_hover_text(format!("rpg --at {place} --quest {q} --stage {stage}"))
                            .clicked()
                        {
                            acts.push(Act::PlayAt(place.clone(), Some((q.clone(), stage.clone()))));
                        }
                    }
                    None => {
                        ui.label("");
                        ui.horizontal(|ui| {
                            ui.set_min_width(wide);
                            ui.label(theme::dim(stage));
                            ui.label(theme::dim("· no place of its own"));
                        });
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
}

fn person_panel(ui: &mut egui::Ui, catalog: &Catalog, st: &mut PlacesState, acts: &mut Vec<Act>) {
    let Some(id) = st.person.clone() else {
        if let Some(h) = st.hour {
            ui.label(
                RichText::new(format!("The Valley at {}", clock(f64::from(h))))
                    .size(18.0)
                    .strong(),
            );
            ui.label(theme::dim(
                "Who is where, by their days (people only the quests bring in are left out)",
            ));
            ui.add_space(6.0);
            let mut by_place: BTreeMap<String, Vec<Placed>> = BTreeMap::new();
            for p in people_now(catalog, st) {
                by_place.entry(p.place.clone()).or_default().push(p);
            }
            for (place, list) in by_place {
                let name = st
                    .data(&place)
                    .map_or_else(|| place.clone(), |d| places::name_of(&d));
                if ui.link(RichText::new(name).strong()).clicked() {
                    st.selected = Some(place.clone());
                }
                for p in list {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        let base = p.doing.split(' ').next().unwrap_or("").to_string();
                        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
                        ui.painter().circle_filled(
                            dot.center(),
                            4.5,
                            crate::people_ui::activity_color(&base),
                        );
                        if ui.link(&p.name).clicked() {
                            st.person = Some(p.id.clone());
                        }
                        if p.walking {
                            ui.label(theme::dim(format!("on the way, to {}", p.doing)));
                        } else {
                            ui.label(theme::dim(&p.doing));
                        }
                    });
                }
                ui.add_space(4.0);
            }
            return;
        }
        ui.label(
            RichText::new("Pick a place or a person")
                .size(16.0)
                .strong(),
        );
        ui.label(
            RichText::new(
                "Rings are places from the places files, sized by their radius and coloured by \
                 kind; a dashed ring is a place no quest or person uses. Teal dots are people \
                 where their records put them: click one to see their day.",
            )
            .color(theme::TEXT_DIM),
        );
        return;
    };
    let Some(r) = records::PEOPLE_KINDS
        .iter()
        .find_map(|k| catalog.get(k, &id))
    else {
        st.person = None;
        return;
    };
    ui.label(RichText::new(r.label()).size(18.0).strong().color(PERSON));
    let role = r.data.get("role").and_then(Value::as_str).unwrap_or("");
    ui.label(
        RichText::new(format!("{role} · {}", r.reference()))
            .size(12.0)
            .color(theme::TEXT_DIM),
    );
    ui.add_space(6.0);
    for f in crate::people_ui::PLACE_FIELDS {
        if let Some(s) = r.data.get(f).and_then(Value::as_str) {
            let known = st.data(s).is_some();
            ui.horizontal(|ui| {
                ui.label(RichText::new(f).color(theme::TEXT_DIM));
                let t = RichText::new(s);
                if ui.link(if known { t } else { t.color(CONFLICT) }).clicked() && known {
                    st.selected = Some(s.to_string());
                }
                if !known {
                    ui.label(RichText::new("not a place").size(12.0).color(CONFLICT));
                }
            });
        }
    }
    ui.add_space(6.0);
    ui.label(RichText::new("THEIR DAY").size(12.0).color(theme::TEXT_DIM));
    let route = day_route(&r.data);
    if route.is_empty() {
        ui.label(
            RichText::new("No day of their own: the quests bring them in.").color(theme::TEXT_DIM),
        );
    }
    for (h, act, place) in route {
        let known = st.data(&place).is_some();
        ui.horizontal(|ui| {
            ui.label(RichText::new(clock(h)).monospace());
            ui.label(&act);
            let t = RichText::new(&place);
            ui.label(if known {
                t.color(PERSON)
            } else {
                t.color(CONFLICT)
            });
        });
    }
    ui.add_space(8.0);
    if ui.button("📄 Open their record").clicked() {
        acts.push(Act::Select(r.kind.clone(), r.id.clone()));
    }
}

// ------------------------------------------------------------------------- saving

/// Writes the drafts and removals into the places files: changed places on their own
/// lines, removals, then new places into the file of their region (or the first file).
pub fn save(st: &mut PlacesState) -> Result<usize, String> {
    let ps = st.places.clone().ok_or("no places read")?;
    let mut texts: BTreeMap<usize, String> = BTreeMap::new();
    let text_of = |texts: &mut BTreeMap<usize, String>, f: usize| -> Result<String, String> {
        if let Some(t) = texts.get(&f) {
            return Ok(t.clone());
        }
        std::fs::read_to_string(&ps.files[f].path).map_err(|e| format!("{}: {e}", ps.files[f].rel))
    };
    let mut n = 0;
    // Same-line changes first: line numbers stay put.
    for (id, d) in &st.drafts {
        if st.new_ids.contains(id) {
            continue;
        }
        let p = ps.get(id).ok_or(format!("{id}: no longer in its file"))?;
        let line = p.line.ok_or(format!(
            "{id} spans several lines in {}: edit it there",
            ps.files[p.file].rel
        ))?;
        let t = text_of(&mut texts, p.file)?;
        texts.insert(p.file, places::replace_line(&t, line, d)?);
        n += 1;
    }
    // Removals from the bottom up.
    let mut gone: Vec<(usize, usize)> = st
        .removed
        .iter()
        .filter_map(|id| ps.get(id))
        .filter_map(|p| Some((p.file, p.line?)))
        .collect();
    gone.sort_by_key(|g| std::cmp::Reverse(g.1));
    for (f, line) in gone {
        let t = text_of(&mut texts, f)?;
        texts.insert(f, places::remove_line(&t, line)?);
        n += 1;
    }
    for id in &st.new_ids {
        let Some(d) = st.drafts.get(id) else {
            continue;
        };
        let region = places::text_of(d, "region");
        let mut count: BTreeMap<usize, usize> = BTreeMap::new();
        for p in &ps.places {
            if places::text_of(&p.data, "region") == region {
                *count.entry(p.file).or_default() += 1;
            }
        }
        let f = count
            .into_iter()
            .max_by_key(|(_, c)| *c)
            .map(|(f, _)| f)
            .or((!ps.files.is_empty()).then_some(0))
            .ok_or("no places file to add it to")?;
        let t = text_of(&mut texts, f)?;
        texts.insert(f, places::insert_place(&t, d)?);
        n += 1;
    }
    for (f, t) in texts {
        std::fs::write(&ps.files[f].path, t).map_err(|e| format!("{}: {e}", ps.files[f].rel))?;
    }
    st.drafts.clear();
    st.new_ids.clear();
    st.removed.clear();
    // Read the files again at the next frame.
    st.read_at = u64::MAX;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_goes_through_its_places_in_hour_order() {
        let d = json!({"home": "tavern.rooms", "work": "tavern.common", "at": "tavern",
        "day": {"blocks": [
            {"from": 7, "to": 23.5, "room": "tavern.common", "activity": "work"},
            {"from": 23.5, "to": 6, "activity": "sleep"},
            {"from": 6, "to": 7, "room": "tavern.kitchen", "activity": "eat"}
        ]}});
        let r = day_route(d.as_object().unwrap());
        let places: Vec<&str> = r.iter().map(|x| x.2.as_str()).collect();
        assert_eq!(places, ["tavern.kitchen", "tavern.common", "tavern.rooms"]);
        assert_eq!(clock(23.5), "23:30");
        assert_eq!(nice_meters(80.0), 50);
    }

    #[test]
    fn the_valley_ground_is_under_the_farm() {
        // The farm stands on open ground near 0 m; the mill's yard about 20 m up.
        assert!(ground(125.0, -35.0).abs() < 4.0, "{}", ground(125.0, -35.0));
        assert!(
            (ground(215.8, -342.7) - 20.0).abs() < 6.0,
            "{}",
            ground(215.8, -342.7)
        );
        let (rgb, size, _) = paint([0.0, 0.0, 20.0, 10.0], 1.0);
        assert_eq!(size, [20, 10]);
        assert_eq!(rgb.len(), 20 * 10 * 3);
    }
}
