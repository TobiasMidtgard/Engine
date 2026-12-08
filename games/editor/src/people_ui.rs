//! The people editor inside the Records tab: a person record's day (the NPC module's
//! `days::Schedule`) as a 24-hour timeline whose blocks are dragged to move and stretched by
//! their edges (the way a calendar or a sequencer edits time), each block's activity, spots,
//! room, weekdays and rain rule, their home, work and haunt picked from the places the game
//! knows, and their look with colour swatches. Above the table, everyone's day on one chart
//! with an hour cursor: who is where at 19:00 (The Sims' and Stardew Valley's schedule views,
//! and the gap plan's "see NPC days drawn on the map").
//!
//! It edits the record's JSON in place, so fields this editor doesn't know stay as they were.

use std::collections::BTreeSet;
use std::path::Path;

use egui::{Align2, Color32, FontId, RichText, Sense, Stroke, vec2};
use serde_json::{Map, Value, json};

use crate::records::{self, Catalog};
use crate::theme;

/// The activities of `engine_npc::days::Activity`, as serde writes them.
pub const ACTIVITIES: [&str; 8] = [
    "sleep", "eat", "work", "inn", "worship", "wander", "shelter", "guard",
];

/// `engine_world::SpotKind`'s named kinds (and `{"other": …}` for the rest).
pub const SPOTS: [&str; 12] = [
    "bed",
    "chair",
    "stall",
    "counter",
    "anvil",
    "hearth",
    "workbench",
    "field",
    "altar",
    "post",
    "lean",
    "well",
];

/// Fields of a person that name a place.
pub const PLACE_FIELDS: [&str; 3] = ["home", "work", "at"];

pub fn activity_color(a: &str) -> Color32 {
    match a {
        "sleep" => Color32::from_rgb(0x4b, 0x5e, 0xa8),
        "eat" => Color32::from_rgb(0xc9, 0x8a, 0x2e),
        "work" => Color32::from_rgb(0x3d, 0x8b, 0x4f),
        "inn" => Color32::from_rgb(0xa8, 0x50, 0x5e),
        "worship" => Color32::from_rgb(0x8e, 0x6b, 0xbf),
        "shelter" => Color32::from_rgb(0x3e, 0x7f, 0x9e),
        "guard" => Color32::from_rgb(0xb0, 0x45, 0x3a),
        _ => Color32::from_rgb(0x6b, 0x74, 0x80),
    }
}

fn hours(b: &Value) -> (f32, f32) {
    let f = |k: &str| b.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    (f("from"), f("to"))
}

fn activity(b: &Value) -> &str {
    b.get("activity")
        .and_then(Value::as_str)
        .unwrap_or("wander")
}

/// A block's stretches of the day: one, or two when it wraps past midnight.
pub fn segments(from: f32, to: f32) -> Vec<(f32, f32)> {
    if (to - from).abs() < 1e-4 {
        vec![(0.0, 24.0)]
    } else if to > from {
        vec![(from, to)]
    } else {
        vec![(from, 24.0), (0.0, to)]
    }
}

fn clock(h: f32) -> String {
    let h = h.rem_euclid(24.0);
    let m = ((h.fract()) * 60.0).round() as u32;
    let (h, m) = if m == 60 {
        (h as u32 + 1, 0)
    } else {
        (h as u32, m)
    };
    format!("{:02}:{:02}", h % 24, m)
}

fn snap(h: f32) -> f32 {
    ((h * 4.0).round() / 4.0).clamp(0.0, 24.0)
}

/// Whether a block runs at hour `h` (on any weekday it is set for).
pub fn covers(from: f32, to: f32, h: f32) -> bool {
    segments(from, to).iter().any(|(a, b)| h >= *a && h < *b)
}

/// Blocks of a day that never run: at every hour they cover, a block listed before them runs.
pub fn dead_blocks(day: &Value) -> Vec<usize> {
    let Ok(schedule) = serde_json::from_value::<engine_npc::days::Schedule>(day.clone()) else {
        return Vec::new();
    };
    let week = u64::from(schedule.week.max(1));
    let mut wins = vec![0usize; schedule.blocks.len()];
    for d in 0..week {
        for q in 0..96 {
            if let Some(i) = schedule.block_at(f64::from(q) / 4.0 + 0.125, d) {
                wins[i] += 1;
            }
        }
    }
    (0..wins.len()).filter(|i| wins[*i] == 0).collect()
}

