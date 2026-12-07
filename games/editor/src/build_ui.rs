//! Building on the World map ([`crate::continent_ui`]): new places with a click (a waystation,
//! a town or a dungeon), roads between places or from a place to the nearest road (laid along
//! the ground at once, see [`crate::road_ui`]), how far each place is from a road, and taking
//! places and roads out. Everything is an unsaved edit until Save, which writes new entries a
//! line each at the end of their list.

use egui::RichText;
use engine_continent::spec::{LineSpec, PlaceSpec, WidthSpec};

use crate::continent::Source;
use crate::continent_ui::{Sel, WorldState, place_color};
use crate::records_ui::{CONFLICT, DRAFT};
use crate::theme;

/// The kinds of place the map can add: (kind, name, flattened radius m, what it is).
pub const KINDS: [(&str, &str, f64, &str); 3] = [
    (
        "waystation",
        "Waystation",
        60.0,
        "An inn or a camp to sleep at on the road",
    ),
    ("city", "Town", 250.0, "A town or a city"),
    ("dungeon", "Dungeon", 0.0, "A ruin, a cave, a lair"),
];

/// An id like `base`, `base_2`, … that no entry in `taken` has.
fn free_id(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}_{n}"))
        .find(|id| !taken(id))
        .unwrap_or_default()
}

/// A name's id: lower case, words joined by `_`.
pub fn slug(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    s.split('_')
        .filter(|w| !w.is_empty() && *w != "the")
        .collect::<Vec<_>>()
        .join("_")
}

/// Adds a place of `kind` at map pixel `at` and selects it.
pub fn add_place(st: &mut WorldState, kind: &str, at: [f64; 2]) -> usize {
    let (_, name, pad, _) = KINDS
        .iter()
        .find(|k| k.0 == kind)
        .copied()
        .unwrap_or(KINDS[0]);
    let id = free_id(&format!("new_{}", slug(name)), |id| {
        st.places.iter().any(|p| p.id == id)
    });
    st.places.push(PlaceSpec {
        id,
        name: format!("New {}", name.to_lowercase()),
        kind: kind.to_string(),
        at: at.map(|v| (v * 100.0).round() / 100.0),
        pad_m: pad,
        note: "Added in the editor".into(),
        ..Default::default()
    });
    let i = st.places.len() - 1;
    st.selected = Some(Sel::Place(i));
    i
}

/// The nearest road to map pixel `p`: (road, segment, point on it, distance in px).
pub fn nearest_road(st: &WorldState, p: [f64; 2]) -> Option<(usize, usize, [f64; 2], f64)> {
    let mut best: Option<(usize, usize, [f64; 2], f64)> = None;
    for (i, r) in st.roads.iter().enumerate() {
        for (k, w) in r.points.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
            let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0);
            let q = [a[0] + d[0] * t, a[1] + d[1] * t];
            let dist = (q[0] - p[0]).hypot(q[1] - p[1]);
            if best.is_none_or(|b| dist < b.3) {
                best = Some((i, k, q, dist));
            }
        }
    }
    best
}

/// Whether a road or river point sits on place `i` (it can't be taken out then).
fn lines_at(st: &WorldState, i: usize) -> Vec<String> {
    let at = st.places[i].at;
    st.roads
        .iter()
        .chain(st.rivers.iter())
        .filter(|l| {
            l.points
                .iter()
                .any(|q| (q[0] - at[0]).abs() < 1e-6 && (q[1] - at[1]).abs() < 1e-6)
        })
        .map(|l| l.name.clone())
        .collect()
}

