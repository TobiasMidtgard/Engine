//! The HUD in play, in gilt (fine gold lines and diamonds, Tobias's picture of 12-07): the
//! portrait in a diamond top left with the level and name, health, magic and stamina as
//! slanted bars and the statuses in small diamonds; the heading as a gold line along the top
//! with the followed quest's diamond and distance; the round map in a gold ring top right
//! with the clock, the place under it and the quest followed under that; the prompt for what
//! is in reach, and the grapple's sight in the middle (engine_ui's instead of Movement's own
//! reticle). Esc opens the gilt menu down the left ([`menu`]).
//!
//! The screens play opens beside it: waiting and sleeping ([`wait`]), trade ([`trade`]),
//! training ([`train`]) and reading ([`book`]).

pub mod book;
pub mod menu;
pub mod trade;
pub mod train;
pub mod wait;

use engine::prelude::*;
use engine_ui::color::Color;
use engine_ui::data::UiData;
use engine_ui::el::El;
use engine_ui::gilt::{self, GiltBar, GiltCompass, GiltDiamond, GiltMinimap, GiltPortrait};
use engine_ui::kit::meridian::Colors;
use engine_ui::node::{Node, Screen};
use engine_ui::screens;
use engine_ui::style::{Align, Corners, Justify, Pick, Position, pct};
use engine_ui::widgets::KeyHint;
use serde_json::Value;

/// Gilt: the look of the role-playing HUD (Tobias's picture, 12-07): fine gold lines, diamonds,
/// a serif for names and numbers, ivory type with a soft shadow.
fn serif(text: &str, size: f32, color: Color) -> El {
    El::text(text)
        .text_style(|t| t.nowrap().shadow())
        .with_style(move |s| {
            s.font_size(size)
                .font_family(engine_ui::text::BOOK_FONT)
                .color(color)
        })
        .pick_ignore()
}

const IVORY: u32 = 0xefe7d6;

/// The statuses under the bars: (id, icon). Lit while they hold (`update`).
const STATUSES: [(&str, &str); 4] = [
    ("rpg_status_quest", "marker_quest"),
    ("rpg_status_hurt", "heart"),
    ("rpg_status_load", "backpack"),
    ("rpg_status_level", "star"),
];

fn gilt_bar(bind: &str, max: &str, width: f32, dark: u32, lit: u32) -> El {
    El::new()
        .with_style(move |s| s.width(width).height(21.0).pick(Pick::Ignore))
        .paint("gilt_bar")
        .attach("GiltBar", &GiltBar::bound(bind, max, dark, lit))
}

/// Top left: the portrait in its diamond, "Lv. N Name" in the serif, health, magic and
/// stamina as slanted bars with their numbers, the statuses in small diamonds.
fn who() -> El {
    let statuses = STATUSES.iter().fold(
        El::new()
            .class("row")
            .with_style(|s| s.gap(16.0).margin([10.0, 0.0, 0.0, 14.0])),
        |row, (id, icon)| {
            row.child(
                El::new()
                    .id(*id)
                    .with_style(|s| s.size(30.0, 30.0).pick(Pick::Ignore))
                    .paint("gilt_diamond")
                    .attach(
                        "GiltDiamond",
                        &GiltDiamond {
                            icon: (*icon).into(),
                            ..Default::default()
                        },
                    ),
            )
        },
    );
    El::new()
        .id("rpg_who")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(22.0)
                .top(18.0)
                .size(600.0, 240.0)
                // A soft shade from the left, so the ivory reads over a bright sky.
                .background(engine_ui::style::Fill::Linear {
                    from: Color::hexa(0x0e0c0978),
                    to: Color::hexa(0x0e0c0900),
                    angle_deg: 0.0,
                })
                .radius(Corners::all(120.0))
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id("rpg_portrait")
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .left(0.0)
                        .top(0.0)
                        .size(196.0, 196.0)
                        .pick(Pick::Ignore)
                })
                .paint("gilt_portrait")
                .attach("GiltPortrait", &GiltPortrait::default()),
        )
        .child(
            El::new()
                .class("col")
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .left(184.0)
                        .top(38.0)
                        .gap(9.0)
                        .pick(Pick::Ignore)
                })
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| {
                            s.gap(12.0)
                                .align_items(Align::End)
                                .margin([0.0, 0.0, 4.0, 14.0])
                        })
                        .child(serif("Lv. {rpg.level}", 23.0, Color::hex(IVORY)))
                        .child(serif("{rpg.name}", 23.0, Color::hex(IVORY))),
                )
                .child(gilt_bar(
                    "rpg.health",
                    "rpg.health_max",
                    350.0,
                    0x5a1410,
                    0xc8402f,
                ))
                .child(gilt_bar(
                    "rpg.mana",
                    "rpg.mana_max",
                    326.0,
                    0x1d2c5c,
                    0x5f7fc4,
                ))
                .child(gilt_bar(
                    "rpg.stamina",
                    "rpg.stamina_max",
                    302.0,
                    0x6a4a14,
                    0xd3a446,
                ))
                .child(statuses),
        )
}

