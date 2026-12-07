//! "Try it": the level 1 character the game makes from an origin, two free attribute points and
//! a keepsake, made by the game's own code (engine_rpg `origins::create` and `hooks::derive`)
//! over the records with their unsaved edits. Shown in the origin editor and the keepsake
//! editor, so a change to a kit, a skill or a keepsake shows at once in the body it makes
//! (the Creation Kit's "test in game" without starting the game; Baldur's Gate 3's
//! character sheet as the creation screen previews it).
//!
//! Also the keepsake editor: its card, what it gives, and its worth against the other
//! keepsakes (they are one pick at creation, so they should weigh about alike).

use egui::{Color32, RichText, Stroke, vec2};
use engine_rpg::RpgRecords;
use engine_rpg::items::{Slot, money_text};
use engine_rpg::origins::{Creation, create};
use engine_rpg::stats::Attributes;
use serde_json::{Map, Value};

use crate::records::Catalog;
use crate::records_ui::Act;
use crate::theme;

/// The picks the panel tries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TryState {
    /// The two free attribute points ("" = not placed).
    pub points: [String; 2],
    /// "" = none.
    pub keepsake: String,
}

/// A worn piece: its slot, name and armour.
#[derive(Debug, Clone, PartialEq)]
pub struct Worn {
    pub slot: Slot,
    pub name: String,
}

/// The new character, as the numbers a player would read.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub attributes: [(String, i32); 6],
    /// Health, stamina, mana, poise.
    pub vitals: [f32; 4],
    pub skills: Vec<(String, u32)>,
    pub worn: Vec<Worn>,
    /// What isn't worn: (name, count).
    pub pack: Vec<(String, u32)>,
    pub chits: u64,
    pub carried_kg: f32,
    pub carry_limit_kg: f32,
    pub armour: f32,
    pub melee_damage: f32,
    pub weapon_skill: String,
    pub safe_fall_m: f32,
    pub followers: u32,
}

/// Makes the character the way the game does, or says why it can't.
pub fn try_origin(
    rpg: &RpgRecords,
    origin: &str,
    points: &[String],
    keepsake: &str,
) -> Result<Sheet, String> {
    let c = Creation {
        name: "Test".into(),
        origin: origin.into(),
        points: points.iter().filter(|p| !p.is_empty()).cloned().collect(),
        keepsake: keepsake.into(),
    };
    let new = create(rpg, &c)?;
    let derived = engine_rpg::hooks::derive(
        &new.belongings,
        &new.skills,
        &new.attributes,
        new.progress.being,
        rpg,
    );
    let name = |id: &str| rpg.items.get(id).map_or(id.to_string(), |d| d.name.clone());
    let mut worn: Vec<Worn> = new
        .belongings
        .stacks
        .iter()
        .filter_map(|s| {
            Some(Worn {
                slot: s.worn?,
                name: name(&s.item),
            })
        })
        .collect();
    worn.sort_by_key(|w| w.slot);
    let pack = new
        .belongings
        .stacks
        .iter()
        .filter(|s| s.worn.is_none())
        .map(|s| (name(&s.item), s.count))
        .collect();
    let a = &new.attributes;
    let attributes = Attributes::NAMES.map(|n| (n.to_string(), a.get(n).unwrap_or(0)));
    Ok(Sheet {
        attributes,
        vitals: [
            new.vitals.max_health,
            new.vitals.max_stamina,
            new.vitals.max_mana,
            new.vitals.max_poise,
        ],
        skills: new
            .skills
            .skills
            .iter()
            .map(|(k, v)| (k.clone(), v.level))
            .collect(),
        worn,
        pack,
        chits: new.belongings.chits,
        carried_kg: derived.carried_kg,
        carry_limit_kg: derived.carry_limit_kg,
        armour: derived.armour.iter().sum(),
        melee_damage: derived.melee_damage,
        weapon_skill: derived.weapon_skill,
        safe_fall_m: derived.safe_fall_m,
        followers: derived.followers,
    })
}

