//! Haggling at the trade screen (G11; the rules in `engine_rpg::market`): H on the chosen
//! row opens a small panel over the trade: what they ask, your price (Left and Right, or the
//! buttons), their patience, and what they last said. Offer, and within what they give they
//! shake on it; past it they meet you half way and their patience runs down; out of it they
//! won't haggle again today. Take their price to settle.

use engine::prelude::*;
use engine_rpg::market::{self, Haggled};
use engine_rpg::{Belongings, RpgRecords};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::input::UiEvent;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Pick};
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde_json::{Value, json};

use bevy_ecs::message::MessageCursor;

use crate::Phase;
use crate::flow::hero;
use crate::hud::trade::{self, Side, TradeState};
use crate::standing::{display, heading, line, small};

/// The panel's key.
pub const HAGGLE_SCREEN: &str = "rpg_haggle";
/// Where the first offer starts: this far past their price.
const OPENING: f32 = 0.15;

/// The haggle under way.
#[derive(Resource, Debug, Clone, Default)]
pub struct HaggleState {
    pub merchant: Option<Entity>,
    pub item: String,
    pub name: String,
    pub count: u32,
    pub selling: bool,
    pub ask: u64,
    pub offer: u64,
    pub patience: f32,
    pub give: f32,
    pub last: Option<Haggled>,
}

fn step(ask: u64) -> u64 {
    (ask / 20).max(1)
}

/// Opens the panel for the trade screen's chosen row.
pub fn open(world: &mut World) -> Result<(), String> {
    let st = begin(world)?;
    world.insert_resource(st);
    redraw(world);
    Ok(())
}

/// The haggle over the trade screen's chosen row: their price, and your first offer.
fn begin(world: &mut World) -> Result<HaggleState, String> {
    let h = hero(world).ok_or("no character")?;
    let ts = world
        .get_resource::<TradeState>()
        .cloned()
        .ok_or("not trading")?;
    let (side, item) = ts.selected.clone().ok_or("choose something first")?;
    let selling = side == Side::Pack;
    let records = world.resource::<RpgRecords>().clone();
    let def = records.item(&item)?.clone();
    let stolen = selling
        && world.get::<Belongings>(h).is_some_and(|b| {
            !b.stacks
                .iter()
                .any(|s| s.item == item && s.worn.is_none() && s.stolen_from.is_none())
        });
    let a = market::asking(world, h, ts.merchant, &def, stolen);
    let ask = if selling { a.sell } else { a.buy };
    if ask == 0 {
        return Err("it's worth nothing to them".into());
    }
    let now = engine_rpg::reputation::game_hours(world);
    let m = world
        .get::<engine_rpg::Merchant>(ts.merchant)
        .cloned()
        .unwrap_or_default();
    if now < m.sulk_until_h {
        return Err("they won't haggle with you again today".into());
    }
    let offer = if selling {
        ((ask as f32) * (1.0 + OPENING)).ceil() as u64
    } else {
        ((ask as f32) * (1.0 - OPENING)).floor().max(1.0) as u64
    };
    let give = market::give(world, h, ts.merchant);
    Ok(HaggleState {
        merchant: Some(ts.merchant),
        item,
        name: def.name.clone(),
        count: ts.count.max(1),
        selling,
        ask,
        offer,
        patience: market::patience(&m, now),
        give,
        last: None,
    })
}

fn redraw(world: &mut World) {
    if let Some(e) = screens::find_screen(world, HAGGLE_SCREEN) {
        screens::close_screen(world, e, true);
    }
    if let Err(e) = screens::show(world, HAGGLE_SCREEN, &json!({})) {
        tracing::warn!("haggle: {e}");
    }
}

fn close(world: &mut World) {
    if let Some(e) = screens::find_screen(world, HAGGLE_SCREEN) {
        screens::close_screen(world, e, false);
    }
}

/// The trade screen drawn again (its rows and prices after the deal).
fn refresh_trade(world: &mut World) {
    if let Some(e) = screens::find_screen(world, trade::SCREEN) {
        screens::close_screen(world, e, true);
        let _ = screens::show(world, trade::SCREEN, &json!({}));
    }
}

fn say(world: &mut World, good: bool, text: &str) {
    let kind = if good {
        ToastKind::Good
    } else {
        ToastKind::Bad
    };
    let mut c = text.chars();
    let text: String = c
        .next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default();
    toast::notify(world, kind, "coins", "", &text, 3.0);
}

