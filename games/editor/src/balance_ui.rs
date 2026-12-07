//! The Records tab's 📈 Balance view: items charted against each other with a fitted line and
//! the ones far off it named, a loot list rolled thousands of times at any level, and every
//! origin's starting wealth side by side. Unsaved edits count, so a change shows before Save.
//! The sums are in [`crate::balance`].

use std::collections::{BTreeMap, BTreeSet};

use egui::{Align2, Color32, FontId, RichText, Sense, Stroke, pos2, vec2};
use engine::prelude::*;
use engine::world::records::Records;
use engine_rpg::RpgRecords;
use serde_json::{Map, Value};

use crate::balance::{self, LootStats, Start};
use crate::records::Catalog;
use crate::records_ui::{Act, CONFLICT, DRAFT, RecordsTab, WINNER};
use crate::sheet_ui::short_num;
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Items,
    Loot,
    Origins,
    Shops,
    Skills,
    Trainers,
}

/// What the Balance view shows, and its cached sums.
pub struct BalanceState {
    pub page: Page,
    /// The item category charted ("" for every item).
    pub category: String,
    pub x: String,
    pub y: String,
    pub log_y: bool,
    pub list: String,
    pub level: u32,
    /// The RPG's records with the unsaved edits, by what they were made from.
    pub(crate) rpg: Option<(u64, RpgRecords)>,
    /// The loot list's sums at the level and over levels 1 to 40, by what they were made from.
    loot: Option<LootCache>,
    pub shops: crate::shops_ui::ShopsState,
}

impl Default for BalanceState {
    fn default() -> Self {
        Self {
            page: Page::Items,
            category: "weapon".into(),
            x: "damage".into(),
            y: "value_chits".into(),
            log_y: false,
            list: "weapon_common".into(),
            level: 8,
            rpg: None,
            loot: None,
            shops: Default::default(),
        }
    }
}

/// The loot sums at a level and the worth curve over levels (level, chits a roll, share empty).
type LootCache = (u64, LootStats, Vec<(u32, f64, f64)>);
/// An item row: its key, fields (with unsaved edits) and whether it is edited.
type ItemRow = ((String, String), Map<String, Value>, bool);

const ROLLS: u32 = 2000;
const CURVE_ROLLS: u32 = 300;
const MAX_LEVEL: u32 = 40;

fn rarity_color(r: &str) -> Color32 {
    match r.to_lowercase().as_str() {
        "fine" => Color32::from_rgb(0x5f, 0xbf, 0x5a),
        "masterwork" => Color32::from_rgb(0x3d, 0x8b, 0xfd),
        "exotic" => Color32::from_rgb(0xb0, 0x6c, 0xf0),
        "storied" => Color32::from_rgb(0xf5, 0xa6, 0x23),
        _ => Color32::from_rgb(0x9a, 0x9e, 0xa6),
    }
}

const RARITIES: [&str; 5] = ["Common", "Fine", "Masterwork", "Exotic", "Storied"];

/// The Balance view.
pub fn panel(
    ui: &mut egui::Ui,
    world: &World,
    catalog: &Catalog,
    tab: &mut RecordsTab,
    acts: &mut Vec<Act>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("📈  Balance").size(17.0).strong());
        ui.add_space(12.0);
        for (page, name) in [
            (Page::Items, "Items against each other"),
            (Page::Loot, "Loot lists rolled"),
            (Page::Origins, "Origins' starts"),
            (Page::Shops, "Traders' shops"),
            (Page::Skills, "Skill trees"),
            (Page::Trainers, "Trainers"),
        ] {
            ui.selectable_value(&mut tab.balance.page, page, name);
        }
        if !tab.drafts.is_empty() {
            ui.label(
                RichText::new(format!("⏺ with {} unsaved edits", tab.drafts.len())).color(DRAFT),
            );
        }
    });
    ui.add_space(4.0);
    match tab.balance.page {
        Page::Items => items_page(ui, catalog, tab, acts),
        Page::Skills => crate::skills_ui::page(ui, catalog, tab, acts),
        Page::Trainers => crate::notices_ui::trainers_page(ui, catalog, tab, acts),
        Page::Loot | Page::Origins | Page::Shops => {
            let Some(records) = world.get_resource::<Records>() else {
                return;
            };
            if !RpgRecords::present_in(records) {
                ui.label(theme::dim(
                    "Loot and origins need the RPG's items and skills loaded",
                ));
                return;
            }
            let key = refresh_rpg(records, tab);
            if tab.balance.page == Page::Loot {
                loot_page(ui, catalog, tab, key, acts);
            } else if tab.balance.page == Page::Shops {
                if let Some(cached) = tab.balance.rpg.take() {
                    crate::shops_ui::page(ui, catalog, &cached.1, tab, acts);
                    tab.balance.rpg = Some(cached);
                }
            } else {
                origins_page(ui, tab, acts);
            }
        }
    }
}