/// A keepsake's worth at creation, chits: its item's value, or its marks at 10 chits.
pub fn keepsake_worth(rpg: &RpgRecords, id: &str) -> Option<f64> {
    let k = rpg.keepsakes.get(id)?;
    let item = k
        .item
        .as_ref()
        .and_then(|i| rpg.items.get(i))
        .map_or(0.0, |d| f64::from(d.value_chits));
    Some(item + f64::from(k.marks) * 10.0)
}

fn pretty(s: &str) -> String {
    crate::inspector::pretty(s)
}

fn slot_name(s: Slot) -> &'static str {
    match s {
        Slot::MainHand => "Main hand",
        Slot::OffHand => "Off hand",
        Slot::Head => "Head",
        Slot::Neck => "Neck",
        Slot::Body => "Body",
        Slot::Arms => "Arms",
        Slot::Hands => "Hands",
        Slot::Legs => "Legs",
        Slot::Feet => "Feet",
        Slot::Clothes => "Clothes",
        Slot::Back => "Back",
        Slot::Ring => "Ring",
    }
}

const VITALS: [(&str, Color32); 4] = [
    ("Health", Color32::from_rgb(0xd8, 0x4c, 0x4c)),
    ("Stamina", Color32::from_rgb(0x5c, 0xb8, 0x5c)),
    ("Mana", Color32::from_rgb(0x5a, 0x8c, 0xe0)),
    ("Poise", Color32::from_rgb(0xb0, 0xa0, 0x80)),
];

/// The picks (points and keepsake) and the character they make. `origin` is tried, or the
/// keepsake editor lets one be picked (`state.origin` lives in `pick_origin`).
pub fn try_panel(
    ui: &mut egui::Ui,
    rpg: Option<&RpgRecords>,
    origin: &str,
    state: &mut TryState,
    pick_origin: Option<&mut String>,
) {
    ui.add_space(8.0);
    ui.label(
        RichText::new("TRY IT: THE LEVEL 1 CHARACTER THE GAME MAKES")
            .small()
            .color(theme::TEXT_DIM),
    )
    .on_hover_text(
        "engine_rpg's own creation (origins::create) and derived numbers (hooks::derive), over \
         the records with your unsaved edits",
    );
    let Some(rpg) = rpg else {
        ui.label(theme::dim("Needs the RPG's items and skills loaded"));
        return;
    };
    let mut origin = origin.to_string();
    ui.horizontal_wrapped(|ui| {
        if let Some(pick) = pick_origin {
            if pick.is_empty() {
                pick.clone_from(rpg.origins.keys().next().unwrap_or(&String::new()));
            }
            egui::ComboBox::from_id_salt("try origin")
                .selected_text(
                    rpg.origins
                        .get(pick.as_str())
                        .map_or(pick.clone(), |o| o.name.clone()),
                )
                .show_ui(ui, |ui| {
                    for (id, o) in &rpg.origins {
                        ui.selectable_value(pick, id.clone(), &o.name);
                    }
                });
            origin.clone_from(pick);
        }
        for (i, p) in state.points.iter_mut().enumerate() {
            ui.label(theme::dim(format!("point {}", i + 1)));
            egui::ComboBox::from_id_salt(("try point", i))
                .width(110.0)
                .selected_text(if p.is_empty() {
                    "not placed".to_string()
                } else {
                    pretty(p)
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(p, String::new(), "not placed");
                    for a in Attributes::NAMES {
                        ui.selectable_value(p, a.to_string(), pretty(a));
                    }
                });
        }
        ui.label(theme::dim("keepsake"));
        egui::ComboBox::from_id_salt("try keepsake")
            .width(220.0)
            .selected_text(
                rpg.keepsakes
                    .get(&state.keepsake)
                    .map_or("none".to_string(), |k| k.name.clone()),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.keepsake, String::new(), "none");
                for (id, k) in &rpg.keepsakes {
                    ui.selectable_value(&mut state.keepsake, id.clone(), &k.name);
                }
            });
    });
    match try_origin(rpg, &origin, &state.points, &state.keepsake) {
        Err(e) => {
            ui.label(
                RichText::new(format!("⚠ The game can't make it: {e}"))
                    .color(crate::records_ui::CONFLICT),
            );
        }
        Ok(sheet) => sheet_view(ui, &sheet),
    }
}

