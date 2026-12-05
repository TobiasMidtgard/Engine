//! An item's own editor in the Records tab's Details: its card as a player sees it (name in its
//! rarity's colour, kind, what makes it special, where it is found), then each of its numbers
//! as a strip with every peer of its kind (the same `type`, else the same category) as a dot:
//! where it ranks, and a handle to drag it to a new value. Weapons show their damage at each
//! skill rank (engine_rpg::Rank::damage_mult); every item shows what a trader pays and asks
//! (balance::prices) and where a player gets it (loot lists, origins' kits). The plain field
//! grid below stays for everything else. `items.json` is written by the RPG's from_wiki.py, so
//! edits here go to the active plugin as usual and never into the master file.

use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, pos2, vec2};
use serde_json::{Map, Value, json};

use crate::records::Catalog;
use crate::records_ui::DRAFT;
use crate::theme;

/// The numbers worth a strip, by category; a dot in a path reaches into an object.
fn stats_for(category: &str) -> &'static [&'static str] {
    match category {
        "weapon" => &[
            "damage",
            "swing_s",
            "stamina",
            "reach_m",
            "range_m",
            "poise_damage",
            "weight_kg",
            "value_chits",
        ],
        "shield" => &["block", "stability", "damage", "weight_kg", "value_chits"],
        "focus" => &["spell_power", "fizzle", "weight_kg", "value_chits"],
        "armour" | "clothing" => &[
            "armour.rating",
            "armour.poise",
            "sneak",
            "carry_bonus_kg",
            "weight_kg",
            "value_chits",
        ],
        _ => &["weight_kg", "value_chits", "stack"],
    }
}

fn label_of(path: &str) -> &str {
    match path {
        "damage" => "Damage",
        "swing_s" => "Swing (s)",
        "stamina" => "Stamina a swing",
        "reach_m" => "Reach (m)",
        "range_m" => "Range (m)",
        "poise_damage" => "Poise damage",
        "weight_kg" => "Weight (kg)",
        "value_chits" => "Worth (chits)",
        "block" => "Blocks (share)",
        "stability" => "Stability",
        "spell_power" => "Spell power",
        "fizzle" => "Fizzle",
        "armour.rating" => "Armour",
        "armour.poise" => "Poise",
        "sneak" => "Sneak",
        "carry_bonus_kg" => "Carry bonus (kg)",
        "stack" => "Stack",
        p => p,
    }
}

/// Whether more is better (for the rank's wording).
fn more_is_better(path: &str) -> bool {
    !matches!(path, "swing_s" | "stamina" | "weight_kg" | "fizzle")
}

pub fn get(data: &Map<String, Value>, path: &str) -> Option<f64> {
    let mut parts = path.split('.');
    let mut v = data.get(parts.next()?)?;
    for p in parts {
        v = v.get(p)?;
    }
    v.as_f64()
}

/// Sets a number at a path, making objects on the way.
pub fn set(data: &mut Map<String, Value>, path: &str, n: f64) {
    let parts: Vec<&str> = path.split('.').collect();
    let mut map = data;
    for p in &parts[..parts.len() - 1] {
        let e = map.entry(p.to_string()).or_insert_with(|| json!({}));
        if !e.is_object() {
            *e = json!({});
        }
        map = e.as_object_mut().expect("made an object");
    }
    let last = parts[parts.len() - 1];
    let v = if n.fract() == 0.0 && n.abs() < 1e12 {
        json!(n as i64)
    } else {
        json!((n * 1000.0).round() / 1000.0)
    };
    map.insert(last.to_string(), v);
}

pub fn rarity_color(r: &str) -> Color32 {
    match r.to_lowercase().as_str() {
        "fine" => Color32::from_rgb(0x5f, 0xbf, 0x5a),
        "masterwork" => Color32::from_rgb(0x3d, 0x8b, 0xfd),
        "exotic" => Color32::from_rgb(0xb0, 0x6c, 0xf0),
        "storied" => Color32::from_rgb(0xf5, 0xa6, 0x23),
        _ => Color32::from_rgb(0xd4, 0xd6, 0xda),
    }
}

