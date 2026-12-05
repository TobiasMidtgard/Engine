//! The HUD in play: the compass along the top (quest markers by bearing), health in the middle, magic to its left and stamina to its right along the
//! bottom (the rules' vitals), name, level and progress top left, the time and the place top
//! right with the quest followed under them, and the prompt for what is in reach.
//!
//! The screens play opens beside it: waiting and sleeping ([`wait`]), trade ([`trade`]),
//! training ([`train`]) and reading ([`book`]).

pub mod book;
pub mod trade;
pub mod train;
pub mod wait;

use engine::prelude::*;
use engine_ui::color::Color;
use engine_ui::data::UiData;
use engine_ui::el::El;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::{Node, Screen};
use engine_ui::screens;
use engine_ui::style::{Align, Corners, Justify, Pick, Position, pct};
use engine_ui::widgets::{Bar, KeyHint};
use serde_json::Value;

/// A vital: a slim bar on smoke with a hairline round it, its name in small capitals above
/// its outer end (`left` puts the name at the left).
fn bar(bind: &str, max: &str, width: f32, c1: u32, c2: u32, name: &str, left: bool) -> El {
    let track = El::new()
        .class("bar_track")
        .with_style(move |s| {
            s.width(width)
                .height(7.0)
                .radius(Corners::all(1.0))
                .background(Color::hexa(0x0b0c0ec8))
                .border(1.0, Color::hexa(0xece6da30))
                .shadow(engine_ui::style::Shadow::new(
                    Color::hexa(0x00000080),
                    10.0,
                    2.0,
                ))
        })
        .paint("bar")
        .attach(
            "Bar",
            &Bar::bound(bind, max, Color::hex(c1), Color::hex(c2)),
        );
    let label = El::text(name)
        .text_style(|t| t.nowrap().shadow().caps(0.18))
        .with_style(|s| {
            s.font_size(11.0)
                .font_family(engine_ui::text::TITLE_FONT)
                .font_weight(700)
                .color(Colors::text_dim())
        })
        .pick_ignore();
    El::new()
        .class("col")
        .with_style(move |s| {
            s.gap(5.0)
                .align_items(if left { Align::Start } else { Align::End })
        })
        .child(label)
        .child(track)
}

fn vitals() -> El {
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .bottom(42.0)
                .row()
                .justify(Justify::Center)
                .align_items(Align::Center)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id("rpg_vitals")
                .class("row")
                .with_style(|s| s.gap(28.0).align_items(Align::End))
                .child(bar(
                    "rpg.mana",
                    "rpg.mana_max",
                    220.0,
                    0x34568f,
                    0x7aa3dc,
                    "Magic",
                    true,
                ))
                .child(bar(
                    "rpg.health",
                    "rpg.health_max",
                    340.0,
                    0x7e2420,
                    0xc95a48,
                    "Health",
                    true,
                ))
                .child(bar(
                    "rpg.stamina",
                    "rpg.stamina_max",
                    220.0,
                    0x546f36,
                    0xa3c27a,
                    "Stamina",
                    false,
                )),
        )
}

/// The compass along the top: the cardinal points, places in range and the quests' markers
/// by bearing, the followed quest's in gold with its distance (engine_ui's `world_compass`).
fn compass() -> El {
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .top(22.0)
                .row()
                .justify(Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id("rpg_compass")
                .with_style(|s| s.size(760.0, 66.0).pick(Pick::Ignore))
                .paint("world_compass")
                .attach(
                    "WorldCompass",
                    &engine_ui::localmap::WorldCompass::default(),
                ),
        )
}

fn who() -> El {
    El::new()
        .id("rpg_who")
        .class("row")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(44.0)
                .top(36.0)
                .gap(14.0)
                .align_items(Align::Center)
                .pick(Pick::Ignore)
        })
        .child(meridian::badge("star", 44.0))
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(5.0))
                .child(
                    El::text("{rpg.name}")
                        .text_style(|t| t.bold().nowrap().shadow())
                        .with_style(|s| {
                            s.font_size(20.0)
                                .font_family(engine_ui::text::TITLE_FONT)
                                .color(Colors::text())
                        }),
                )
                .child(
                    El::text("Level {rpg.level}")
                        .text_style(|t| t.nowrap().shadow().caps(0.18))
                        .with_style(|s| {
                            s.font_size(11.0)
                                .font_family(engine_ui::text::TITLE_FONT)
                                .font_weight(700)
                                .color(Colors::accent())
                        }),
                )
                .child(
                    El::new()
                        .class("bar_track")
                        .with_style(|s| s.width(170.0).height(4.0))
                        .paint("bar")
                        .attach(
                            "Bar",
                            &Bar::bound(
                                "rpg.xp",
                                "rpg.xp_max",
                                Colors::accent_dark(),
                                Colors::accent_light(),
                            ),
                        ),
                ),
        )
}