fn sheet_view(ui: &mut egui::Ui, s: &Sheet) {
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::HOVER))
        .corner_radius(6.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.columns(3, |cols| {
                // Body: attributes and vitals.
                let ui = &mut cols[0];
                ui.label(RichText::new("Body").strong());
                for (name, v) in &s.attributes {
                    ui.horizontal(|ui| {
                        ui.add_sized([92.0, 16.0], egui::Label::new(theme::dim(pretty(name))));
                        for k in 1..=10 {
                            let (r, _) =
                                ui.allocate_exact_size(vec2(9.0, 12.0), egui::Sense::hover());
                            ui.painter().rect_filled(
                                r,
                                2.0,
                                if k <= *v {
                                    theme::ACCENT
                                } else {
                                    Color32::from_rgb(0x2a, 0x2b, 0x30)
                                },
                            );
                        }
                        ui.label(RichText::new(v.to_string()).strong());
                    });
                }
                ui.add_space(6.0);
                for ((name, color), v) in VITALS.iter().zip(s.vitals) {
                    ui.horizontal(|ui| {
                        ui.add_sized([92.0, 16.0], egui::Label::new(theme::dim(*name)));
                        ui.add(
                            egui::ProgressBar::new((v / 200.0).clamp(0.0, 1.0))
                                .desired_width(120.0)
                                .desired_height(10.0)
                                .fill(*color),
                        );
                        ui.label(RichText::new(format!("{v:.0}")).strong());
                    });
                }
                // Gear.
                let ui = &mut cols[1];
                ui.label(RichText::new("Worn").strong());
                if s.worn.is_empty() {
                    ui.label(theme::dim("nothing"));
                }
                for w in &s.worn {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [80.0, 16.0],
                            egui::Label::new(theme::dim(slot_name(w.slot))),
                        );
                        ui.label(&w.name);
                    });
                }
                ui.add_space(4.0);
                ui.label(RichText::new("In the pack").strong());
                if s.pack.is_empty() {
                    ui.label(theme::dim("nothing"));
                }
                for (name, n) in &s.pack {
                    ui.label(if *n > 1 {
                        format!("{name} ×{n}")
                    } else {
                        name.clone()
                    });
                }
                ui.add_space(4.0);
                ui.label(format!("Purse: {}", money_text(s.chits)));
                // What it adds up to.
                let ui = &mut cols[2];
                ui.label(RichText::new("What it adds up to").strong());
                let over = s.carried_kg > s.carry_limit_kg;
                ui.horizontal(|ui| {
                    ui.label(theme::dim("Carrying"));
                    ui.add(
                        egui::ProgressBar::new(
                            (s.carried_kg / s.carry_limit_kg.max(1.0)).clamp(0.0, 1.0),
                        )
                        .desired_width(120.0)
                        .desired_height(10.0)
                        .fill(if over {
                            crate::records_ui::CONFLICT
                        } else {
                            theme::ACCENT
                        }),
                    );
                    ui.label(format!("{:.1} of {:.0} kg", s.carried_kg, s.carry_limit_kg));
                });
                let row = |ui: &mut egui::Ui, k: &str, v: String| {
                    ui.horizontal(|ui| {
                        ui.add_sized([120.0, 16.0], egui::Label::new(theme::dim(k)));
                        ui.label(RichText::new(v).strong());
                    });
                };
                row(
                    ui,
                    "Damage a hit",
                    format!("{:.1} ({})", s.melee_damage, pretty(&s.weapon_skill)),
                );
                row(ui, "Armour", format!("{:.0}", s.armour));
                row(ui, "Safe fall", format!("{:.1} m", s.safe_fall_m));
                row(ui, "Followers", s.followers.to_string());
                ui.add_space(4.0);
                ui.label(RichText::new("Skills above 0").strong());
                for (k, l) in &s.skills {
                    row(ui, &pretty(k), l.to_string());
                }
            });
        });
}