/// An item record: id, name, fields.
pub type Peer = (String, String, Map<String, Value>);

/// The item's peers: (id, name, data) of the same type when there are three or more, else of
/// the same category; and what they were picked by.
pub fn peers(catalog: &Catalog, data: &Map<String, Value>) -> (Vec<Peer>, String) {
    let s = |d: &Map<String, Value>, f: &str| {
        d.get(f).and_then(Value::as_str).unwrap_or("").to_string()
    };
    let (ty, cat) = (s(data, "type"), s(data, "category"));
    let all: Vec<_> = catalog
        .of_kind("item")
        .map(|r| (r.id.clone(), r.label(), r.data.clone()))
        .collect();
    let same_type: Vec<_> = all
        .iter()
        .filter(|(_, _, d)| !ty.is_empty() && s(d, "type") == ty)
        .cloned()
        .collect();
    if same_type.len() >= 3 {
        (same_type, ty)
    } else {
        (
            all.into_iter()
                .filter(|(_, _, d)| s(d, "category") == cat)
                .collect(),
            cat,
        )
    }
}

/// 1-based rank of `v` among `values` (best first) and how many there are.
pub fn rank(values: &[f64], v: f64, higher_better: bool) -> (usize, usize) {
    let better = values
        .iter()
        .filter(|x| if higher_better { **x > v } else { **x < v })
        .count();
    (better + 1, values.len())
}

fn ordinal(n: usize) -> String {
    let s = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{s}")
}

