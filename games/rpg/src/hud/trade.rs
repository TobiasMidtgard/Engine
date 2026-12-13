//! The trade screen (`rpg_trade`): a merchant's wares on the left, your pack on the right, the
//! chosen thing in the middle with its price, how many, and Buy or Sell; both purses in
//! ascents, marks and chits; what you can't sell said plainly (stolen, not what they buy,
//! needed for a quest). Every deal goes through the rules (`rpg.buy`, `rpg.sell`), so prices,
//! skill use and the merchant's purse stay theirs.
//!
//! `rpg.trade` (the conversations' `<<trade>>`) opens it: the game wraps the rules' API so the
//! screen is up when the call returns, and the conversation waits until it closes.

use bevy_ecs::message::MessageCursor;
use engine::prelude::*;
use engine_rpg::{Belongings, Merchant, RpgRecords};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::input::UiEvent;
use engine_ui::items::{ItemDatabase, ItemStack};
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Corners, Fill, Pick};
use engine_ui::text::TITLE_FONT;
use engine_ui::theme::Theme;
use engine_ui::widgets;
use serde_json::{Value, json};

/// The screen's key.
pub const SCREEN: &str = "rpg_trade";

/// Which side a row is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The merchant's wares (you buy).
    Wares,
    /// Your pack (you sell).
    Pack,
}

/// The open trade.
#[derive(Resource, Debug, Clone)]
pub struct TradeState {
    pub merchant: Entity,
    pub selected: Option<(Side, String)>,
    pub count: u32,
    /// This visit's deals, newest last ("Bought 2 Rations · 9 chits").
    pub deals: Vec<(bool, String)>,
}

/// Registers the screen and wraps `rpg.trade` so it opens (after the RPG plugin and the UI
/// plugin).
pub fn register(app: &mut App) {
    app.world.resource_mut::<ScreenRegistry>().add(
        SCREEN,
        "Trade with a merchant: their wares, your pack, prices, Buy and Sell through rpg.buy/rpg.sell. {\"merchant\": name or id}",
        r#"{"merchant": "Wenna Kell"}"#,
        build_screen,
    );
    let inner = app
        .world
        .resource::<engine::core::registry::ApiRegistry>()
        .get("rpg.trade")
        .cloned();
    if let Some(inner) = inner {
        let summary = format!("{} The game's trade screen opens.", inner.summary);
        app.register_api(
            "rpg.trade",
            &summary,
            &inner.args_example.clone(),
            move |world, args| {
                let out = (inner.func)(world, args.clone())?;
                if out.get("ok") != Some(&Value::Bool(false))
                    && let Some(sel) = args.get("merchant")
                {
                    let m = engine::core::registry::resolve_entity(world, sel)?;
                    open(world, m)?;
                }
                Ok(out)
            },
        );
    }
}

/// Opens trade with `merchant`.
pub fn open(world: &mut World, merchant: Entity) -> Result<(), String> {
    if world.get::<Merchant>(merchant).is_none() {
        return Err("they don't trade".into());
    }
    world.insert_resource(TradeState {
        merchant,
        selected: None,
        count: 1,
        deals: Vec::new(),
    });
    if let Some(e) = screens::find_screen(world, SCREEN) {
        screens::close_screen(world, e, true);
    }
    screens::show(world, SCREEN, &json!({}))?;
    // The first thing on their shelf, so the middle has something to say.
    let first = rows(world, Side::Wares).into_iter().next();
    if let Some(r) = first {
        world.resource_mut::<TradeState>().selected = Some((Side::Wares, r.item));
        rebuild(world);
    }
    Ok(())
}

// ------------------------------------------------------------------------------- the rows

/// One line of wares or of the pack.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    item: String,
    name: String,
    count: u32,
    /// Price each, chits.
    price: u64,
    /// Why it can't change hands, if it can't.
    blocked: Option<String>,
    /// Stolen goods (a fence takes its cut).
    stolen: bool,
}

fn records(world: &World) -> RpgRecords {
    world.resource::<RpgRecords>().clone()
}

fn hero(world: &mut World) -> Option<Entity> {
    crate::flow::hero(world)
}

