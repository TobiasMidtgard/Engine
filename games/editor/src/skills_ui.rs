//! A skill's own editor in the Records tab's Details: its perk tree as cards along the ranks
//! (one perk at Apprentice, Expert and Ascended, a choice of two at Adept and Master), each
//! editable in place, and "the climb": how many blows, metres or uses take it from where a
//! character starts to each rank, by engine_rpg's own sums (cost `(level + 1)^1.95`, challenge,
//! novelty, rested), next to what a trainer would charge and the character levels the climb
//! gives on the way. The Creation Kit sets a skill's use and improve multipliers as bare numbers
//! in its actor value form and leaves the designer to work out what they mean in play; here
//! the number is shown as play.
//!
//! [`page`] is the Balance view's "Skill trees": every skill's perks and climb in one table.

use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, pos2, vec2};
use engine_rpg::RpgSettings;
use engine_rpg::skills::{challenge, cost};
use engine_rpg::stats::level_cost;
use serde_json::{Map, Value, json};

use crate::records::Catalog;
use crate::records_ui::{Act, DRAFT, RecordsTab};
use crate::theme;

/// The fields this editor shows (the plain field grid leaves them out).
pub const FIELDS: [&str; 3] = ["perks", "branches", "use_mult"];

/// A rank on the tree: its key in `perks`, its name, the level it opens at (0: by
/// breakthrough only) and whether the player chooses one of two there.
pub const TIERS: [(&str, &str, u32, bool); 5] = [
    ("apprentice", "Apprentice", 25, false),
    ("adept", "Adept", 50, true),
    ("expert", "Expert", 75, false),
    ("master", "Master", 100, true),
    ("ascended", "Ascended", 0, false),
];

/// Where a new character starts in a skill: untrained, or one of their origin's two
/// (engine_rpg::origins::ORIGIN_SKILL).
const STARTS: [(u32, &str); 2] = [(0, "untrained (0)"), (10, "an origin's skill (10)")];

/// How familiar what it is used on is: engine_rpg::skills::novelty, a subject never met before
/// teaching double.
const NOVELTY: [(f64, &str); 3] = [
    (2.0, "something new each time (×2)"),
    (1.0, "met once before (×1)"),
    (0.426, "the tenth time running (×0.43)"),
];

const TREE_H: f32 = 176.0;
const CHART_H: f32 = 230.0;
const LINE: Color32 = Color32::from_rgb(0x5f, 0xbf, 0x5a);

/// The editor's choices for the climb, and the perk picked on the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillState {
    /// The skill these choices were made for (they reset on another).
    pub skill: String,
    pub from: u32,
    /// Which of [`ways`] (`usize::MAX`: the skill's usual one, [`usual_way`]).
    pub way: usize,
    pub novelty: f64,
    /// `None`: as hard as the user's level (challenge ×1).
    pub difficulty: Option<f32>,
    /// Experience of one use for skills only scripts teach.
    pub custom_xp: f64,
    pub rested: bool,
    /// The perk being edited: its tier key and which of a choice.
    pub perk: Option<(String, usize)>,
}

impl Default for SkillState {
    fn default() -> Self {
        Self {
            skill: String::new(),
            from: 10,
            way: usize::MAX,
            novelty: 1.0,
            difficulty: None,
            custom_xp: 10.0,
            rested: false,
            perk: Some(("apprentice".into(), 0)),
        }
    }
}

/// One way a skill is taught, as engine_rpg's hooks teach it: `xp` experience per `unit`.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    pub what: String,
    pub unit: String,
    pub xp: f64,
    /// Novelty applies (the hook names what it was used on).
    pub on_something: bool,
    /// A difficulty can be set (scripts' `rpg.use_skill`).
    pub hard: bool,
}

fn way(what: impl Into<String>, unit: &str, xp: f64, on_something: bool) -> Way {
    Way {
        what: what.into(),
        unit: unit.into(),
        xp,
        on_something,
        hard: false,
    }
}

