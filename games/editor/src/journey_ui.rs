//! The World map's journeys ([`crate::journey`]): pick two places, see the way over the roads
//! drawn on the map, its height profile from the game's own bake, the hours it takes on foot,
//! by cart and on horseback, the day legs between places to sleep, the places on and off the
//! road and the regions crossed.

use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, pos2, vec2};
use glam::DVec2;

use crate::continent::Source;
use crate::continent_ui::{WorldState, key_of, level_color, levels_text, place_color, shadow_text};
use crate::journey::{
    self, CART_STEEP, DAY_CART_KM, DAY_FOOT_KM, Graph, Near, Route, Sample, Stats,
};
use crate::records_ui::CONFLICT;
use crate::theme;

const ROUTE: Color32 = Color32::from_rgb(0x5c, 0xe0, 0xf0);

/// A journey worked out: the route, heights along it and what it takes.
pub struct Trip {
    key: u64,
    pub route: Route,
    pub samples: Vec<Sample>,
    pub grades: Vec<f64>,
    pub stats: Stats,
    pub on: Vec<Near>,
    pub near: Vec<Near>,
    pub crossed: Vec<(usize, f64)>,
    /// Heights come from a bake older than the edits.
    pub stale: bool,
}

/// One day's leg between places to sleep (or the ends).
pub struct Leg {
    pub from: String,
    pub to: String,
    pub km: f64,
    pub stats: Stats,
}

/// Work the journey out again when it, the edits or the bake changed.
pub fn update(src: &Source, st: &mut WorldState, edit_key: u64) {
    let Some((from, to)) = st.journey else {
        st.trip = None;
        return;
    };
    let Some((baked_key, c)) = st.baked.clone() else {
        return;
    };
    let key = key_of(&(edit_key, from, to, baked_key));
    if st.trip.as_ref().is_some_and(|t| t.key == key) {
        return;
    }
    let Some(spec) = st.edited() else {
        return;
    };
    let g = Graph::build(&spec);
    let Some(route) = journey::route(&spec, &g, from, to) else {
        st.trip = None;
        return;
    };
    let samples = journey::samples(&route, spec.m_per_px, 100.0, |px| {
        let p = c.to_world(DVec2::from_array(px));
        let wet = c.fields(p.x, p.y).water != engine_continent::Water::Land;
        (c.height(p.x, p.y), wet)
    });
    let grades = journey::grades(&samples, 200.0);
    let stats = journey::stats(&samples);
    let (on, near) = journey::places_by(&spec, &samples, 300.0, 3000.0);
    let crossed = journey::regions_crossed(src, &st.regions, &samples);
    st.trip = Some(Trip {
        key,
        route,
        samples,
        grades,
        stats,
        on,
        near,
        crossed,
        stale: baked_key != edit_key,
    });
}

/// The trip's day legs: from the start to each place to sleep on the way, to the end.
pub fn legs(st: &WorldState, t: &Trip) -> Vec<Leg> {
    let name = |i: usize| st.places.get(i).map_or(String::new(), |p| p.name.clone());
    let mut stops: Vec<(String, f64)> = vec![(name(t.route.from), 0.0)];
    for n in &t.on {
        if n.place != t.route.from
            && n.place != t.route.to
            && st
                .places
                .get(n.place)
                .is_some_and(|p| journey::overnight(&p.kind))
        {
            stops.push((name(n.place), n.at_m));
        }
    }
    stops.push((name(t.route.to), t.stats.length_m));
    stops
        .windows(2)
        .map(|w| {
            let part: Vec<Sample> = t
                .samples
                .iter()
                .filter(|s| s.at_m >= w[0].1 - 1e-6 && s.at_m <= w[1].1 + 1e-6)
                .copied()
                .collect();
            Leg {
                from: w[0].0.clone(),
                to: w[1].0.clone(),
                km: (w[1].1 - w[0].1) / 1000.0,
                stats: journey::stats(&part),
            }
        })
        .collect()
}

fn hours(h: f64) -> String {
    let m = (h * 60.0).round() as i64;
    format!("{}h {:02}m", m / 60, m % 60)
}

fn grade_color(g: f64) -> Color32 {
    if g.abs() > CART_STEEP {
        CONFLICT
    } else if g.abs() > 0.06 {
        theme::WARN
    } else {
        ROUTE
    }
}