/// The fix for a block that never runs: moved up to just above the block that hides it, the
/// lowest place where it gets hours of its own. The block's new place, the block it now sits
/// above, and the changed day.
pub fn dead_block_fix(day: &Value, block: usize) -> Option<(usize, String, Value)> {
    let blocks = day.get("blocks")?.as_array()?;
    if block >= blocks.len() {
        return None;
    }
    for to in (0..block).rev() {
        let mut list = blocks.clone();
        let b = list.remove(block);
        list.insert(to, b);
        let mut fixed = day.clone();
        fixed["blocks"] = Value::Array(list);
        if !dead_blocks(&fixed).contains(&to) {
            let above = &blocks[to];
            let (f, t) = hours(above);
            return Some((
                to,
                format!("{} {}-{}", activity(above), clock(f), clock(t)),
                fixed,
            ));
        }
    }
    None
}

/// A block in a line of text: "eat 05:00-06:00".
pub fn block_text(day: &Value, block: usize) -> String {
    day.get("blocks")
        .and_then(|b| b.get(block))
        .map(|b| {
            let (f, t) = hours(b);
            format!("{} {}-{}", activity(b), clock(f), clock(t))
        })
        .unwrap_or_default()
}

/// Problems with a day, read the way engine_npc reads it ([`Schedule::block_at`]: at any hour
/// the first listed block that runs wins, so a later block overlapping an earlier one is an
/// override, not a mistake). A problem is what the NPC module can't read, hours outside 0 to
/// 24, and a block that never runs because earlier blocks take all its hours. Hours no block
/// covers are not one: the module spends them wandering near home.
///
/// [`Schedule::block_at`]: engine_npc::days::Schedule::block_at
pub fn day_problems(day: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let schedule = match serde_json::from_value::<engine_npc::days::Schedule>(day.clone()) {
        Ok(s) => s,
        Err(e) => {
            out.push(format!("day: the NPC module can't read it: {e}"));
            return out;
        }
    };
    let blocks = day
        .get("blocks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for (i, a) in blocks.iter().enumerate() {
        let (af, at) = hours(a);
        if !(0.0..=24.0).contains(&af) || !(0.0..=24.0).contains(&at) {
            out.push(format!("day: block {} has hours outside 0 to 24", i + 1));
        }
    }
    if schedule.blocks.is_empty() {
        return out;
    }
    let week = u64::from(schedule.week.max(1));
    for i in dead_blocks(day) {
        let b = &blocks[i];
        let runs = (0..week)
            .any(|d| (0..96).any(|q| schedule.blocks[i].runs(f64::from(q) / 4.0 + 0.125, d)));
        out.push(if runs {
            format!(
                "day: block {} ({}) never runs: blocks listed before it take all its hours",
                i + 1,
                activity(b)
            )
        } else {
            format!(
                "day: block {} ({}) never runs: none of its days is in the {week}-day week",
                i + 1,
                activity(b)
            )
        });
    }
    out
}

/// Place ids people can be at: the places files' ids, and every place people records name.
pub fn known_places(root: &Path, catalog: &Catalog) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for dir in records::script_folders(root) {
        for p in records::files_with(&dir.join("places"), &["places"]) {
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            // JSON with // comments.
            let clean: String = text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            if let Ok(v) = serde_json::from_str::<Value>(&clean) {
                for place in v
                    .get("places")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if let Some(id) = place.get("id").and_then(Value::as_str) {
                        out.insert(id.to_string());
                    }
                }
            }
        }
    }
    for kind in records::PEOPLE_KINDS {
        for r in catalog.of_kind(kind) {
            for f in PLACE_FIELDS {
                if let Some(s) = r.data.get(f).and_then(Value::as_str)
                    && !s.is_empty()
                {
                    out.insert(s.to_string());
                }
            }
            let blocks = r.data.get("day").and_then(|d| d.get("blocks"));
            for b in blocks.and_then(Value::as_array).into_iter().flatten() {
                if let Some(s) = b.get("room").and_then(Value::as_str)
                    && !s.is_empty()
                {
                    out.insert(s.to_string());
                }
            }
        }
    }
    out.into_iter().collect()
}

/// The day the game gives someone whose record has no `day` of its own but names a home or a
/// work place (engine_npc's `Schedule::for_trade`, from their role), and the trade it read
/// from the role, with its article ("an innkeeper"). `None` when the record has a day, the quests bring them in, or it names
/// neither home nor work.
pub fn trade_day(data: &Map<String, Value>) -> Option<(Value, String)> {
    if data.contains_key("day") || data.get("spawn").and_then(Value::as_str) == Some("story") {
        return None;
    }
    let s = |f: &str| data.get(f).and_then(Value::as_str).unwrap_or("");
    let (home, work) = (s("home"), s("work"));
    if home.is_empty() && work.is_empty() {
        return None;
    }
    let role = if s("role").is_empty() {
        s("title")
    } else {
        s("role")
    };
    let day = engine_npc::days::Schedule::for_trade(role, home, work);
    let trade = format!("{:?}", engine_npc::trades::Trade::of(role)).to_lowercase();
    let a = if trade.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    Some((serde_json::to_value(day).ok()?, format!("{a} {trade}")))
}