fn rows(world: &mut World, side: Side) -> Vec<Row> {
    let Some(st) = world.get_resource::<TradeState>().cloned() else {
        return Vec::new();
    };
    let Some(h) = hero(world) else {
        return Vec::new();
    };
    let Some(m) = world.get::<Merchant>(st.merchant).cloned() else {
        return Vec::new();
    };
    let recs = records(world);
    let bag = world.get::<Belongings>(h).cloned().unwrap_or_default();
    let mut out: Vec<Row> = Vec::new();
    let mut add = |item: &str, count: u32, row: &dyn Fn(&engine_rpg::ItemDef) -> Row| {
        if let Some(r) = out.iter_mut().find(|r| r.item == item) {
            r.count += count;
            return;
        }
        if let Some(d) = recs.items.get(item) {
            let mut r = row(d);
            r.count = count;
            out.push(r);
        }
    };
    match side {
        Side::Wares => {
            for s in &m.stock {
                // The rules' own price: the region's worth of the category, the merchant's.
                let buy = recs.items.get(&s.item).map_or(0, |d| {
                    engine_rpg::market::asking(world, h, st.merchant, d, false).buy
                });
                let row = |d: &engine_rpg::ItemDef| Row {
                    item: d.id.clone(),
                    name: d.name.clone(),
                    count: 0,
                    price: buy,
                    blocked: (buy > bag.chits).then(|| "you can't afford it".to_string()),
                    stolen: false,
                };
                add(&s.item, s.count, &row);
            }
        }
        Side::Pack => {
            for s in bag.stacks.iter().filter(|s| s.worn.is_none()) {
                let stolen = s.stolen_from.is_some();
                // What they pay for one: the region's worth, their glut of it lately, and a
                // fence's cut on stolen goods only.
                let each = recs.items.get(&s.item).map_or(0, |d| {
                    engine_rpg::market::asking(world, h, st.merchant, d, stolen).sell
                });
                let row = |d: &engine_rpg::ItemDef| {
                    let blocked = if d.quest {
                        Some("you need that".to_string())
                    } else if !m.buys.is_empty() && !m.buys.contains(&d.category) {
                        Some(format!("they don't buy {}", d.category))
                    } else if stolen && !m.fence {
                        Some("stolen: they won't touch it".to_string())
                    } else if each == 0 {
                        Some("worth nothing to them".to_string())
                    } else {
                        None
                    };
                    Row {
                        item: d.id.clone(),
                        name: if stolen {
                            format!("{} (stolen)", d.name)
                        } else {
                            d.name.clone()
                        },
                        count: 0,
                        price: each,
                        blocked,
                        stolen,
                    }
                };
                add(&s.item, s.count, &row);
            }
        }
    }
    out.sort_by(|a, b| {
        a.blocked
            .is_some()
            .cmp(&b.blocked.is_some())
            .then(b.price.cmp(&a.price))
            .then(a.name.cmp(&b.name))
    });
    out
}

// --------------------------------------------------------------------------------- money

/// A purse as coins: ascents (gold), marks (silver), chits (copper), the empty ones left out
/// (but at least the chits).
pub fn purse(chits: u64, size: f32) -> El {
    let (a, m, c) = (chits / 100, (chits / 10) % 10, chits % 10);
    let coin = |n: u64, inner: u32, outer: u32, name: &str| {
        El::new()
            .class("row")
            .with_style(|s| s.gap(5.0).align_items(Align::Center))
            .tooltip(name, "")
            .child(
                El::new()
                    .with_style(move |s| {
                        s.size(size * 0.72, size * 0.72)
                            .radius(Corners::all(size))
                            .background(Fill::Radial {
                                inner: Color::hex(inner),
                                outer: Color::hex(outer),
                            })
                            .border(1.0, Color::hexa(0x00000070))
                    })
                    .pick_ignore(),
            )
            .child(
                El::text(n.to_string())
                    .text_style(|t| t.bold().tabular().nowrap())
                    .with_style(move |s| s.font_size(size).color(Colors::text()))
                    .pick_ignore(),
            )
    };
    let mut row = El::new()
        .class("row")
        .with_style(|s| s.gap(12.0).align_items(Align::Center));
    if a > 0 {
        row = row.child(coin(a, 0xffe7a0, 0xb07a1c, "Ascents (100 chits)"));
    }
    if a > 0 || m > 0 {
        row = row.child(coin(m, 0xf2f4f6, 0x8a929c, "Marks (10 chits)"));
    }
    row.child(coin(c, 0xf0b07a, 0x8c4a22, "Chits"))
}

// ------------------------------------------------------------------------------ the screen