// ------------------------------------------------------------------------- plot frame

/// Maps chart values to screen points inside a frame with axes.
struct Frame {
    rect: egui::Rect,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}

impl Frame {
    fn px(&self, x: f64) -> f32 {
        self.rect.left() + ((x - self.x0) / (self.x1 - self.x0)) as f32 * self.rect.width()
    }
    fn py(&self, y: f64) -> f32 {
        self.rect.bottom() - ((y - self.y0) / (self.y1 - self.y0)) as f32 * self.rect.height()
    }
    fn p(&self, x: f64, y: f64) -> egui::Pos2 {
        pos2(self.px(x), self.py(y))
    }
}

/// A round step near `span / n`: 1, 2 or 5 times a power of ten.
fn nice_step(span: f64, n: f64) -> f64 {
    let raw = (span / n).max(1e-9);
    let p = 10f64.powf(raw.log10().floor());
    let f = raw / p;
    p * if f < 1.5 {
        1.0
    } else if f < 3.5 {
        2.0
    } else if f < 7.5 {
        5.0
    } else {
        10.0
    }
}

/// Grid and labels; `log_y` labels the y axis in powers of ten.
fn axes(ui: &egui::Ui, f: &Frame, x_name: &str, y_name: &str, log_y: bool) {
    let painter = ui.painter();
    let grid = Stroke::new(1.0, Color32::from_rgb(0x2a, 0x2c, 0x31));
    let font = FontId::proportional(11.5);
    let step = nice_step(f.x1 - f.x0, 8.0);
    let mut x = (f.x0 / step).ceil() * step;
    while x <= f.x1 + 1e-9 {
        let px = f.px(x);
        painter.line_segment([pos2(px, f.rect.top()), pos2(px, f.rect.bottom())], grid);
        painter.text(
            pos2(px, f.rect.bottom() + 4.0),
            Align2::CENTER_TOP,
            short_num(x),
            font.clone(),
            theme::TEXT_DIM,
        );
        x += step;
    }
    if log_y {
        let mut d = f.y0.floor();
        while d <= f.y1 + 1e-9 {
            for m in [1.0, 2.0, 5.0] {
                let y = d + f64::log10(m);
                if y < f.y0 || y > f.y1 {
                    continue;
                }
                let py = f.py(y);
                painter.line_segment([pos2(f.rect.left(), py), pos2(f.rect.right(), py)], grid);
                painter.text(
                    pos2(f.rect.left() - 6.0, py),
                    Align2::RIGHT_CENTER,
                    short_num(10f64.powf(y)),
                    font.clone(),
                    theme::TEXT_DIM,
                );
            }
            d += 1.0;
        }
    } else {
        let step = nice_step(f.y1 - f.y0, 6.0);
        let mut y = (f.y0 / step).ceil() * step;
        while y <= f.y1 + 1e-9 {
            let py = f.py(y);
            painter.line_segment([pos2(f.rect.left(), py), pos2(f.rect.right(), py)], grid);
            painter.text(
                pos2(f.rect.left() - 6.0, py),
                Align2::RIGHT_CENTER,
                short_num(y),
                font.clone(),
                theme::TEXT_DIM,
            );
            y += step;
        }
    }
    painter.rect_stroke(
        f.rect,
        0.0,
        Stroke::new(1.0, theme::WIDGET),
        egui::StrokeKind::Inside,
    );
    painter.text(
        pos2(f.rect.center().x, f.rect.bottom() + 20.0),
        Align2::CENTER_TOP,
        x_name,
        FontId::proportional(13.0),
        theme::TEXT,
    );
    painter.text(
        pos2(f.rect.left(), f.rect.top() - 6.0),
        Align2::LEFT_BOTTOM,
        format!("{y_name}{}", if log_y { "  (log scale)" } else { "" }),
        FontId::proportional(13.0),
        theme::TEXT,
    );
}