/// The item's editor, under the Details header.
pub fn editor(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    id: &str,
    data: &mut Map<String, Value>,
    saved: &Map<String, Value>,
) {
    let s = |d: &Map<String, Value>, f: &str| {
        d.get(f).and_then(Value::as_str).unwrap_or("").to_string()
    };
    let rarity = s(data, "rarity");
    let category = s(data, "category");

    // The card.
    ui.add_space(8.0);
    ui.label(
        RichText::new("AS A PLAYER SEES IT")
            .small()
            .color(theme::TEXT_DIM),
    );
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, rarity_color(&rarity).gamma_multiply(0.6)))
        .corner_radius(6.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width().min(1100.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(s(data, "name"))
                        .size(22.0)
                        .strong()
                        .color(rarity_color(&rarity)),
                );
                ui.label(theme::dim(format!(
                    "{} · {} · {}",
                    if rarity.is_empty() { "Common" } else { &rarity },
                    s(data, "type"),
                    category
                )));
            });
            let effect = s(data, "effect");
            if !effect.is_empty() {
                ui.label(RichText::new(effect).italics());
            }
            let wher = s(data, "where");
            if !wher.is_empty() {
                ui.label(theme::dim(format!("Found: {wher}")));
            }
            let mut flags = Vec::new();
            for (f, t) in [
                ("two_handed", "two-handed"),
                ("thrown", "thrown"),
                ("unique", "unique"),
                ("quest", "quest item: can't be dropped or sold"),
            ] {
                if data.get(f).and_then(Value::as_bool) == Some(true) {
                    flags.push(t);
                }
            }
            if let Some(Value::Array(slots)) = data.get("slots") {
                let names: Vec<&str> = slots.iter().filter_map(Value::as_str).collect();
                if !names.is_empty() {
                    ui.label(theme::dim(format!("Worn on: {}", names.join(", "))));
                }
            }
            if !flags.is_empty() {
                ui.label(theme::dim(flags.join(" · ")));
            }
        });

    // Against its peers.
    let (peers, by) = peers(catalog, data);
    ui.add_space(8.0);
    ui.label(
        RichText::new(format!(
            "AGAINST THE OTHER {} {}  (drag its handle to change it)",
            peers.iter().filter(|p| p.0 != id).count(),
            by.to_uppercase()
        ))
        .small()
        .color(theme::TEXT_DIM),
    );
    for path in stats_for(&category) {
        let values: Vec<(String, f64)> = peers
            .iter()
            .filter(|(pid, _, _)| pid != id)
            .filter_map(|(_, n, d)| get(d, path).map(|v| (n.clone(), v)))
            .collect();
        let mine = get(data, path);
        if mine.is_none() && values.len() < 2 {
            continue;
        }
        let was = get(saved, path);
        if let Some(n) = strip(ui, id, path, mine, was, &values) {
            set(data, path, n);
        }
    }
    // Derived: damage a second.
    if category == "weapon" {
        let dps = |d: &Map<String, Value>| {
            let (dm, sw) = (get(d, "damage")?, get(d, "swing_s")?);
            (sw > 0.0).then(|| dm / sw)
        };
        let values: Vec<(String, f64)> = peers
            .iter()
            .filter(|(pid, _, _)| pid != id)
            .filter_map(|(_, n, d)| dps(d).map(|v| (n.clone(), v)))
            .collect();
        if let Some(v) = dps(data) {
            strip_ro(ui, "Damage a second", v, dps(saved), &values, true);
        }
        weapon_ranks(ui, data);
    }

    // Trade and where it comes from.
    let value = get(data, "value_chits").unwrap_or(0.0).max(0.0) as u32;
    if value > 0 {
        let (buy, sell) = crate::balance::prices(value, 4, 10);
        let kg = get(data, "weight_kg").unwrap_or(0.0);
        ui.add_space(6.0);
        ui.label(theme::dim(format!(
            "A trader asks {buy} chits for it and pays {sell} (presence 4, trade 10){}.",
            if kg > 0.0 {
                format!("; it is worth {:.0} chits a kg", f64::from(value) / kg)
            } else {
                String::new()
            }
        )));
    }
    let got = sources(catalog, id);
    ui.add_space(4.0);
    if got.is_empty() {
        ui.label(
            RichText::new("No loot list or origin gives it: players only meet it where scripts or places put it")
                .color(theme::TEXT_DIM),
        );
    } else {
        ui.label(theme::dim(format!(
            "Players get it from: {}",
            got.join(" · ")
        )));
    }
}

/// Loot lists (with the entry's level and chance) and origins' kits that hold an item.
pub fn sources(catalog: &Catalog, id: &str) -> Vec<String> {
    let mut out = Vec::new();
    for r in catalog.of_kind("loot") {
        for e in r
            .data
            .get("entries")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if e.get("item").and_then(Value::as_str) == Some(id) {
                let level = e.get("level").and_then(Value::as_u64).unwrap_or(1);
                let chance = e.get("chance").and_then(Value::as_f64).unwrap_or(1.0);
                out.push(format!(
                    "{} from level {level}{}",
                    r.label(),
                    if chance < 1.0 {
                        format!(" ({:.0}%)", chance * 100.0)
                    } else {
                        String::new()
                    }
                ));
            }
        }
    }
    for r in catalog.of_kind("origin") {
        if crate::origins_ui::kit_of(&r.data)
            .iter()
            .any(|(i, _)| i == id)
        {
            out.push(format!("the {}'s kit", r.label()));
        }
    }
    out
}

/// A weapon's damage at each skill rank.
fn weapon_ranks(ui: &mut egui::Ui, data: &Map<String, Value>) {
    use engine_rpg::Rank;
    let Some(d) = get(data, "damage") else {
        return;
    };
    let ranks = [
        Rank::Untrained,
        Rank::Novice,
        Rank::Apprentice,
        Rank::Adept,
        Rank::Expert,
        Rank::Master,
        Rank::Ascended(1),
    ];
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(theme::dim("Damage by the wielder's rank:"));
        for r in ranks {
            ui.label(format!(
                "{} {:.0}",
                r.name(),
                d * f64::from(r.damage_mult())
            ));
            ui.label(theme::dim("·"));
        }
    });
}