/// A place: pick one the game knows, or type a new one.
pub fn place_picker(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    places: &[String],
) {
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(value)
                .desired_width(200.0)
                .hint_text("place or room"),
        );
        egui::ComboBox::from_id_salt(("place", salt))
            .selected_text("")
            .width(24.0)
            .height(320.0)
            .show_ui(ui, |ui| {
                for p in places {
                    if ui.selectable_label(value == p, p).clicked() {
                        *value = p.clone();
                    }
                }
            })
            .response
            .on_hover_text("Places from the places files and other people's records");
    });
}

/// One person's day: the timeline, then the chosen block's settings. True if it changed.
pub fn day_editor(
    ui: &mut egui::Ui,
    person: &str,
    day: &mut Value,
    places: &[String],
    selected: &mut Option<usize>,
) {
    if !day.is_object() {
        *day = json!({"week": 7, "blocks": []});
    }
    let week = day
        .get("week")
        .and_then(Value::as_u64)
        .unwrap_or(7)
        .clamp(1, 14);
    let Some(blocks) = day
        .as_object_mut()
        .map(|o| o.entry("blocks").or_insert_with(|| json!([])))
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    if selected.is_some_and(|i| i >= blocks.len()) {
        *selected = None;
    }
    timeline(ui, person, blocks, selected, true, 70.0);
    ui.horizontal(|ui| {
        if ui
            .button("➕ Block")
            .on_hover_text("An hour of wandering after the last block")
            .clicked()
        {
            let start = blocks
                .iter()
                .map(|b| hours(b).1)
                .fold(12.0f32, f32::max)
                .min(23.0);
            blocks
                .push(json!({"from": start, "to": (start + 1.0).min(24.0), "activity": "wander"}));
            *selected = Some(blocks.len() - 1);
        }
        if let Some(i) = *selected
            && ui.button("🗑 Delete block").clicked()
        {
            blocks.remove(i);
            *selected = None;
        }
        ui.label(theme::dim(
            "Drag a block to move it, its edges to change its hours; quarter hours.",
        ));
    });
    let Some(i) = *selected else {
        return;
    };
    let b = &mut blocks[i];
    if !b.is_object() {
        *b = json!({});
    }
    let before = b.clone();
    block_settings(ui, person, i, week, b, places);
    // Writing a default the record left out is no change.
    if norm_block(&before) == norm_block(b) {
        *b = before;
    }
}

/// A block with its defaults written out, for telling a real change from a spelled-out default.
fn norm_block(b: &Value) -> Value {
    let mut o = b.as_object().cloned().unwrap_or_default();
    o.entry("activity").or_insert(json!("wander"));
    for (k, empty) in [
        ("room", json!("")),
        ("spots", json!([])),
        ("days", json!([])),
        ("shelter_in_rain", json!(false)),
    ] {
        if o.get(k) == Some(&empty) {
            o.remove(k);
        }
    }
    for k in ["from", "to"] {
        if let Some(h) = o.get(k).and_then(Value::as_f64) {
            o.insert(k.into(), json!(h));
        }
    }
    Value::Object(o)
}