fn text(t: impl Into<String>, size: f32, color: Color) -> El {
    El::text(t)
        .text_style(|t| t.nowrap())
        .with_style(move |s| s.font_size(size).color(color))
        .pick_ignore()
}

fn display(t: impl Into<String>, size: f32, color: Color) -> El {
    El::text(t)
        .text_style(|t| t.bold().nowrap().shadow())
        .with_style(move |s| s.font_size(size).font_family(TITLE_FONT).color(color))
        .pick_ignore()
}

fn caps(t: &str) -> El {
    El::text(t)
        .class("m_label")
        .text_style(|t| t.nowrap().bold())
        .with_style(|s| s.font_size(14.0))
        .pick_ignore()
}

fn stack(item: &str, count: u32) -> ItemStack {
    ItemStack::new(item, count)
}

fn row_el(theme: &Theme, db: &ItemDatabase, side: Side, r: &Row, selected: bool) -> El {
    let key = match side {
        Side::Wares => "buy",
        Side::Pack => "sell",
    };
    let dim = r.blocked.is_some();
    let price_color = match (side, dim) {
        (_, true) => Colors::text_dim().fade(0.6),
        (Side::Wares, false) => Colors::accent_light(),
        (Side::Pack, false) => Color::hex(0x9fd08a),
    };
    let mut name_col = El::new()
        .class("col")
        .with_style(|s| s.grow(1.0).gap(2.0))
        .child(
            El::text(r.name.clone())
                .text_style(|t| t.semibold().nowrap())
                .with_style(move |s| {
                    s.font_size(17.0).color(if dim {
                        Colors::text_dim()
                    } else {
                        Colors::text()
                    })
                })
                .pick_ignore(),
        );
    if let Some(why) = &r.blocked {
        name_col = name_col.child(text(why.clone(), 13.0, Color::hex(0xd99a7a)));
    } else if r.count > 1 {
        name_col = name_col.child(text(
            format!("{} in stock", r.count),
            13.0,
            Colors::text_dim(),
        ));
    }
    El::new()
        .class("list_item")
        .selected(selected)
        .on_click(format!("rpg.trade.pick:{key}:{}", r.item))
        .focusable(true)
        .with_style(|s| {
            s.gap(14.0)
                .align_items(Align::Center)
                .padding([6.0, 12.0])
                .height(72.0)
        })
        .child(engine_ui::inventory::item_slot(
            theme,
            db,
            Some(&stack(&r.item, r.count)),
            56.0,
        ))
        .child(name_col)
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(6.0).align_items(Align::Center))
                .child(
                    El::text(r.price.to_string())
                        .text_style(|t| t.bold().tabular().nowrap())
                        .with_style(move |s| s.font_size(20.0).color(price_color))
                        .pick_ignore(),
                )
                .child(
                    El::new()
                        .with_style(|s| {
                            s.size(13.0, 13.0)
                                .radius(Corners::all(7.0))
                                .background(Fill::Radial {
                                    inner: Color::hex(0xf0b07a),
                                    outer: Color::hex(0x8c4a22),
                                })
                        })
                        .pick_ignore(),
                ),
        )
}

fn column(
    world: &mut World,
    side: Side,
    title: &str,
    who: &str,
    chits: u64,
    selected: &Option<(Side, String)>,
) -> El {
    let theme = world.resource::<Theme>().clone();
    let db = world
        .get_resource::<ItemDatabase>()
        .cloned()
        .unwrap_or_else(|| crate::mirror::item_database(&records(world)));
    let list = rows(world, side);
    let mut items = El::new()
        .class("col scroll")
        .id(match side {
            Side::Wares => "rpg_trade_wares",
            Side::Pack => "rpg_trade_pack",
        })
        .with_style(|s| s.gap(4.0).height(560.0).padding([4.0, 2.0]));
    if list.is_empty() {
        items = items.child(
            El::text(match side {
                Side::Wares => "Nothing left on the shelf.",
                Side::Pack => "Nothing in your pack to sell.",
            })
            .with_style(|s| s.font_size(16.0).color(Colors::text_dim()).margin(20.0))
            .pick_ignore(),
        );
    }
    for r in &list {
        let on = selected
            .as_ref()
            .is_some_and(|(s, i)| *s == side && *i == r.item);
        items = items.child(row_el(&theme, &db, side, r, on));
    }
    meridian::plate()
        .class("col")
        .with_style(|s| s.width(520.0).padding([18.0, 18.0]).gap(10.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.align_items(Align::Center).gap(10.0))
                .child(caps(title))
                .child(El::new().with_style(|s| s.grow(1.0)))
                .child(text(
                    format!("{} things", list.iter().map(|r| r.count).sum::<u32>()),
                    14.0,
                    Colors::text_dim(),
                )),
        )
        .child(items)
        .child(meridian::divider(480.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.align_items(Align::Center).gap(10.0))
                .child(text(format!("{who} purse"), 15.0, Colors::text_dim()))
                .child(El::new().with_style(|s| s.grow(1.0)))
                .child(purse(chits, 20.0)),
        )
}

