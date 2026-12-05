//! A notice's own editor in the Records tab's Details, and the Balance view's "Trainers".
//!
//! A notice is shown on its board the way the game's `rpg_notices` screen draws it (games/rpg
//! notices.rs): a wooden board, parchment sheets each a little askew with a red pin, the sort
//! as WANTED / WORK / NEWS / NOTICE, the title, the text without its STAND-IN mark, the reward
//! in ascents, marks and chits, who put it up, and Take it on jobs and bounties. The notice
//! being edited is picked out; another sheet opens that notice. Its fields are edited beside
//! the board, and checks name a board that is no place, a quest with no file, and a job or
//! bounty that gives nothing.
//!
//! [`trainers_page`] lists every person who trains (engine_rpg::world::Trainer: skills and a
//! rank that caps them at 49, 74, 99 or 100), what a full course costs from an origin's 10
//! (2 chits for each point of the new level, an hour a point, five points a character level)
//! and which skills nobody in the world teaches yet.

use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, pos2, vec2};
use serde_json::{Map, Value, json};

use crate::records::Catalog;
use crate::records_ui::{Act, DRAFT, RecordsTab};
use crate::theme;

/// The fields this editor shows (the plain field grid leaves them out).
pub const FIELDS: [&str; 7] = ["board", "sort", "title", "text", "from", "reward", "quest"];

const SORTS: [(&str, &str); 4] = [
    ("job", "Work"),
    ("bounty", "Wanted"),
    ("notice", "Notice"),
    ("news", "News"),
];

const WOOD: Color32 = Color32::from_rgb(0x5a, 0x3b, 0x22);
const WOOD_EDGE: Color32 = Color32::from_rgb(0x3a, 0x24, 0x14);
const PAPER: Color32 = Color32::from_rgb(0xe9, 0xdc, 0xbc);
const INK: Color32 = Color32::from_rgb(0x2b, 0x22, 0x18);
const INK_DIM: Color32 = Color32::from_rgb(0x6a, 0x5a, 0x46);
const BAD_INK: Color32 = Color32::from_rgb(0x8a, 0x2a, 0x1c);
const GOOD_INK: Color32 = Color32::from_rgb(0x2f, 0x5e, 0x2a);

fn text(d: &Map<String, Value>, f: &str) -> String {
    d.get(f).and_then(Value::as_str).unwrap_or("").to_string()
}

/// engine_rpg::items::money_text.
pub fn money(chits: u64) -> String {
    engine_rpg::items::money_text(chits)
}

/// What would go wrong with a notice.
pub fn checks(
    catalog: &Catalog,
    data: &Map<String, Value>,
    places: &[(String, String)],
) -> Vec<String> {
    let mut out = Vec::new();
    let board = text(data, "board");
    if board.is_empty() {
        out.push("hangs on no board".into());
    } else if !places.is_empty() && !places.iter().any(|(p, _)| *p == board) {
        out.push(format!(
            "its board \"{board}\" is no place in the places files"
        ));
    }
    let sort = text(data, "sort");
    if !SORTS.iter().any(|(s, _)| *s == sort) {
        out.push(format!(
            "sort \"{sort}\" is none of job, bounty, notice, news (the game shows it as NOTICE)"
        ));
    }
    if data.contains_key("kind") {
        out.push(
            "has a field \"kind\", which the records read as its record kind: use \"sort\"".into(),
        );
    }
    let quest = data.get("quest").and_then(Value::as_str);
    if let Some(q) = quest
        && catalog.get("quest", q).is_none()
    {
        out.push(format!("quest \"{q}\" has no file yet"));
    }
    let reward = data.get("reward").and_then(Value::as_u64).unwrap_or(0);
    if matches!(sort.as_str(), "job" | "bounty") && quest.is_none() && reward == 0 {
        out.push("can be taken but starts no quest and offers nothing".into());
    }
    if text(data, "title").is_empty() {
        out.push("has no title".into());
    }
    if text(data, "text").starts_with("STAND-IN") {
        out.push("text is still a stand-in".into());
    }
    out
}