/// A new road from place `from` to `to` (a place's point, or a point on a road), selected and
/// queued to be laid along the ground once the continent is baked with it.
pub fn build_road(st: &mut WorldState, from: usize, to: [f64; 2], to_name: &str) -> usize {
    let a = &st.places[from];
    let dungeon = a.kind == "dungeon";
    let id = free_id(&format!("{}_{}", slug(&a.name), slug(to_name)), |id| {
        st.roads.iter().any(|r| r.id == id)
    });
    let name = if dungeon {
        format!(
            "The {} Track (stand-in name)",
            a.name.trim_start_matches("The ")
        )
    } else {
        format!(
            "The {} Road (stand-in name)",
            a.name.trim_start_matches("The ")
        )
    };
    st.roads.push(LineSpec {
        id,
        name,
        kind: if dungeon { "track" } else { "trade" }.into(),
        points: vec![a.at, to],
        width_m: WidthSpec::One(if dungeon { 3.0 } else { 5.0 }),
        surface: None,
    });
    let i = st.roads.len() - 1;
    st.selected = Some(Sel::Road(i));
    st.road_tools.pending = Some(i);
    i
}

/// Joins place `i` to the nearest road: a point is put into that road where the new one meets
/// it (so the journeys' road network joins them), and a road built from the place to it.
pub fn join_nearest(st: &mut WorldState, i: usize) -> Option<usize> {
    let (r, k, q, _) = nearest_road(st, st.places[i].at)?;
    let q = q.map(|v| (v * 100.0).round() / 100.0);
    let pts = &mut st.roads[r].points;
    if !pts
        .iter()
        .any(|p| (p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6)
    {
        pts.insert(k + 1, q);
    }
    let name = st.roads[r].name.clone();
    Some(build_road(st, i, q, &name))
}

/// Takes place `i` out (nothing may end on it).
fn remove_place(st: &mut WorldState, i: usize) {
    st.places.remove(i);
    st.selected = None;
    st.journey = None;
}

/// Takes road `i` out.
pub fn remove_road(st: &mut WorldState, i: usize) {
    st.roads.remove(i);
    st.selected = None;
    st.journey = None;
    st.road_tools.proposal = None;
    st.road_tools.pending = None;
}

/// "Build" in the overview: add a place where the map is clicked next.
pub fn build_bar(ui: &mut egui::Ui, st: &mut WorldState) {
    crate::records_ui::group(
        ui,
        "Build",
        "New places go where you click the map next; roads are built from a place's panel.",
        |ui| {
            ui.horizontal_wrapped(|ui| {
                for (kind, name, _, hint) in KINDS {
                    let on = st.adding == Some(kind);
                    if ui
                        .selectable_label(
                            on,
                            RichText::new(format!("+ {name}")).color(place_color(kind)),
                        )
                        .on_hover_text(hint)
                        .clicked()
                    {
                        st.adding = if on { None } else { Some(kind) };
                    }
                }
            });
            if let Some(kind) = st.adding {
                ui.label(
                    RichText::new(format!(
                        "Click the map to put the new {kind} there (Esc stops)."
                    ))
                    .color(DRAFT),
                );
            }
        },
    );
}

/// The end of a place's panel: its road, roads from it, and taking it out.
pub fn place_tools(ui: &mut egui::Ui, src: &Source, st: &mut WorldState, i: usize) {
    let m = src.spec.m_per_px;
    let at = st.places[i].at;
    ui.add_space(10.0);
    ui.label(RichText::new("Roads").size(15.0).strong());
    match nearest_road(st, at) {
        Some((r, _, _, d)) if d * m < 30.0 => {
            ui.label(format!("On {}.", st.roads[r].name));
        }
        Some((r, _, _, d)) => {
            let km = d * m / 1000.0;
            // Off a road: Tobler's 5 km/h × 3/5.
            let text = format!(
                "{km:.1} km from the nearest road ({}): about {:.1} h on foot over open ground.",
                st.roads[r].name,
                km / 3.0
            );
            ui.label(if km > 10.0 {
                RichText::new(text).color(theme::WARN)
            } else {
                RichText::new(text)
            });
            if ui
                .button(format!("Join {} here", st.roads[r].name))
                .on_hover_text(
                    "A road from here to the nearest point of that road, laid along the ground",
                )
                .clicked()
            {
                join_nearest(st, i);
                return;
            }
        }
        None => {
            ui.label(theme::dim("No roads yet."));
        }
    }
    ui.horizontal(|ui| {
        ui.label("Build a road to");
        let mut to = st
            .road_tools
            .build_to
            .filter(|&t| t < st.places.len() && t != i);
        egui::ComboBox::from_id_salt(("road to", i))
            .selected_text(to.map_or("…".to_string(), |t| st.places[t].name.clone()))
            .height(400.0)
            .show_ui(ui, |ui| {
                let mut order: Vec<usize> = (0..st.places.len())
                    .filter(|&t| t != i && st.places[t].kind != "region")
                    .collect();
                order.sort_by(|&a, &b| {
                    let d = |t: usize| {
                        let p = st.places[t].at;
                        (p[0] - at[0]).hypot(p[1] - at[1])
                    };
                    d(a).total_cmp(&d(b))
                });
                for t in order {
                    let p = &st.places[t];
                    let km = (p.at[0] - at[0]).hypot(p.at[1] - at[1]) * m / 1000.0;
                    ui.selectable_value(&mut to, Some(t), format!("{} · {km:.0} km", p.name));
                }
            });
        st.road_tools.build_to = to;
        if ui
            .add_enabled(to.is_some(), egui::Button::new("Build it"))
            .on_hover_text("A new road between them, laid along the ground")
            .clicked()
            && let Some(t) = to
        {
            let (to_at, to_name) = (st.places[t].at, st.places[t].name.clone());
            build_road(st, i, to_at, &to_name);
        }
    });
    ui.add_space(8.0);
    let ends = lines_at(st, i);
    let new = !src.spec.places.iter().any(|p| p.id == st.places[i].id);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(ends.is_empty(), egui::Button::new("🗑 Take this place out"))
            .on_hover_text(if new {
                "It's new: nothing is written"
            } else {
                "Its line goes from continent.json on Save"
            })
            .on_disabled_hover_text("Roads and rivers end on it: take those out first")
            .clicked()
        {
            remove_place(st, i);
        }
        if !ends.is_empty() {
            ui.label(
                RichText::new(format!(
                    "{} end{} here",
                    ends.join(", "),
                    if ends.len() == 1 { "s" } else { "" }
                ))
                .color(theme::TEXT_DIM),
            );
        }
    });
    if new && i < st.places.len() {
        id_field(ui, src, st, i);
        ui.label(
            RichText::new(format!(
                "New: written to continent.json as \"{}\" on Save.",
                st.places[i].id
            ))
            .color(DRAFT),
        );
    }
}