fn block_settings(
    ui: &mut egui::Ui,
    person: &str,
    i: usize,
    week: u64,
    b: &mut Value,
    places: &[String],
) {
    let Some(o) = b.as_object_mut() else {
        return;
    };
    egui::Frame::new()
        .fill(theme::WIDGET)
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            egui::Grid::new(("block", person, i))
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Activity");
                    let mut act = o
                        .get("activity")
                        .and_then(Value::as_str)
                        .unwrap_or("wander")
                        .to_string();
                    ui.horizontal_wrapped(|ui| {
                        for a in ACTIVITIES {
                            let on = act == a;
                            let text = RichText::new(crate::inspector::pretty(a)).color(if on {
                                theme::BG
                            } else {
                                theme::TEXT
                            });
                            let fill = if on { activity_color(a) } else { theme::PANEL };
                            if ui.add(egui::Button::new(text).fill(fill)).clicked() {
                                act = a.to_string();
                            }
                        }
                    });
                    o.insert("activity".into(), Value::String(act));
                    ui.end_row();

                    ui.label("Hours");
                    ui.horizontal(|ui| {
                        for k in ["from", "to"] {
                            let mut h = o.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                            ui.label(theme::dim(k));
                            if ui
                                .add(
                                    egui::DragValue::new(&mut h)
                                        .range(0.0..=24.0)
                                        .speed(0.05)
                                        .custom_formatter(|v, _| clock(v as f32)),
                                )
                                .changed()
                            {
                                o.insert(k.into(), json!(snap(h)));
                            }
                        }
                    });
                    ui.end_row();

                    ui.label("Room");
                    let mut room = o
                        .get("room")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    place_picker(ui, (person, i, "room"), &mut room, places);
                    if room.is_empty() {
                        o.remove("room");
                    } else {
                        o.insert("room".into(), Value::String(room));
                    }
                    ui.end_row();

                    ui.label("Spots");
                    let mut spots: Vec<Value> = o
                        .get("spots")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    ui.horizontal_wrapped(|ui| {
                        for s in SPOTS {
                            let v = if s == "well" {
                                json!({"other": "well"})
                            } else {
                                Value::String(s.into())
                            };
                            let on = spots.contains(&v);
                            if ui
                                .selectable_label(on, crate::inspector::pretty(s))
                                .clicked()
                            {
                                if on {
                                    spots.retain(|x| *x != v);
                                } else {
                                    spots.push(v);
                                }
                            }
                        }
                        for other in spots
                            .iter()
                            .filter_map(|x| x.get("other").and_then(Value::as_str))
                        {
                            if other != "well" {
                                ui.label(RichText::new(other).color(theme::ACCENT));
                            }
                        }
                    });
                    if spots.is_empty() {
                        o.remove("spots");
                    } else {
                        o.insert("spots".into(), Value::Array(spots));
                    }
                    ui.end_row();

                    ui.label("Days")
                        .on_hover_text("Only on these days of the week; none chosen: every day");
                    let mut days: Vec<u64> = o
                        .get("days")
                        .and_then(Value::as_array)
                        .map(|d| d.iter().filter_map(Value::as_u64).collect())
                        .unwrap_or_default();
                    ui.horizontal_wrapped(|ui| {
                        for d in 0..week {
                            let on = days.contains(&d);
                            if ui.selectable_label(on, format!("Day {}", d + 1)).clicked() {
                                if on {
                                    days.retain(|x| *x != d);
                                } else {
                                    days.push(d);
                                    days.sort();
                                }
                            }
                        }
                        if days.is_empty() {
                            ui.label(theme::dim("every day"));
                        }
                    });
                    if days.is_empty() {
                        o.remove("days");
                    } else {
                        o.insert("days".into(), json!(days));
                    }
                    ui.end_row();

                    ui.label("In rain");
                    let mut rain = o
                        .get("shelter_in_rain")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if ui.checkbox(&mut rain, "goes under a roof").changed() {
                        if rain {
                            o.insert("shelter_in_rain".into(), Value::Bool(true));
                        } else {
                            o.remove("shelter_in_rain");
                        }
                    }
                    ui.end_row();
                });
        });
}

