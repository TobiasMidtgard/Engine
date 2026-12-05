//! The train screen (`rpg_train`): what a trainer teaches, each skill with your level on a
//! brass bar to the trainer's limit, its rank, and what the next point costs; the five
//! training points a character level gives as pips; your purse. Train pays through the rules
//! (`rpg.train`, one point a click), so prices and limits stay theirs.
//!
//! The conversations' `<<train>>` (no points named) opens it: the game wraps `rpg.train` so
//! the screen is up when the call returns, and the conversation waits until it closes. A call
//! that names its points trains straight away, as before.

use bevy_ecs::message::MessageCursor;
use engine::prelude::*;
use engine_rpg::{Belongings, Progress, Rank, RpgRecords, Skills, Trainer};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::input::UiEvent;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Corners, Fill, Pick, pct};
use engine_ui::text::TITLE_FONT;
use engine_ui::widgets;
use serde_json::{Value, json};

use super::trade::{purse, role_of};

/// The screen's key.
pub const SCREEN: &str = "rpg_train";
/// Training points a character level gives.
const PER_LEVEL: u32 = 5;

/// The open training.
#[derive(Resource, Debug, Clone)]
pub struct TrainState {
    pub trainer: Entity,
    pub selected: Option<String>,
    /// This visit's lessons, newest last.
    pub lessons: Vec<String>,
}

/// Registers the screen and wraps `rpg.train` so `<<train>>` opens it (after the RPG plugin
/// and the UI plugin).
pub fn register(app: &mut App) {
    app.world.resource_mut::<ScreenRegistry>().add(
        SCREEN,
        "Train with a trainer: their skills, your levels to their limit, the next point's price, training points left. {\"trainer\": name or id}",
        r#"{"trainer": "Hedd Mallory"}"#,
        build_screen,
    );
    let inner = app
        .world
        .resource::<engine::core::registry::ApiRegistry>()
        .get("rpg.train")
        .cloned();
    if let Some(inner) = inner {
        let summary = format!(
            "{} Without points, with a trainer, the game's train screen opens instead.",
            inner.summary
        );
        app.register_api(
            "rpg.train",
            &summary,
            &inner.args_example.clone(),
            move |world, args| {
                let screen = args.get("points").is_none_or(Value::is_null)
                    && args.get("trainer").is_some_and(|t| !t.is_null())
                    && screens::find_screen(world, SCREEN).is_none();
                if screen {
                    let t = engine::core::registry::resolve_entity(world, &args["trainer"])?;
                    if world.get::<Trainer>(t).is_some() {
                        open(world, t)?;
                        return Ok(json!({"ok": true, "screen": SCREEN}));
                    }
                }
                (inner.func)(world, args)
            },
        );
    }
}

/// Opens training with `trainer`.
pub fn open(world: &mut World, trainer: Entity) -> Result<(), String> {
    let first = world
        .get::<Trainer>(trainer)
        .ok_or("they don't teach")?
        .skills
        .first()
        .cloned();
    world.insert_resource(TrainState {
        trainer,
        selected: first,
        lessons: Vec::new(),
    });
    screens::show(world, SCREEN, &json!({}))?;
    Ok(())
}

/// The price of raising a skill from `level` by one (the rules' `rpg.train`).
fn price(level: u32) -> u64 {
    let to = level + 1;
    if to >= 100 { 300 } else { 2 * u64::from(to) }
}

fn rank_name(rank: u8) -> &'static str {
    match rank {
        0 | 1 => "Apprentice",
        2 => "Adept",
        3 => "Expert",
        _ => "Master",
    }
}

