//! A loot list's own editor in the Records tab's Details: its rules in words, its entries as
//! rows (level, item or list, count, chance) with each one's exact chance for a player of the
//! chosen level, and a strip of levels 1 to 40 showing which entries can come at each level.
//! Drag an entry's bar along the strip to change its level. The Creation Kit's leveled list
//! window, which lists entries by level and count and says nothing of the odds, is what it
//! improves on (engine_rpg::loot follows its rules, plus a chance per entry).

use std::collections::BTreeSet;

use egui::{Align2, Color32, FontId, RichText, Sense, Stroke, pos2, vec2};
use serde_json::{Map, Value, json};

use crate::records::Catalog;
use crate::records_ui::DRAFT;
use crate::sheet_ui::short_num;
use crate::theme;

/// The fields this editor shows (the plain field grid leaves them out).
pub const FIELDS: [&str; 4] = ["entries", "chance_none", "from_all_levels", "use_all"];

const MAX_LEVEL: u32 = 40;

/// An entry as read from its JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub level: u32,
    pub item: Option<String>,
    pub list: Option<String>,
    pub count: [u32; 2],
    pub chance: f64,
}

pub fn entry_of(v: &Value) -> Entry {
    let count = match v.get("count") {
        Some(Value::Array(a)) if a.len() == 2 => [
            a[0].as_u64().unwrap_or(1) as u32,
            a[1].as_u64().unwrap_or(1) as u32,
        ],
        Some(n) => {
            let n = n.as_u64().unwrap_or(1) as u32;
            [n, n]
        }
        None => [1, 1],
    };
    Entry {
        level: v.get("level").and_then(Value::as_u64).unwrap_or(1) as u32,
        item: v.get("item").and_then(Value::as_str).map(str::to_string),
        list: v.get("list").and_then(Value::as_str).map(str::to_string),
        count,
        chance: v.get("chance").and_then(Value::as_f64).unwrap_or(1.0),
    }
}

/// The entry back as JSON, writing only what isn't the default.
pub fn entry_json(e: &Entry) -> Value {
    let mut m = Map::new();
    m.insert("level".into(), json!(e.level));
    if let Some(i) = &e.item {
        m.insert("item".into(), json!(i));
    }
    if let Some(l) = &e.list {
        m.insert("list".into(), json!(l));
    }
    let (lo, hi) = (e.count[0].min(e.count[1]), e.count[0].max(e.count[1]));
    if lo == hi {
        m.insert("count".into(), json!(lo));
    } else {
        m.insert("count".into(), json!([lo, hi]));
    }
    if e.chance < 1.0 {
        m.insert("chance".into(), json!((e.chance * 100.0).round() / 100.0));
    }
    Value::Object(m)
}

/// The list's rules.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rules {
    pub chance_none: f64,
    pub from_all_levels: bool,
    pub use_all: bool,
}