/// The route on the map: the line, a mark every 5 km, its ends and the pointer's place along.
pub fn draw(painter: &egui::Painter, to_screen: impl Fn([f64; 2]) -> Pos2, st: &WorldState) {
    let Some(t) = &st.trip else {
        return;
    };
    let pts: Vec<Pos2> = t.route.points.iter().map(|p| to_screen(*p)).collect();
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(8.0, Color32::from_black_alpha(190)),
    ));
    painter.add(Shape::line(pts, Stroke::new(4.0, ROUTE)));
    let mut next = 5000.0;
    for s in &t.samples {
        if s.at_m >= next {
            let at = to_screen(s.px);
            painter.circle_filled(at, 4.0, Color32::WHITE);
            painter.circle_stroke(at, 4.0, Stroke::new(1.0, Color32::BLACK));
            shadow_text(
                painter,
                at + vec2(7.0, -7.0),
                Align2::LEFT_BOTTOM,
                &format!("{} km", (next / 1000.0).round()),
                12.0,
                Color32::WHITE,
            );
            next += 5000.0;
        }
    }
    for (p, label) in [(t.route.points.first(), "A"), (t.route.points.last(), "B")] {
        if let Some(p) = p {
            let at = to_screen(*p);
            painter.circle_filled(at, 9.0, ROUTE);
            painter.circle_stroke(at, 9.0, Stroke::new(2.0, Color32::BLACK));
            painter.text(
                at,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.0),
                Color32::BLACK,
            );
        }
    }
    if let Some(h) = st.trip_hover
        && let Some(s) = t
            .samples
            .iter()
            .min_by(|a, b| (a.at_m - h).abs().total_cmp(&(b.at_m - h).abs()))
    {
        let at = to_screen(s.px);
        painter.circle_filled(at, 7.0, Color32::WHITE);
        painter.circle_stroke(at, 7.0, Stroke::new(2.5, Color32::BLACK));
    }
}

fn place_combo(ui: &mut egui::Ui, st: &WorldState, salt: &str, value: &mut usize) {
    let mut list: Vec<(usize, String)> = st
        .places
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let name = if p.kind == "region" {
                format!("{} (region)", p.name)
            } else {
                p.name.clone()
            };
            (i, name)
        })
        .collect();
    list.sort_by(|a, b| a.1.cmp(&b.1));
    let current = list
        .iter()
        .find(|(i, _)| i == value)
        .map_or(String::new(), |l| l.1.clone());
    egui::ComboBox::from_id_salt(salt)
        .width(200.0)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (i, name) in list {
                ui.selectable_value(value, i, name);
            }
        });
}

pub fn panel(ui: &mut egui::Ui, src: &Source, st: &mut WorldState) {
    crate::records_ui::group(
        ui,
        "Journey",
        "The way over the roads between two places and what it takes: hours on foot (Tobler's \
         hiking function, 5 km/h on the flat), by loaded cart (3 km/h) and on horseback, from \
         the ground as the game bakes it.",
        |ui| {
            let idx = |id: &str| st.places.iter().position(|p| p.id == id);
            ui.horizontal(|ui| {
                if let (Some(a), Some(b)) = (idx("valley"), idx("gilded_ascent"))
                    && ui
                        .button("The Bell Road")
                        .on_hover_text("From the Valley to the Gilded Ascent")
                        .clicked()
                {
                    st.journey = Some((a, b));
                }
                if st.journey.is_some() && ui.button("Clear").clicked() {
                    st.journey = None;
                    st.trip_hover = None;
                }
                if st.journey.is_none() {
                    ui.label(theme::dim("or pick a place and press Journey from here"));
                }
            });
            let Some((mut a, mut b)) = st.journey else {
                return;
            };
            ui.horizontal(|ui| {
                ui.label("From");
                place_combo(ui, st, "journey from", &mut a);
                ui.label("to");
                place_combo(ui, st, "journey to", &mut b);
                if ui.button("Swap").clicked() {
                    std::mem::swap(&mut a, &mut b);
                }
            });
            st.journey = Some((a, b));
            let Some(t) = &st.trip else {
                ui.label(theme::dim(if st.baked.is_none() {
                    "Baking the continent as the game does…"
                } else {
                    "No road joins them"
                }));
                return;
            };
            trip_view(ui, src, st, t);
        },
    );
}