/// Makes the offer (or takes `take`, their price): the deal, a counter, or they walk off.
pub(crate) fn offer(world: &mut World, price: u64) {
    let Some(h) = hero(world) else { return };
    let st = world.resource::<HaggleState>().clone();
    let Some(m) = st.merchant else { return };
    match market::haggle(world, h, m, &st.item, st.count, price, st.selling) {
        Ok(out) => {
            let mut s = world.resource_mut::<HaggleState>();
            s.patience = out.patience;
            if let Some(c) = out.counter {
                s.offer = c;
            }
            s.last = Some(out.clone());
            if out.deal {
                let verb = if st.selling { "Sold" } else { "Bought" };
                if let Some(mut ts) = world.get_resource_mut::<TradeState>() {
                    ts.deals.push((
                        true,
                        format!(
                            "{verb} {} {} · {} chits, haggled",
                            st.count,
                            st.name,
                            out.each * u64::from(st.count)
                        ),
                    ));
                }
                close(world);
                refresh_trade(world);
            } else if out.walked {
                close(world);
                say(world, false, &out.line);
            } else {
                redraw(world);
            }
        }
        Err(e) => {
            close(world);
            say(world, false, &e);
        }
    }
}

/// H at the trade screen; the panel's buttons and keys (`Update`).
pub fn keys(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    if *world.resource::<Phase>() != Phase::Play {
        return;
    }
    let open_now = screens::find_screen(world, HAGGLE_SCREEN).is_some();
    let trading = screens::find_screen(world, trade::SCREEN).is_some();
    let mut todo: Vec<String> = Vec::new();
    for ev in events {
        if let UiEvent::Action { action, .. } = ev
            && let Some(rest) = action.strip_prefix("haggle.")
        {
            todo.push(rest.to_string());
        }
    }
    if let Some(k) = world.get_resource::<ButtonInput<KeyCode>>() {
        if k.just_pressed(KeyCode::H) {
            todo.push(if open_now {
                "back".into()
            } else {
                "open".into()
            });
        }
        if open_now {
            if k.just_pressed(KeyCode::ArrowLeft) || k.just_pressed(KeyCode::A) {
                todo.push("down".into());
            }
            if k.just_pressed(KeyCode::ArrowRight) || k.just_pressed(KeyCode::D) {
                todo.push("up".into());
            }
            if k.just_pressed(KeyCode::Enter) {
                todo.push("offer".into());
            }
        }
    }
    for t in todo {
        match t.as_str() {
            "open" if trading => {
                if let Err(e) = open(world) {
                    say(world, false, &e);
                }
            }
            "down" | "up" => {
                let mut s = world.resource_mut::<HaggleState>();
                let d = step(s.ask);
                s.offer = if t == "up" {
                    s.offer + d
                } else {
                    s.offer.saturating_sub(d).max(1)
                };
                redraw(world);
            }
            "offer" => {
                let price = world.resource::<HaggleState>().offer;
                offer(world, price);
            }
            "take" => {
                let s = world.resource::<HaggleState>().clone();
                let price = s.last.and_then(|l| l.counter).unwrap_or(s.ask);
                offer(world, price);
            }
            "back" => close(world),
            _ => {}
        }
    }
    // The trade screen gone (Esc), the panel goes with it.
    if open_now && !trading {
        close(world);
    }
}