/// The id field of a new place (a saved one's id is what everything else names it by).
pub fn id_field(ui: &mut egui::Ui, src: &Source, st: &mut WorldState, i: usize) {
    let new = !src.spec.places.iter().any(|p| p.id == st.places[i].id);
    if !new {
        return;
    }
    ui.horizontal(|ui| {
        ui.label("Id");
        let mut id = st.places[i].id.clone();
        if ui.text_edit_singleline(&mut id).changed() {
            let id = slug(&id);
            let taken = st
                .places
                .iter()
                .enumerate()
                .any(|(k, p)| k != i && p.id == id);
            if !id.is_empty() && !taken {
                st.places[i].id = id;
            }
        }
        if ui.small_button("from the name").clicked() {
            let base = slug(&st.places[i].name);
            let id = free_id(&base, |id| {
                st.places
                    .iter()
                    .enumerate()
                    .any(|(k, p)| k != i && p.id == id)
            });
            st.places[i].id = id;
        }
    });
}

/// "Take this road out", at the end of a road's panel.
pub fn road_tools(ui: &mut egui::Ui, src: &Source, st: &mut WorldState, i: usize) {
    ui.add_space(12.0);
    let new = !src.spec.roads.iter().any(|r| r.id == st.roads[i].id);
    if new {
        ui.label(
            RichText::new(format!(
                "New: written to continent.json as \"{}\" on Save.",
                st.roads[i].id
            ))
            .color(DRAFT),
        );
    }
    if ui
        .button(RichText::new("🗑 Take this road out").color(if new {
            theme::TEXT
        } else {
            CONFLICT
        }))
        .on_hover_text(if new {
            "It's new: nothing is written"
        } else {
            "Its line goes from continent.json on Save"
        })
        .clicked()
    {
        remove_road(st, i);
    }
}