fn trip_view(ui: &mut egui::Ui, src: &Source, st: &WorldState, t: &Trip) {
    let s = &t.stats;
    ui.add_space(4.0);
    ui.label(
        RichText::new(format!(
            "{:.1} km · up {:.0} m, down {:.0} m · {:.0} to {:.0} m above the sea",
            s.length_m / 1000.0,
            s.up_m,
            s.down_m,
            s.low_m.round() + 0.0,
            s.high_m
        ))
        .strong(),
    );
    ui.label(format!(
        "On foot {} · by cart {} · on horseback {}",
        hours(s.foot_h),
        hours(s.cart_h),
        hours(s.horse_h)
    ));
    ui.label(
        RichText::new(format!(
            "Steepest {:.0}% at km {:.1}{}",
            s.steepest.abs() * 100.0,
            s.steepest_at_m / 1000.0,
            if s.cart_steep_m > 0.0 {
                format!(
                    " · {:.1} km steeper than {:.0}%, hard going for a loaded cart",
                    s.cart_steep_m / 1000.0,
                    CART_STEEP * 100.0
                )
            } else {
                String::new()
            }
        ))
        .color(if s.cart_steep_m > 0.0 {
            theme::WARN
        } else {
            theme::TEXT
        }),
    );
    if s.cliff_m > 0.0 {
        ui.label(
            RichText::new(format!(
                "⚠ {:.1} km of the way is steeper than {:.0}%: the road climbs a cliff there \
                 (steepest at km {:.1}). The ground or the road's points need a look.",
                s.cliff_m / 1000.0,
                journey::CLIFF * 100.0,
                s.steepest_at_m / 1000.0
            ))
            .color(CONFLICT),
        );
    }
    if s.wet_m > 0.0 {
        let first = t.samples.iter().find(|q| q.wet).map_or(0.0, |q| q.at_m);
        ui.label(
            RichText::new(format!(
                "⚠ {:.1} km of the way runs under water as the game bakes it (from km {:.1})",
                s.wet_m / 1000.0,
                first / 1000.0
            ))
            .color(CONFLICT),
        );
    }
    if t.stale {
        ui.label(theme::dim(
            "Heights from before the last edit: baking again…",
        ));
    }
    ui.add_space(6.0);
    profile(ui, st, t);

    // Day legs.
    ui.add_space(8.0);
    ui.label(RichText::new("Day legs").strong());
    egui::Grid::new("journey legs")
        .striped(true)
        .spacing(vec2(10.0, 3.0))
        .show(ui, |ui| {
            for h in ["From", "To", "km", "On foot", "By cart", "Climb"] {
                ui.label(theme::dim(h));
            }
            ui.end_row();
            for leg in legs(st, t) {
                let long = leg.km > DAY_CART_KM;
                ui.label(&leg.from);
                ui.label(&leg.to);
                ui.label(
                    RichText::new(format!("{:.1}", leg.km)).color(if long {
                        theme::WARN
                    } else {
                        theme::TEXT
                    }),
                )
                .on_hover_text(if long {
                    format!(
                        "Longer than a cart's day ({DAY_CART_KM:.0} km; {DAY_FOOT_KM:.0} km on foot)"
                    )
                } else {
                    format!("A cart does 16 to {DAY_CART_KM:.0} km a day")
                });
                ui.label(hours(leg.stats.foot_h));
                ui.label(hours(leg.stats.cart_h));
                ui.label(format!("{:.0} m", leg.stats.up_m));
                ui.end_row();
            }
        });

    // Places on the way and off it.
    ui.add_space(8.0);
    ui.label(RichText::new(format!("On the way ({})", t.on.len())).strong());
    for n in &t.on {
        let Some(p) = st.places.get(n.place) else {
            continue;
        };
        ui.horizontal_wrapped(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter()
                .circle_filled(dot.center(), 4.0, place_color(&p.kind));
            ui.label(format!("km {:.1}", n.at_m / 1000.0));
            ui.label(RichText::new(&p.name).strong());
            ui.label(theme::dim(if p.note.is_empty() {
                p.kind.clone()
            } else {
                format!("{} · {}", p.kind, p.note)
            }));
        });
    }
    if !t.near.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(format!("Off the road, within 3 km ({})", t.near.len())).strong());
        for n in &t.near {
            let Some(p) = st.places.get(n.place) else {
                continue;
            };
            ui.horizontal_wrapped(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot.center(), 4.0, place_color(&p.kind));
                ui.label(format!("km {:.1}", n.at_m / 1000.0));
                ui.label(RichText::new(&p.name).strong());
                ui.label(theme::dim(format!(
                    "{}, {:.1} km off",
                    p.kind,
                    n.off_m / 1000.0
                )));
            });
        }
    }

    // Regions crossed.
    ui.add_space(8.0);
    ui.label(RichText::new("Regions crossed").strong());
    for (r, m) in &t.crossed {
        let Some(reg) = st.regions.get(*r) else {
            continue;
        };
        let w = st.wiki.get(&reg.id);
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter()
                .circle_filled(dot.center(), 4.0, level_color(w.and_then(|w| w.levels)));
            ui.label(RichText::new(&reg.name).strong());
            ui.label(theme::dim(format!(
                "{:.1} km · {}",
                m / 1000.0,
                levels_text(w)
            )));
        });
    }
    let _ = src;
}