/// A day drawn over 24 hours; `edit` lets blocks be dragged and picked.
pub fn timeline(
    ui: &mut egui::Ui,
    person: &str,
    blocks: &mut [Value],
    selected: &mut Option<usize>,
    edit: bool,
    height: f32,
) -> egui::Response {
    let w = ui.available_width().max(240.0);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, height + if edit { 16.0 } else { 0.0 }),
        Sense::click(),
    );
    let track = egui::Rect::from_min_size(rect.min, vec2(w, height));
    let x = |h: f32| track.left() + h / 24.0 * w;
    let p = ui.painter();
    p.rect_filled(track, 3.0, Color32::from_rgb(0x18, 0x19, 0x1c));
    // Free hours: hatched (the NPC wanders near home then).
    for q in 0..96 {
        let h = q as f32 / 4.0 + 0.125;
        if !blocks.iter().any(|b| {
            let (f, t) = hours(b);
            covers(f, t, h)
        }) {
            let r = egui::Rect::from_min_max(
                egui::pos2(x(q as f32 / 4.0), track.top()),
                egui::pos2(x(q as f32 / 4.0 + 0.25), track.bottom()),
            );
            p.rect_filled(r, 0.0, Color32::from_rgb(0x22, 0x23, 0x27));
        }
    }
    for h in 0..=24 {
        let major = h % 6 == 0;
        p.line_segment(
            [
                egui::pos2(x(h as f32), track.top()),
                egui::pos2(x(h as f32), track.bottom()),
            ],
            Stroke::new(
                1.0,
                if major {
                    Color32::from_rgb(0x44, 0x46, 0x4c)
                } else {
                    Color32::from_rgb(0x2a, 0x2b, 0x30)
                },
            ),
        );
        if edit && h % 3 == 0 && h < 24 {
            p.text(
                egui::pos2(x(h as f32) + 3.0, track.bottom() + 2.0),
                Align2::LEFT_TOP,
                format!("{h:02}:00"),
                FontId::proportional(11.5),
                theme::TEXT_DIM,
            );
        }
    }
    let mut changed: Option<(usize, f32, f32)> = None;
    // Last listed first: where blocks overlap, the one the game picks (the first listed that
    // runs) is drawn on top and takes the pointer.
    for (i, b) in blocks.iter().enumerate().rev() {
        let (from, to) = hours(b);
        let act = activity(b);
        let color = activity_color(act);
        let room = b.get("room").and_then(Value::as_str).unwrap_or("");
        let rain = b
            .get("shelter_in_rain")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let days = b.get("days").and_then(Value::as_array).map_or(0, Vec::len);
        let is_sel = *selected == Some(i);
        for (s, (a, z)) in segments(from, to).into_iter().enumerate() {
            let r = egui::Rect::from_min_max(
                egui::pos2(x(a) + 1.0, track.top() + 3.0),
                egui::pos2(x(z) - 1.0, track.bottom() - 3.0),
            );
            if r.width() <= 0.0 {
                continue;
            }
            let fill = if days > 0 {
                color.gamma_multiply(0.6)
            } else {
                color
            };
            p.rect_filled(r, 3.0, fill);
            if is_sel {
                p.rect_stroke(
                    r,
                    3.0,
                    Stroke::new(2.0, Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
            }
            let clip = p.with_clip_rect(r.shrink(4.0));
            let mut label = crate::inspector::pretty(act);
            if height >= 40.0 {
                if !room.is_empty() {
                    clip.text(
                        r.left_top() + vec2(6.0, 22.0),
                        Align2::LEFT_TOP,
                        room,
                        FontId::proportional(11.5),
                        Color32::from_white_alpha(200),
                    );
                }
                let mut tags = Vec::new();
                if rain {
                    tags.push("☔".to_string());
                }
                if days > 0 {
                    tags.push(format!("{days} days"));
                }
                if !tags.is_empty() {
                    clip.text(
                        r.left_bottom() + vec2(6.0, -4.0),
                        Align2::LEFT_BOTTOM,
                        tags.join(" "),
                        FontId::proportional(11.0),
                        Color32::from_white_alpha(190),
                    );
                }
                label = format!("{label}  {}–{}", clock(from), clock(to));
            }
            clip.text(
                r.left_top() + vec2(6.0, 4.0),
                Align2::LEFT_TOP,
                label,
                FontId::proportional(if height >= 40.0 { 13.0 } else { 11.5 }),
                Color32::WHITE,
            );
            if !edit {
                continue;
            }
            // Body: move; edges: stretch.
            let id = ui.id().with(("block", person, i, s));
            let body = ui.interact(r.shrink2(vec2(6.0, 0.0)), id, Sense::click_and_drag());
            if body.clicked() || body.drag_started() {
                *selected = Some(i);
            }
            if body.drag_started() {
                ui.data_mut(|d| d.insert_temp(id, (from, to)));
            }
            if body.dragged()
                && let (Some(origin), Some(pos)) = (
                    ui.input(|i| i.pointer.press_origin()),
                    body.interact_pointer_pos(),
                )
            {
                let (f0, t0): (f32, f32) = ui.data(|d| d.get_temp(id)).unwrap_or((from, to));
                let shift = ((pos.x - origin.x) / w * 24.0 * 4.0).round() / 4.0;
                changed = Some((
                    i,
                    (f0 + shift).rem_euclid(24.0),
                    (t0 + shift).rem_euclid(24.0),
                ));
            }
            body.on_hover_cursor(egui::CursorIcon::Grab);
            for (edge, at) in [(0, r.left()), (1, r.right())] {
                let er = egui::Rect::from_center_size(
                    egui::pos2(at, r.center().y),
                    vec2(10.0, r.height()),
                );
                let e = ui
                    .interact(er, id.with(edge), Sense::drag())
                    .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                if e.dragged()
                    && let Some(pos) = e.interact_pointer_pos()
                {
                    *selected = Some(i);
                    let h = snap((pos.x - track.left()) / w * 24.0);
                    // Which end of the block this edge of this stretch is.
                    let is_start = edge == 0 && (a - from).abs() < 1e-4;
                    let is_end = edge == 1 && ((z - to).abs() < 1e-4 || (to == 0.0 && z == 24.0));
                    if is_start {
                        changed = Some((i, h, to));
                    } else if is_end {
                        changed = Some((i, from, h));
                    }
                }
            }
        }
    }
    if let Some((i, f, t)) = changed
        && let Some(o) = blocks[i].as_object_mut()
    {
        o.insert("from".into(), json!(snap(f) % 24.0));
        o.insert(
            "to".into(),
            json!(if snap(t) == 0.0 { 24.0 } else { snap(t) }),
        );
    }
    resp
}

/// What a person does at hour `h` (the first block that runs then, ignoring weekdays).
pub fn doing_at(day: Option<&Value>, h: f32) -> Option<(String, String)> {
    let blocks = day?.get("blocks")?.as_array()?;
    let every = |b: &&Value| {
        b.get("days")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty)
    };
    // A block for every day first, then one for some days only.
    let pick = blocks
        .iter()
        .filter(every)
        .find(|b| covers(hours(b).0, hours(b).1, h))
        .or_else(|| blocks.iter().find(|b| covers(hours(b).0, hours(b).1, h)))?;
    let mut act = activity(pick).to_string();
    if !every(&pick) {
        act.push_str(" (some days)");
    }
    Some((
        act,
        pick.get("room")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    ))
}