/// The notice's editor, under the Details header.
pub fn editor(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    id: &str,
    data: &mut Map<String, Value>,
    saved: &Map<String, Value>,
    places: &[(String, String)],
    acts: &mut Vec<Act>,
) {
    let board = text(data, "board");
    let board_name = places
        .iter()
        .find(|(p, _)| *p == board)
        .map_or(board.clone(), |(_, n)| n.clone());
    // Everything on the same board, this one as edited.
    let mut sheets: Vec<(String, Map<String, Value>)> = catalog
        .of_kind("notice")
        .filter(|r| r.id == id || text(&r.data, "board") == board)
        .map(|r| {
            (
                r.id.clone(),
                if r.id == id {
                    data.clone()
                } else {
                    r.data.clone()
                },
            )
        })
        .collect();
    if !sheets.iter().any(|(s, _)| s == id) {
        sheets.push((id.to_string(), data.clone()));
    }
    ui.add_space(8.0);
    ui.label(
        RichText::new(format!(
            "ON THE BOARD AT {}  ({} notices; click one to open it)",
            board_name.to_uppercase(),
            sheets.len()
        ))
        .small()
        .color(theme::TEXT_DIM),
    );
    if let Some(open) = board_view(ui, id, &board_name, &sheets) {
        acts.push(Act::Select("notice".into(), open));
    }

    // Its fields.
    let edited = |data: &Map<String, Value>, f: &str| data.get(f) != saved.get(f);
    let name = |f: &str, e: bool| {
        if e {
            RichText::new(f).color(DRAFT)
        } else {
            RichText::new(f)
        }
    };
    ui.add_space(8.0);
    egui::Grid::new(("notice fields", id))
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label(name("Sort", edited(data, "sort")));
            ui.horizontal(|ui| {
                let mut sort = text(data, "sort");
                for (s, label) in SORTS {
                    ui.selectable_value(&mut sort, s.to_string(), label);
                }
                if sort != text(data, "sort") {
                    data.insert("sort".into(), json!(sort));
                }
                ui.label(theme::dim("work and wanted can be taken"));
            });
            ui.end_row();
            for (f, label, lines) in [
                ("title", "Title", 1),
                ("text", "Text", 4),
                ("from", "Put up by", 1),
            ] {
                ui.label(name(label, edited(data, f)));
                let mut v = text(data, f);
                let resp = if lines > 1 {
                    ui.add(
                        egui::TextEdit::multiline(&mut v)
                            .desired_rows(lines)
                            .desired_width(560.0),
                    )
                } else {
                    ui.add(egui::TextEdit::singleline(&mut v).desired_width(560.0))
                };
                if resp.changed() {
                    data.insert(f.into(), json!(v));
                }
                ui.end_row();
            }
            ui.label(name("Reward", edited(data, "reward")));
            ui.horizontal(|ui| {
                let mut r = data.get("reward").and_then(Value::as_u64).unwrap_or(0);
                if ui
                    .add(
                        egui::DragValue::new(&mut r)
                            .range(0..=100_000)
                            .suffix(" chits"),
                    )
                    .changed()
                {
                    data.insert("reward".into(), json!(r));
                }
                ui.label(theme::dim(if r > 0 {
                    format!("= {}", money(r))
                } else {
                    "none".into()
                }));
            });
            ui.end_row();
            ui.label(name("Board", edited(data, "board")));
            let mut pick = board.clone();
            egui::ComboBox::from_id_salt(("notice board", id))
                .selected_text(format!("{board_name}  ·  {board}"))
                .width(320.0)
                .height(400.0)
                .show_ui(ui, |ui| {
                    for (p, n) in places {
                        ui.selectable_value(&mut pick, p.clone(), format!("{n}  ·  {p}"));
                    }
                });
            if pick != board {
                data.insert("board".into(), json!(pick));
            }
            ui.end_row();
            ui.label(name("Starts quest", edited(data, "quest")));
            let q = data.get("quest").and_then(Value::as_str).map(String::from);
            let mut pick = q.clone();
            let quests: Vec<(String, String)> = catalog
                .of_kind("quest")
                .map(|r| (r.id.clone(), r.label()))
                .collect();
            egui::ComboBox::from_id_salt(("notice quest", id))
                .selected_text(match &q {
                    Some(qid) => quests
                        .iter()
                        .find(|(x, _)| x == qid)
                        .map_or(format!("{qid} (no file yet)"), |(_, n)| n.clone()),
                    None => "none".into(),
                })
                .width(320.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut pick, None, "none");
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
    ui.label(theme::dim(format!(
        "Taking it is a `take` of notice.{id} and sets the fact notice_{id}_taken; the story pins \
         and takes down notices with game.notice."
    )));
    let found = checks(catalog, data, places);
    ui.add_space(6.0);
    ui.label(
        RichText::new(format!("CHECKS  {}", found.len()))
            .small()
            .color(theme::TEXT_DIM),
    );
    if found.is_empty() {
        ui.label(RichText::new("✔ Nothing wrong with it").color(theme::PLAY));
    }
    for c in found {
        ui.label(RichText::new(format!("⚠ {c}")).color(theme::WARN));
    }
}