/// The weapons that train `skill` (their own `skill`, else their class's), as (damage, name),
/// weakest first.
pub fn weapons(skill: &str, catalog: &Catalog) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = Vec::new();
    for r in catalog.of_kind("item") {
        let mut data = r.data.clone();
        data.insert("id".into(), json!(r.id));
        let Ok(def) = serde_json::from_value::<engine_rpg::ItemDef>(Value::Object(data)) else {
            continue;
        };
        if def.damage <= 0.0 {
            continue;
        }
        let trains = match &def.skill {
            Some(s) => s.clone(),
            None if def.class == engine::world::combat::ItemClass::None => continue,
            None => engine_rpg::items::class_skill(def.class).to_string(),
        };
        if trains == skill {
            out.push((f64::from(def.damage), def.name.clone()));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    out
}

/// What teaches a skill in play (engine_rpg::hooks), then always "uses" for scripts.
pub fn ways(skill: &str, catalog: &Catalog) -> Vec<Way> {
    let mut out = Vec::new();
    let m = engine_rpg::hooks::MOTION_XP;
    let arms = weapons(skill, catalog);
    if !arms.is_empty() {
        let mut picks = vec![0, arms.len() / 2, arms.len() - 1];
        picks.dedup();
        for i in picks {
            let (d, name) = &arms[i];
            out.push(way(
                format!(
                    "blows landed with a {name} ({} damage)",
                    crate::sheet_ui::short_num(*d)
                ),
                "blows",
                *d,
                true,
            ));
        }
    }
    match skill {
        "shields" => {
            // hooks::blocks: 4 + energy / 20, at most 20.
            out.push(way("light blows blocked (60 J)", "blocks", 7.0, true));
            out.push(way("heavy blows blocked (300 J)", "blocks", 19.0, true));
        }
        "light_armour" | "heavy_armour" => {
            // hooks: half the damage of a physical blow taken.
            out.push(way("hits taken in it (10 damage)", "hits", 5.0, true));
            out.push(way("hits taken in it (30 damage)", "hits", 15.0, true));
        }
        // engine_rpg::hooks::MOTION_XP, experience a metre.
        "athletics" => {
            out.push(way(
                "kilometres sprinted",
                "km",
                1000.0 * f64::from(m.sprint),
                false,
            ));
            out.push(way(
                "kilometres swum",
                "km",
                1000.0 * f64::from(m.swim),
                false,
            ));
        }
        "climbing" => {
            out.push(way("metres climbed up", "m", f64::from(m.climb_up), false));
            out.push(way(
                "metres climbed across",
                "m",
                f64::from(m.climb_across),
                false,
            ));
        }
        "acrobatics" => {
            out.push(way(
                "metres run along walls",
                "m",
                f64::from(m.wall_run),
                false,
            ));
            out.push(way("metres mantled up", "m", f64::from(m.mantle_up), false));
        }
        "sneak" => out.push(way(
            "kilometres crept crouching",
            "km",
            1000.0 * f64::from(m.crouch),
            false,
        )),
        _ => {}
    }
    out.push(Way {
        what: "uses from scripts (rpg.use_skill)".into(),
        unit: "uses".into(),
        xp: 0.0,
        on_something: true,
        hard: true,
    });
    out
}

/// The way a skill is mostly learned: a middling weapon for weapon skills, else the first.
pub fn usual_way(ways: &[Way]) -> usize {
    if ways.iter().filter(|w| w.unit == "blows").count() >= 2 {
        1
    } else {
        0
    }
}

/// Magic skills have branches, and their Adept and Master ranks open branch pairs and the
/// three combined instead of a choice of perks.
pub fn is_magic(data: &Map<String, Value>) -> bool {
    data.get("branches")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
}

fn branch_names(data: &Map<String, Value>) -> Vec<String> {
    data.get("branches")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// The factors on one use besides its own experience.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Factors {
    pub mult: f64,
    pub novelty: f64,
    pub difficulty: Option<f32>,
    pub rested: bool,
}

/// Units of a way (experience `xp` each) to reach each level from `from`: index = level, 0 at
/// and below `from`. Spread evenly, as the game's leftover experience carries over.
pub fn climb(from: u32, xp: f64, f: &Factors, settings: &RpgSettings) -> Vec<f64> {
    let mut out = vec![0.0; 101];
    let mut total = 0.0;
    for l in from.min(100)..100 {
        let per = xp
            * f.mult
            * f64::from(settings.skill_rate)
            * f64::from(challenge(l, f.difficulty))
            * f.novelty
            * if f.rested { 1.1 } else { 1.0 };
        total += f64::from(cost(l, settings)) / per.max(1e-9);
        out[(l + 1) as usize] = total;
    }
    out
}

/// The character level a new character reaches from this climb alone: each point raised gives
/// its new level in character experience (engine_rpg::skills::raise).
pub fn char_level(from: u32, to: u32) -> u32 {
    let (mut level, mut xp) = (1u32, 0.0f32);
    for l in from + 1..=to {
        xp += l as f32;
        while xp >= level_cost(level) {
            xp -= level_cost(level);
            level += 1;
        }
    }
    level
}

/// A trainer from `from` to `to` (they train to 99 at most; Master needs a deed): points,
/// chits (2 for each point of the new level, wiki play/skills.md), and the character levels
/// whose five training points it takes.
pub fn training(from: u32, to: u32) -> (u32, u64, u32) {
    let to = to.min(99);
    if to <= from {
        return (0, 0, 0);
    }
    let points = to - from;
    let chits: u64 = (from + 1..=to).map(|l| 2 * u64::from(l)).sum();
    (points, chits, points.div_ceil(5))
}

pub(crate) fn nice(n: f64) -> String {
    let n = n.round();
    if n >= 10_000.0 {
        let s = format!("{:.0}", n);
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        out
    } else {
        format!("{n:.0}")
    }
}

/// The perk at a tier (the `i`th of a choice), as JSON.
fn perk_at<'a>(data: &'a Map<String, Value>, tier: &str, i: usize) -> Option<&'a Value> {
    let t = data.get("perks")?.get(tier)?;
    match t {
        Value::Array(a) => a.get(i),
        Value::Object(_) if i == 0 => Some(t),
        _ => None,
    }
}