fn content(world: &mut World) -> El {
    let s = world.resource::<HaggleState>().clone();
    let theirs = s.last.as_ref().and_then(|l| l.counter).unwrap_or(s.ask);
    let saved = if s.selling {
        s.offer as i64 - s.ask as i64
    } else {
        s.ask as i64 - s.offer as i64
    };
    let push = saved as f32 / s.ask.max(1) as f32;
    let reach = if push <= s.give + 1e-4 {
        ("They might take that.", Colors::good())
    } else if push <= s.give * 2.5 {
        ("A stretch: they will haggle.", Color::hex(0xe0b85a))
    } else {
        ("They will take offence.", Colors::bad())
    };
    let pat_color = if s.patience > 0.6 {
        Colors::good()
    } else if s.patience > 0.3 {
        Color::hex(0xe0b85a)
    } else {
        Colors::bad()
    };
    let mut p = meridian::plate()
        .class("col")
        .with_style(|st| {
            st.width(520.0)
                .padding([22.0, 28.0])
                .gap(6.0)
                .align_items(Align::Center)
        })
        .child(display("Haggle", 30.0, Colors::text()))
        .child(small(
            format!(
                "{} {}{}",
                if s.selling { "Selling" } else { "Buying" },
                s.name,
                if s.count > 1 {
                    format!(" ×{}", s.count)
                } else {
                    String::new()
                }
            ),
            15.0,
            Colors::text_dim(),
        ))
        .child(heading(if s.selling { "They offer" } else { "They ask" }))
        .child(line(format!("{theirs} chits each"), 20.0, Colors::text()))
        .child(heading("Your price"))
        .child(
            El::new()
                .class("row")
                .with_style(|st| st.gap(18.0).align_items(Align::Center))
                .child(meridian::medallion("ui_minus", 40.0, "haggle.down"))
                .child(display(
                    format!("{}", s.offer),
                    46.0,
                    Colors::accent_light(),
                ))
                .child(meridian::medallion("ui_plus", 40.0, "haggle.up")),
        )
        .child(small(
            format!(
                "{}{} chits {} their price",
                if saved >= 0 { "" } else { "−" },
                saved.abs(),
                if s.selling { "over" } else { "under" }
            ),
            14.0,
            Colors::text_dim(),
        ))
        .child(line(reach.0, 15.0, reach.1))
        .child(heading("Their patience"))
        .child(meridian::meter(300.0, s.patience))
        .child(small(
            match s.patience {
                x if x > 0.6 => "Patient",
                x if x > 0.3 => "Losing patience",
                _ => "At the end of it",
            },
            13.0,
            pat_color,
        ));
    if let Some(l) = &s.last {
        p = p.child(
            El::new()
                .with_style(|st| st.margin([10.0, 0.0, 0.0, 0.0]))
                .child(line(l.line.clone(), 17.0, Colors::text())),
        );
    }
    p = p.child(
        El::new()
            .class("row")
            .with_style(|st| st.gap(10.0).margin([14.0, 0.0, 0.0, 0.0]))
            .child(El::button(format!("Offer {}", s.offer), "haggle.offer"))
            .child(El::button(format!("Take {theirs}"), "haggle.take"))
            .child(
                El::new()
                    .class("button ghost")
                    .on_click("haggle.back")
                    .child(El::text("Back").pick_ignore()),
            ),
    );
    p = p.child(
        El::new()
            .class("row")
            .with_style(|st| st.gap(18.0).margin([8.0, 0.0, 0.0, 0.0]))
            .child(widgets::key_hint2(["Left", "Right"], ["", ""], "Price"))
            .child(widgets::key_hint("Enter", "A", "Offer"))
            .child(widgets::key_hint("H", "B", "Back")),
    );
    El::new()
        .with_style(|st| st.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.5)))
        .child(p)
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: HAGGLE_SCREEN.into(),
            modal: true,
            layer: 26,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(c),
    )?;
    sp.root.ok_or_else(|| "the haggle panel is empty".into())
}

pub fn register(app: &mut App) {
    app.init_resource::<HaggleState>();
    app.world.resource_mut::<ScreenRegistry>().add(
        HAGGLE_SCREEN,
        "Haggling over the trade screen's chosen row: their price, yours, their patience, \
         Offer and Take their price (engine_rpg::market::haggle).",
        "{}",
        build_screen,
    );
    app.add_systems(Update, keys);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// H on a sword at the smith's: the panel asks their price and starts you below it; a
    /// smith out of patience won't haggle again today.
    #[test]
    fn the_panel_starts_below_their_price_and_a_sulking_smith_wont_haggle() {
        use engine::core::time::TimeSource;
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::default(),
            ))
            .id();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand",
                   "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        app.world.get_mut::<Belongings>(h).unwrap().chits = 2000;
        let m = app
            .world
            .spawn((
                Name::new("Garr Holm"),
                engine_rpg::Opinion::new("villager", "folk", "westend.holm"),
                engine_rpg::Merchant {
                    stock: vec![engine_rpg::Stack::new("arming_sword", 2)],
                    ..Default::default()
                },
            ))
            .id();
        app.world.insert_resource(TradeState {
            merchant: m,
            selected: Some((Side::Wares, "arming_sword".into())),
            count: 1,
            deals: Vec::new(),
        });
        let st = begin(&mut app.world).unwrap();
        assert_eq!(st.name, "Arming sword");
        assert!(!st.selling && st.ask > 50);
        assert!(st.offer < st.ask && st.offer as f32 >= st.ask as f32 * 0.8);
        assert!((st.patience - 1.0).abs() < 1e-6 && st.give > 0.0);
        app.world.insert_resource(st.clone());
        let _ = content(&mut app.world);

        // An insult: they walk, and the panel won't open again.
        let out =
            market::haggle(&mut app.world, h, m, "arming_sword", 1, st.ask / 3, false).unwrap();
        assert!(out.walked, "{out:?}");
        assert!(begin(&mut app.world).is_err());
    }
}