/// The board with its sheets; returns another notice when its sheet was clicked.
fn board_view(
    ui: &mut egui::Ui,
    id: &str,
    board_name: &str,
    sheets: &[(String, Map<String, Value>)],
) -> Option<String> {
    let width = ui.available_width().min(1180.0);
    let sheet_w = 250.0;
    let gap = 22.0;
    let per_row = (((width - 60.0 + gap) / (sheet_w + gap)).floor() as usize).max(1);
    let painter_probe = ui.painter().clone();
    // Lay out each sheet's text first to know its height.
    let galleys: Vec<_> = sheets
        .iter()
        .map(|(_, d)| {
            let body = text(d, "text").trim_start_matches("STAND-IN. ").to_string();
            let inner = sheet_w - 36.0;
            (
                painter_probe.layout(text(d, "title"), FontId::proportional(20.0), INK, inner),
                painter_probe.layout(body, FontId::proportional(14.5), INK, inner),
            )
        })
        .collect();
    let heights: Vec<f32> = sheets
        .iter()
        .zip(&galleys)
        .map(|((_, d), (t, b))| {
            let reward = d.get("reward").and_then(Value::as_u64).unwrap_or(0) > 0;
            let take = matches!(text(d, "sort").as_str(), "job" | "bounty");
            44.0 + t.size().y
                + 6.0
                + b.size().y
                + if reward { 24.0 } else { 0.0 }
                + 22.0
                + if take { 34.0 } else { 0.0 }
        })
        .collect();
    let rows = sheets.len().div_ceil(per_row);
    let row_h: Vec<f32> = (0..rows)
        .map(|r| {
            heights[r * per_row..((r + 1) * per_row).min(heights.len())]
                .iter()
                .copied()
                .fold(0.0, f32::max)
        })
        .collect();
    let total_h = 70.0 + row_h.iter().sum::<f32>() + gap * rows.saturating_sub(1) as f32 + 30.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, total_h), Sense::hover());
    let painter = ui.painter_at(rect.expand(4.0));
    // The roof and the board.
    let roof = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 18.0));
    painter.rect_filled(roof, 3.0, WOOD_EDGE);
    let board = Rect::from_min_max(pos2(rect.left() + 8.0, roof.bottom()), rect.max);
    painter.rect(
        board,
        6.0,
        WOOD,
        Stroke::new(6.0, WOOD_EDGE),
        egui::StrokeKind::Inside,
    );
    // Planks.
    let mut y = board.top() + 34.0;
    while y < board.bottom() - 10.0 {
        painter.line_segment(
            [pos2(board.left() + 8.0, y), pos2(board.right() - 8.0, y)],
            Stroke::new(1.0, WOOD_EDGE.gamma_multiply(0.5)),
        );
        y += 34.0;
    }
    painter.text(
        pos2(board.center().x, board.top() + 22.0),
        Align2::CENTER_CENTER,
        format!("{board_name} notices"),
        FontId::proportional(20.0),
        PAPER,
    );
    let mut clicked = None;
    let used_w = per_row.min(sheets.len()) as f32 * (sheet_w + gap) - gap;
    let x0 = board.center().x - used_w * 0.5;
    let mut top = board.top() + 50.0;
    for (r, h) in row_h.iter().enumerate() {
        for c in 0..per_row {
            let i = r * per_row + c;
            let Some((sid, d)) = sheets.get(i) else {
                break;
            };
            // A little askew, as in the game (tilt by offset; egui text does not rotate).
            let dy = [-3.0_f32, 4.0, -1.0, 5.0, -2.0, 2.0][i % 6];
            let r_sheet = Rect::from_min_size(
                pos2(x0 + c as f32 * (sheet_w + gap), top + dy),
                vec2(sheet_w, heights[i]),
            );
            let me = sid == id;
            let resp = ui.interact(r_sheet, ui.id().with(("sheet", sid)), Sense::click());
            if resp.clicked() && !me {
                clicked = Some(sid.clone());
            }
            painter.rect_filled(
                r_sheet.translate(vec2(4.0, 6.0)),
                2.0,
                Color32::from_black_alpha(110),
            );
            painter.rect(
                r_sheet,
                2.0,
                PAPER,
                if me {
                    Stroke::new(3.0, DRAFT)
                } else if resp.hovered() {
                    Stroke::new(2.0, theme::ACCENT)
                } else {
                    Stroke::NONE
                },
                egui::StrokeKind::Outside,
            );
            painter.circle(
                pos2(r_sheet.center().x, r_sheet.top() + 8.0),
                6.0,
                BAD_INK,
                Stroke::new(1.0, Color32::from_black_alpha(90)),
            );
            let (label, col) = match text(d, "sort").as_str() {
                "bounty" => ("WANTED", BAD_INK),
                "job" => ("WORK", GOOD_INK),
                "news" => ("NEWS", INK_DIM),
                _ => ("NOTICE", INK_DIM),
            };
            let mut y = r_sheet.top() + 20.0;
            let x = r_sheet.left() + 18.0;
            painter.text(
                pos2(x, y),
                Align2::LEFT_TOP,
                label,
                FontId::proportional(12.0),
                col,
            );
            y += 20.0;
            let (t, b) = &galleys[i];
            painter.galley(pos2(x, y), t.clone(), INK);
            y += t.size().y + 6.0;
            painter.galley(pos2(x, y), b.clone(), INK);
            y += b.size().y + 6.0;
            let reward = d.get("reward").and_then(Value::as_u64).unwrap_or(0);
            if reward > 0 {
                painter.text(
                    pos2(x, y),
                    Align2::LEFT_TOP,
                    format!("Reward: {}", money(reward)),
                    FontId::proportional(14.5),
                    BAD_INK,
                );
                y += 24.0;
            }
            painter.text(
                pos2(x, y),
                Align2::LEFT_TOP,
                format!("— {}", text(d, "from")),
                FontId::proportional(13.0),
                INK_DIM,
            );
            y += 22.0;
            if matches!(text(d, "sort").as_str(), "job" | "bounty") {
                let btn = Rect::from_min_size(pos2(r_sheet.right() - 96.0, y), vec2(78.0, 26.0));
                painter.rect_filled(btn, 4.0, Color32::from_rgb(0x3a, 0x30, 0x22));
                painter.text(
                    btn.center(),
                    Align2::CENTER_CENTER,
                    "Take it",
                    FontId::proportional(13.0),
                    Color32::from_rgb(0xe8, 0xc8, 0x7a),
                );
            }
        }
        top += h + gap;
    }
    clicked
}