fn middle(world: &mut World, st: &TradeState) -> El {
    let theme = world.resource::<Theme>().clone();
    let recs = records(world);
    let db = world
        .get_resource::<ItemDatabase>()
        .cloned()
        .unwrap_or_else(|| crate::mirror::item_database(&recs));
    let chosen = st.selected.clone().and_then(|(side, item)| {
        rows(world, side)
            .into_iter()
            .find(|r| r.item == item)
            .map(|r| (side, r))
    });
    let mut deal = El::new()
        .class("col")
        .with_style(|s| s.gap(12.0).align_items(Align::Center));
    if let Some((side, r)) = &chosen {
        let n = st.count.clamp(1, r.count.max(1));
        // Selling several: each one more fetches less (the merchant's glut).
        let total = match (side, hero(world), recs.items.get(&r.item)) {
            (Side::Pack, Some(h), Some(d)) => {
                engine_rpg::market::selling(world, h, st.merchant, d, r.stolen, n, 0)
            }
            _ => r.price * u64::from(n),
        };
        let verb = match side {
            Side::Wares => "Buy",
            Side::Pack => "Sell",
        };
        deal = deal
            .child(
                El::new()
                    .class("row")
                    .with_style(|s| s.gap(10.0).align_items(Align::Center))
                    .child(
                        meridian::medallion("ui_minus", 38.0, "rpg.trade.count:-1")
                            .disabled(n <= 1),
                    )
                    .child(
                        El::new()
                            .class("m_well")
                            .with_style(|s| s.width(96.0).height(44.0).center())
                            .child(display(format!("{n}"), 24.0, Colors::text())),
                    )
                    .child(
                        meridian::medallion("ui_plus", 38.0, "rpg.trade.count:1")
                            .disabled(n >= r.count),
                    )
                    .child(
                        El::new()
                            .class("chip")
                            .on_click("rpg.trade.count:all")
                            .focusable(true)
                            .with_style(|s| s.padding([6.0, 12.0]))
                            .child(text("All", 15.0, Colors::text())),
                    ),
            )
            .child(
                El::new()
                    .class("row")
                    .with_style(|s| s.gap(10.0).align_items(Align::Center))
                    .child(text(
                        if *side == Side::Wares {
                            "You pay"
                        } else {
                            "You get"
                        },
                        16.0,
                        Colors::text_dim(),
                    ))
                    .child(purse(total, 22.0)),
            )
            .child(
                El::new()
                    .class(if *side == Side::Wares {
                        "m_button"
                    } else {
                        "m_button_dark"
                    })
                    .on_click("rpg.trade.deal")
                    .focusable(true)
                    .disabled(r.blocked.is_some())
                    .with_style(|s| s.width(300.0).height(52.0).center())
                    .child(
                        El::text(match &r.blocked {
                            Some(why) => capital(why),
                            None => {
                                format!("{verb} {n} · {}", engine_rpg::items::money_text(total))
                            }
                        })
                        .text_style(|t| t.bold().nowrap())
                        .with_style(|s| s.font_size(17.0))
                        .pick_ignore(),
                    ),
            );
    }
    let details = engine_ui::inventory::item_details(
        &theme,
        &db,
        chosen
            .as_ref()
            .map(|(_, r)| stack(&r.item, r.count))
            .as_ref(),
        None,
        None,
        Vec::new(),
    );
    let mut ledger = El::new()
        .class("col")
        .with_style(|s| s.gap(4.0).width(pct_w()));
    for (bought, line) in st.deals.iter().rev().take(4) {
        ledger = ledger.child(text(
            line.clone(),
            14.0,
            if *bought {
                Colors::accent_light()
            } else {
                Color::hex(0x9fd08a)
            },
        ));
    }
    let mut col = meridian::plate()
        .class("col")
        .with_style(|s| s.width(420.0).padding([20.0, 22.0]).gap(14.0).height(706.0))
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.grow(1.0))
                .child(details),
        );
    if chosen.is_some() {
        col = col.child(meridian::divider(370.0)).child(deal);
    }
    if !st.deals.is_empty() {
        col = col
            .child(meridian::divider(370.0))
            .child(caps("THIS VISIT"))
            .child(ledger);
    }
    col
}

