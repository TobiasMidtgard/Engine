//! The Balance view's Shops page: every trader in the people records, their stock as the game
//! rolls it the first time the player trades (their restock list, their seed, the player's
//! level), what the player pays and gets at a chosen origin's presence and trade skill, and
//! what that origin's starting kit would sell for there. Checks below: lists that don't
//! exist, item categories no one buys, traders who can't pay for what they buy. Sums in
//! [`crate::balance`].

use std::collections::BTreeMap;

use egui::{Color32, RichText};
use engine_rpg::RpgRecords;
use serde_json::{Map, Value};

use crate::balance::{self, Shop};
use crate::records::{self, Catalog};
use crate::records_ui::{Act, CONFLICT, DRAFT, RecordsTab};
use crate::sheet_ui::short_num;
use crate::theme;

/// The shops page's choices.
#[derive(Debug, Clone, Default)]
pub struct ShopsState {
    pub shop: Option<String>,
    pub origin: Option<String>,
    /// Overrides of the origin's presence and trade skill.
    pub presence: Option<i32>,
    pub trade: Option<u32>,
}

/// People records with unsaved edits laid over.
fn people(catalog: &Catalog, tab: &RecordsTab) -> Vec<(String, Map<String, Value>)> {
    records::PEOPLE_KINDS
        .iter()
        .flat_map(|k| catalog.of_kind(k))
        .map(|r| {
            let d = tab
                .drafts
                .get(&(r.kind.clone(), r.id.clone()))
                .cloned()
                .unwrap_or_else(|| r.data.clone());
            (r.id.clone(), d)
        })
        .collect()
}

fn rarity_of(rpg: &RpgRecords, catalog: &Catalog, item: &str) -> Color32 {
    let r = catalog
        .get("item", item)
        .and_then(|r| r.data.get("rarity"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let _ = rpg;
    match r.to_lowercase().as_str() {
        "fine" => Color32::from_rgb(0x5f, 0xbf, 0x5a),
        "masterwork" => Color32::from_rgb(0x3d, 0x8b, 0xfd),
        "exotic" => Color32::from_rgb(0xb0, 0x6c, 0xf0),
        "storied" => Color32::from_rgb(0xf5, 0xa6, 0x23),
        _ => theme::TEXT,
    }
}

pub fn page(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    rpg: &RpgRecords,
    tab: &mut RecordsTab,
    acts: &mut Vec<Act>,
) {
    let people = people(catalog, tab);
    let shops = balance::shops(people.iter().map(|(id, d)| (id.as_str(), d)));
    if shops.is_empty() {
        ui.label(theme::dim(
            "No one trades yet: give a person a \"merchant\" with a \"restock\" loot list",
        ));
        return;
    }
    let level = tab.balance.level;
    let st = &mut tab.balance.shops;
    if st
        .shop
        .as_ref()
        .is_none_or(|s| !shops.iter().any(|x| &x.id == s))
    {
        st.shop = Some(shops[0].id.clone());
    }
    if st
        .origin
        .as_ref()
        .is_none_or(|o| !rpg.origins.contains_key(o))
    {
        st.origin = rpg.origins.keys().next().cloned();
    }
    let origin = st.origin.as_ref().and_then(|o| rpg.origins.get(o));
    let presence = st.presence.unwrap_or_else(|| {
        4 + i32::from(origin.is_some_and(|o| o.attributes.iter().any(|a| a == "presence")))
    });
    let trade = st.trade.unwrap_or_else(|| {
        if origin.is_some_and(|o| o.skills.iter().any(|s| s == "trade")) {
            10
        } else {
            0
        }
    });
    let purse = origin.map_or(0, |o| u64::from(o.marks) * 10);

    // The player: level, origin, presence, trade.
    ui.horizontal(|ui| {
        ui.label("A player of level");
        ui.add(egui::DragValue::new(&mut tab.balance.level).range(1..=40));
        ui.add_space(10.0);
        ui.label("from");
        let st = &mut tab.balance.shops;
        let name = origin.map_or("no origin".to_string(), |o| o.name.clone());
        egui::ComboBox::from_id_salt("shops origin")
            .selected_text(name)
            .width(200.0)
            .show_ui(ui, |ui| {
                for (id, o) in &rpg.origins {
                    if ui
                        .selectable_label(st.origin.as_deref() == Some(id.as_str()), &o.name)
                        .clicked()
                    {
                        st.origin = Some(id.clone());
                        st.presence = None;
                        st.trade = None;
                    }
                }
            });
        ui.add_space(10.0);
        let mut p = presence;
        ui.label("presence");
        if ui.add(egui::DragValue::new(&mut p).range(1..=20)).changed() {
            st.presence = Some(p);
        }
        let mut t = trade;
        ui.label("trade");
        if ui
            .add(egui::DragValue::new(&mut t).range(0..=100))
            .changed()
        {
            st.trade = Some(t);
        }
        let (b, s) = balance::prices(100, presence, trade);
        ui.label(theme::dim(format!(
            "pays {b}% to buy, gets {s}% selling · purse {} chits",
            short_num(purse as f64)
        )));
    });
    ui.add_space(6.0);

    let full = ui.available_rect_before_wrap();
    let list_w = 300.0;
    let left = egui::Rect::from_min_size(full.min, egui::vec2(list_w, full.height()));
    let right =
        egui::Rect::from_min_max(egui::pos2(full.min.x + list_w + 14.0, full.min.y), full.max);
    ui.allocate_rect(full, egui::Sense::hover());

    // The traders.
    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(left));
    lui.label(RichText::new("TRADERS").size(12.0).color(theme::TEXT_DIM));
    for s in &shops {
        let (goods, chits) = balance::stock(rpg, s, level);
        let worth: f64 = goods
            .iter()
            .map(|(i, n)| balance::worth(rpg, i) * f64::from(*n))
            .sum();
        let sel = tab.balance.shops.shop.as_deref() == Some(s.id.as_str());
        let frame = egui::Frame::new()
            .fill(if sel { theme::WIDGET } else { theme::PANEL })
            .stroke(egui::Stroke::new(
                1.0,
                if sel { theme::ACCENT } else { theme::BORDER },
            ))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(10));
        let r = frame
            .show(&mut lui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(&s.name).size(15.0).strong());
                ui.label(theme::dim(format!(
                    "{} · {}",
                    if s.role.is_empty() { "trader" } else { &s.role },
                    if s.at.is_empty() {
                        "nowhere yet"
                    } else {
                        &s.at
                    }
                )));
                ui.label(format!(
                    "{} goods worth {} · {} chits to buy with",
                    goods.len(),
                    short_num(worth.round()),
                    short_num(chits as f64)
                ));
                let buys = if s.buys.is_empty() {
                    "buys anything".to_string()
                } else {
                    format!("buys {}", s.buys.join(", "))
                };
                ui.label(theme::dim(buys + if s.fence { " · a fence" } else { "" }));
            })
            .response
            .interact(egui::Sense::click());
        if r.clicked() {
            tab.balance.shops.shop = Some(s.id.clone());
        }
        lui.add_space(6.0);
    }

    let Some(shop) = shops
        .iter()
        .find(|s| tab.balance.shops.shop.as_deref() == Some(s.id.as_str()))
    else {
        return;
    };
    let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(right));
    egui::ScrollArea::vertical()
        .id_salt("shop window")
        .auto_shrink([false, false])
        .show(&mut rui, |ui| {
            shop_window(
                ui, catalog, rpg, shop, &shops, level, presence, trade, purse, origin, acts,
            )
        });
}