fn text_of(v: Option<&Value>, f: &str) -> String {
    v.and_then(|p| p.get(f))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// Writes one field of the perk at a tier, making the tree, tier and choice as needed.
fn set_perk(data: &mut Map<String, Value>, tier: &str, fork: bool, i: usize, f: &str, s: &str) {
    let perks = data.entry("perks").or_insert_with(|| json!({}));
    if !perks.is_object() {
        *perks = json!({});
    }
    let Some(perks) = perks.as_object_mut() else {
        return;
    };
    let t = perks
        .entry(tier)
        .or_insert_with(|| if fork { json!([]) } else { json!({}) });
    let p = if fork {
        if !t.is_array() {
            *t = json!([]);
        }
        let Some(a) = t.as_array_mut() else {
            return;
        };
        while a.len() <= i {
            a.push(json!({"id": "", "name": "", "text": ""}));
        }
        &mut a[i]
    } else {
        if !t.is_object() {
            *t = json!({});
        }
        t
    };
    if let Some(o) = p.as_object_mut() {
        o.insert(f.into(), json!(s));
    }
}

fn mult_of(data: &Map<String, Value>) -> f64 {
    data.get("use_mult").and_then(Value::as_f64).unwrap_or(1.0)
}

/// The skill's editor, under the Details header.
pub fn editor(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    id: &str,
    data: &mut Map<String, Value>,
    saved: &Map<String, Value>,
    st: &mut SkillState,
) {
    if st.skill != id {
        *st = SkillState {
            skill: id.to_string(),
            ..Default::default()
        };
    }
    let ways = ways(id, catalog);
    if st.way == usize::MAX {
        st.way = usual_way(&ways);
    }
    st.way = st.way.min(ways.len() - 1);
    let mut w = ways[st.way].clone();
    if w.xp == 0.0 {
        w.xp = st.custom_xp;
    }
    let f = Factors {
        mult: mult_of(data),
        novelty: if w.on_something { st.novelty } else { 1.0 },
        difficulty: if w.hard { st.difficulty } else { None },
        rested: st.rested,
    };
    let settings = RpgSettings::default();
    let units = climb(st.from, w.xp, &f, &settings);

    ui.add_space(8.0);
    ui.label(RichText::new("THE TREE").small().color(theme::TEXT_DIM));
    tree(ui, data, saved, st, &units, &w);
    perk_fields(ui, data, saved, st);

    if data.get("branches").and_then(Value::as_array).is_some() {
        ui.add_space(8.0);
        ui.label(RichText::new("BRANCHES").small().color(theme::TEXT_DIM));
        branches(ui, data, saved);
    }

    ui.add_space(10.0);
    ui.label(RichText::new("THE CLIMB").small().color(theme::TEXT_DIM));
    egui::Grid::new(("skill climb", id))
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            ui.label("Learned from");
            egui::ComboBox::from_id_salt(("skill way", id))
                .width(330.0)
                .selected_text(&w.what)
                .show_ui(ui, |ui| {
                    for (i, wy) in ways.iter().enumerate() {
                        ui.selectable_value(&mut st.way, i, &wy.what);
                    }
                });
            ui.end_row();
            if w.hard {
                ui.label("Experience a use");
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut st.custom_xp, 1.0..=60.0).step_by(1.0))
                        .on_hover_text("A lock teaches 10 to 40, a blow its damage");
                    let mut set = st.difficulty.is_some();
                    ui.checkbox(&mut set, "set how hard").on_hover_text(
                        "challenge 2^((difficulty − level) / 25), 0.1 to 2: a thing far above \
                             the skill teaches double, far below almost nothing",
                    );
                    if set != st.difficulty.is_some() {
                        st.difficulty = set.then_some(40.0);
                    }
                    if let Some(d) = st.difficulty.as_mut() {
                        ui.add(egui::Slider::new(d, 0.0..=100.0).step_by(5.0));
                    }
                });
                ui.end_row();
            }
            if w.on_something {
                ui.label("Used on");
                ui.horizontal(|ui| {
                    for (n, label) in NOVELTY {
                        ui.selectable_value(&mut st.novelty, n, label);
                    }
                });
                ui.end_row();
            }
            ui.label("Starting at");
            ui.horizontal(|ui| {
                for (l, label) in STARTS {
                    ui.selectable_value(&mut st.from, l, label);
                }
                ui.checkbox(&mut st.rested, "rested (×1.1)")
                    .on_hover_text("Slept in a bed in the last half day");
            });
            ui.end_row();
            let mut mult = mult_of(data) as f32;
            let was = mult;
            let changed = mult_of(saved) != mult_of(data);
            ui.label(if changed {
                RichText::new("Learn rate").color(DRAFT)
            } else {
                RichText::new("Learn rate")
            })
            .on_hover_text("use_mult: experience against the other skills (1 = the usual)");
            ui.add(
                egui::Slider::new(&mut mult, 0.25..=3.0)
                    .step_by(0.05)
                    .suffix("×"),
            );
            if mult != was {
                data.insert(
                    "use_mult".into(),
                    json!((f64::from(mult) * 100.0).round() / 100.0),
                );
            }
            ui.end_row();
        });

    ui.add_space(6.0);
    chart(ui, id, &ways, st, &f, &settings, &units, &w, saved);
    summary(ui, st, &units, &w);
}

