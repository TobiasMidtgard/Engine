//! A road on the World map ([`crate::continent_ui`]): picked by clicking its line, its points
//! dragged (Ctrl+click on it adds one, right-click removes one), and "Lay along the ground"
//! ([`crate::road_lay`]): a new line between its ends and the places it passes, as gentle as
//! the land allows under a chosen grade, shown beside the old one with both height profiles
//! before it is used. Using it is an ordinary unsaved edit: Save writes the road's points.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, pos2, vec2};
use engine_continent::spec::ContinentSpec;
use engine_continent::{Continent, Water};
use image::GrayImage;

use crate::continent::Source;
use crate::continent_ui::{Sel, WorldState};
use crate::journey::{self, CART_STEEP, Sample, Stats};
use crate::records_ui::{CONFLICT, DRAFT};
use crate::road_lay::{self, Limits};
use crate::theme;

/// The proposed line's colour on the map and in the profile.
pub const NEW: Color32 = Color32::from_rgb(0x4c, 0xe0, 0xc8);
const OLD: Color32 = Color32::from_rgb(0xc8, 0xc8, 0xc8);

/// A line measured as the game lays it (its cuttings and embankments in), or over the bare
/// ground.
#[derive(Debug, Clone, Default)]
pub struct Measure {
    pub samples: Vec<Sample>,
    pub stats: Stats,
    pub bridges: usize,
    pub points: usize,
}

impl Measure {
    /// Road `i` of a baked continent along the line the game lays (its points smoothed and
    /// kept off the rivers' banks) and its surface's height there.
    pub fn of_road(c: &Continent, i: usize) -> Self {
        let Some(line) = c.roads.get(i) else {
            return Self::default();
        };
        let mut samples = Vec::new();
        let mut at = 0.0;
        let mut last_kept = 0.0;
        for (k, p) in line.points.iter().enumerate() {
            if k > 0 {
                at += (*p - line.points[k - 1]).length();
            }
            // About every 100 m (the points are ~25 m apart), and the end.
            if k == 0 || at - last_kept >= 99.0 || k + 1 == line.points.len() {
                last_kept = at;
                let f = c.fields(p.x, p.y);
                samples.push(Sample {
                    at_m: at,
                    px: c.to_map(*p).to_array(),
                    height_m: line.profile[k],
                    road: true,
                    wet: f.water != Water::Land && line.widths[k] > 0.0,
                });
            }
        }
        let stats = journey::stats(&samples);
        let spec_points = c.spec.roads.get(i).map_or(0, |r| r.points.len());
        Self {
            bridges: road_lay::river_crossings(
                c,
                &samples.iter().map(|s| s.px).collect::<Vec<_>>(),
            ),
            samples,
            stats,
            points: spec_points,
        }
    }
}

/// A new line for road `road`, with it and the old one measured.
#[derive(Debug, Clone)]
pub struct Proposal {
    pub road: usize,
    pub max_grade: f64,
    pub points: Vec<[f64; 2]>,
    pub old: Measure,
    pub new: Measure,
    pub secs: f64,
}

type Laid = Result<Proposal, String>;

pub struct RoadTools {
    /// The grade "Lay along the ground" keeps under.
    pub max_grade: f64,
    job: Option<(usize, Instant, JoinHandle<Laid>)>,
    pub proposal: Option<Proposal>,
    pub error: Option<String>,
    /// The selected road as the game lays it (bake key, road, its points' key).
    laid: Option<((u64, usize, u64), Measure)>,
    /// A road just built, laid along the ground once the bake has it.
    pub pending: Option<usize>,
    /// The place "Build a road to" has picked.
    pub build_to: Option<usize>,
}

impl Default for RoadTools {
    fn default() -> Self {
        Self {
            max_grade: 0.10,
            job: None,
            proposal: None,
            error: None,
            laid: None,
            pending: None,
            build_to: None,
        }
    }
}