// ------------------------------------------------------------------------- items

struct Point {
    key: (String, String),
    name: String,
    x: f64,
    y: f64,
    rarity: String,
    edited: bool,
}

fn items_page(ui: &mut egui::Ui, catalog: &Catalog, tab: &mut RecordsTab, acts: &mut Vec<Act>) {
    let rows: Vec<ItemRow> = catalog
        .of_kind("item")
        .map(|r| {
            let key = (r.kind.clone(), r.id.clone());
            let draft = tab.drafts.get(&key);
            (key, draft.unwrap_or(&r.data).clone(), draft.is_some())
        })
        .collect();
    let mut cats: BTreeMap<String, usize> = BTreeMap::new();
    for (_, d, _) in &rows {
        if let Some(c) = d.get("category").and_then(Value::as_str) {
            *cats.entry(c.to_string()).or_default() += 1;
        }
    }
    let b = &mut tab.balance;
    let shown: Vec<&ItemRow> = rows
        .iter()
        .filter(|(_, d, _)| {
            b.category.is_empty()
                || d.get("category").and_then(Value::as_str) == Some(b.category.as_str())
        })
        .collect();
    let fields = balance::number_fields(shown.iter().map(|(_, d, _)| d), 3);
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("balance category")
            .selected_text(if b.category.is_empty() {
                "Every item".to_string()
            } else {
                crate::inspector::pretty(&b.category)
            })
            .width(150.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut b.category,
                    String::new(),
                    format!("Every item  {}", rows.len()),
                );
                for (c, n) in &cats {
                    ui.selectable_value(
                        &mut b.category,
                        c.clone(),
                        format!("{}  {n}", crate::inspector::pretty(c)),
                    );
                }
            });
        ui.label(theme::dim("across"));
        field_combo(ui, "balance x", &mut b.x, &fields);
        ui.label(theme::dim("up"));
        field_combo(ui, "balance y", &mut b.y, &fields);
        ui.checkbox(&mut b.log_y, "Log scale");
        ui.add_space(14.0);
        for r in RARITIES {
            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter()
                .circle_filled(dot.center(), 4.5, rarity_color(r));
            ui.label(theme::dim(r));
        }
    });
    let points: Vec<Point> = shown
        .iter()
        .filter_map(|(key, d, edited)| {
            let x = d.get(&b.x)?.as_f64()?;
            let y = d.get(&b.y)?.as_f64()?;
            if b.log_y && y <= 0.0 {
                return None;
            }
            Some(Point {
                key: key.clone(),
                name: d
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(&key.1)
                    .to_string(),
                x,
                y,
                rarity: d
                    .get("rarity")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                edited: *edited,
            })
        })
        .collect();
    if points.len() < 2 {
        ui.add_space(20.0);
        ui.label(theme::dim("Pick two number fields that these items have."));
        return;
    }
    let log_y = b.log_y;
    let ty = |y: f64| if log_y { y.log10() } else { y };
    let pts: Vec<(f64, f64)> = points.iter().map(|p| (p.x, ty(p.y))).collect();
    let line = balance::fit(&pts);
    let far = balance::outliers(&pts, 2.0);
    let far_set: BTreeSet<usize> = far.iter().map(|(i, _)| *i).collect();

    let list_w = 400.0;
    let avail = ui.available_size();
    ui.horizontal_top(|ui| {
        let (outer, resp) = ui.allocate_exact_size(
            vec2((avail.x - list_w - 12.0).max(400.0), (avail.y - 8.0).clamp(320.0, 1000.0)),
            Sense::click(),
        );
        let rect = egui::Rect::from_min_max(outer.min + vec2(62.0, 26.0), outer.max - vec2(14.0, 44.0));
        let (mut x0, mut x1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (mut y0, mut y1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        let px = ((x1 - x0) * 0.05).max(0.5);
        let py = ((y1 - y0) * 0.08).max(if log_y { 0.1 } else { 0.5 });
        x0 = if x0 >= 0.0 && x0 - px < 0.0 { 0.0 } else { x0 - px };
        x1 += px;
        y0 = if !log_y && y0 >= 0.0 && y0 - py < 0.0 { 0.0 } else { y0 - py };
        y1 += py;
        let f = Frame { rect, x0, x1, y0, y1 };
        axes(ui, &f, &crate::inspector::pretty(&b.x), &crate::inspector::pretty(&b.y), log_y);
        let painter = ui.painter().with_clip_rect(rect);
        if let Some(l) = line {
            // The band two deviations either side, then the line.
            let band = vec![
                f.p(x0, l.at(x0) - 2.0 * l.sigma),
                f.p(x1, l.at(x1) - 2.0 * l.sigma),
                f.p(x1, l.at(x1) + 2.0 * l.sigma),
                f.p(x0, l.at(x0) + 2.0 * l.sigma),
            ];
            painter.add(egui::Shape::convex_polygon(
                band,
                Color32::from_rgba_unmultiplied(0x3d, 0x8b, 0xfd, 22),
                Stroke::NONE,
            ));
            painter.line_segment([f.p(x0, l.at(x0)), f.p(x1, l.at(x1))], Stroke::new(1.5, theme::ACCENT));
        }
        let hover = resp.hover_pos();
        let mut near: Option<(usize, f32)> = None;
        for (i, p) in points.iter().enumerate() {
            let c = f.p(p.x, ty(p.y));
            painter.circle_filled(c, 5.0, rarity_color(&p.rarity));
            if p.edited {
                painter.circle_stroke(c, 6.5, Stroke::new(2.0, DRAFT));
            }
            if far_set.contains(&i) {
                painter.circle_stroke(c, 10.0, Stroke::new(1.8, CONFLICT));
                let (at, align) = if c.x > rect.right() - 160.0 {
                    (c + vec2(-13.0, -2.0), Align2::RIGHT_CENTER)
                } else {
                    (c + vec2(13.0, -2.0), Align2::LEFT_CENTER)
                };
                painter.text(at, align, &p.name, FontId::proportional(12.5), CONFLICT);
            }
            if let Some(h) = hover {
                let d = h.distance(c);
                if d < 10.0 && near.is_none_or(|(_, nd)| d < nd) {
                    near = Some((i, d));
                }
            }
        }
        if let Some((i, _)) = near {
            let p = &points[i];
            let c = f.p(p.x, ty(p.y));
            painter.circle_stroke(c, 8.0, Stroke::new(2.0, theme::TEXT));
            let text = format!(
                "{}\n{} {}  ·  {} {}{}",
                p.name,
                crate::inspector::pretty(&b.x),
                short_num(p.x),
                crate::inspector::pretty(&b.y),
                short_num(p.y),
                if p.rarity.is_empty() { String::new() } else { format!("  ·  {}", p.rarity) }
            );
            let resp = resp.on_hover_text_at_pointer(text);
            if resp.clicked() {
                acts.push(Act::Select(p.key.0.clone(), p.key.1.clone()));
            }
        }

        ui.vertical(|ui| {
            ui.set_width(list_w);
            ui.label(RichText::new(format!("{} items", points.len())).strong());
            if let Some(l) = line {
                let what = if log_y {
                    format!(
                        "{} grows ×{} for each point of {}",
                        crate::inspector::pretty(&b.y),
                        short_num(10f64.powf(l.slope)),
                        crate::inspector::pretty(&b.x).to_lowercase()
                    )
                } else {
                    format!(
                        "about {} {} for each point of {}",
                        short_num(l.slope),
                        crate::inspector::pretty(&b.y).to_lowercase(),
                        crate::inspector::pretty(&b.x).to_lowercase()
                    )
                };
                ui.label(theme::dim(format!("The line: {what}. The band is two deviations either side.")));
            }
            ui.add_space(8.0);
            ui.label(RichText::new(format!("FAR FROM THE LINE  {}", far.len())).small().strong().color(if far.is_empty() { WINNER } else { CONFLICT }));
            if far.is_empty() {
                ui.label(theme::dim("Every item is within two deviations of its peers."));
            }
            let mut far = far.clone();
            far.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
            egui::Grid::new("balance far").striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                for (i, d) in &far {
                    let p = &points[*i];
                    let expected = line.map(|_| {
                        let others: Vec<(f64, f64)> = pts.iter().enumerate().filter(|(j, _)| j != i).map(|(_, q)| *q).collect();
                        balance::fit(&others).map_or(p.y, |l| if log_y { 10f64.powf(l.at(p.x)) } else { l.at(p.x) })
                    });
                    if ui.link(RichText::new(&p.name).color(rarity_color(&p.rarity))).clicked() {
                        acts.push(Act::Select(p.key.0.clone(), p.key.1.clone()));
                    }
                    ui.label(format!("{}  ·  {}", short_num(p.x), short_num(p.y)));
                    let e = expected.unwrap_or(p.y);
                    let pct = if e.abs() > 1e-9 { (p.y / e - 1.0) * 100.0 } else { 0.0 };
                    ui.label(
                        RichText::new(if *d > 0.0 {
                            format!("{}% above (~{})", short_num(pct.round()), short_num(e.round()))
                        } else {
                            format!("{}% below (~{})", short_num((-pct).round()), short_num(e.round()))
                        })
                        .color(CONFLICT),
                    );
                    ui.end_row();
                }
            });
            ui.add_space(10.0);
            ui.label(theme::dim(
                "Click a point or a name to open the item; an edit moves its point at once (gold ring) before Save.",
            ));
        });
    });
}

