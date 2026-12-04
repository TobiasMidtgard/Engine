//! The HUD in play: health in the middle, magic to its left and stamina to its right along the
//! bottom (the rules' vitals), name, level and progress top left, the time and the place top
//! right with the quest followed under them, and the prompt for what is in reach.

use engine::prelude::*;
use engine_ui::color::Color;
use engine_ui::data::UiData;
use engine_ui::el::El;
use engine_ui::kit::brass::{self, Colors};
use engine_ui::node::{Node, Screen};
use engine_ui::screens;
use engine_ui::style::{Align, Corners, Justify, Pick, Position, pct};
use engine_ui::widgets::{Bar, KeyHint};
use serde_json::Value;

fn bar(bind: &str, max: &str, width: f32, c1: u32, c2: u32) -> El {
    El::new()
        .class("bar_track")
        .with_style(|s| s.width(width).height(14.0))
        .paint("bar")
        .attach(
            "Bar",
            &Bar::bound(bind, max, Color::hex(c1), Color::hex(c2)),
        )
}

fn vitals() -> El {
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .bottom(46.0)
                .row()
                .justify(Justify::Center)
                .align_items(Align::Center)
                .gap(46.0)
                .pick(Pick::Ignore)
        })
        .child(bar("rpg.mana", "rpg.mana_max", 250.0, 0x2c63c9, 0x63a7ff))
        .child(bar(
            "rpg.health",
            "rpg.health_max",
            340.0,
            0x9e1f1f,
            0xe0503c,
        ))
        .child(bar(
            "rpg.stamina",
            "rpg.stamina_max",
            250.0,
            0x2f7d3a,
            0x86d06a,
        ))
}

fn who() -> El {
    El::new()
        .class("row")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(44.0)
                .top(36.0)
                .gap(14.0)
                .align_items(Align::Center)
                .pick(Pick::Ignore)
        })
        .child(brass::badge("star", 46.0))
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(5.0))
                .child(
                    El::text("{rpg.name}")
                        .text_style(|t| t.bold().nowrap().shadow())
                        .with_style(|s| s.font_size(22.0).color(Colors::cream())),
                )
                .child(
                    El::text("Level {rpg.level}")
                        .text_style(|t| t.nowrap().shadow())
                        .with_style(|s| s.font_size(14.0).color(Colors::brass_light())),
                )
                .child(
                    El::new()
                        .class("bar_track")
                        .with_style(|s| s.width(170.0).height(6.0))
                        .paint("bar")
                        .attach(
                            "Bar",
                            &Bar::bound(
                                "rpg.xp",
                                "rpg.xp_max",
                                Colors::brass_dark(),
                                Colors::brass_light(),
                            ),
                        ),
                ),
        )
}

fn when_where() -> El {
    El::new()
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(48.0)
                .top(32.0)
                .gap(2.0)
                .align_items(Align::End)
                .pick(Pick::Ignore)
        })
        .child(
            El::text("{rpg.time}")
                .text_style(|t| t.bold().nowrap().shadow().tabular())
                .with_style(|s| s.font_size(30.0).color(Colors::cream())),
        )
        .child(
            El::text("{rpg.day}")
                .text_style(|t| t.nowrap().shadow())
                .with_style(|s| s.font_size(14.0).color(Colors::brass_light())),
        )
        .child(
            El::text("{rpg.place}")
                .text_style(|t| t.nowrap().shadow())
                .with_style(|s| s.font_size(14.0).color(Colors::cream_dim())),
        )
}

/// The quest followed, under the time and place: its title in brass, what to do next.
fn quest() -> El {
    El::new()
        .id("rpg_quest")
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(48.0)
                .top(150.0)
                .max_width(400.0)
                .gap(4.0)
                .padding([12.0, 16.0])
                .radius(Corners::all(6.0))
                .background(Color::hexa(0x0d1820a0))
                .border(1.0, Colors::brass().fade(0.45))
                .align_items(Align::End)
                .opacity(0.0)
                .transition(0.3)
                .pick(Pick::Ignore)
        })
        .child(
            El::text("{quest.title}")
                .text_style(|t| t.bold().shadow())
                .with_style(|s| s.font_size(19.0).color(Colors::brass_light())),
        )
        .child(
            El::text("{quest.step}")
                .text_style(|t| t.shadow())
                .with_style(|s| s.font_size(16.0).color(Colors::cream())),
        )
}

fn prompt() -> El {
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .top(pct(62.0))
                .row()
                .justify(Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id("rpg_prompt")
                .class("row")
                .with_style(|s| {
                    s.gap(12.0)
                        .padding([8.0, 18.0, 8.0, 10.0])
                        .radius(Corners::all(999.0))
                        .background(Color::hexa(0x0d1820c8))
                        .border(1.0, Colors::brass().fade(0.5))
                        .align_items(Align::Center)
                        .opacity(0.0)
                        .transition(0.15)
                })
                .child(
                    El::new()
                        .class("kbd")
                        .attach(
                            "KeyHint",
                            &KeyHint {
                                key: "E".into(),
                                pad: "X".into(),
                            },
                        )
                        .text_style(|t| t.semibold().nowrap())
                        .with_style(|s| s.min_width(28.0).height(28.0).font_size(14.0)),
                )
                .child(
                    El::text("{rpg.prompt}")
                        .text_style(|t| t.semibold().nowrap())
                        .with_style(|s| s.font_size(18.0).color(Colors::cream())),
                ),
        )
}

/// Builder for `ui.show {"screen": "rpg_hud"}`.
pub fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let el = El::new()
        .class("screen")
        .with_style(|s| s.pick(Pick::Ignore))
        .child(who())
        .child(when_where())
        .child(quest())
        .child(vitals())
        .child(prompt());
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: "rpg_hud".into(),
            modal: false,
            layer: 5,
            closable: false,
            ..Default::default()
        },
        &el,
    )?;
    sp.root.ok_or_else(|| "the HUD is empty".into())
}

/// Shows the prompt while something is in reach; fades the HUD under menus (`Update`).
pub fn update(world: &mut World) {
    let Some(root) = screens::find_screen(world, "rpg_hud") else {
        return;
    };
    let (on, frac, quest_on) = {
        let d = world.resource::<UiData>();
        (
            d.get_f64("rpg.prompt_on").unwrap_or(0.0) as f32,
            d.get_f64("rpg.xp_frac").unwrap_or(0.0),
            d.get_f64("rpg.quest_on").unwrap_or(0.0) as f32,
        )
    };
    {
        let mut d = world.resource_mut::<UiData>();
        d.set("rpg.xp", (frac * 100.0).round());
        d.set("rpg.xp_max", 100.0);
    }
    let menu = crate::flow::menu_open(world);
    let hud_alpha = if menu { 0.0 } else { 1.0 };
    if let Some(mut n) = world.get_mut::<Node>(root)
        && n.style.opacity != Some(hud_alpha)
    {
        n.style.opacity = Some(hud_alpha);
        n.style.transition = Some(0.2);
    }
    for (id, want) in [("rpg_prompt", on), ("rpg_quest", quest_on)] {
        if let Some(e) = screens::find_in(world, root, id)
            && let Some(mut n) = world.get_mut::<Node>(e)
            && n.style.opacity != Some(want)
        {
            n.style.opacity = Some(want);
        }
    }
}