/// The perk cards along the ranks, with how much of the way it takes to open each.
fn tree(
    ui: &mut egui::Ui,
    data: &Map<String, Value>,
    saved: &Map<String, Value>,
    st: &mut SkillState,
    units: &[f64],
    w: &Way,
) {
    let width = ui.available_width().min(1400.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, TREE_H), Sense::hover());
    let painter = ui.painter_at(rect);
    let gap = 26.0;
    let col_w = (width - gap * 4.0) / 5.0;
    let card_h = 70.0;
    let mut prev: Vec<Rect> = Vec::new();
    for (col, (key, name, at, fork)) in TIERS.iter().enumerate() {
        let x = rect.left() + col as f32 * (col_w + gap);
        let head = if *at == 0 {
            format!("{name} · by breakthrough")
        } else if *at <= st.from {
            format!("{name} · {at}")
        } else {
            format!("{name} · {at} · {} {}", nice(units[*at as usize]), w.unit)
        };
        painter.text(
            pos2(x, rect.top() + 2.0),
            Align2::LEFT_TOP,
            head,
            FontId::proportional(12.0),
            theme::TEXT_DIM,
        );
        let top = rect.top() + 22.0;
        let mut cards = Vec::new();
        if *fork && is_magic(data) {
            // Branches instead of a choice of perks (wiki play/progression.md).
            let r = Rect::from_min_size(pos2(x, top + (card_h + 10.0) * 0.5), vec2(col_w, card_h));
            painter.rect(
                r,
                5.0,
                theme::PANEL,
                Stroke::new(1.0, theme::HOVER),
                egui::StrokeKind::Inside,
            );
            let inner = r.shrink2(vec2(8.0, 6.0));
            let (title, text) = if *key == "adept" {
                ("Branch pairs open", "any two of ")
            } else {
                ("All three combine", "the strongest spells of ")
            };
            let g = painter.layout(
                title.into(),
                FontId::proportional(14.0),
                theme::TEXT,
                inner.width(),
            );
            let th = g.size().y;
            painter.galley(inner.min, g, theme::TEXT);
            let g = painter.layout(
                format!("{text}{}", branch_names(data).join(", ")),
                FontId::proportional(11.5),
                theme::TEXT_DIM,
                inner.width(),
            );
            painter.galley(
                pos2(inner.left(), inner.top() + th + 2.0),
                g,
                theme::TEXT_DIM,
            );
            cards.push(r);
        }
        let n = if !*fork {
            1
        } else if is_magic(data) {
            0
        } else {
            2
        };
        for i in 0..n {
            let y = if *fork {
                top + i as f32 * (card_h + 10.0)
            } else {
                top + (card_h + 10.0) * 0.5
            };
            let r = Rect::from_min_size(pos2(x, y), vec2(col_w, card_h));
            let p = perk_at(data, key, i);
            let pname = text_of(p, "name");
            let ptext = text_of(p, "text");
            let edited = p != perk_at(saved, key, i);
            let picked = st.perk.as_ref() == Some(&(key.to_string(), i));
            let resp = ui.interact(r, ui.id().with(("perk card", *key, i)), Sense::click());
            if resp.clicked() {
                st.perk = Some((key.to_string(), i));
            }
            let stroke = if picked {
                Stroke::new(2.0, theme::ACCENT)
            } else if edited {
                Stroke::new(1.5, DRAFT)
            } else if pname.is_empty() {
                Stroke::new(1.5, theme::WARN)
            } else {
                Stroke::new(1.0, theme::HOVER)
            };
            let fill = if resp.hovered() {
                theme::HOVER
            } else {
                theme::WIDGET
            };
            painter.rect(r, 5.0, fill, stroke, egui::StrokeKind::Inside);
            let inner = r.shrink2(vec2(8.0, 6.0));
            let title = if pname.is_empty() {
                "unnamed".to_string()
            } else {
                pname
            };
            let tcol = if edited { DRAFT } else { theme::TEXT };
            let g = painter.layout(title, FontId::proportional(14.0), tcol, inner.width());
            let th = g.size().y;
            painter.galley(inner.min, g, tcol);
            if !ptext.is_empty() {
                let g = painter.layout(
                    ptext,
                    FontId::proportional(11.5),
                    theme::TEXT_DIM,
                    inner.width(),
                );
                let clip =
                    Rect::from_min_max(pos2(inner.left(), inner.top() + th + 2.0), inner.max);
                painter
                    .with_clip_rect(clip)
                    .galley(clip.min, g, theme::TEXT_DIM);
            }
            cards.push(r);
        }
        for a in &prev {
            for b in &cards {
                painter.line_segment(
                    [pos2(a.right(), a.center().y), pos2(b.left(), b.center().y)],
                    Stroke::new(1.2, theme::TEXT_DIM.gamma_multiply(0.6)),
                );
            }
        }
        prev = cards;
    }
}