/// The keepsake editor: its card, what it gives, its worth against the others, and the
/// character it makes with a chosen origin.
#[allow(clippy::too_many_arguments)]
pub fn keepsake_editor(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    rpg: Option<&RpgRecords>,
    id: &str,
    data: &Map<String, Value>,
    state: &mut TryState,
    origin: &mut String,
    acts: &mut Vec<Act>,
) {
    let text = |k: &str| {
        data.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    ui.add_space(8.0);
    ui.label(
        RichText::new("ON THE CREATION SCREEN")
            .small()
            .color(theme::TEXT_DIM),
    );
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::HOVER))
        .corner_radius(6.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text("name")).size(18.0).strong());
            ui.label(RichText::new(text("text")).italics());
            ui.add_space(4.0);
            let item = text("item");
            let marks = data.get("marks").and_then(Value::as_u64).unwrap_or(0);
            ui.horizontal(|ui| {
                ui.label(theme::dim("Gives"));
                if !item.is_empty() {
                    let label = catalog
                        .get("item", &item)
                        .map_or(item.clone(), |r| r.label());
                    if ui.link(format!("📦 {label}")).clicked() {
                        acts.push(Act::Select("item".into(), item.clone()));
                    }
                }
                if marks > 0 {
                    ui.label(format!("{marks} marks"));
                }
                if item.is_empty() && marks == 0 {
                    ui.label(RichText::new("nothing").color(crate::records_ui::CONFLICT));
                }
            });
        });
    if let Some(rpg) = rpg {
        ui.add_space(8.0);
        ui.label(
            RichText::new("WORTH AGAINST THE OTHER KEEPSAKES")
                .small()
                .color(theme::TEXT_DIM),
        )
        .on_hover_text("The item's value, or the marks at 10 chits: one pick at creation");
        let rows: Vec<(String, String, f64)> = rpg
            .keepsakes
            .iter()
            .filter_map(|(k, d)| Some((k.clone(), d.name.clone(), keepsake_worth(rpg, k)?)))
            .collect();
        let most = rows.iter().map(|r| r.2).fold(1.0, f64::max);
        for (k, name, worth) in &rows {
            ui.horizontal(|ui| {
                let this = k == id;
                ui.add_sized(
                    [220.0, 16.0],
                    egui::Label::new(if this {
                        RichText::new(name).strong().color(theme::ACCENT)
                    } else {
                        theme::dim(name)
                    }),
                );
                ui.add(
                    egui::ProgressBar::new((worth / most) as f32)
                        .desired_width(220.0)
                        .desired_height(10.0)
                        .fill(if this {
                            theme::ACCENT
                        } else {
                            Color32::from_rgb(0x55, 0x58, 0x60)
                        }),
                );
                ui.label(money_text(*worth as u64));
            });
        }
    }
    state.keepsake = id.to_string();
    try_panel(ui, rpg, "", state, Some(origin));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheet_is_the_games_own_character() {
        let rpg = RpgRecords::base();
        let origin = rpg.origins.keys().next().unwrap().clone();
        let plain = try_origin(&rpg, &origin, &[], "").unwrap();
        let strong =
            try_origin(&rpg, &origin, &["strength".into(), "strength".into()], "").unwrap();
        let s = |sh: &Sheet| sh.attributes[0].1;
        assert_eq!(s(&strong), s(&plain) + 2);
        // 5 kg more to carry per point of Strength.
        assert!((strong.carry_limit_kg - plain.carry_limit_kg - 10.0).abs() < 1e-3);
        assert!(plain.vitals[0] > 0.0);
        // A keepsake of marks fills the purse.
        if let Some((k, d)) = rpg.keepsakes.iter().find(|(_, d)| d.marks > 0) {
            let with = try_origin(&rpg, &origin, &[], k).unwrap();
            assert_eq!(with.chits, plain.chits + u64::from(d.marks) * 10);
            assert_eq!(keepsake_worth(&rpg, k), Some(f64::from(d.marks) * 10.0));
        }
        assert!(try_origin(&rpg, "no_such", &[], "").is_err());
    }
}