/// The heading along the top as one fine gold line (engine_ui's `gilt_compass`).
fn compass() -> El {
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .top(18.0)
                .row()
                .justify(Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id("rpg_compass")
                .with_style(|s| s.size(600.0, 92.0).pick(Pick::Ignore))
                .paint("gilt_compass")
                .attach("GiltCompass", &GiltCompass::default()),
        )
}

/// Top right: the round map in its gold ring, the clock with the sun or the moon over its
/// shoulder, the place under the ring.
fn when_where() -> El {
    El::new()
        .id("rpg_when")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(18.0)
                .top(14.0)
                .size(330.0, 300.0)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id("rpg_minimap")
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .right(36.0)
                        .top(26.0)
                        .size(244.0, 244.0)
                        .pick(Pick::Ignore)
                })
                .paint("gilt_minimap")
                .attach("GiltMinimap", &GiltMinimap::default()),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .right(6.0)
                        .top(4.0)
                        .gap(8.0)
                        .align_items(Align::Center)
                })
                .child(
                    El::icon("ui_sun")
                        .id("rpg_sky")
                        .with_style(|s| s.size(24.0, 24.0).color(gilt::gold()))
                        .pick_ignore(),
                )
                .child(
                    El::text("{rpg.time}")
                        .text_style(|t| t.nowrap().shadow().tabular())
                        .with_style(|s| {
                            s.font_size(22.0)
                                .font_family(engine_ui::text::BOOK_FONT)
                                .color(Color::hex(IVORY))
                        })
                        .pick_ignore(),
                ),
        )
        .child(
            El::new()
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .right(36.0)
                        .top(272.0)
                        .width(244.0)
                        .row()
                        .justify(Justify::Center)
                })
                .child(serif("{rpg.place}", 15.0, Color::hex(IVORY).fade(0.72))),
        )
}

/// The quest followed, under the map: a lit diamond and the title in gold, what to do next
/// after a ring, the distance after a small diamond, on smoke that fades in from the left.
fn quest() -> El {
    let line = |bullet: El, text: El| {
        El::new()
            .class("row")
            .with_style(|s| {
                s.gap(10.0)
                    .align_items(Align::Center)
                    .padding([0.0, 0.0, 0.0, 9.0])
            })
            .child(
                El::new()
                    .with_style(|s| {
                        s.size(16.0, 16.0)
                            .row()
                            .justify(Justify::Center)
                            .align_items(Align::Center)
                    })
                    .child(bullet),
            )
            .child(text)
    };
    El::new()
        .id("rpg_quest")
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(0.0)
                .top(330.0)
                .width(380.0)
                .gap(7.0)
                .padding([10.0, 24.0, 14.0, 28.0])
                .background(engine_ui::style::Fill::Linear {
                    from: Color::hexa(0x0e0c0900),
                    to: Color::hexa(0x0e0c09b8),
                    angle_deg: 0.0,
                })
                .opacity(0.0)
                .transition(0.3)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(10.0).align_items(Align::Center))
                .child(
                    El::new()
                        .with_style(|s| s.size(32.0, 32.0))
                        .paint("gilt_diamond")
                        .attach(
                            "GiltDiamond",
                            &GiltDiamond {
                                icon: "marker_quest".into(),
                                lit: true,
                                ..Default::default()
                            },
                        ),
                )
                .child(
                    El::text("{quest.title}")
                        .text_style(|t| t.shadow().nowrap())
                        .with_style(|s| {
                            s.font_size(21.0)
                                .font_family(engine_ui::text::BOOK_FONT)
                                .font_weight(700)
                                .color(gilt::gold_light())
                        }),
                ),
        )
        .child(line(
            El::new().with_style(|s| {
                s.size(11.0, 11.0)
                    .radius(Corners::all(6.0))
                    .border(1.4, gilt::gold())
            }),
            El::text("{quest.step}")
                .text_style(|t| t.shadow())
                .with_style(|s| {
                    s.font_size(17.0)
                        .font_family(engine_ui::text::BOOK_FONT)
                        .color(Color::hex(IVORY))
                        .max_width(300.0)
                }),
        ))
        .child(
            line(
                El::new()
                    .with_style(|s| s.size(12.0, 12.0))
                    .paint("gilt_diamond")
                    .attach("GiltDiamond", &GiltDiamond::default()),
                serif("{rpg.quest_dist}", 17.0, Color::hex(IVORY)),
            )
            .id("rpg_quest_dist"),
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
                        .text_style(|t| t.bold().nowrap())
                        .with_style(|s| s.min_width(28.0).height(28.0).font_size(14.0)),
                )
                .child(
                    El::text("{rpg.prompt}")
                        .text_style(|t| t.nowrap())
                        .with_style(|s| s.font_size(18.0).color(Colors::text())),
                ),
        )
}