/// Everyone's day on one chart, with an hour cursor. Returns the person clicked.
pub fn days_chart(
    ui: &mut egui::Ui,
    people: &[(String, String, Map<String, Value>)],
    hour: &mut f32,
) -> Option<(String, String)> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.label("At");
        ui.add(
            egui::Slider::new(hour, 0.0..=23.75)
                .step_by(0.25)
                .custom_formatter(|v, _| clock(v as f32)),
        );
        ui.add_space(12.0);
        for a in ACTIVITIES {
            let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
            ui.painter().rect_filled(r, 2.0, activity_color(a));
            ui.label(theme::dim(crate::inspector::pretty(a)));
        }
    });
    ui.add_space(4.0);
    let name_w = 190.0;
    let doing_w = 260.0;
    // The hours along the top, over the rows' tracks.
    ui.horizontal(|ui| {
        ui.allocate_exact_size(vec2(name_w, 16.0), Sense::hover());
        let width = (ui.available_width() - doing_w).max(200.0);
        let (r, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
        for h in (0..24).step_by(3) {
            let x = r.left() + h as f32 / 24.0 * r.width();
            ui.painter().text(
                egui::pos2(x + 3.0, r.center().y),
                Align2::LEFT_CENTER,
                format!("{h:02}:00"),
                FontId::proportional(11.5),
                theme::TEXT_DIM,
            );
        }
        let cx = r.left() + *hour / 24.0 * r.width();
        ui.painter().text(
            egui::pos2(cx, r.center().y),
            Align2::CENTER_CENTER,
            clock(*hour),
            FontId::proportional(12.0),
            Color32::from_rgb(0xf5, 0xc5, 0x4a),
        );
    });
    egui::ScrollArea::vertical()
        .id_salt("people days")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (kind, id, data) in people {
                ui.horizontal(|ui| {
                    let name = data.get("name").and_then(Value::as_str).unwrap_or(id);
                    let mut role = crate::inspector::pretty(
                        data.get("role")
                            .or(data.get("title"))
                            .and_then(Value::as_str)
                            .unwrap_or(""),
                    );
                    let stand_in = data.get("stand_in").and_then(Value::as_bool) == Some(true);
                    if stand_in {
                        role.push_str("  · stand-in name");
                    }
                    let (nr, nresp) = ui.allocate_exact_size(vec2(name_w, 26.0), Sense::click());
                    ui.painter().text(
                        nr.left_center() + vec2(4.0, -6.0),
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(13.5),
                        theme::TEXT,
                    );
                    ui.painter().text(
                        nr.left_center() + vec2(4.0, 7.0),
                        Align2::LEFT_CENTER,
                        role,
                        FontId::proportional(11.0),
                        if stand_in {
                            Color32::from_rgb(0xc9, 0xa2, 0x3c)
                        } else {
                            theme::TEXT_DIM
                        },
                    );
                    if nresp.clicked() {
                        clicked = Some((kind.clone(), id.clone()));
                    }
                    let mut blocks: Vec<Value> = data
                        .get("day")
                        .and_then(|d| d.get("blocks"))
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let width = (ui.available_width() - doing_w).max(200.0);
                    // Someone the quests bring in has no day of their own.
                    let story = data.get("spawn").and_then(Value::as_str) == Some("story");
                    if let Some((day, trade)) = trade_day(data) {
                        let mut blocks: Vec<Value> = day
                            .get("blocks")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        let r = ui
                            .allocate_ui(vec2(width, 26.0), |ui| {
                                ui.multiply_opacity(0.45);
                                timeline(ui, id, &mut blocks, &mut None, false, 26.0)
                            })
                            .inner;
                        if r.clicked() {
                            clicked = Some((kind.clone(), id.clone()));
                        }
                        let cx = r.rect.left() + *hour / 24.0 * r.rect.width();
                        ui.painter().line_segment(
                            [
                                egui::pos2(cx, r.rect.top() - 2.0),
                                egui::pos2(cx, r.rect.bottom() + 2.0),
                            ],
                            Stroke::new(2.0, Color32::from_rgb(0xf5, 0xc5, 0x4a)),
                        );
                        let doing = match doing_at(Some(&day), *hour) {
                            Some((a, room)) if room.is_empty() => crate::inspector::pretty(&a),
                            Some((a, room)) => {
                                format!("{} · {room}", crate::inspector::pretty(&a))
                            }
                            None => "free · near home".into(),
                        };
                        ui.label(theme::dim(format!("{doing}  ({trade}'s day)")))
                            .on_hover_text(
                                "No day in the record: the game gives them the day of their \
                                 trade, read from their role, home and work",
                            );
                        return;
                    }
                    if data.get("day").is_none() {
                        let (r, resp) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
                        ui.painter()
                            .rect_filled(r.shrink2(vec2(0.0, 3.0)), 3.0, theme::WIDGET);
                        ui.painter().text(
                            r.left_center() + vec2(10.0, 0.0),
                            Align2::LEFT_CENTER,
                            if story {
                                "No day of their own: the quests bring them in"
                            } else {
                                "No day yet"
                            },
                            FontId::proportional(12.0),
                            theme::TEXT_DIM,
                        );
                        if resp.clicked() {
                            clicked = Some((kind.clone(), id.clone()));
                        }
                        ui.label(theme::dim(if story {
                            "where the story puts them"
                        } else {
                            ""
                        }));
                        return;
                    }
                    let r = ui
                        .allocate_ui(vec2(width, 26.0), |ui| {
                            timeline(ui, id, &mut blocks, &mut None, false, 26.0)
                        })
                        .inner;
                    if r.clicked() {
                        clicked = Some((kind.clone(), id.clone()));
                    }
                    // The hour cursor.
                    let cx = r.rect.left() + *hour / 24.0 * r.rect.width();
                    ui.painter().line_segment(
                        [
                            egui::pos2(cx, r.rect.top() - 2.0),
                            egui::pos2(cx, r.rect.bottom() + 2.0),
                        ],
                        Stroke::new(2.0, Color32::from_rgb(0xf5, 0xc5, 0x4a)),
                    );
                    let text = match doing_at(data.get("day"), *hour) {
                        Some((a, room)) if room.is_empty() => crate::inspector::pretty(&a),
                        Some((a, room)) => format!("{} · {room}", crate::inspector::pretty(&a)),
                        None => "free · near home".into(),
                    };
                    ui.label(RichText::new(text).color(theme::TEXT));
                });
            }
        });
    clicked
}

