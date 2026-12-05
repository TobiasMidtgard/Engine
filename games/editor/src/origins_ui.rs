//! An origin's own editor in the Records tab's Details: what the creation screen says of it
//! (name, home, story), the two attributes it raises and the two skills it starts at 10 (with
//! how far each is from Apprentice, by [`crate::skills_ui`]'s climb), its kit as rows of items
//! with their weight and worth, its purse, and where and when its game begins (a story place,
//! an hour, its own quest), with a button that starts the game as it. Its worth is set against
//! every other origin's, and checks name anything that would break the start. Fields follow
//! engine_rpg::origins::OriginDef; a field is written only when it is changed.

use std::collections::BTreeSet;

use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, pos2, vec2};
use engine_rpg::RpgSettings;
use serde_json::{Map, Value, json};

use crate::records::Catalog;
use crate::records_ui::{Act, DRAFT};
use crate::theme;

/// The fields this editor shows (the plain field grid leaves them out).
pub const FIELDS: [&str; 9] = [
    "home",
    "attributes",
    "skills",
    "kit",
    "marks",
    "story",
    "quest",
    "start_at",
    "start_hour",
];

/// engine_rpg::stats::Attributes, in its order.
pub const ATTRIBUTES: [&str; 6] = [
    "strength",
    "agility",
    "endurance",
    "perception",
    "presence",
    "attunement",
];