impl RoadTools {
    /// Starts laying road `i` of `spec` (keeping the points in `keep`) on a thread, then bakes
    /// the continent again with the new line in to measure it as the game would lay it.
    pub fn start(
        &mut self,
        c: Arc<Continent>,
        (spec, water, dry): (ContinentSpec, GrayImage, GrayImage),
        i: usize,
        keep: Vec<usize>,
    ) {
        let lim = Limits {
            max_grade: self.max_grade,
            ..Limits::default()
        };
        self.proposal = None;
        self.error = None;
        let started = Instant::now();
        self.job = Some((
            i,
            started,
            std::thread::spawn(move || {
                let m_per_px = spec.m_per_px;
                let points = spec.roads.get(i).ok_or("no such road")?.points.clone();
                let new = road_lay::lay(&c, &points, &keep, &lim, m_per_px)?;
                let mut with_new = spec;
                with_new.roads[i].points = new.clone();
                let c2 = Continent::bake(with_new, &water, &dry)?;
                Ok(Proposal {
                    road: i,
                    max_grade: lim.max_grade,
                    old: Measure::of_road(&c, i),
                    new: Measure::of_road(&c2, i),
                    points: new,
                    secs: started.elapsed().as_secs_f64(),
                })
            }),
        ));
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Takes a finished job's result.
    pub fn poll(&mut self) {
        if self.job.as_ref().is_some_and(|j| j.2.is_finished())
            && let Some((_, _, j)) = self.job.take()
        {
            match j
                .join()
                .unwrap_or_else(|_| Err("laying the road panicked".into()))
            {
                Ok(p) => self.proposal = Some(p),
                Err(e) => self.error = Some(e),
            }
        }
    }

    /// Waits for a running job (for scripted shots).
    pub fn wait(&mut self) {
        if let Some((_, _, j)) = self.job.take() {
            match j
                .join()
                .unwrap_or_else(|_| Err("laying the road panicked".into()))
            {
                Ok(p) => self.proposal = Some(p),
                Err(e) => self.error = Some(e),
            }
        }
    }
}

/// The points of road `i` that sit on a place (they stay where they are).
pub fn kept_points(st: &WorldState, i: usize) -> Vec<usize> {
    let pts = &st.roads[i].points;
    (1..pts.len().saturating_sub(1))
        .filter(|&k| {
            st.places
                .iter()
                .any(|p| (p.at[0] - pts[k][0]).hypot(p.at[1] - pts[k][1]) < 0.05)
        })
        .collect()
}

/// Starts laying road `i` with the last bake (true if it could start).
pub fn lay(src: &Source, st: &mut WorldState, i: usize) -> bool {
    let (Some((_, c)), Some(spec), Some((water, dry))) =
        (st.baked.clone(), st.edited(), src.masks())
    else {
        return false;
    };
    let keep = kept_points(st, i);
    st.road_tools.start(c, (spec, water, dry), i, keep);
    true
}

/// Puts the proposal's points into the road (an unsaved edit).
pub fn use_proposal(st: &mut WorldState) {
    if let Some(p) = st.road_tools.proposal.take()
        && let Some(r) = st.roads.get_mut(p.road)
    {
        r.points = p.points;
        st.status = Some((format!("{} laid along the ground (unsaved)", r.name), false));
    }
}

fn km(m: f64) -> String {
    format!("{:.1} km", m / 1000.0)
}

fn hours(h: f64) -> String {
    let m = (h * 60.0).round() as i64;
    format!("{}h {:02}m", m / 60, m % 60)
}

pub fn grade_color(g: f64) -> Color32 {
    if g.abs() > CART_STEEP {
        CONFLICT
    } else if g.abs() > 0.06 {
        theme::WARN
    } else {
        NEW
    }
}

/// The selected road's line, its point handles and a proposal for it, on the map.
pub fn draw(
    painter: &egui::Painter,
    to_screen: impl Fn([f64; 2]) -> Pos2,
    st: &WorldState,
    selected: Option<usize>,
) {
    let Some(i) = selected else {
        return;
    };
    let Some(r) = st.roads.get(i) else {
        return;
    };
    let pts: Vec<Pos2> = r.points.iter().map(|p| to_screen(*p)).collect();
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(6.0, Color32::from_white_alpha(70)),
    ));
    if let Some(p) = &st.road_tools.proposal
        && p.road == i
    {
        let new: Vec<Pos2> = p.points.iter().map(|q| to_screen(*q)).collect();
        painter.add(Shape::line(
            new.clone(),
            Stroke::new(5.0, Color32::from_black_alpha(180)),
        ));
        // Coloured by its grade as the game lays it, as in the profile.
        let s = &p.new.samples;
        let g = journey::grades(s, 200.0);
        for k in 1..s.len() {
            painter.line_segment(
                [to_screen(s[k - 1].px), to_screen(s[k].px)],
                Stroke::new(3.0, grade_color(g[k - 1])),
            );
        }
    }
    for (k, p) in pts.iter().enumerate() {
        let end = k == 0 || k + 1 == pts.len();
        let rect = Rect::from_center_size(*p, vec2(7.0, 7.0));
        painter.rect_filled(rect, 1.0, if end { theme::ACCENT } else { Color32::WHITE });
        painter.rect_stroke(
            rect,
            1.0,
            Stroke::new(1.0, Color32::BLACK),
            egui::StrokeKind::Outside,
        );
    }
}