const STRIP_H: f32 = 30.0;

/// Draws one stat's strip; returns a new value when its handle was dragged.
fn strip(
    ui: &mut egui::Ui,
    id: &str,
    path: &str,
    mine: Option<f64>,
    was: Option<f64>,
    values: &[(String, f64)],
) -> Option<f64> {
    let width = ui.available_width().min(1100.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, STRIP_H), Sense::hover());
    let painter = ui.painter_at(rect);
    let label_w = 170.0;
    let rank_w = 170.0;
    let track = Rect::from_min_max(
        pos2(rect.left() + label_w + 50.0, rect.top() + 8.0),
        pos2(rect.right() - rank_w - 50.0, rect.bottom() - 8.0),
    );
    let mut lo = values.iter().map(|v| v.1).fold(f64::INFINITY, f64::min);
    let mut hi = values.iter().map(|v| v.1).fold(f64::NEG_INFINITY, f64::max);
    if let Some(m) = mine {
        lo = lo.min(m);
        hi = hi.max(m);
    }
    if let Some(w) = was {
        lo = lo.min(w);
        hi = hi.max(w);
    }
    if !lo.is_finite() {
        lo = 0.0;
        hi = 1.0;
    }
    lo = lo.min(0.0);
    if hi <= lo {
        hi = lo + 1.0;
    }
    let pad = (hi - lo) * 0.08;
    let (lo, hi) = (lo, hi + pad);
    let x_of = |v: f64| track.left() + track.width() * ((v - lo) / (hi - lo)) as f32;
    let v_of = |x: f32| lo + (hi - lo) * f64::from((x - track.left()) / track.width());
    let edited = mine != was;
    painter.text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label_of(path),
        FontId::proportional(13.0),
        if edited { DRAFT } else { theme::TEXT },
    );
    painter.text(
        pos2(rect.left() + label_w + 40.0, rect.center().y),
        Align2::RIGHT_CENTER,
        mine.map_or("—".into(), |m| {
            crate::sheet_ui::short_num((m * 100.0).round() / 100.0)
        }),
        FontId::proportional(13.0),
        if edited { DRAFT } else { theme::TEXT },
    );
    painter.line_segment(
        [
            pos2(track.left(), track.center().y),
            pos2(track.right(), track.center().y),
        ],
        Stroke::new(2.0, theme::WIDGET),
    );
    let hover = ui.input(|i| i.pointer.hover_pos());
    let mut tip: Option<String> = None;
    for (name, v) in values {
        let p = pos2(x_of(*v), track.center().y);
        painter.circle_filled(p, 4.0, theme::TEXT_DIM.gamma_multiply(0.7));
        if hover.is_some_and(|h| h.distance(p) < 6.0) {
            tip = Some(format!("{name}: {}", crate::sheet_ui::short_num(*v)));
        }
    }
    if let Some(w) = was.filter(|_| edited) {
        painter.circle_stroke(
            pos2(x_of(w), track.center().y),
            6.0,
            Stroke::new(1.5, theme::TEXT_DIM),
        );
    }
    let mut out = None;
    if let Some(m) = mine {
        let p = pos2(x_of(m), track.center().y);
        let handle = Rect::from_center_size(p, vec2(16.0, STRIP_H));
        let resp = ui.interact(handle, ui.id().with(("item stat", id, path)), Sense::drag());
        if resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let raw = v_of(pos.x.clamp(track.left(), track.right())).max(0.0);
            let integer = values.iter().all(|(_, v)| v.fract() == 0.0) && m.fract() == 0.0;
            let n = if integer {
                raw.round()
            } else if hi - lo > 20.0 {
                (raw * 2.0).round() / 2.0
            } else {
                (raw * 100.0).round() / 100.0
            };
            if (n - m).abs() > 1e-9 {
                out = Some(n);
            }
        }
        let col = if edited { DRAFT } else { theme::ACCENT };
        painter.circle_filled(
            p,
            if resp.hovered() || resp.dragged() {
                8.0
            } else {
                6.5
            },
            col,
        );
        let all: Vec<f64> = values.iter().map(|v| v.1).collect();
        let better = more_is_better(path);
        let (r, n) = rank(&all, m, better);
        painter.text(
            pos2(track.right() + 50.0, rect.center().y),
            Align2::LEFT_CENTER,
            format!(
                "{} of {} by {}",
                ordinal(r),
                n + 1,
                if better { "most" } else { "least" }
            ),
            FontId::proportional(12.0),
            theme::TEXT_DIM,
        );
    }
    if let Some(t) = tip
        && let Some(h) = hover
    {
        painter.text(
            h + vec2(10.0, -14.0),
            Align2::LEFT_BOTTOM,
            t,
            FontId::proportional(12.0),
            theme::TEXT,
        );
    }
    out
}