/// Chits a mark (engine_rpg::origins).
const CHITS_A_MARK: f64 = 10.0;
const GOLD: Color32 = Color32::from_rgb(0xf5, 0xa6, 0x23);

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn text(data: &Map<String, Value>, f: &str) -> String {
    data.get(f)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// A kit as (item, count).
pub fn kit_of(data: &Map<String, Value>) -> Vec<(String, u32)> {
    data.get("kit")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|k| {
                    (
                        k.get("item")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        k.get("count").and_then(Value::as_u64).unwrap_or(1) as u32,
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn kit_json(kit: &[(String, u32)]) -> Value {
    Value::Array(
        kit.iter()
            .map(|(i, n)| json!({"item": i, "count": n}))
            .collect(),
    )
}

/// An item's name, category, kilograms and chits, if it has a record.
pub fn item_info(catalog: &Catalog, id: &str) -> Option<(String, String, f64, f64)> {
    let r = catalog.get("item", id)?;
    let d = &r.data;
    Some((
        r.label(),
        d.get("category")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        d.get("weight_kg").and_then(Value::as_f64).unwrap_or(0.0),
        d.get("value_chits").and_then(Value::as_f64).unwrap_or(0.0),
    ))
}

/// What an origin starts with: kit chits, kit kilograms, purse chits.
pub fn worth(catalog: &Catalog, data: &Map<String, Value>) -> (f64, f64, f64) {
    let (mut v, mut kg) = (0.0, 0.0);
    for (item, n) in kit_of(data) {
        if let Some((_, _, w, c)) = item_info(catalog, &item) {
            v += c * f64::from(n);
            kg += w * f64::from(n);
        }
    }
    let purse = data.get("marks").and_then(Value::as_f64).unwrap_or(0.0) * CHITS_A_MARK;
    (v, kg, purse)
}

/// Everything that would break or weaken the start.
pub fn checks(
    catalog: &Catalog,
    data: &Map<String, Value>,
    places: &[(String, String)],
) -> Vec<String> {
    let mut out = Vec::new();
    let attrs = strings(data.get("attributes"));
    if attrs.len() != 2 {
        out.push(format!(
            "raises {} attributes; the creation rules give an origin two",
            attrs.len()
        ));
    }
    for a in &attrs {
        if !ATTRIBUTES.contains(&a.as_str()) {
            out.push(format!("\"{a}\" is not an attribute"));
        }
    }
    let skills = strings(data.get("skills"));
    if skills.len() != 2 {
        out.push(format!(
            "starts {} skills at 10; the creation rules give an origin two",
            skills.len()
        ));
    }
    for s in &skills {
        if catalog.get("skill", s).is_none() {
            out.push(format!("skill \"{s}\" has no record"));
        }
    }
    let mut seen = BTreeSet::new();
    for (item, n) in kit_of(data) {
        if catalog.get("item", &item).is_none() {
            out.push(format!("kit item \"{item}\" has no record"));
        }
        if n == 0 {
            out.push(format!("kit gives no {item} (count 0)"));
        }
        if !seen.insert(item.clone()) {
            out.push(format!("{item} is in the kit twice"));
        }
    }
    if let Some(at) = data.get("start_at").and_then(Value::as_str)
        && !places.is_empty()
        && !places.iter().any(|(id, _)| id == at)
    {
        out.push(format!("begins at \"{at}\", which no places file has"));
    }
    if let Some(q) = data.get("quest").and_then(Value::as_str)
        && catalog.get("quest", q).is_none()
    {
        out.push(format!("quest \"{q}\" has no file yet"));
    }
    if text(data, "story").is_empty() {
        out.push("has no story for the creation screen".into());
    }
    out
}

fn clock(h: f64) -> String {
    let m = (h.rem_euclid(24.0) * 60.0).round() as i64;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The origin's editor, under the Details header. `places` are the story places (id, name).
#[allow(clippy::too_many_arguments)]
pub fn editor(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    id: &str,
    data: &mut Map<String, Value>,
    saved: &Map<String, Value>,
    places: &[(String, String)],
    acts: &mut Vec<Act>,
) {
    let edited = |data: &Map<String, Value>, f: &str| data.get(f) != saved.get(f);
    let head = |ui: &mut egui::Ui, t: &str, e: bool| {
        ui.add_space(8.0);
        ui.label(
            RichText::new(t)
                .small()
                .color(if e { DRAFT } else { theme::TEXT_DIM }),
        );
    };

    // What the creation screen shows.
    head(
        ui,
        "ON THE CREATION SCREEN",
        edited(data, "home") || edited(data, "story"),
    );
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::HOVER))
        .corner_radius(6.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width().min(1100.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(text(data, "name"))
                        .size(22.0)
                        .strong()
                        .color(GOLD),
                );
                ui.label(theme::dim("from"));
                let mut home = text(data, "home");
                if ui
                    .add(egui::TextEdit::singleline(&mut home).desired_width(220.0))
                    .changed()
                {
                    data.insert("home".into(), json!(home));
                }
            });
            let mut story = text(data, "story");
            ui.label(theme::dim("You were…"));
            if ui
                .add(
                    egui::TextEdit::multiline(&mut story)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                )
                .changed()
            {
                data.insert("story".into(), json!(story));
            }
        });

    // Attributes.
    let mut attrs = strings(data.get("attributes"));
    head(ui, "RAISES TWO ATTRIBUTES TO 5", edited(data, "attributes"));
    ui.horizontal(|ui| {
        for a in ATTRIBUTES {
            let on = attrs.iter().any(|x| x == a);
            let v = if on { 5 } else { 4 };
            let label = format!("{}  {v}", crate::inspector::pretty(a));
            let r = ui.selectable_label(
                on,
                if on {
                    RichText::new(label).strong()
                } else {
                    RichText::new(label)
                },
            );
            if r.clicked() {
                if on {
                    attrs.retain(|x| x != a);
                } else {
                    attrs.push(a.to_string());
                    if attrs.len() > 2 {
                        attrs.remove(0);
                    }
                }
            }
        }
    });
    if json!(attrs) != data.get("attributes").cloned().unwrap_or(json!([])) {
        data.insert("attributes".into(), json!(attrs));
    }

    // Skills.
    let mut skills = strings(data.get("skills"));
    head(ui, "STARTS TWO SKILLS AT 10", edited(data, "skills"));
    let mut all: Vec<(String, String, String)> = catalog
        .of_kind("skill")
        .map(|r| {
            (
                r.data
                    .get("group")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                r.label(),
                r.id.clone(),
            )
        })
        .collect();
    all.sort();
    while skills.len() < 2 {
        skills.push(String::new());
    }
    let settings = RpgSettings::default();
    for (i, s) in skills.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let shown = catalog
                .get("skill", s)
                .map_or_else(|| "pick a skill".to_string(), |r| r.label());
            egui::ComboBox::from_id_salt(("origin skill", id, i))
                .selected_text(shown)
                .width(200.0)
                .height(400.0)
                .show_ui(ui, |ui| {
                    let mut group = String::new();
                    for (g, label, sid) in &all {
                        if *g != group {
                            ui.label(RichText::new(g).small().color(theme::TEXT_DIM));
                            group = g.clone();
                        }
                        if ui.selectable_label(s == sid, label).clicked() {
                            *s = sid.clone();
                        }
                    }
                });
            if catalog.get("skill", s).is_some() {
                let ways = crate::skills_ui::ways(s, catalog);
                let w = &ways[crate::skills_ui::usual_way(&ways)];
                if w.xp > 0.0 {
                    let u = crate::skills_ui::climb(
                        10,
                        w.xp,
                        &crate::skills_ui::Factors {
                            mult: catalog
                                .get("skill", s)
                                .and_then(|r| r.data.get("use_mult"))
                                .and_then(Value::as_f64)
                                .unwrap_or(1.0),
                            novelty: 1.0,
                            difficulty: None,
                            rested: false,
                        },
                        &settings,
                    );
                    ui.label(theme::dim(format!(
                        "Apprentice after {} more {} ({})",
                        crate::skills_ui::nice(u[25]),
                        w.unit,
                        w.what
                    )));
                } else {
                    ui.label(theme::dim("taught by scripts only so far"));
                }
            }
        });
    }
    let skills: Vec<String> = skills.into_iter().filter(|s| !s.is_empty()).collect();
    if json!(skills) != data.get("skills").cloned().unwrap_or(json!([])) {
        data.insert("skills".into(), json!(skills));
    }

    // Kit.
    let mut kit = kit_of(data);
    head(ui, "KIT, CARRIED AND WORN", edited(data, "kit"));
    let mut items: Vec<(String, String, String)> = catalog
        .of_kind("item")
        .map(|r| {
            (
                r.data
                    .get("category")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                r.label(),
                r.id.clone(),
            )
        })
        .collect();
    items.sort();
    let mut remove = None;
    let (mut kg, mut chits) = (0.0, 0.0);
    egui::Grid::new(("origin kit", id))
        .striped(true)
        .spacing([14.0, 4.0])
        .show(ui, |ui| {
            for h in ["Item", "Count", "Kind", "Weight", "Worth", ""] {
                ui.label(RichText::new(h).small().color(theme::TEXT_DIM));
            }
            ui.end_row();
            for (i, (item, n)) in kit.iter_mut().enumerate() {
                let info = item_info(catalog, item);
                let shown = info
                    .as_ref()
                    .map_or_else(|| format!("{item} (no record)"), |x| x.0.clone());
                egui::ComboBox::from_id_salt(("origin kit item", id, i))
                    .selected_text(if info.is_some() {
                        RichText::new(shown)
                    } else {
                        RichText::new(shown).color(theme::WARN)
                    })
                    .width(220.0)
                    .height(420.0)
                    .show_ui(ui, |ui| {
                        let mut cat = String::new();
                        for (c, label, iid) in &items {
                            if *c != cat {
                                ui.label(RichText::new(c).small().color(theme::TEXT_DIM));
                                cat = c.clone();
                            }
                            if ui.selectable_label(item == iid, label).clicked() {
                                *item = iid.clone();
                            }
                        }
                    });
                ui.add(egui::DragValue::new(n).range(0..=999));
                match &info {
                    Some((_, cat, w, c)) => {
                        ui.label(theme::dim(cat));
                        ui.label(format!("{:.1} kg", w * f64::from(*n)));
                        ui.label(format!("{:.0} chits", c * f64::from(*n)));
                        kg += w * f64::from(*n);
                        chits += c * f64::from(*n);
                    }
                    None => {
                        ui.label("");
                        ui.label("");
                        ui.label("");
                    }
                }
                if ui.small_button("✖").on_hover_text("Take it out").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
            if ui.button("➕ Add an item").clicked() {
                kit.push(("work_clothes".into(), 1));
            }
            ui.label("");
            ui.label(theme::dim("in all"));
            ui.label(RichText::new(format!("{kg:.1} kg")).strong());
            ui.label(RichText::new(format!("{chits:.0} chits")).strong());
            ui.end_row();
        });
    if let Some(i) = remove {
        kit.remove(i);
    }
    if kit_json(&kit) != data.get("kit").cloned().unwrap_or(json!([])) {
        data.insert("kit".into(), kit_json(&kit));
    }

    // Purse, and worth against the others.
    head(ui, "PURSE", edited(data, "marks"));
    ui.horizontal(|ui| {
        let mut marks = data.get("marks").and_then(Value::as_u64).unwrap_or(0) as u32;
        if ui
            .add(egui::Slider::new(&mut marks, 0..=60).suffix(" marks"))
            .changed()
        {
            data.insert("marks".into(), json!(marks));
        }
        ui.label(theme::dim(format!(
            "= {:.0} chits (10 a mark); a keepsake may add 10 marks or an item",
            f64::from(marks) * CHITS_A_MARK
        )));
    });
    let mut rows: Vec<(String, String, f64, f64)> = catalog
        .of_kind("origin")
        .map(|r| {
            let d = if r.id == id { &*data } else { &r.data };
            let (v, _, p) = worth(catalog, d);
            (r.id.clone(), r.label(), v, p)
        })
        .collect();
    rows.sort_by(|a, b| (b.2 + b.3).total_cmp(&(a.2 + a.3)));
    worth_strip(ui, id, &rows);

    // Where and when.
    head(
        ui,
        "WHERE AND WHEN ITS GAME BEGINS",
        edited(data, "start_at") || edited(data, "start_hour") || edited(data, "quest"),
    );
    egui::Grid::new(("origin start", id))
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label("Place");
            let at = data
                .get("start_at")
                .and_then(Value::as_str)
                .map(String::from);
            let shown = match &at {
                Some(a) => places
                    .iter()
                    .find(|(pid, _)| pid == a)
                    .map_or(format!("{a} (no such place)"), |(pid, n)| {
                        format!("{n}  ·  {pid}")
                    }),
                None => "wherever the game puts a new character".into(),
            };
            let mut pick = at.clone();
            egui::ComboBox::from_id_salt(("origin start at", id))
                .selected_text(shown)
                .width(320.0)
                .height(420.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut pick, None, "wherever the game puts a new character");
                    for (pid, n) in places {
                        ui.selectable_value(&mut pick, Some(pid.clone()), format!("{n}  ·  {pid}"));
                    }
                });
            if pick != at {
                match pick {
                    Some(p) => data.insert("start_at".into(), json!(p)),
                    None => data.remove("start_at"),
                };
            }
            ui.end_row();

            ui.label("Hour");
            ui.horizontal(|ui| {
                let hour = data.get("start_hour").and_then(Value::as_f64);
                let mut set = hour.is_some();
                ui.checkbox(&mut set, "its own");
                let mut h = hour.unwrap_or(8.0);
                if set {
                    ui.add(
                        egui::Slider::new(&mut h, 0.0..=23.9)
                            .step_by(0.1)
                            .show_value(false),
                    );
                    ui.label(RichText::new(clock(h)).monospace().strong());
                    ui.label(theme::dim(if !(5.0..21.0).contains(&h) {
                        "before light"
                    } else if h < 7.0 {
                        "dawn"
                    } else if h < 18.0 {
                        "day"
                    } else {
                        "evening"
                    }));
                } else {
                    ui.label(theme::dim("the game's own"));
                }
                let new = set.then_some((h * 10.0).round() / 10.0);
                if new != hour {
                    match new {
                        Some(h) => data.insert("start_hour".into(), json!(h)),
                        None => data.remove("start_hour"),
                    };
                }
            });
            ui.end_row();

            ui.label("Its quest");
            let q = data.get("quest").and_then(Value::as_str).map(String::from);
            let quests: Vec<(String, String)> = catalog
                .of_kind("quest")
                .map(|r| (r.id.clone(), r.label()))
                .collect();
            let shown = match &q {
                Some(qid) => quests
                    .iter()
                    .find(|(x, _)| x == qid)
                    .map_or(format!("{qid} (no file yet)"), |(_, n)| n.clone()),
                None => "none (the story fills it)".into(),
            };
            let mut pick = q.clone();
            egui::ComboBox::from_id_salt(("origin quest", id))
                .selected_text(shown)
                .width(320.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut pick, None, "none (the story fills it)");
                    for (qid, n) in &quests {
                        ui.selectable_value(&mut pick, Some(qid.clone()), n);
                    }
                });
            if pick != q {
                match pick {
                    Some(p) => data.insert("quest".into(), json!(p)),
                    None => data.remove("quest"),
                };
            }
            ui.end_row();
        });
    ui.add_space(4.0);
    if ui
        .button(RichText::new("▶ Play as this origin").color(theme::PLAY))
        .on_hover_text(format!("rpg --origin {id} (Save first to play your edits)"))
        .clicked()
    {
        acts.push(Act::Play("origin".into(), id.to_string()));
    }

    // Checks.
    let found = checks(catalog, data, places);
    head(ui, &format!("CHECKS  {}", found.len()), false);
    if found.is_empty() {
        ui.label(RichText::new("✔ Nothing would break its start").color(theme::PLAY));
    }
    for c in found {
        ui.label(RichText::new(format!("⚠ {c}")).color(theme::WARN));
    }
}