/// The picked perk's id, name and text.
fn perk_fields(
    ui: &mut egui::Ui,
    data: &mut Map<String, Value>,
    saved: &Map<String, Value>,
    st: &SkillState,
) {
    let Some((key, i)) = st.perk.clone() else {
        return;
    };
    let Some((_, name, _, fork)) = TIERS.iter().find(|t| t.0 == key) else {
        return;
    };
    let p = perk_at(data, &key, i).cloned();
    let s = perk_at(saved, &key, i).cloned();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let which = if *fork {
            format!("{name} perk, choice {}", i + 1)
        } else {
            format!("{name} perk")
        };
        ui.label(RichText::new(which).strong());
        for (f, width) in [("name", 180.0), ("id", 130.0), ("text", 520.0)] {
            let mut v = text_of(p.as_ref(), f);
            let edited = v != text_of(s.as_ref(), f);
            ui.label(if edited {
                RichText::new(f).color(DRAFT)
            } else {
                theme::dim(f)
            });
            if ui
                .add(egui::TextEdit::singleline(&mut v).desired_width(width))
                .changed()
            {
                set_perk(data, &key, *fork, i, f, &v);
            }
        }
    });
}

/// A magic skill's four branches, each editable.
fn branches(ui: &mut egui::Ui, data: &mut Map<String, Value>, saved: &Map<String, Value>) {
    let list: Vec<String> = data
        .get("branches")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let before: Vec<String> = saved
        .get("branches")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let mut out = list.clone();
    ui.horizontal_wrapped(|ui| {
        for (i, b) in out.iter_mut().enumerate() {
            let edited = before.get(i) != Some(b);
            let resp = ui.add(egui::TextEdit::singleline(b).desired_width(150.0));
            if edited {
                ui.painter().rect_stroke(
                    resp.rect,
                    3.0,
                    Stroke::new(1.5, DRAFT),
                    egui::StrokeKind::Outside,
                );
            }
        }
    });
    if out != list {
        data.insert("branches".into(), json!(out));
    }
}