fn field_combo(ui: &mut egui::Ui, salt: &str, value: &mut String, fields: &[String]) {
    egui::ComboBox::from_id_salt(salt)
        .selected_text(crate::inspector::pretty(value))
        .width(140.0)
        .show_ui(ui, |ui| {
            for f in fields {
                ui.selectable_value(value, f.clone(), crate::inspector::pretty(f));
            }
        });
}

// ------------------------------------------------------------------------- loot

fn loot_page(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    tab: &mut RecordsTab,
    key: u64,
    acts: &mut Vec<Act>,
) {
    let lists: Vec<String> = catalog.of_kind("loot").map(|r| r.id.clone()).collect();
    let b = &mut tab.balance;
    if !lists.contains(&b.list)
        && let Some(first) = lists.first()
    {
        b.list = first.clone();
    }
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("balance loot list")
            .selected_text(crate::inspector::pretty(&b.list))
            .width(200.0)
            .show_ui(ui, |ui| {
                for l in &lists {
                    ui.selectable_value(&mut b.list, l.clone(), crate::inspector::pretty(l));
                }
            });
        ui.label("for a player of level");
        ui.add(egui::Slider::new(&mut b.level, 1..=MAX_LEVEL));
        if ui.link("open the list").clicked() {
            acts.push(Act::Select("loot".into(), b.list.clone()));
        }
    });
    let Some((_, rpg)) = b.rpg.as_ref() else {
        return;
    };
    let k = crate::records::hash_str(&format!("{key}{}{}", b.list, b.level));
    if b.loot.as_ref().is_none_or(|(kk, _, _)| *kk != k) {
        let stats = balance::simulate(rpg, &b.list, b.level, ROLLS);
        let curve = (1..=MAX_LEVEL)
            .map(|l| {
                let s = balance::simulate(rpg, &b.list, l, CURVE_ROLLS);
                (l, s.value, s.nothing)
            })
            .collect();
        b.loot = Some((k, stats, curve));
    }
    let Some((_, stats, curve)) = b.loot.as_ref() else {
        return;
    };
    ui.add_space(4.0);
    ui.label(
        RichText::new(format!(
            "At level {}: {}% of {} rolls give something, worth {} chits a roll on average.",
            b.level,
            short_num(((1.0 - stats.nothing) * 100.0).round()),
            stats.rolls,
            short_num((stats.value * 10.0).round() / 10.0)
        ))
        .size(15.0),
    );
    ui.add_space(6.0);
    let name = |id: &str| rpg.items.get(id).map_or(id.to_string(), |i| i.name.clone());
    let avail = ui.available_size();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width((avail.x * 0.5).max(560.0));
            egui::Grid::new("balance loot table")
                .striped(true)
                .spacing([14.0, 5.0])
                .show(ui, |ui| {
                    for h in [
                        "Item",
                        "Chance a roll",
                        "",
                        "Count when found",
                        "Worth each",
                        "Per roll",
                        "Rolls to see one",
                    ] {
                        ui.label(theme::dim(h));
                    }
                    ui.end_row();
                    let best = stats
                        .items
                        .iter()
                        .map(|i| i.1)
                        .fold(0.0, f64::max)
                        .max(1e-9);
                    for (item, chance, count) in &stats.items {
                        let worth = balance::worth(rpg, item);
                        if ui.link(name(item)).clicked() {
                            acts.push(Act::Select("item".into(), item.clone()));
                        }
                        let (bar, _) = ui.allocate_exact_size(vec2(150.0, 14.0), Sense::hover());
                        ui.painter().rect_filled(bar, 2.0, theme::WIDGET);
                        let mut fill = bar;
                        fill.set_width(bar.width() * (*chance / best) as f32);
                        ui.painter().rect_filled(fill, 2.0, theme::ACCENT);
                        ui.label(format!("{}%", short_num((chance * 1000.0).round() / 10.0)));
                        ui.label(short_num((count * 10.0).round() / 10.0));
                        ui.label(short_num(worth));
                        ui.label(short_num((chance * count * worth * 10.0).round() / 10.0));
                        ui.label(if *chance > 0.0 {
                            short_num((1.0 / chance).round().max(1.0))
                        } else {
                            "never".into()
                        });
                        ui.end_row();
                    }
                    if stats.nothing > 0.0 {
                        ui.label(theme::dim("nothing"));
                        ui.label("");
                        ui.label(theme::dim(format!(
                            "{}%",
                            short_num((stats.nothing * 1000.0).round() / 10.0)
                        )));
                        ui.end_row();
                    }
                });
        });
        ui.add_space(16.0);
        // Worth per roll over levels, with the levels where the list's entries begin.
        let (outer, _) =
            ui.allocate_exact_size(vec2(ui.available_width().max(400.0), 360.0), Sense::hover());
        let rect =
            egui::Rect::from_min_max(outer.min + vec2(56.0, 26.0), outer.max - vec2(12.0, 44.0));
        let top = curve.iter().map(|c| c.1).fold(0.0, f64::max).max(1.0) * 1.1;
        let f = Frame {
            rect,
            x0: 1.0,
            x1: f64::from(MAX_LEVEL),
            y0: 0.0,
            y1: top,
        };
        axes(ui, &f, "Player level", "Chits a roll", false);
        let painter = ui.painter().with_clip_rect(rect.expand(2.0));
        if let Some(rec) = catalog.get("loot", &b.list) {
            let mut levels: BTreeSet<u64> = BTreeSet::new();
            for e in rec
                .data
                .get("entries")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(l) = e.get("level").and_then(Value::as_u64) {
                    levels.insert(l);
                }
            }
            // Labels only where they don't run into the one before.
            let mut free_from = f32::MIN;
            let mut first = true;
            for l in levels {
                let x = f.px(l as f64);
                painter.line_segment(
                    [pos2(x, rect.top()), pos2(x, rect.bottom())],
                    Stroke::new(1.0, Color32::from_rgb(0x4a, 0x4d, 0x55)),
                );
                if x >= free_from {
                    let text = if first {
                        format!("entries from level {l}")
                    } else {
                        format!("{l}")
                    };
                    let r = painter.text(
                        pos2(x + 3.0, rect.top() + 2.0),
                        Align2::LEFT_TOP,
                        text,
                        FontId::proportional(10.5),
                        theme::TEXT_DIM,
                    );
                    free_from = r.right() + 6.0;
                    first = false;
                }
            }
        }
        let line: Vec<egui::Pos2> = curve
            .iter()
            .map(|(l, v, _)| f.p(f64::from(*l), *v))
            .collect();
        painter.add(egui::Shape::line(line, Stroke::new(2.0, WINNER)));
        let nothing: Vec<egui::Pos2> = curve
            .iter()
            .map(|(l, _, n)| f.p(f64::from(*l), n * top))
            .collect();
        painter.extend(egui::Shape::dashed_line(
            &nothing,
            Stroke::new(1.2, theme::TEXT_DIM),
            5.0,
            4.0,
        ));
        let x = f.px(f64::from(b.level));
        painter.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(2.0, DRAFT),
        );
        painter.text(
            pos2(rect.right() - 4.0, rect.top() + 4.0),
            Align2::RIGHT_TOP,
            "— chits a roll   - - share of empty rolls",
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
    });
}