/// A skill's picture: its own where the icon set has one, else its group's.
fn skill_icon(id: &str, group: &str) -> &'static str {
    match id {
        "daggers" => "dagger",
        "axes" => "axe",
        "maces" | "great_axes_and_hammers" | "smithing" => "hammer",
        "two_handed_blades" => "greatsword",
        "spears" => "staff",
        "shields" | "off_hand" => "shield",
        "bows" => "bow",
        "firearms" => "pistol",
        "unarmed" => "gloves",
        "athletics" => "stamina",
        "acrobatics" => "ability_dash",
        "climbing" => "rope",
        "light_armour" => "chest_armor",
        "heavy_armour" => "helmet",
        "riding" => "boots",
        "sneak" | "disguise" => "cloak",
        "lockcraft" => "lockpick",
        "pickpocket" | "trade" => "coins",
        "sleight_of_hand" => "key",
        "alchemy" => "potion_health",
        "enchanting" => "gem_sapphire",
        "engineering" => "circuit",
        "cooking" => "meat",
        "animal_handling" => "herb",
        "evocation" => "ability_fireball",
        "malefice" => "ability_lightning",
        "vitalism" => "ability_heal",
        "shaping" => "ability_frost",
        "pactbinding" => "quest_contract",
        "illusion" => "crystal_glow",
        "domination" => "ability_time_slow",
        _ => group_icon(group),
    }
}

fn group_icon(group: &str) -> &'static str {
    match group {
        "combat" => "sword",
        "body" => "heart",
        "stealth" => "lockpick",
        "social" => "scroll",
        "craft" => "hammer",
        "magic" => "spellbook",
        "piloting" => "compass",
        _ => "star",
    }
}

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

/// A level bar: filled to `level`, a notch at the trainer's `cap`, out of 100.
fn level_bar(level: u32, cap: u32, width: f32) -> El {
    let frac = (level as f32 / 100.0).clamp(0.0, 1.0);
    let cap_x = width * (cap as f32 / 100.0).clamp(0.0, 1.0);
    El::new()
        .with_style(move |s| {
            s.width(width)
                .height(14.0)
                .radius(Corners::all(7.0))
                .background(Color::hexa(0x0b0c0ee0))
                .border(1.0, Colors::accent().fade(0.6))
        })
        .child(
            // What the trainer can still teach.
            El::new()
                .with_style(move |s| {
                    s.position(engine_ui::style::Position::Absolute)
                        .left(0.0)
                        .top(0.0)
                        .width(cap_x)
                        .height(pct(100.0))
                        .radius(Corners::all(7.0))
                        .background(Colors::accent().fade(0.16))
                })
                .pick_ignore(),
        )
        .child(
            El::new()
                .with_style(move |s| {
                    s.position(engine_ui::style::Position::Absolute)
                        .left(0.0)
                        .top(0.0)
                        .width(pct(frac * 100.0))
                        .height(pct(100.0))
                        .radius(Corners::all(7.0))
                        .background(Fill::Linear {
                            from: Colors::accent_dark(),
                            to: Colors::accent_light(),
                            angle_deg: 90.0,
                        })
                })
                .pick_ignore(),
        )
        .child(
            El::new()
                .with_style(move |s| {
                    s.position(engine_ui::style::Position::Absolute)
                        .left(cap_x - 1.5)
                        .top(-4.0)
                        .width(3.0)
                        .height(22.0)
                        .radius(Corners::all(1.5))
                        .background(Colors::text())
                })
                .pick_ignore(),
        )
}