/// The grapple's sight at the middle of the view (engine_ui's `grapple_sight`).
fn sight() -> El {
    El::new()
        .id("rpg_sight")
        .paint("grapple_sight")
        .attach("GrappleSight", &engine_ui::hud::GrappleSight::default())
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(pct(50.0))
                .top(pct(50.0))
                .width(72.0)
                .height(72.0)
                .margin([-36.0, 0.0, 0.0, -36.0])
                .pick(Pick::Ignore)
        })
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
        .child(prompt())
        .child(sight());
    // The HUD draws the grapple's sight itself, in the game's look.
    let _ = engine_ui::data::write(world, "$GrappleReticle.enabled", Value::Bool(false));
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
    // The gilt menu sits beside the HUD as in the picture; other menus hide it.
    let menu = screens::open_screens(world)
        .iter()
        .any(|(key, _, _, modal)| *modal && key != "rpg_hud" && key != "hud" && key != "pause");
    let hud_alpha = if menu { 0.0 } else { 1.0 };
    if let Some(mut n) = world.get_mut::<Node>(root)
        && n.style.opacity != Some(hud_alpha)
    {
        n.style.opacity = Some(hud_alpha);
        n.style.transition = Some(0.2);
    }
    let dist = quest_distance(world);
    let dist_on = if dist.is_some() { 1.0 } else { 0.0 };
    if let Some(m) = dist {
        let text = engine_ui::hud::format_distance(m);
        let mut d = world.resource_mut::<UiData>();
        if d.get_str("rpg.quest_dist") != Some(text.as_str()) {
            d.set("rpg.quest_dist", text);
        }
    }
    for (id, want) in [
        ("rpg_prompt", on),
        ("rpg_quest", quest_on),
        ("rpg_quest_dist", dist_on),
    ] {
        if let Some(e) = screens::find_in(world, root, id)
            && let Some(mut n) = world.get_mut::<Node>(e)
            && n.style.opacity != Some(want)
        {
            n.style.opacity = Some(want);
        }
    }
    // The statuses: following a quest, hurt, heavily laden, nearly the next level.
    let (hurt, load, near_level, hour) = {
        let d = world.resource::<UiData>();
        let f = |k: &str| d.get_f64(k).unwrap_or(0.0);
        let carry: Vec<f64> = d
            .get_str("rpg.carry")
            .unwrap_or("")
            .split(['/', ' '])
            .filter_map(|w| w.parse().ok())
            .collect();
        let hour = d
            .get_str("rpg.time")
            .and_then(|t| t.split(':').next())
            .and_then(|h| h.parse::<u32>().ok());
        (
            f("rpg.health") < 0.5 * f("rpg.health_max"),
            carry.len() == 2 && carry[0] > 0.75 * carry[1],
            frac >= 0.85,
            hour,
        )
    };
    for (id, lit) in [
        ("rpg_status_quest", quest_on > 0.5),
        ("rpg_status_hurt", hurt),
        ("rpg_status_load", load),
        ("rpg_status_level", near_level),
    ] {
        if let Some(e) = screens::find_in(world, root, id)
            && let Some(mut g) = world.get_mut::<GiltDiamond>(e)
            && g.lit != lit
        {
            g.lit = lit;
        }
    }
    // The sun by day, the moon by night, over the clock's shoulder.
    if let Some(h) = hour {
        let sky = if (5..21).contains(&h) {
            "ui_sun"
        } else {
            "ui_moon"
        };
        if let Some(e) = screens::find_in(world, root, "rpg_sky")
            && let Some(mut i) = world.get_mut::<engine_ui::node::Icon>(e)
            && i.name != sky
        {
            i.name = sky.into();
        }
    }
}

/// How far the followed quest's nearest marker is from the hero (m, along the ground).
fn quest_distance(world: &mut World) -> Option<f64> {
    let title = world
        .resource::<UiData>()
        .get_str("quest.title")
        .unwrap_or("")
        .to_string();
    if title.is_empty() {
        return None;
    }
    let at = crate::flow::hero(world)
        .and_then(|h| world.get::<GlobalTransform>(h))
        .map(|t| t.translation())?;
    engine_ui::localmap::marker_points(world, &title)
        .into_iter()
        .filter(|m| m.tracked)
        .map(|m| {
            let d = m.at - at;
            (d.x * d.x + d.z * d.z).sqrt()
        })
        .min_by(f64::total_cmp)
}

/// Registers the wait, trade, train, book and menu screens (after the RPG plugin and the UI
/// plugin; the menu takes the `pause` key from engine_ui's).
pub fn register(app: &mut App) {
    wait::register(app);
    trade::register(app);
    train::register(app);
    book::register(app);
    menu::register(app);
    app.add_systems(
        Update,
        (
            wait::update,
            trade::update,
            train::update,
            book::update,
            book::on_read,
            menu::update,
        )
            .after(crate::flow::keys),
    );
}