/// The Balance view's "Trainers": who trains what, how far, at what cost, and what nobody
/// teaches.
pub fn trainers_page(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    tab: &mut RecordsTab,
    acts: &mut Vec<Act>,
) {
    let mut trainers: Vec<(String, String, String, Vec<String>, u64)> = Vec::new();
    for kind in crate::records::PEOPLE_KINDS {
        for r in catalog.of_kind(kind) {
            let d = tab
                .drafts
                .get(&(r.kind.clone(), r.id.clone()))
                .unwrap_or(&r.data);
            let Some(t) = d.get("trainer") else {
                continue;
            };
            let skills: Vec<String> = t
                .get("skills")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let rank = t.get("rank").and_then(Value::as_u64).unwrap_or(1);
            let place = ["work", "at"]
                .iter()
                .map(|f| text(d, f))
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            trainers.push((r.kind.clone(), r.id.clone(), place, skills, rank));
        }
    }
    let cap = |rank: u64| {
        engine_rpg::world::Trainer {
            skills: Vec::new(),
            rank: rank as u8,
        }
        .cap()
    };
    let rank_name = |rank: u64| match rank {
        0 | 1 => "Apprentice",
        2 => "Adept",
        3 => "Expert",
        _ => "Master",
    };
    let taught: std::collections::BTreeSet<&str> = trainers
        .iter()
        .flat_map(|t| t.3.iter().map(String::as_str))
        .collect();
    let skills: Vec<(String, String)> = catalog
        .of_kind("skill")
        .map(|r| (r.id.clone(), r.label()))
        .collect();
    let untaught: Vec<&str> = skills
        .iter()
        .filter(|(id, _)| !taught.contains(id.as_str()))
        .map(|(_, n)| n.as_str())
        .collect();
    ui.label(theme::dim(format!(
        "{} trainers teach {} of the {} skills. A course is from an origin's 10 to the \
         trainer's cap: 2 chits for each point of the new level, an hour a point, five points \
         a character level. Click a trainer to open them.",
        trainers.len(),
        taught.len(),
        skills.len()
    )));
    ui.add_space(6.0);
    egui::Grid::new("trainers grid")
        .striped(true)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for h in [
                "Trainer", "Where", "Rank", "Teaches", "Up to", "Course", "Hours", "Levels",
            ] {
                ui.label(RichText::new(h).small().color(theme::TEXT_DIM));
            }
            ui.end_row();
            for (kind, id, place, skills, rank) in &trainers {
                let name = catalog.get(kind, id).map_or(id.clone(), |r| r.label());
                if ui.link(RichText::new(name).strong()).clicked() {
                    acts.push(Act::Select(kind.clone(), id.clone()));
                }
                ui.label(theme::dim(place));
                ui.label(rank_name(*rank));
                let names: Vec<String> = skills
                    .iter()
                    .map(|s| catalog.get("skill", s).map_or(s.clone(), |r| r.label()))
                    .collect();
                ui.label(names.join(", "));
                let c = cap(*rank);
                ui.label(c.to_string());
                let (points, chits, levels) = crate::skills_ui::training(10, c);
                ui.label(format!("{} a skill", money(chits)));
                ui.label(format!("{points}"));
                ui.label(format!("{levels}"));
                ui.end_row();
            }
        });
    ui.add_space(10.0);
    ui.label(
        RichText::new(format!("NOBODY TEACHES ({})", untaught.len()))
            .small()
            .color(theme::TEXT_DIM),
    );
    ui.label(RichText::new(untaught.join(", ")).color(theme::WARN));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_name_what_would_go_wrong() {
        let mut d = Map::new();
        d.insert("board".into(), json!("nowhere"));
        d.insert("sort".into(), json!("job"));
        d.insert("kind".into(), json!("job"));
        d.insert("text".into(), json!("STAND-IN. Hands wanted"));
        let places = vec![("halfbell".to_string(), "Halfbell".to_string())];
        let found = checks(&Catalog::default(), &d, &places);
        let has = |s: &str| found.iter().any(|f| f.contains(s));
        assert!(has("is no place"));
        assert!(has("use \"sort\""));
        assert!(has("offers nothing"));
        assert!(has("no title"));
        assert!(has("stand-in"));
        assert_eq!(money(40), "4 marks");
        assert_eq!(money(125), "1 ascent 2 marks 5 chits");
    }
}