/// A person's look: seed with a reroll, sex and age, the outfit's colours as swatches.
pub fn look_editor(ui: &mut egui::Ui, person: &str, look: &mut Value) {
    let before = look.clone();
    if !look.is_object() {
        *look = json!({});
    }
    look_fields(ui, person, look);
    let norm = |v: &Value| {
        let mut o = v.as_object().cloned().unwrap_or_default();
        if o.get("headgear") == Some(&json!("none")) {
            o.remove("headgear");
        }
        if o.get("outfit") == Some(&json!({})) {
            o.remove("outfit");
        }
        Value::Object(o)
    };
    if norm(&before) == norm(look) {
        *look = before;
    }
}

fn look_fields(ui: &mut egui::Ui, person: &str, look: &mut Value) {
    let Some(o) = look.as_object_mut() else {
        return;
    };
    egui::Grid::new(("look", person))
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label("Seed");
            ui.horizontal(|ui| {
                // No seed (or 0): the game takes one from the id (games/rpg people.rs, PersonDef::seed).
                let own = o.get("seed").and_then(Value::as_u64).filter(|s| *s != 0);
                let mut seed = own.unwrap_or(crate::records::hash_str(person) & 0xff_ffff);
                if ui.add(egui::DragValue::new(&mut seed)).changed() {
                    o.insert("seed".into(), json!(seed));
                }
                if ui
                    .button("🎲")
                    .on_hover_text("Another face from the same rules")
                    .clicked()
                {
                    let next = crate::records::hash_str(&format!("{person}{seed}")) % 1_000_000;
                    o.insert("seed".into(), json!(next));
                }
                if own.is_none() {
                    ui.label(theme::dim("from the id")).on_hover_text(
                        "No seed in the record: the game makes this one from the id",
                    );
                }
            });
            ui.end_row();
            ui.label("Sex");
            let mut sex = o.get("sex").and_then(Value::as_f64).unwrap_or(0.5) as f32;
            if ui
                .add(egui::Slider::new(&mut sex, 0.0..=1.0).text("0 female · 1 male"))
                .changed()
            {
                o.insert("sex".into(), json!((sex * 100.0).round() / 100.0));
            }
            ui.end_row();
            ui.label("Age");
            ui.horizontal(|ui| {
                let mut age: Vec<f64> = o
                    .get("age")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_f64).collect())
                    .unwrap_or_default();
                age.resize(2, 30.0);
                let mut changed = false;
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut age[0])
                            .range(1.0..=110.0)
                            .fixed_decimals(0),
                    )
                    .changed();
                ui.label("to");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut age[1])
                            .range(1.0..=110.0)
                            .fixed_decimals(0),
                    )
                    .changed();
                if changed {
                    o.insert(
                        "age".into(),
                        json!([age[0].round(), age[1].max(age[0]).round()]),
                    );
                }
            });
            ui.end_row();
            let mut outfit = o.get("outfit").cloned().unwrap_or_else(|| json!({}));
            if let Some(of) = outfit.as_object_mut() {
                let keys: Vec<String> = of.keys().cloned().collect();
                for k in keys {
                    ui.label(theme::dim(crate::inspector::pretty(&k)));
                    let v = of.get_mut(&k).expect("listed");
                    match v {
                        Value::Array(c) if is_color(&k, c) => {
                            color_edit(ui, c);
                        }
                        Value::String(s) => {
                            ui.add(egui::TextEdit::singleline(s).desired_width(160.0));
                        }
                        other => {
                            ui.label(other.to_string());
                        }
                    }
                    ui.end_row();
                }
            }
            o.insert("outfit".into(), outfit);
            ui.label("Headgear");
            let mut hg = o
                .get("headgear")
                .and_then(Value::as_str)
                .unwrap_or("none")
                .to_string();
            ui.add(egui::TextEdit::singleline(&mut hg).desired_width(160.0));
            o.insert("headgear".into(), Value::String(hg));
            ui.end_row();
        });
}