fn when_where() -> El {
    El::new()
        .id("rpg_when")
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
                .text_style(|t| t.nowrap().shadow().tabular())
                .with_style(|s| s.font_size(30.0).color(Colors::text())),
        )
        .child(
            El::text("{rpg.day}")
                .text_style(|t| t.nowrap().shadow().caps(0.18))
                .with_style(|s| {
                    s.font_size(11.0)
                        .font_family(engine_ui::text::TITLE_FONT)
                        .font_weight(700)
                        .color(Colors::accent())
                }),
        )
        .child(
            El::text("{rpg.place}")
                .text_style(|t| t.nowrap().shadow())
                .with_style(|s| s.font_size(14.0).color(Colors::text_dim())),
        )
}

/// The quest followed, under the time and place: a quest diamond and its title in capitals,
/// what to do next under it, a hairline in the accent down its right edge.
fn quest() -> El {
    El::new()
        .id("rpg_quest")
        .class("row")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(48.0)
                .top(150.0)
                .gap(12.0)
                .align_items(Align::Stretch)
                .opacity(0.0)
                .transition(0.3)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .class("col")
                .with_style(|s| {
                    s.gap(6.0)
                        .max_width(380.0)
                        .padding([10.0, 16.0, 12.0, 22.0])
                        .background(engine_ui::style::Fill::Linear {
                            from: Color::hexa(0x0b0c0e00),
                            to: Color::hexa(0x0b0c0ea8),
                            angle_deg: 0.0,
                        })
                        .align_items(Align::End)
                })
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(8.0).align_items(Align::Center))
                        .child(
                            El::text("{quest.title}")
                                .text_style(|t| t.bold().shadow().nowrap())
                                .with_style(|s| {
                                    s.font_size(18.0)
                                        .font_family(engine_ui::text::TITLE_FONT)
                                        .color(Colors::accent_light())
                                }),
                        )
                        .child(
                            El::icon("marker_quest")
                                .with_style(|s| s.size(20.0, 20.0))
                                .pick_ignore(),
                        ),
                )
                .child(
                    El::text("{quest.step}")
                        .text_style(|t| t.shadow().align(engine_ui::node::TextAlign::Right))
                        .with_style(|s| s.font_size(17.0).color(Colors::text()).max_width(340.0)),
                ),
        )
        .child(El::new().with_style(|s| {
            s.width(1.0).background(engine_ui::style::Fill::Linear {
                from: Colors::accent_light(),
                to: Colors::accent_dark().fade(0.0),
                angle_deg: 90.0,
            })
        }))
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
                        .radius(Corners::all(2.0))
                        .background(Color::hexa(0x0b0c0ed0))
                        .border(1.0, Color::hexa(0xece6da30))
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
                        .with_style(|s| s.font_size(18.0).color(Colors::text())),
                ),
        )
}

/// Builder for `ui.show {"screen": "rpg_hud"}`.
pub fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let el = El::new()
        .class("screen")
        .with_style(|s| s.pick(Pick::Ignore))
        .child(compass())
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
    let origin = crate::flow::hero(world)
        .and_then(|h| world.get::<engine_rpg::Progress>(h))
        .map(|p| p.origin.clone())
        .and_then(|id| {
            world
                .get_resource::<engine_rpg::RpgRecords>()
                .and_then(|r| r.origins.get(&id).map(|o| o.name.clone()))
        })
        .unwrap_or_default();
    {
        let mut d = world.resource_mut::<UiData>();
        let xp = (frac * 100.0).round();
        d.set("rpg.xp", xp);
        d.set("rpg.xp_max", 100.0);
        d.set("player.xp", xp);
        d.set("player.xp_max", 100.0);
        // The pause menu's words (engine_ui's defaults are the showcase's): the place as its
        // title, the origin under the name, no build line.
        // "Farmhouse, Ostrow farm" is titled by the farm.
        let place = d
            .get_str("rpg.place")
            .unwrap_or("")
            .rsplit(", ")
            .next()
            .unwrap_or("")
            .to_uppercase();
        for (k, v) in [
            ("game.title", place),
            ("game.chapter", String::new()),
            ("game.build", String::new()),
            ("player.title", origin),
            ("player.portrait", "star".to_string()),
        ] {
            if d.get_str(k) != Some(v.as_str()) {
                d.set(k, v);
            }
        }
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

/// Registers the wait, trade and train screens (after the RPG plugin and the UI plugin).
pub fn register(app: &mut App) {
    wait::register(app);
    trade::register(app);
    train::register(app);
    book::register(app);
    app.add_systems(
        Update,
        (
            wait::update,
            trade::update,
            train::update,
            book::update,
            book::on_read,
        )
            .after(crate::flow::keys),
    );
}