/// Every origin's starting worth as a bar (kit, then purse), this one picked out.
fn worth_strip(ui: &mut egui::Ui, id: &str, rows: &[(String, String, f64, f64)]) {
    let row_h = 17.0;
    let width = ui.available_width().min(1100.0);
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, row_h * rows.len() as f32 + 22.0),
        Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    let top = rows.iter().map(|r| r.2 + r.3).fold(1.0f64, f64::max);
    let left = rect.left() + 170.0;
    let span = rect.right() - left - 90.0;
    painter.text(
        rect.left_top(),
        Align2::LEFT_TOP,
        "Every origin's start in chits: kit, then purse",
        FontId::proportional(11.5),
        theme::TEXT_DIM,
    );
    for (i, (oid, name, kit, purse)) in rows.iter().enumerate() {
        let y = rect.top() + 20.0 + i as f32 * row_h;
        let me = oid == id;
        let col = if me { theme::TEXT } else { theme::TEXT_DIM };
        painter.text(
            pos2(left - 8.0, y + row_h * 0.5),
            Align2::RIGHT_CENTER,
            name,
            FontId::proportional(if me { 13.0 } else { 12.0 }),
            col,
        );
        let kw = span * (*kit / top) as f32;
        let pw = span * (*purse / top) as f32;
        let a = if me { 1.0 } else { 0.45 };
        painter.rect_filled(
            Rect::from_min_size(pos2(left, y + 3.0), vec2(kw, row_h - 6.0)),
            2.0,
            theme::ACCENT.gamma_multiply(a),
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(left + kw, y + 3.0), vec2(pw, row_h - 6.0)),
            2.0,
            GOLD.gamma_multiply(a),
        );
        painter.text(
            pos2(left + kw + pw + 6.0, y + row_h * 0.5),
            Align2::LEFT_CENTER,
            format!("{:.0}", kit + purse),
            FontId::proportional(12.0),
            col,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kits_round_trip_and_checks_count_the_rules() {
        let mut d = Map::new();
        d.insert(
            "kit".into(),
            json!([{"item": "a", "count": 2}, {"item": "a", "count": 0}]),
        );
        d.insert("attributes".into(), json!(["strength", "luck"]));
        d.insert("skills".into(), json!(["athletics"]));
        let kit = kit_of(&d);
        assert_eq!(kit, vec![("a".to_string(), 2), ("a".to_string(), 0)]);
        assert_eq!(kit_json(&kit), d["kit"]);
        let cat = Catalog::default();
        let found = checks(&cat, &d, &[]);
        let has = |s: &str| found.iter().any(|f| f.contains(s));
        assert!(has("\"luck\" is not an attribute"));
        assert!(has("starts 1 skills"));
        assert!(has("kit item \"a\" has no record"));
        assert!(has("count 0"));
        assert!(has("in the kit twice"));
        assert!(has("no story"));
        assert_eq!(clock(5.6), "05:36");
    }
}