fn content(world: &mut World) -> El {
    let Some(st) = world.get_resource::<TrainState>().cloned() else {
        return El::new();
    };
    let Some(tr) = world.get::<Trainer>(st.trainer).cloned() else {
        return El::new();
    };
    let recs = world.resource::<RpgRecords>().clone();
    let name = world
        .get::<Name>(st.trainer)
        .map_or("A trainer".to_string(), |n| n.as_str().to_string());
    let role = role_of(world, st.trainer).unwrap_or_else(|| "Trainer".into());
    let h = crate::flow::hero(world);
    let skills = h
        .and_then(|h| world.get::<Skills>(h).cloned())
        .unwrap_or_default();
    let progress = h.and_then(|h| world.get::<Progress>(h).cloned());
    let points = progress.as_ref().map_or(0, |p| p.training_points);
    let chits = h
        .and_then(|h| world.get::<Belongings>(h).map(|b| b.chits))
        .unwrap_or(0);
    let cap = tr.cap();

    let mut list = El::new()
        .class("col")
        .with_style(|s| s.gap(6.0).width(760.0));
    for id in &tr.skills {
        let Some(def) = recs.skills.get(id) else {
            continue;
        };
        let level = skills.level(id);
        let rank = skills.rank(id);
        let cost = price(level);
        let why = if level >= cap {
            Some(format!("{name} can teach no more"))
        } else if points == 0 {
            Some("No training points left this level".to_string())
        } else if cost > chits {
            Some("You can't afford it".to_string())
        } else {
            None
        };
        let on = st.selected.as_deref() == Some(id.as_str());
        let button = El::new()
            .class("m_button")
            .on_click(format!("rpg.train.one:{id}"))
            .focusable(true)
            .disabled(why.is_some())
            .with_style(|s| s.width(190.0).height(46.0).center())
            .child(
                El::text(if level >= cap {
                    "Mastered here".to_string()
                } else {
                    format!("Train · {}", engine_rpg::items::money_text(cost))
                })
                .text_style(|t| t.bold().nowrap())
                .with_style(|s| s.font_size(16.0))
                .pick_ignore(),
            );
        let mut words = El::new()
            .class("col")
            .with_style(|s| s.gap(6.0).grow(1.0))
            .child(
                El::new()
                    .class("row")
                    .with_style(|s| s.gap(10.0).align_items(Align::End))
                    .child(display(def.name.clone(), 22.0, Colors::text()))
                    .child(text(
                        if rank == Rank::Untrained {
                            "Untrained".to_string()
                        } else {
                            rank.name()
                        },
                        15.0,
                        Colors::accent_light(),
                    )),
            )
            .child(level_bar(level, cap, 340.0));
        if let Some(w) = &why {
            words = words.child(text(w.clone(), 13.0, Color::hex(0xd99a7a)));
        }
        list = list.child(
            El::new()
                .class("list_item")
                .selected(on)
                .on_click(format!("rpg.train.pick:{id}"))
                .focusable(true)
                .with_style(|s| s.gap(18.0).align_items(Align::Center).padding([12.0, 16.0]))
                .child(meridian::badge(skill_icon(id, &def.group), 52.0))
                .child(words)
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.align_items(Align::Center).width(90.0))
                        .child(display(level.to_string(), 34.0, Colors::text()))
                        .child(text(format!("of {cap}"), 13.0, Colors::text_dim())),
                )
                .child(button),
        );
    }

    // Training points: five pips a level, the used ones hollow.
    let mut pips = El::new().class("row").with_style(|s| s.gap(8.0));
    for i in 0..PER_LEVEL {
        let full = i < points;
        pips = pips.child(
            El::new()
                .with_style(move |s| {
                    let s = s
                        .size(26.0, 26.0)
                        .radius(Corners::all(13.0))
                        .border(2.0, Colors::accent());
                    if full {
                        s.background(Fill::Radial {
                            inner: Colors::accent_light(),
                            outer: Colors::accent_dark(),
                        })
                    } else {
                        s.background(Color::hexa(0x0b0c0e80))
                    }
                })
                .pick_ignore(),
        );
    }
    let mut side = meridian::parchment()
        .class("col")
        .with_style(|s| s.width(360.0).padding([24.0, 26.0]).gap(16.0))
        .child(
            El::text("TRAINING THIS LEVEL")
                .text_style(|t| t.semibold().nowrap())
                .with_style(|s| s.font_size(13.0).color(Colors::ink_dim()))
                .pick_ignore(),
        )
        .child(pips)
        .child(
            El::text(format!(
                "{points} of {PER_LEVEL} points left. They come back when you reach level {}.",
                progress.as_ref().map_or(2, |p| p.level + 1)
            ))
            .with_style(|s| s.font_size(16.0).color(Colors::ink()).max_width(300.0))
            .pick_ignore(),
        )
        .child(meridian::divider(300.0))
        .child(
            El::text("WHAT IT COSTS")
                .text_style(|t| t.semibold().nowrap())
                .with_style(|s| s.font_size(13.0).color(Colors::ink_dim()))
                .pick_ignore(),
        )
        .child(
            El::text(format!(
                "Two chits for each point of the level you reach; three ascents for Master. {name} teaches to {cap} ({}).",
                rank_name(tr.rank)
            ))
            .with_style(|s| s.font_size(16.0).color(Colors::ink()).max_width(300.0))
            .pick_ignore(),
        );
    if !st.lessons.is_empty() {
        side = side.child(meridian::divider(300.0)).child(
            El::text("THIS VISIT")
                .text_style(|t| t.semibold().nowrap())
                .with_style(|s| s.font_size(13.0).color(Colors::ink_dim()))
                .pick_ignore(),
        );
        for l in st.lessons.iter().rev().take(4) {
            side = side.child(
                El::text(l.clone())
                    .with_style(|s| s.font_size(15.0).color(Colors::ink()))
                    .pick_ignore(),
            );
        }
    }

    let plate = meridian::plate()
        .class("col")
        .with_style(|s| s.padding([20.0, 20.0]).gap(12.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.align_items(Align::Center).gap(10.0))
                .child(caps("THEY TEACH"))
                .child(El::new().with_style(|s| s.grow(1.0)))
                .child(text("Your purse", 15.0, Colors::text_dim()))
                .child(purse(chits, 20.0)),
        )
        .child(list);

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
                .child(meridian::badge("spellbook", 54.0))
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.gap(2.0))
                        .child(display(name.clone(), 36.0, Colors::text()))
                        .child(text(
                            format!("{role} · {} trainer, teaches to {cap}", rank_name(tr.rank)),
                            16.0,
                            Colors::accent_light(),
                        )),
                ),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(18.0).align_items(Align::Start))
                .child(plate)
                .child(side),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([16.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint("Click", "", "Train a point"))
                .child(widgets::key_hint("Esc", "", "Leave")),
        )
}