/// Height along the way: the ground under the road, coloured by grade, with the places on it.
fn profile(ui: &mut egui::Ui, st: &WorldState, t: &Trip) {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 190.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(0x16, 0x18, 0x1c));
    let plot = Rect::from_min_max(rect.min + vec2(46.0, 26.0), rect.max - vec2(10.0, 20.0));
    let len = t.stats.length_m.max(1.0);
    let mut lo = t.stats.low_m;
    let mut hi = t.stats.high_m;
    if hi - lo < 100.0 {
        let mid = (hi + lo) * 0.5;
        (lo, hi) = (mid - 50.0, mid + 50.0);
    }
    let pad = (hi - lo) * 0.08;
    let (lo, hi) = (lo - pad, hi + pad);
    let x = |m: f64| plot.left() + (m / len) as f32 * plot.width();
    let y = |h: f64| plot.bottom() - ((h - lo) / (hi - lo)) as f32 * plot.height();
    // Height grid.
    for k in 0..=3 {
        let h = lo + (hi - lo) * f64::from(k) / 3.0;
        let yy = y(h);
        painter.line_segment(
            [pos2(plot.left(), yy), pos2(plot.right(), yy)],
            Stroke::new(1.0, Color32::from_white_alpha(18)),
        );
        painter.text(
            pos2(plot.left() - 6.0, yy),
            Align2::RIGHT_CENTER,
            format!("{h:.0} m"),
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
    }
    // Km along.
    let step = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0]
        .into_iter()
        .find(|s| len / 1000.0 / s <= 10.0)
        .unwrap_or(100.0);
    let mut km = 0.0;
    while km * 1000.0 <= len + 1.0 {
        let xx = x(km * 1000.0);
        painter.text(
            pos2(xx, plot.bottom() + 4.0),
            Align2::CENTER_TOP,
            format!("{km:.0}"),
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
        km += step;
    }
    painter.text(
        pos2(plot.left() - 6.0, plot.bottom() + 4.0),
        Align2::RIGHT_TOP,
        "km",
        FontId::proportional(11.0),
        theme::TEXT_DIM,
    );
    // The ground, and the line coloured by grade.
    for (i, w) in t.samples.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let c = if b.wet {
            Color32::from_rgb(0x3c, 0x7a, 0xd8)
        } else {
            grade_color(t.grades[i])
        };
        painter.add(Shape::convex_polygon(
            vec![
                pos2(x(a.at_m), y(a.height_m)),
                pos2(x(b.at_m), y(b.height_m)),
                pos2(x(b.at_m), plot.bottom()),
                pos2(x(a.at_m), plot.bottom()),
            ],
            c.gamma_multiply(0.18),
            Stroke::NONE,
        ));
        painter.line_segment(
            [
                pos2(x(a.at_m), y(a.height_m)),
                pos2(x(b.at_m), y(b.height_m)),
            ],
            Stroke::new(2.0, c),
        );
    }
    // Places on the way.
    for (k, n) in t.on.iter().enumerate() {
        let Some(p) = st.places.get(n.place) else {
            continue;
        };
        let xx = x(n.at_m);
        painter.line_segment(
            [pos2(xx, plot.top() - 2.0), pos2(xx, plot.bottom())],
            Stroke::new(1.0, Color32::from_white_alpha(70)),
        );
        painter.text(
            pos2(xx, rect.top() + 3.0 + (k % 2) as f32 * 11.0),
            if xx > plot.right() - 60.0 {
                Align2::RIGHT_TOP
            } else {
                Align2::CENTER_TOP
            },
            &p.name,
            FontId::proportional(10.5),
            place_color(&p.kind),
        );
    }
    // The pointer: where, how high, how steep.
    let mut hover = None;
    if let Some(hp) = resp.hover_pos()
        && plot.x_range().contains(hp.x)
    {
        let m = f64::from((hp.x - plot.left()) / plot.width()) * len;
        if let Some((i, s)) = t
            .samples
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1.at_m - m).abs().total_cmp(&(b.1.at_m - m).abs()))
        {
            hover = Some(s.at_m);
            let at = pos2(x(s.at_m), y(s.height_m));
            painter.line_segment(
                [pos2(at.x, plot.top()), pos2(at.x, plot.bottom())],
                Stroke::new(1.0, Color32::WHITE),
            );
            painter.circle_filled(at, 4.0, Color32::WHITE);
            let g = t.grades[i];
            painter.text(
                pos2(plot.right(), plot.top() + 2.0),
                Align2::RIGHT_TOP,
                format!(
                    "km {:.1} · {:.0} m · {:.0}% {}",
                    s.at_m / 1000.0,
                    s.height_m,
                    g.abs() * 100.0,
                    if g >= 0.0 { "up" } else { "down" }
                ),
                FontId::proportional(12.0),
                Color32::WHITE,
            );
        }
    }
    // The map draws the pointer's spot (one frame behind).
    ui.data_mut(|d| d.insert_temp(egui::Id::new("journey hover"), hover));
}

/// The profile's hover, for the map (set by the last drawn profile).
pub fn hover(ctx: &egui::Context) -> Option<f64> {
    ctx.data(|d| d.get_temp::<Option<f64>>(egui::Id::new("journey hover")))
        .flatten()
}