pub fn rules_of(data: &Map<String, Value>) -> Rules {
    Rules {
        chance_none: data
            .get("chance_none")
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
        from_all_levels: data
            .get("from_all_levels")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        use_all: data
            .get("use_all")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

/// Each entry's chance to give anything for a player of `level` (engine_rpg::loot's rules:
/// the entries at or below the level, only the highest such level unless from all levels,
/// one of them at random or every one, each entry's own chance, the list's chance of
/// nothing).
pub fn chances(entries: &[Entry], rules: Rules, level: u32) -> Vec<f64> {
    let top = entries
        .iter()
        .filter(|e| e.level <= level)
        .map(|e| e.level)
        .max();
    let live: Vec<bool> = entries
        .iter()
        .map(|e| e.level <= level && (rules.from_all_levels || Some(e.level) == top))
        .collect();
    let n = live.iter().filter(|l| **l).count();
    let roll = 1.0 - rules.chance_none.clamp(0.0, 1.0);
    entries
        .iter()
        .zip(&live)
        .map(|(e, l)| {
            if !*l || n == 0 {
                0.0
            } else if rules.use_all {
                roll * e.chance
            } else {
                roll * e.chance / n as f64
            }
        })
        .collect()
}

/// The levels at which an entry can come: from its level, to the next higher entry level when
/// only the highest level counts.
pub fn live_span(entries: &[Entry], rules: Rules, i: usize) -> (u32, u32) {
    let from = entries[i].level.max(1);
    if rules.from_all_levels {
        return (from, MAX_LEVEL);
    }
    let next = entries
        .iter()
        .map(|e| e.level)
        .filter(|l| *l > entries[i].level)
        .min();
    (
        from,
        next.map_or(MAX_LEVEL, |n| n.saturating_sub(1).max(from)),
    )
}

fn color_of(catalog: &Catalog, e: &Entry) -> Color32 {
    if e.list.is_some() {
        return Color32::from_rgb(0x6c, 0xc8, 0xd8);
    }
    let r = e
        .item
        .as_ref()
        .and_then(|i| catalog.get("item", i))
        .and_then(|r| r.data.get("rarity"))
        .and_then(Value::as_str)
        .unwrap_or("");
    match r.to_lowercase().as_str() {
        "fine" => Color32::from_rgb(0x5f, 0xbf, 0x5a),
        "masterwork" => Color32::from_rgb(0x3d, 0x8b, 0xfd),
        "exotic" => Color32::from_rgb(0xb0, 0x6c, 0xf0),
        "storied" => Color32::from_rgb(0xf5, 0xa6, 0x23),
        _ => Color32::from_rgb(0xa8, 0xac, 0xb4),
    }
}

fn name_of(catalog: &Catalog, e: &Entry) -> String {
    if let Some(l) = &e.list {
        return format!("a roll of {l}");
    }
    e.item
        .as_ref()
        .map(|i| {
            catalog
                .get("item", i)
                .map_or_else(|| i.clone(), |r| r.label())
        })
        .unwrap_or_else(|| "nothing".into())
}

fn value_of(catalog: &Catalog, e: &Entry) -> f64 {
    match e.item.as_deref() {
        Some("chit" | "chits") => 1.0,
        Some(i) => catalog
            .get("item", i)
            .and_then(|r| r.data.get("value_chits"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
        None => 0.0,
    }
}

/// The editor. Changes go into `data` (the record with its unsaved edits).
pub fn editor(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    reference: &str,
    data: &mut Map<String, Value>,
    saved: &Map<String, Value>,
    level: &mut u32,
) {
    let mut rules = rules_of(data);
    let before_rules = rules;
    ui.add_space(8.0);
    ui.label(RichText::new("HOW IT ROLLS").small().color(theme::TEXT_DIM));
    ui.horizontal(|ui| {
        let mut none = (rules.chance_none * 100.0).round();
        ui.label("Gives nothing");
        if ui
            .add(
                egui::Slider::new(&mut none, 0.0..=95.0)
                    .suffix("%")
                    .step_by(5.0),
            )
            .on_hover_text("chance_none: the whole list gives nothing this often")
            .changed()
        {
            rules.chance_none = none / 100.0;
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut rules.from_all_levels, "Every level up to the player's")
            .on_hover_text(
                "from_all_levels: off, only the entries of the highest level at or below the \
                 player's can come (the Creation Kit's default)",
            );
        ui.checkbox(&mut rules.use_all, "Give every entry, not one of them")
            .on_hover_text("use_all: each live entry gives (with its own chance)");
    });
    if rules != before_rules {
        let num = |f: f64| crate::sheet::json_number(f, f.fract() == 0.0);
        for (k, on, v) in [
            (
                "chance_none",
                rules.chance_none > 0.0,
                num((rules.chance_none * 100.0).round() / 100.0),
            ),
            ("from_all_levels", rules.from_all_levels, json!(true)),
            ("use_all", rules.use_all, json!(true)),
        ] {
            if on {
                data.insert(k.into(), v);
            } else {
                data.remove(k);
            }
        }
    }

    let mut entries: Vec<Entry> = data
        .get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(entry_of)
        .collect();
    let saved_entries: Vec<Entry> = saved
        .get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(entry_of)
        .collect();
    let before = entries.clone();

    // Which entries can come at each level.
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("ENTRIES BY LEVEL")
                .small()
                .color(theme::TEXT_DIM),
        );
        ui.add_space(10.0);
        ui.label("chances for a player of level");
        ui.add(egui::DragValue::new(level).range(1..=MAX_LEVEL));
    });
    let p = chances(&entries, rules, *level);
    let row_h = 22.0;
    let label_w = 170.0;
    let width = ui.available_width().max(420.0);
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, row_h * entries.len().max(1) as f32 + 24.0),
        Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    let x0 = rect.left() + label_w;
    let x1 = rect.right() - 8.0;
    let px = |l: f32| x0 + (l - 1.0) / (MAX_LEVEL as f32) * (x1 - x0);
    let to_level = |x: f32| {
        ((x - x0) / (x1 - x0) * MAX_LEVEL as f32 + 1.0)
            .round()
            .clamp(1.0, MAX_LEVEL as f32) as u32
    };
    painter.rect_filled(rect, 4.0, theme::PANEL);
    for l in [1u32, 5, 10, 15, 20, 25, 30, 35, 40] {
        let x = px(l as f32);
        painter.line_segment(
            [pos2(x, rect.top() + 16.0), pos2(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_rgb(0x30, 0x32, 0x37)),
        );
        painter.text(
            pos2(x, rect.top() + 2.0),
            Align2::CENTER_TOP,
            l.to_string(),
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
    }
    let cursor = px(*level as f32 + 0.5);
    painter.line_segment(
        [pos2(cursor, rect.top() + 14.0), pos2(cursor, rect.bottom())],
        Stroke::new(2.0, Color32::from_rgb(0xf5, 0xc5, 0x4a)),
    );
    for (i, e) in entries.clone().iter().enumerate() {
        let y = rect.top() + 20.0 + i as f32 * row_h;
        let (from, to) = live_span(&entries, rules, i);
        let col = color_of(catalog, e);
        let edited = saved_entries.get(i) != Some(e);
        painter.text(
            pos2(rect.left() + 8.0, y + row_h * 0.5),
            Align2::LEFT_CENTER,
            name_of(catalog, e),
            FontId::proportional(12.5),
            if edited { DRAFT } else { theme::TEXT },
        );
        let bar = egui::Rect::from_min_max(
            pos2(px(from as f32), y + 4.0),
            pos2(px(to as f32 + 1.0), y + row_h - 4.0),
        );
        let live = p[i] > 0.0;
        painter.rect_filled(bar, 3.0, col.gamma_multiply(if live { 0.85 } else { 0.35 }));
        if live {
            painter.text(
                bar.left_center() + vec2(6.0, 0.0),
                Align2::LEFT_CENTER,
                format!("{:.0}%", p[i] * 100.0),
                FontId::proportional(11.5),
                Color32::BLACK,
            );
        }
        // Drag the bar's start to change the entry's level.
        let grip = egui::Rect::from_min_size(bar.min - vec2(4.0, 0.0), vec2(12.0, bar.height()));
        let r = ui
            .interact(
                grip,
                ui.id().with((reference, "loot grip", i)),
                Sense::drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
            .on_hover_text("Drag to change the level it starts at");
        painter.rect_filled(
            grip.shrink2(vec2(4.0, 2.0)),
            2.0,
            Color32::WHITE.gamma_multiply(0.8),
        );
        if r.dragged()
            && let Some(pp) = r.interact_pointer_pos()
        {
            entries[i].level = to_level(pp.x);
        }
    }

    // The rows.
    ui.add_space(6.0);
    let mut lists: BTreeSet<String> = catalog.of_kind("loot").map(|r| r.id.clone()).collect();
    lists.remove(reference.trim_start_matches("loot."));
    let items: Vec<(String, String)> = catalog
        .of_kind("item")
        .map(|r| (r.id.clone(), r.label()))
        .collect();
    let mut remove = None;
    let mut worth = 0.0;
    egui::Grid::new((reference, "loot rows"))
        .striped(true)
        .spacing([10.0, 5.0])
        .show(ui, |ui| {
            for h in [
                "Level",
                "Gives",
                "Count",
                "Own chance",
                "At this level",
                "Worth",
                "",
            ] {
                ui.label(RichText::new(h).small().color(theme::TEXT_DIM));
            }
            ui.end_row();
            for (i, e) in entries.iter_mut().enumerate() {
                ui.add(egui::DragValue::new(&mut e.level).range(1..=MAX_LEVEL));
                let shown = name_of(catalog, e);
                egui::ComboBox::from_id_salt((reference, "loot gives", i))
                    .selected_text(shown)
                    .width(180.0)
                    .height(320.0)
                    .show_ui(ui, |ui| {
                        for l in &lists {
                            if ui
                                .selectable_label(
                                    e.list.as_ref() == Some(l),
                                    format!("🎲 a roll of {l}"),
                                )
                                .clicked()
                            {
                                e.list = Some(l.clone());
                                e.item = None;
                            }
                        }
                        ui.separator();
                        for (id, label) in &items {
                            if ui
                                .selectable_label(e.item.as_ref() == Some(id), label)
                                .clicked()
                            {
                                e.item = Some(id.clone());
                                e.list = None;
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut e.count[0]).range(0..=999));
                    ui.label("to");
                    ui.add(egui::DragValue::new(&mut e.count[1]).range(0..=999));
                });
                let mut c = (e.chance * 100.0).round();
                if ui
                    .add(egui::DragValue::new(&mut c).range(1.0..=100.0).suffix("%"))
                    .changed()
                {
                    e.chance = c / 100.0;
                }
                let pi = p.get(i).copied().unwrap_or(0.0);
                ui.label(if pi > 0.0 {
                    RichText::new(format!("{:.1}%", pi * 100.0)).color(theme::PLAY)
                } else {
                    theme::dim("not at this level")
                });
                let mean = f64::from(e.count[0] + e.count[1]) * 0.5;
                let w = value_of(catalog, e) * mean * pi;
                worth += w;
                ui.label(if e.list.is_some() {
                    theme::dim("see its own list")
                } else {
                    RichText::new(short_num((w * 10.0).round() / 10.0))
                });
                if ui
                    .small_button("✖")
                    .on_hover_text("Remove this entry")
                    .clicked()
                {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove {
        entries.remove(i);
    }
    ui.horizontal(|ui| {
        if ui.button("➕ Entry").clicked() {
            entries.push(Entry {
                level: *level,
                item: items.first().map(|i| i.0.clone()),
                list: None,
                count: [1, 1],
                chance: 1.0,
            });
        }
        ui.label(theme::dim(format!(
            "At level {}: {:.0}% of rolls give something, worth {} chits a roll from items (lists not counted)",
            *level,
            if rules.use_all {
                (1.0 - rules.chance_none) * 100.0
            } else {
                p.iter().sum::<f64>() * 100.0
            },
            short_num((worth * 10.0).round() / 10.0)
        )));
    });
    if entries != before {
        data.insert(
            "entries".into(),
            Value::Array(entries.iter().map(entry_json).collect()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(level: u32, item: &str, chance: f64) -> Entry {
        Entry {
            level,
            item: Some(item.into()),
            list: None,
            count: [1, 1],
            chance,
        }
    }

    #[test]
    fn chances_follow_the_leveled_list_rules() {
        let list = vec![e(1, "club", 1.0), e(1, "dirk", 0.5), e(8, "sword", 1.0)];
        // Highest level only: at 5 the two level-1 entries share the roll.
        let r = Rules::default();
        assert_eq!(chances(&list, r, 5), vec![0.5, 0.25, 0.0]);
        assert_eq!(chances(&list, r, 8), vec![0.0, 0.0, 1.0]);
        // From all levels, with a 20% chance of nothing.
        let all = Rules {
            chance_none: 0.2,
            from_all_levels: true,
            use_all: false,
        };
        let c = chances(&list, all, 8);
        assert!((c[0] - 0.8 / 3.0).abs() < 1e-9 && (c[1] - 0.4 / 3.0).abs() < 1e-9);
        // Every entry.
        let every = Rules {
            use_all: true,
            from_all_levels: true,
            ..Rules::default()
        };
        assert_eq!(chances(&list, every, 1), vec![1.0, 0.5, 0.0]);
        assert_eq!(live_span(&list, r, 0), (1, 7));
        assert_eq!(live_span(&list, all, 0), (1, MAX_LEVEL));
        // Written back: defaults left out.
        let v = entry_json(&Entry {
            count: [3, 1],
            ..e(2, "chit", 1.0)
        });
        assert_eq!(v, json!({"level": 2, "item": "chit", "count": [1, 3]}));
        assert_eq!(entry_of(&v).count, [1, 3]);
    }
}