/// A colour of 3 or 4 numbers in 0..1, as a swatch with a picker.
/// A colour field: named "...color" or "accent", three or four numbers from 0 to 1.
pub fn is_color(name: &str, c: &[Value]) -> bool {
    (name.ends_with("color") || name.ends_with("colour") || name == "accent")
        && (3..=4).contains(&c.len())
        && c.iter()
            .all(|v| v.as_f64().is_some_and(|f| (0.0..=1.0).contains(&f)))
}

pub fn color_edit(ui: &mut egui::Ui, c: &mut [Value]) {
    let mut rgb = [0.0f32; 3];
    for (i, v) in c.iter().take(3).enumerate() {
        rgb[i] = v.as_f64().unwrap_or(0.0) as f32;
    }
    // Stored linear; the swatch shows it as seen.
    let before = rgb;
    ui.horizontal(|ui| {
        ui.color_edit_button_rgb(&mut rgb);
        ui.label(theme::dim(format!(
            "{:.2} {:.2} {:.2}",
            rgb[0], rgb[1], rgb[2]
        )));
    });
    if rgb != before {
        for (i, v) in rgb.iter().enumerate() {
            c[i] = json!(((*v as f64) * 1000.0).round() / 1000.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_wrap_midnight_and_overlaps_are_found() {
        assert_eq!(segments(22.0, 6.0), [(22.0, 24.0), (0.0, 6.0)]);
        assert!(covers(22.0, 6.0, 2.0) && !covers(22.0, 6.0, 12.0));
        let ok = json!({"week": 7, "blocks": [
            {"from": 22, "to": 6, "activity": "sleep", "room": "yard.farmhouse"},
            {"from": 7, "to": 12, "activity": "work", "spots": ["workbench"]},
            {"from": 12, "to": 13, "activity": "eat", "days": [0, 1]},
            {"from": 12, "to": 14, "activity": "inn", "days": [2]},
        ]});
        assert!(day_problems(&ok).is_empty(), "{:?}", day_problems(&ok));
        // An earlier block overriding a later one is how days are written: no problem.
        let over = json!({"blocks": [
            {"from": 6, "to": 18, "activity": "worship", "days": [6]},
            {"from": 0, "to": 0, "activity": "work"},
        ]});
        assert!(day_problems(&over).is_empty(), "{:?}", day_problems(&over));
        let bad = json!({"blocks": [
            {"from": 22, "to": 6, "activity": "sleep"},
            {"from": 23, "to": 5, "activity": "work"},
            {"from": 6, "to": 20, "activity": "work"},
        ]});
        assert_eq!(
            day_problems(&bad),
            ["day: block 2 (work) never runs: blocks listed before it take all its hours"]
        );
        // Breakfast under the night's sleep: moved above it, it gets its hour.
        let hidden = json!({"blocks": [
            {"from": 22, "to": 6, "activity": "sleep"},
            {"from": 5, "to": 6, "activity": "eat"},
            {"from": 6, "to": 18, "activity": "guard"},
        ]});
        assert_eq!(dead_blocks(&hidden), [1]);
        let (to, above, fixed) = dead_block_fix(&hidden, 1).unwrap();
        assert_eq!((to, above.as_str()), (0, "sleep 22:00-06:00"));
        assert!(dead_blocks(&fixed).is_empty());
        assert_eq!(fixed["blocks"][0]["activity"], "eat");
        assert_eq!(block_text(&hidden, 1), "eat 05:00-06:00");
        let unreadable = json!({"blocks": [{"from": 1, "to": 2, "activity": "juggle"}]});
        assert!(day_problems(&unreadable)[0].contains("can't read"));
        assert_eq!(
            doing_at(Some(&ok), 9.5),
            Some(("work".to_string(), String::new()))
        );
        assert_eq!(clock(6.25), "06:15");
    }
}