/// A derived number's strip (no handle).
fn strip_ro(
    ui: &mut egui::Ui,
    label: &str,
    v: f64,
    was: Option<f64>,
    values: &[(String, f64)],
    better: bool,
) {
    let width = ui.available_width().min(1100.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, STRIP_H), Sense::hover());
    let painter = ui.painter_at(rect);
    let track = Rect::from_min_max(
        pos2(rect.left() + 220.0, rect.top() + 8.0),
        pos2(rect.right() - 220.0, rect.bottom() - 8.0),
    );
    let hi = values
        .iter()
        .map(|x| x.1)
        .fold(v.max(was.unwrap_or(0.0)), f64::max)
        * 1.08;
    let x_of = |x: f64| track.left() + track.width() * (x / hi.max(1e-9)) as f32;
    let edited = was.is_some_and(|w| (w - v).abs() > 1e-9);
    painter.text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        if edited { DRAFT } else { theme::TEXT },
    );
    painter.text(
        pos2(rect.left() + 210.0, rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{v:.1}"),
        FontId::proportional(13.0),
        if edited { DRAFT } else { theme::TEXT },
    );
    painter.line_segment(
        [
            pos2(track.left(), track.center().y),
            pos2(track.right(), track.center().y),
        ],
        Stroke::new(2.0, theme::WIDGET),
    );
    for (_, x) in values {
        painter.circle_filled(
            pos2(x_of(*x), track.center().y),
            4.0,
            theme::TEXT_DIM.gamma_multiply(0.7),
        );
    }
    painter.circle_filled(
        pos2(x_of(v), track.center().y),
        6.5,
        if edited { DRAFT } else { theme::PLAY },
    );
    let all: Vec<f64> = values.iter().map(|x| x.1).collect();
    let (r, n) = rank(&all, v, better);
    painter.text(
        pos2(track.right() + 50.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!("{} of {} by most", ordinal(r), n + 1),
        FontId::proportional(12.0),
        theme::TEXT_DIM,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_reach_into_objects_and_ranks_count_the_better() {
        let mut d = Map::new();
        set(&mut d, "armour.rating", 10.0);
        set(&mut d, "weight_kg", 2.5);
        assert_eq!(get(&d, "armour.rating"), Some(10.0));
        assert_eq!(d["armour"]["rating"], json!(10));
        assert_eq!(get(&d, "weight_kg"), Some(2.5));
        assert_eq!(rank(&[5.0, 9.0, 12.0], 10.0, true), (2, 3));
        assert_eq!(rank(&[5.0, 9.0, 12.0], 10.0, false), (3, 3));
        assert_eq!(ordinal(1), "1st");
        assert_eq!(ordinal(12), "12th");
        assert_eq!(ordinal(23), "23rd");
    }
}