/// Units to each level, with the other ways faint and the ranks marked.
#[allow(clippy::too_many_arguments)]
fn chart(
    ui: &mut egui::Ui,
    id: &str,
    ways: &[Way],
    st: &SkillState,
    f: &Factors,
    settings: &RpgSettings,
    units: &[f64],
    w: &Way,
    saved: &Map<String, Value>,
) {
    let width = ui.available_width().min(1400.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, CHART_H), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, theme::PANEL);
    let plot = Rect::from_min_max(rect.min + vec2(70.0, 30.0), rect.max - vec2(16.0, 28.0));
    let saved_mult = mult_of(saved);
    let saved_units = ((saved_mult - f.mult).abs() > 1e-6).then(|| {
        climb(
            st.from,
            w.xp,
            &Factors {
                mult: saved_mult,
                ..*f
            },
            settings,
        )
    });
    let top = units[100]
        .max(saved_units.as_ref().map_or(0.0, |u| u[100]))
        .max(1.0);
    let x_of = |l: f64| plot.left() + plot.width() * (l / 100.0) as f32;
    let y_of = |u: f64| plot.bottom() - plot.height() * (u / top) as f32;
    // Ranks.
    for (_, name, at, _) in TIERS.iter().filter(|t| t.2 > 0) {
        let x = x_of(f64::from(*at));
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.0, theme::HOVER),
        );
        painter.text(
            pos2(x - 4.0, plot.bottom() + 4.0),
            Align2::RIGHT_TOP,
            *name,
            FontId::proportional(11.5),
            theme::TEXT_DIM,
        );
    }
    for frac in [0.0, 0.5, 1.0] {
        let y = y_of(top * frac);
        painter.text(
            pos2(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            nice(top * frac),
            FontId::proportional(11.5),
            theme::TEXT_DIM,
        );
    }
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 6.0),
        Align2::LEFT_TOP,
        &w.unit,
        FontId::proportional(11.5),
        theme::TEXT_DIM,
    );
    let line = |painter: &egui::Painter, u: &[f64], stroke: Stroke| {
        let pts: Vec<_> = (st.from..=100)
            .map(|l| {
                pos2(
                    x_of(f64::from(l)),
                    y_of(u[l as usize]).max(plot.top() - 6.0),
                )
            })
            .collect();
        painter.add(egui::Shape::line(pts, stroke));
    };
    // The same way at the saved learn rate, when it was changed.
    if let Some(u) = &saved_units {
        line(&painter, u, Stroke::new(1.5, theme::TEXT_DIM));
        let x = x_of(100.0);
        painter.text(
            pos2(x - 10.0, y_of(u[100]) - 2.0),
            Align2::RIGHT_BOTTOM,
            format!("saved ×{saved_mult}"),
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
    }
    // The other ways of the same unit, faint.
    for (i, o) in ways.iter().enumerate() {
        if i == st.way || o.unit != w.unit || o.xp == 0.0 {
            continue;
        }
        let u = climb(st.from, o.xp, f, settings);
        line(&painter, &u, Stroke::new(1.0, LINE.gamma_multiply(0.35)));
    }
    line(&painter, units, Stroke::new(2.5, LINE));
    for (_, _, at, _) in TIERS.iter().filter(|t| t.2 > st.from) {
        let p = pos2(x_of(f64::from(*at)), y_of(units[*at as usize]));
        painter.circle_filled(p, 4.0, LINE);
        painter.text(
            p + vec2(-6.0, -6.0),
            Align2::RIGHT_BOTTOM,
            nice(units[*at as usize]),
            FontId::proportional(12.5),
            theme::TEXT,
        );
    }
    let _ = id;
}