fn pct_w() -> f32 {
    370.0
}

/// What a person is ("Innkeeper"), from their record.
pub fn role_of(world: &World, e: Entity) -> Option<String> {
    let id = &world.get::<crate::people::Person>(e)?.id;
    world
        .get_resource::<crate::people::People>()?
        .0
        .get(id)
        .map(|d| d.role.clone())
        .filter(|r| !r.is_empty())
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn content(world: &mut World) -> El {
    let Some(st) = world.get_resource::<TradeState>().cloned() else {
        return El::new();
    };
    let name = world
        .get::<Name>(st.merchant)
        .map_or("A merchant".to_string(), |n| n.as_str().to_string());
    let role = role_of(world, st.merchant).unwrap_or_else(|| "Merchant".into());
    let m = world
        .get::<Merchant>(st.merchant)
        .cloned()
        .unwrap_or_default();
    let mine = hero(world)
        .and_then(|h| world.get::<Belongings>(h).map(|b| b.chits))
        .unwrap_or(0);
    let buys = if m.buys.is_empty() {
        "Buys anything".to_string()
    } else {
        format!("Buys {}", m.buys.join(", "))
    };

    let wares = column(
        world,
        Side::Wares,
        "THEIR WARES",
        "Their",
        m.chits,
        &st.selected,
    );
    let pack = column(world, Side::Pack, "YOUR PACK", "Your", mine, &st.selected);
    let mid = middle(world, &st);
    // The market: where it is and what it prices its own way, and the shop's hours.
    let market = match hero(world) {
        Some(h) => engine_rpg::market::market_json(world, h, st.merchant),
        None => Value::Null,
    };
    let market_line = {
        let get = |k: &str| {
            market
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let mut parts: Vec<String> = Vec::new();
        let about = get("about");
        if !about.is_empty() {
            parts.push(capital(&about));
        }
        let hours = get("hours");
        if !hours.is_empty() {
            parts.push(format!("Open {hours}"));
        }
        parts.join(" · ")
    };

    El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.8)))
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.gap(16.0)
                        .align_items(Align::Center)
                        .margin([0.0, 0.0, 14.0, 0.0])
                })
                .child(meridian::badge("marker_vendor", 54.0))
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.gap(2.0))
                        .child(display(name, 36.0, Colors::text()))
                        .child(text(
                            format!(
                                "{role} · {buys}{}",
                                if m.fence { " · buys stolen goods" } else { "" }
                            ),
                            16.0,
                            Colors::accent_light(),
                        ))
                        .child_opt(
                            (!market_line.is_empty())
                                .then(|| text(market_line.clone(), 14.0, Colors::text_dim())),
                        ),
                ),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(18.0).align_items(Align::Start))
                .child(wares)
                .child(mid)
                .child(pack),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([16.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint("Click", "", "Choose"))
                .child(widgets::key_hint("Right click", "", "Buy or sell one"))
                .child(widgets::key_hint("Enter", "", "Deal"))
                .child(widgets::key_hint("H", "", "Haggle"))
                .child(widgets::key_hint("Esc", "", "Leave")),
        )
}

fn build_screen(world: &mut World, args: &Value) -> Result<Entity, String> {
    if let Some(sel) = args.get("merchant") {
        let m = engine::core::registry::resolve_entity(world, sel)?;
        if world.get::<Merchant>(m).is_none() {
            return Err("they don't trade".into());
        }
        world.insert_resource(TradeState {
            merchant: m,
            selected: None,
            count: 1,
            deals: Vec::new(),
        });
    }
    if world.get_resource::<TradeState>().is_none() {
        return Err("no merchant: pass {\"merchant\": name}".into());
    }
    let el = content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: SCREEN.into(),
            modal: true,
            layer: 22,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(el),
    )?;
    sp.root.ok_or_else(|| "the trade screen is empty".into())
}