#[allow(clippy::too_many_arguments)]
fn shop_window(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    rpg: &RpgRecords,
    shop: &Shop,
    shops: &[Shop],
    level: u32,
    presence: i32,
    trade: u32,
    purse: u64,
    origin: Option<&engine_rpg::origins::OriginDef>,
    acts: &mut Vec<Act>,
) {
    let (goods, chits) = balance::stock(rpg, shop, level);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{}'s goods", shop.name))
                .size(18.0)
                .strong(),
        );
        if ui.link("open their record").clicked() {
            acts.push(Act::Select("person".into(), shop.id.clone()));
        }
        if let Some(list) = &shop.restock
            && ui.link(format!("open {list}")).clicked()
        {
            acts.push(Act::Select("loot".into(), list.clone()));
        }
    });
    ui.label(theme::dim(format!(
        "What they hold the first time a level {level} player trades: {} rolled once with seed {}. \
         Chits rolled go to their purse ({} chits).",
        shop.restock.as_deref().unwrap_or("no list"),
        shop.seed,
        short_num(chits as f64)
    )));
    ui.add_space(6.0);
    let mut afford = 0;
    let mut total_buy = 0u64;
    egui::Grid::new(("shop goods", &shop.id))
        .striped(true)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for h in [
                "Item",
                "Count",
                "Category",
                "Worth",
                "You pay",
                "You get back",
                "",
            ] {
                ui.label(RichText::new(h).small().color(theme::TEXT_DIM));
            }
            ui.end_row();
            for (item, n) in &goods {
                let def = rpg.items.get(item);
                let name = def.map_or(item.clone(), |d| d.name.clone());
                let value = def.map_or(0, |d| d.value_chits);
                let (buy, sell) = balance::prices(value, presence, trade);
                total_buy += buy * u64::from(*n);
                if ui
                    .link(RichText::new(name).color(rarity_of(rpg, catalog, item)))
                    .clicked()
                {
                    acts.push(Act::Select("item".into(), item.clone()));
                }
                ui.label(n.to_string());
                ui.label(theme::dim(def.map_or("?", |d| d.category.as_str())));
                ui.label(short_num(f64::from(value)));
                let can = buy <= purse;
                if can {
                    afford += 1;
                }
                ui.label(
                    RichText::new(format!("{} chits", short_num(buy as f64))).color(if can {
                        theme::PLAY
                    } else {
                        theme::TEXT_DIM
                    }),
                );
                ui.label(theme::dim(format!("{} chits", short_num(sell as f64))));
                if def.is_none() {
                    ui.label(RichText::new("⚠ no item record").color(CONFLICT));
                } else if !can {
                    ui.label(theme::dim("more than the purse"));
                } else {
                    ui.label("");
                }
                ui.end_row();
            }
        });
    if goods.is_empty() {
        ui.label(theme::dim("Nothing in stock at this level"));
    }
    ui.label(theme::dim(format!(
        "{afford} of {} goods fit a starting purse of {} chits; all of it costs {} chits.",
        goods.len(),
        short_num(purse as f64),
        short_num(total_buy as f64)
    )));

    // The origin's kit, sold here.
    if let Some(o) = origin {
        ui.add_space(14.0);
        ui.label(
            RichText::new(format!("A {}'s kit, sold to {}", o.name, shop.name))
                .size(16.0)
                .strong(),
        );
        let mut sum = 0u64;
        egui::Grid::new(("shop kit", &shop.id))
            .striped(true)
            .spacing([18.0, 6.0])
            .show(ui, |ui| {
                for k in &o.kit {
                    let Some(def) = rpg.items.get(&k.item) else {
                        continue;
                    };
                    ui.label(&def.name);
                    ui.label(format!("× {}", k.count));
                    let (_, sell) = balance::prices(def.value_chits, presence, trade);
                    let each = if shop.fence {
                        (sell as f32 * 0.6) as u64
                    } else {
                        sell
                    };
                    if def.quest {
                        ui.label(theme::dim("can't sell: a quest item"));
                    } else if !shop.buys(&def.category) {
                        ui.label(theme::dim(format!("they don't buy {}", def.category)));
                    } else {
                        let t = each * u64::from(k.count);
                        sum += t;
                        ui.label(
                            RichText::new(format!("{} chits", short_num(t as f64))).color(DRAFT),
                        );
                    }
                    ui.end_row();
                }
            });
        let short = sum > chits;
        ui.label(
            RichText::new(format!(
                "All of it: {} chits; they have {} chits{}",
                short_num(sum as f64),
                short_num(chits as f64),
                if short {
                    ", not enough to buy it all"
                } else {
                    ""
                }
            ))
            .color(if short { theme::WARN } else { theme::TEXT_DIM }),
        );
    }

    // Checks across every trader.
    ui.add_space(14.0);
    ui.label(RichText::new("⚠  CHECKS").size(12.0).color(theme::WARN));
    let mut found = 0;
    for s in shops {
        if let Some(l) = &s.restock
            && !rpg.loot.contains_key(l)
        {
            found += 1;
            ui.label(
                RichText::new(format!(
                    "{} restocks from {l}, which isn't a loot list",
                    s.name
                ))
                .color(CONFLICT),
            );
        }
        if s.restock.is_none() {
            found += 1;
            ui.label(
                RichText::new(format!("{} has no restock list: nothing to sell", s.name))
                    .color(theme::WARN),
            );
        }
        // The dearest thing they'd buy from a player against what they can pay.
        let dearest = rpg
            .items
            .values()
            .filter(|d| s.buys(&d.category) && !d.quest && d.category != "money")
            .map(|d| {
                (
                    balance::prices(d.value_chits, presence, trade).1,
                    d.name.clone(),
                )
            })
            .max();
        let (_, purse_now) = balance::stock(rpg, s, level);
        if let Some((sell, name)) = dearest
            && sell > purse_now
        {
            found += 1;
            ui.label(theme::dim(format!(
                "{} can't pay for a {name} ({} chits; they have {})",
                s.name,
                short_num(sell as f64),
                short_num(purse_now as f64)
            )));
        }
    }
    let mut unbought: BTreeMap<String, usize> = BTreeMap::new();
    for d in rpg.items.values() {
        if d.category != "money" && !d.quest && !shops.iter().any(|s| s.buys(&d.category)) {
            *unbought.entry(d.category.clone()).or_default() += 1;
        }
    }
    if !unbought.is_empty() {
        found += 1;
        let list: Vec<String> = unbought.iter().map(|(c, n)| format!("{c} ({n})")).collect();
        ui.label(RichText::new(format!("No one buys: {}", list.join(", "))).color(theme::WARN));
    }
    if found == 0 {
        ui.label(theme::dim("Nothing found"));
    }
}