/// Heights along the old line (grey) and the new one (coloured by grade), on one km axis.
fn profile(ui: &mut egui::Ui, p: &Proposal) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 200.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(0x16, 0x18, 0x1c));
    let plot = Rect::from_min_max(rect.min + vec2(50.0, 24.0), rect.max - vec2(10.0, 22.0));
    let len = p.old.stats.length_m.max(p.new.stats.length_m).max(1.0);
    let lo = p.old.stats.low_m.min(p.new.stats.low_m);
    let hi = p.old.stats.high_m.max(p.new.stats.high_m).max(lo + 100.0);
    let pad = (hi - lo) * 0.08;
    let (lo, hi) = (lo - pad, hi + pad);
    let x = |m: f64| plot.left() + (m / len) as f32 * plot.width();
    let y = |h: f64| plot.bottom() - ((h - lo) / (hi - lo)) as f32 * plot.height();
    for k in 0..=3 {
        let h = lo + (hi - lo) * f64::from(k) / 3.0;
        painter.line_segment(
            [pos2(plot.left(), y(h)), pos2(plot.right(), y(h))],
            Stroke::new(1.0, Color32::from_white_alpha(18)),
        );
        painter.text(
            pos2(plot.left() - 6.0, y(h)),
            Align2::RIGHT_CENTER,
            format!("{h:.0} m"),
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
    }
    let step = if len > 30_000.0 { 10_000.0 } else { 5_000.0 };
    let mut m = 0.0;
    while m <= len {
        painter.text(
            pos2(x(m), plot.bottom() + 4.0),
            Align2::CENTER_TOP,
            format!("{:.0}", m / 1000.0),
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
        m += step;
    }
    painter.text(
        pos2(plot.right(), plot.bottom() + 4.0),
        Align2::RIGHT_TOP,
        "km",
        FontId::proportional(11.0),
        theme::TEXT_DIM,
    );
    let old: Vec<Pos2> = p
        .old
        .samples
        .iter()
        .map(|s| pos2(x(s.at_m), y(s.height_m)))
        .collect();
    painter.add(Shape::line(old, Stroke::new(1.6, OLD)));
    let s = &p.new.samples;
    let g = journey::grades(s, 200.0);
    for k in 1..s.len() {
        painter.line_segment(
            [
                pos2(x(s[k - 1].at_m), y(s[k - 1].height_m)),
                pos2(x(s[k].at_m), y(s[k].height_m)),
            ],
            Stroke::new(2.4, grade_color(g[k - 1])),
        );
    }
    painter.text(
        plot.left_top() + vec2(4.0, -18.0),
        Align2::LEFT_TOP,
        "Height as the game lays the road: grey the old line, coloured the new one by grade",
        FontId::proportional(11.5),
        theme::TEXT,
    );
}

fn compare(ui: &mut egui::Ui, p: &Proposal) {
    let (o, n) = (&p.old, &p.new);
    let row = |ui: &mut egui::Ui, name: &str, a: String, b: String, better: Option<bool>| {
        ui.label(theme::dim(name));
        ui.label(a);
        let color = match better {
            Some(true) => NEW,
            Some(false) => CONFLICT,
            None => theme::TEXT,
        };
        ui.label(RichText::new(b).color(color).strong());
        ui.end_row();
    };
    egui::Grid::new("road compare")
        .num_columns(3)
        .spacing([18.0, 3.0])
        .show(ui, |ui| {
            ui.label("");
            ui.label(RichText::new("Old line").color(OLD));
            ui.label(RichText::new("New line").color(NEW));
            ui.end_row();
            let (a, b) = (o.stats, n.stats);
            row(ui, "Length", km(a.length_m), km(b.length_m), None);
            row(
                ui,
                "Climb, total",
                format!("{:.0} m", a.up_m),
                format!("{:.0} m", b.up_m),
                Some(b.up_m <= a.up_m),
            );
            row(
                ui,
                "Steepest (200 m)",
                format!("{:.0} %", a.steepest.abs() * 100.0),
                format!("{:.0} %", b.steepest.abs() * 100.0),
                Some(b.steepest.abs() <= a.steepest.abs()),
            );
            row(
                ui,
                "Too steep for a cart",
                km(a.cart_steep_m),
                km(b.cart_steep_m),
                Some(b.cart_steep_m <= a.cart_steep_m),
            );
            row(
                ui,
                "On foot",
                hours(a.foot_h),
                hours(b.foot_h),
                Some(b.foot_h <= a.foot_h),
            );
            row(
                ui,
                "Loaded cart",
                hours(a.cart_h),
                hours(b.cart_h),
                Some(b.cart_h <= a.cart_h),
            );
            row(
                ui,
                "Bridges",
                o.bridges.to_string(),
                n.bridges.to_string(),
                None,
            );
            row(
                ui,
                "Points",
                o.points.to_string(),
                n.points.to_string(),
                None,
            );
        });
}

/// The side panel for road `i`.
pub fn panel(ui: &mut egui::Ui, src: &Source, st: &mut WorldState, i: usize) {
    st.road_tools.poll();
    if st.road_tools.busy() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
    if ui.link("‹ All regions").clicked() {
        st.selected = None;
        return;
    }
    // A road just built: laid along the ground as soon as the bake has it.
    if st.road_tools.pending == Some(i) && !st.road_tools.busy() {
        let baked_it = st.baked.as_ref().is_some_and(|(_, c)| {
            c.spec.roads.get(i).map(|l| &l.points) == Some(&st.roads[i].points)
        });
        if baked_it && lay(src, st, i) {
            st.road_tools.pending = None;
        }
    }
    let r = &st.roads[i];
    let file = src.spec.roads.iter().find(|f| f.id == r.id);
    let edited = file.is_none_or(|f| f.points != r.points);
    ui.horizontal(|ui| {
        ui.label(RichText::new(&r.name).size(18.0).strong());
        ui.label(theme::dim(format!("{} · {}", r.kind, r.id)));
        if edited {
            ui.label(RichText::new("⏺ edited").color(DRAFT));
        }
    });
    let len_px: f64 = r
        .points
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum();
    ui.label(theme::dim(format!(
        "{} points, {} along them. Drag a point to move it, Ctrl+click on the road to add \
         one, right-click a point to take it out.",
        r.points.len(),
        km(len_px * src.spec.m_per_px)
    )));
    if edited
        && let Some(f) = file
        && ui
            .small_button("Put its points back")
            .on_hover_text("As continent.json has them")
            .clicked()
    {
        let pts = f.points.clone();
        st.roads[i].points = pts;
    }

    crate::build_ui::road_tools(ui, src, st, i);
    if i >= st.roads.len() {
        return;
    }

    // As the game lays it (cuttings and embankments in), from the last bake.
    let points_key = crate::continent_ui::key_of(&st.roads[i].points);
    if let Some((bk, c)) = st.baked.clone() {
        let key = (bk, i, points_key);
        if st.road_tools.laid.as_ref().is_none_or(|l| l.0 != key) {
            // Only once the bake has these points in it.
            let baked_pts = c.spec.roads.get(i).map(|l| &l.points);
            if baked_pts == Some(&st.roads[i].points) {
                st.road_tools.laid = Some((key, Measure::of_road(&c, i)));
            }
        }
    }
    ui.add_space(6.0);
    match st
        .road_tools
        .laid
        .as_ref()
        .filter(|l| l.0.1 == i && l.0.2 == points_key)
    {
        Some((_, m)) => {
            let s = m.stats;
            ui.label(RichText::new("As the game lays it").strong());
            ui.label(format!(
                "{} · climbs {:.0} m · highest {:.0} m · steepest {:.0} % at km {:.1}",
                km(s.length_m),
                s.up_m,
                s.high_m,
                s.steepest.abs() * 100.0,
                s.steepest_at_m / 1000.0
            ));
            let steep = RichText::new(format!(
                "{} too steep for a loaded cart (over 12 %) · on foot {} · by cart {}",
                km(s.cart_steep_m),
                hours(s.foot_h),
                hours(s.cart_h)
            ));
            ui.label(if s.cart_steep_m > 500.0 {
                steep.color(theme::WARN)
            } else {
                steep
            });
        }
        None => {
            ui.label(theme::dim("Baking the continent to measure it…"));
        }
    }

    ui.add_space(10.0);
    ui.label(RichText::new("Lay along the ground").size(15.0).strong());
    ui.label(theme::dim(
        "Finds the cheapest way between its ends and the places it passes, where steeper \
         ground costs more than its length and the sea and lakes can't be crossed: \
         switchbacks where the land is steep, the old line kept where it was already easy.",
    ));
    ui.horizontal(|ui| {
        let mut pct = st.road_tools.max_grade * 100.0;
        ui.label("Keep under");
        if ui
            .add(
                egui::Slider::new(&mut pct, 5.0..=20.0)
                    .suffix(" %")
                    .integer(),
            )
            .on_hover_text("Loaded carts manage about 12 %; 8 to 10 % is an easy mountain road")
            .changed()
        {
            st.road_tools.max_grade = pct.round() / 100.0;
        }
        let ready = st.baked.is_some() && !st.road_tools.busy();
        if ui
            .add_enabled(ready, egui::Button::new("🔍 Find a gentler line"))
            .clicked()
        {
            lay(src, st, i);
        }
    });
    if let Some((_, t, _)) = &st.road_tools.job {
        ui.label(theme::dim(format!(
            "Searching the ground… {:.0} s",
            t.elapsed().as_secs_f64()
        )));
    }
    if let Some(e) = &st.road_tools.error {
        ui.label(RichText::new(format!("⚠ {e}")).color(CONFLICT));
    }
    let Some(p) = st.road_tools.proposal.clone().filter(|p| p.road == i) else {
        return;
    };
    ui.add_space(4.0);
    ui.label(theme::dim(format!(
        "Under {:.0} % where the land allows ({:.1} s, the continent baked again with it). Both \
         lines measured as the game lays them, cuttings and embankments in.",
        p.max_grade * 100.0,
        p.secs
    )));
    let (o, n) = (p.old.stats, p.new.stats);
    let worse = n.cart_steep_m > o.cart_steep_m + 50.0
        || (n.cart_steep_m >= o.cart_steep_m - 50.0 && n.steepest.abs() > o.steepest.abs());
    if worse {
        ui.label(
            RichText::new(
                "The old line is already gentler than this: it keeps to ground the search \
                 can't see (a river's valley floor, say). Keep it, or try a higher limit.",
            )
            .color(theme::WARN),
        );
    }
    compare(ui, &p);
    ui.add_space(4.0);
    profile(ui, &p);
    ui.horizontal(|ui| {
        if ui
            .button(RichText::new("✔ Use the new line").color(NEW))
            .on_hover_text("Replaces the road's points (unsaved until you Save)")
            .clicked()
        {
            use_proposal(st);
        }
        if ui.button("Drop it").clicked() {
            st.road_tools.proposal = None;
        }
    });
}

/// The road whose line passes within `tol` points of `p` on screen, nearest first.
pub fn road_at(
    st: &WorldState,
    to_screen: impl Fn([f64; 2]) -> Pos2,
    p: Pos2,
    tol: f32,
) -> Option<(usize, usize)> {
    let mut best: Option<(f32, usize, usize)> = None;
    for (i, r) in st.roads.iter().enumerate() {
        for (k, w) in r.points.windows(2).enumerate() {
            let (a, b) = (to_screen(w[0]), to_screen(w[1]));
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
            let d = (a + ab * t).distance(p);
            if d < tol && best.is_none_or(|b| d < b.0) {
                best = Some((d, i, k));
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

/// Whether the selection is road `i`.
pub fn selected(st: &WorldState) -> Option<usize> {
    match st.selected {
        Some(Sel::Road(i)) if i < st.roads.len() => Some(i),
        _ => None,
    }
}