fn rebuild(world: &mut World) {
    let Some(root) = screens::find_screen(world, SCREEN) else {
        return;
    };
    // Keep where the lists were scrolled to.
    let keep: Vec<(String, engine_ui::node::ScrollState)> = ["rpg_trade_wares", "rpg_trade_pack"]
        .iter()
        .filter_map(|id| {
            screens::find_in(world, root, id)
                .and_then(|e| world.get::<engine_ui::node::ScrollState>(e).copied())
                .map(|s| (id.to_string(), s))
        })
        .collect();
    let el = El::new().class("screen").child(content(world));
    let _ = engine_ui::el::replace_children(world, root, &[el]);
    for (id, s) in keep {
        if let Some(e) = screens::find_in(world, root, &id) {
            world.entity_mut(e).insert(s);
        }
    }
}

// ------------------------------------------------------------------------------ the deals

fn deal(world: &mut World, side: Side, item: &str, count: u32) {
    let Some(st) = world.get_resource::<TradeState>().cloned() else {
        return;
    };
    let name = records(world)
        .items
        .get(item)
        .map_or(item.to_string(), |d| d.name.clone());
    let api = match side {
        Side::Wares => "rpg.buy",
        Side::Pack => "rpg.sell",
    };
    let out = engine::core::registry::call_api(
        world,
        api,
        json!({"merchant": st.merchant.to_bits(), "item": item, "count": count}),
    );
    match out {
        Ok(v) if v["ok"] != false => {
            let price = v["price"].as_str().unwrap_or_default().to_string();
            let line = match side {
                Side::Wares => format!("Bought {count} {name} · {price}"),
                Side::Pack => format!("Sold {count} {name} · {price}"),
            };
            let mut s = world.resource_mut::<TradeState>();
            s.deals.push((side == Side::Wares, line));
            s.count = 1;
        }
        Ok(v) => toast(world, v["why"].as_str().unwrap_or("no deal")),
        Err(e) => toast(world, &e),
    }
    // Sold out: choose what is next on that side.
    let left = rows(world, side);
    let mut s = world.resource_mut::<TradeState>();
    if !left.iter().any(|r| r.item == item) {
        s.selected = left.first().map(|r| (side, r.item.clone()));
    }
}

fn toast(world: &mut World, why: &str) {
    engine_ui::toast::notify(
        world,
        engine_ui::toast::ToastKind::Bad,
        "coins",
        "",
        &capital(why),
        2.5,
    );
}

/// The screen's clicks, right clicks and Enter (`Update`).
pub fn update(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    if screens::find_screen(world, SCREEN).is_none() {
        return;
    }
    let mut changed = false;
    let enter = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(KeyCode::Enter));
    let mut events: Vec<(String, bool)> = events
        .into_iter()
        .filter_map(|ev| match ev {
            UiEvent::Action { action, alt, .. } => Some((action, alt)),
            _ => None,
        })
        .collect();
    if enter {
        events.push(("rpg.trade.deal".into(), false));
    }
    for (action, alt) in events {
        if let Some(rest) = action.strip_prefix("rpg.trade.pick:") {
            let Some((key, item)) = rest.split_once(':') else {
                continue;
            };
            let side = if key == "buy" {
                Side::Wares
            } else {
                Side::Pack
            };
            if alt {
                deal(world, side, item, 1);
            } else {
                let mut s = world.resource_mut::<TradeState>();
                if s.selected.as_ref() != Some(&(side, item.to_string())) {
                    s.count = 1;
                }
                s.selected = Some((side, item.to_string()));
            }
            changed = true;
        } else if let Some(d) = action.strip_prefix("rpg.trade.count:") {
            let Some((side, item)) = world.resource::<TradeState>().selected.clone() else {
                continue;
            };
            let have = rows(world, side)
                .into_iter()
                .find(|r| r.item == item)
                .map_or(1, |r| r.count.max(1));
            let mut s = world.resource_mut::<TradeState>();
            s.count = match d {
                "all" => have,
                d => (s.count as i64 + d.parse::<i64>().unwrap_or(0)).clamp(1, have as i64) as u32,
            };
            changed = true;
        } else if action == "rpg.trade.deal" {
            let Some((side, item)) = world.resource::<TradeState>().selected.clone() else {
                continue;
            };
            let n = world.resource::<TradeState>().count.max(1);
            deal(world, side, &item, n);
            changed = true;
        }
    }
    if changed {
        rebuild(world);
    }
}