/// The climb in sentences: to each rank, a trainer instead, the character levels it gives.
fn summary(ui: &mut egui::Ui, st: &SkillState, units: &[f64], w: &Way) {
    let rank = |at: u32| -> String {
        if at <= st.from {
            "already".into()
        } else {
            format!("{} {}", nice(units[at as usize]), w.unit)
        }
    };
    ui.add_space(4.0);
    ui.label(format!(
        "From {}: Apprentice after {}, Adept after {}, Expert after {}, Master after {} ({}).",
        st.from,
        rank(25),
        rank(50),
        rank(75),
        rank(100),
        w.what
    ));
    let (points, chits, levels) = training(st.from, 49);
    if points > 0 {
        ui.label(theme::dim(format!(
            "A trainer instead: {} to 49 is {points} points, {} chits ({} marks) and {points} \
             hours, using the training points of {levels} character levels.",
            st.from,
            nice(chits as f64),
            nice(chits as f64 / 10.0)
        )));
    }
    ui.label(theme::dim(format!(
        "This climb alone raises a new character to level {} by Apprentice, {} by Expert and {} \
         by Master (every point raised gives its new level in character experience).",
        char_level(st.from, 25),
        char_level(st.from, 75),
        char_level(st.from, 100)
    )));
}

/// The Balance view's "Skill trees": every skill's perks, and its climb by its first way.
pub fn page(ui: &mut egui::Ui, catalog: &Catalog, tab: &mut RecordsTab, acts: &mut Vec<Act>) {
    let settings = RpgSettings::default();
    let mut skills: Vec<(String, String, Map<String, Value>, bool)> = catalog
        .of_kind("skill")
        .map(|r| {
            let key = (r.kind.clone(), r.id.clone());
            let draft = tab.drafts.get(&key);
            (
                r.id.clone(),
                r.label(),
                draft.cloned().unwrap_or_else(|| r.data.clone()),
                draft.is_some(),
            )
        })
        .collect();
    skills.sort_by_key(|s| {
        (
            s.2.get("order").and_then(Value::as_i64).unwrap_or(i64::MAX),
            s.0.clone(),
        )
    });
    let missing: usize = skills
        .iter()
        .map(|s| {
            TIERS
                .iter()
                .filter(|t| !(t.3 && is_magic(&s.2)))
                .map(|(k, _, _, fork)| {
                    (0..if *fork { 2 } else { 1 })
                        .filter(|i| text_of(perk_at(&s.2, k, *i), "name").is_empty())
                        .count()
                })
                .sum::<usize>()
        })
        .sum();
    ui.label(theme::dim(format!(
        "{} skills, {} perks{}. The climb is from an origin's 10, by the way each is mostly learned (a \
         middling weapon for weapon skills), on things met before. Click a skill to edit it.",
        skills.len(),
        skills
            .iter()
            .map(|s| if is_magic(&s.2) { 3 } else { 7 })
            .sum::<usize>(),
        if missing > 0 {
            format!(", {missing} without a name")
        } else {
            String::new()
        }
    )));
    ui.add_space(4.0);
    egui::ScrollArea::both()
        .id_salt("skill trees")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("skill trees grid")
                .striped(true)
                .spacing([14.0, 5.0])
                .show(ui, |ui| {
                    for h in [
                        "Skill",
                        "Group",
                        "Apprentice",
                        "Adept (one of)",
                        "Expert",
                        "Master (one of)",
                        "Ascended",
                        "Learned from",
                        "To Apprentice",
                        "To Master",
                    ] {
                        ui.label(RichText::new(h).small().color(theme::TEXT_DIM));
                    }
                    ui.end_row();
                    let mut group = String::new();
                    for (id, name, data, edited) in &skills {
                        let g = data.get("group").and_then(Value::as_str).unwrap_or("");
                        let first = g != group;
                        group = g.to_string();
                        let label = if *edited {
                            RichText::new(format!("⏺ {name}")).color(DRAFT)
                        } else {
                            RichText::new(name.as_str()).strong()
                        };
                        if ui.link(label).clicked() {
                            acts.push(Act::Select("skill".into(), id.clone()));
                        }
                        ui.label(if first {
                            RichText::new(g).color(theme::TEXT)
                        } else {
                            theme::dim(g)
                        });
                        for (k, _, _, fork) in TIERS {
                            if fork && is_magic(data) {
                                ui.add(
                                    egui::Label::new(theme::dim(if k == "adept" {
                                        "branch pairs"
                                    } else {
                                        "all three"
                                    }))
                                    .extend(),
                                );
                                continue;
                            }
                            let names: Vec<RichText> = (0..if fork { 2 } else { 1 })
                                .map(|i| {
                                    let n = text_of(perk_at(data, k, i), "name");
                                    if n.is_empty() {
                                        RichText::new("unnamed").color(theme::WARN)
                                    } else {
                                        RichText::new(n)
                                    }
                                })
                                .collect();
                            ui.vertical(|ui| {
                                for n in names {
                                    ui.add(egui::Label::new(n).extend());
                                }
                            });
                        }
                        let ways = ways(id, catalog);
                        let w = &ways[usual_way(&ways)];
                        if w.xp > 0.0 {
                            let f = Factors {
                                mult: mult_of(data),
                                novelty: 1.0,
                                difficulty: None,
                                rested: false,
                            };
                            let u = climb(10, w.xp, &f, &settings);
                            ui.label(theme::dim(&w.what));
                            ui.label(format!("{} {}", nice(u[25]), w.unit));
                            ui.label(format!("{} {}", nice(u[100]), w.unit));
                        } else {
                            ui.label(theme::dim("scripts only"));
                            ui.label(theme::dim("—"));
                            ui.label(theme::dim("—"));
                        }
                        ui.end_row();
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_climb_follows_the_games_sums() {
        let s = RpgSettings::default();
        let f = Factors {
            mult: 1.0,
            novelty: 1.0,
            difficulty: None,
            rested: false,
        };
        // One experience a use: the units are the experience itself.
        let u = climb(10, 1.0, &f, &s);
        let want: f64 = (10..25).map(|l| f64::from(cost(l, &s))).sum();
        assert!((u[25] - want).abs() < 1e-6, "{} vs {want}", u[25]);
        assert_eq!(u[10], 0.0);
        // Novelty and learn rate divide; ten experience a use takes a tenth the uses.
        let u2 = climb(
            10,
            10.0,
            &Factors {
                novelty: 2.0,
                mult: 0.5,
                ..f
            },
            &s,
        );
        assert!((u2[100] - u[100] / 10.0).abs() < 1e-6);
        // A thing far above the skill teaches double, capped.
        let hard = climb(
            0,
            1.0,
            &Factors {
                difficulty: Some(100.0),
                ..f
            },
            &s,
        );
        assert!(hard[50] < climb(0, 1.0, &f, &s)[50]);
        // Training: 10 to 49 is 39 points, 2 chits per point of the new level.
        let (p, c, l) = training(10, 49);
        assert_eq!((p, l), (39, 8));
        assert_eq!(c, (11..=49).map(|l| 2 * l as u64).sum::<u64>());
        assert!(char_level(10, 100) > char_level(10, 25));
    }

    #[test]
    fn perks_are_written_into_their_tier() {
        let mut d = Map::new();
        set_perk(&mut d, "adept", true, 1, "name", "Shieldmate");
        set_perk(&mut d, "expert", false, 0, "name", "Disarm");
        assert_eq!(text_of(perk_at(&d, "adept", 1), "name"), "Shieldmate");
        assert_eq!(text_of(perk_at(&d, "adept", 0), "name"), "");
        assert_eq!(text_of(perk_at(&d, "expert", 0), "name"), "Disarm");
        assert!(perk_at(&d, "expert", 1).is_none());
    }
}