fn build_screen(world: &mut World, args: &Value) -> Result<Entity, String> {
    if let Some(sel) = args.get("trainer") {
        let t = engine::core::registry::resolve_entity(world, sel)?;
        let first = world
            .get::<Trainer>(t)
            .ok_or("they don't teach")?
            .skills
            .first()
            .cloned();
        world.insert_resource(TrainState {
            trainer: t,
            selected: first,
            lessons: Vec::new(),
        });
    }
    if world.get_resource::<TrainState>().is_none() {
        return Err("no trainer: pass {\"trainer\": name}".into());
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
    sp.root.ok_or_else(|| "the train screen is empty".into())
}

fn rebuild(world: &mut World) {
    if let Some(root) = screens::find_screen(world, SCREEN) {
        let el = El::new().class("screen").child(content(world));
        let _ = engine_ui::el::replace_children(world, root, &[el]);
    }
}

/// The screen's clicks (`Update`).
pub fn update(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    if screens::find_screen(world, SCREEN).is_none() {
        return;
    }
    let mut changed = false;
    for ev in events {
        let UiEvent::Action { action, .. } = ev else {
            continue;
        };
        if let Some(id) = action.strip_prefix("rpg.train.pick:") {
            world.resource_mut::<TrainState>().selected = Some(id.to_string());
            changed = true;
        } else if let Some(id) = action.strip_prefix("rpg.train.one:") {
            let t = world.resource::<TrainState>().trainer;
            let out = engine::core::registry::call_api(
                world,
                "rpg.train",
                json!({"trainer": t.to_bits(), "skill": id, "points": 1}),
            );
            let name = world
                .resource::<RpgRecords>()
                .skills
                .get(id)
                .map_or(id.to_string(), |d| d.name.clone());
            match out {
                Ok(v) if v["ok"] != false => {
                    let line = format!(
                        "{name} to {} · {}",
                        v["level"].as_u64().unwrap_or(0),
                        v["paid"].as_str().unwrap_or_default()
                    );
                    let mut s = world.resource_mut::<TrainState>();
                    s.lessons.push(line);
                    s.selected = Some(id.to_string());
                }
                Ok(v) => notify(world, v["why"].as_str().unwrap_or("not now")),
                Err(e) => notify(world, &e),
            }
            changed = true;
        }
    }
    if changed {
        rebuild(world);
    }
}

fn notify(world: &mut World, why: &str) {
    engine_ui::toast::notify(
        world,
        engine_ui::toast::ToastKind::Bad,
        "spellbook",
        "",
        why,
        2.5,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_price_is_the_rules_price() {
        assert_eq!(price(0), 2);
        assert_eq!(price(24), 50);
        assert_eq!(price(99), 300);
    }
}