// ------------------------------------------------------------------------- origins

fn origins_page(ui: &mut egui::Ui, tab: &mut RecordsTab, acts: &mut Vec<Act>) {
    let Some((_, rpg)) = tab.balance.rpg.as_ref() else {
        return;
    };
    let mut starts: Vec<Start> = balance::starts(rpg);
    if starts.is_empty() {
        ui.label(theme::dim("No origins yet"));
        return;
    }
    starts.sort_by(|a, b| b.total().total_cmp(&a.total()).then(a.id.cmp(&b.id)));
    let most = starts.first().map_or(1.0, Start::total).max(1.0);
    let least = starts.last().map_or(0.0, Start::total);
    let mean = starts.iter().map(Start::total).sum::<f64>() / starts.len() as f64;
    ui.label(theme::dim(format!(
        "What each origin starts with: the kit at its items' value plus the purse at 10 chits a mark. \
         Mean {} chits; the richest start is {}× the poorest.",
        short_num(mean.round()),
        short_num(((most / least.max(1.0)) * 10.0).round() / 10.0)
    )));
    ui.add_space(6.0);
    let bar_w = (ui.available_width() - 760.0).max(300.0);
    egui::Grid::new("balance origins")
        .striped(true)
        .spacing([14.0, 7.0])
        .show(ui, |ui| {
            for h in [
                "Origin",
                "Kit and purse",
                "Total",
                "Kit weight",
                "Attributes",
                "Skills",
            ] {
                ui.label(theme::dim(h));
            }
            ui.end_row();
            for s in &starts {
                if ui.link(&s.name).clicked() {
                    acts.push(Act::Select("origin".into(), s.id.clone()));
                }
                let (bar, resp) = ui.allocate_exact_size(vec2(bar_w, 16.0), Sense::hover());
                let kit_w = bar.width() * (s.kit_value / most) as f32;
                let purse_w = bar.width() * (s.purse / most) as f32;
                let painter = ui.painter();
                painter.rect_filled(
                    egui::Rect::from_min_size(bar.min, vec2(kit_w, bar.height())),
                    2.0,
                    theme::ACCENT,
                );
                painter.rect_filled(
                    egui::Rect::from_min_size(
                        bar.min + vec2(kit_w, 0.0),
                        vec2(purse_w, bar.height()),
                    ),
                    2.0,
                    Color32::from_rgb(0xc9, 0xa2, 0x3c),
                );
                let mx = bar.left() + bar.width() * (mean / most) as f32;
                painter.line_segment(
                    [pos2(mx, bar.top() - 3.0), pos2(mx, bar.bottom() + 3.0)],
                    Stroke::new(1.5, theme::TEXT_DIM),
                );
                resp.on_hover_text(format!(
                    "Kit {} chits, purse {} chits",
                    short_num(s.kit_value),
                    short_num(s.purse)
                ));
                let far = (s.total() - mean).abs() > mean * 0.5;
                ui.label(RichText::new(short_num(s.total())).color(if far {
                    CONFLICT
                } else {
                    theme::TEXT
                }));
                ui.label(format!(
                    "{} kg",
                    short_num((s.kit_kg * 10.0).round() / 10.0)
                ));
                let o = rpg.origins.get(&s.id);
                ui.label(theme::dim(
                    o.map(|o| o.attributes.join(", ")).unwrap_or_default(),
                ));
                let mut skills = o.map(|o| o.skills.join(", ")).unwrap_or_default();
                if !s.missing.is_empty() {
                    skills.push_str(&format!("   ⚠ no item {}", s.missing.join(", ")));
                }
                ui.label(theme::dim(skills));
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
        ui.painter().rect_filled(r, 2.0, theme::ACCENT);
        ui.label(theme::dim("kit"));
        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
        ui.painter()
            .rect_filled(r, 2.0, Color32::from_rgb(0xc9, 0xa2, 0x3c));
        ui.label(theme::dim("purse"));
        ui.label(theme::dim(
            "·  the grey tick is the mean; totals in red are half again away from it",
        ));
    });
}

/// Brings `tab.balance.rpg` (the game's typed view of the records with the unsaved edits) up to
/// date. Its key.
pub(crate) fn refresh_rpg(records: &Records, tab: &mut RecordsTab) -> u64 {
    let key = crate::records::hash_str(&format!("{}{:?}", tab.generation, tab.drafts));
    if tab.balance.rpg.as_ref().is_none_or(|(k, _)| *k != key) {
        tab.balance.rpg = Some((key, balance::with_drafts(records, &tab.drafts)));
        tab.balance.loot = None;
    }
    key
}
