//! The HUD in play, in gilt (Tobias's picture of 12-07), built from engine_ui's gilt blocks:
//! the portrait in its gold frame top left with the level and name, health, magic and
//! stamina as bars that close on the frame's corner and the statuses under them, and while
//! riding the horse's name, gait and wind under those (your other horses are horseshoes on
//! the compass, minimap and map); the heading
//! as a gold line along the top with the followed quest's diamond and distance; the round
//! map in its ring top right with the clock, the place under it and the quest followed
//! under that; the prompt for what is in reach, and the grapple's sight in the middle
//! (engine_ui's instead of Movement's own reticle). Esc opens the gilt menu down the left
//! ([`menu`]).
//!
//! The screens play opens beside it: waiting and sleeping ([`wait`]), trade ([`trade`]),
//! training ([`train`]) and reading ([`book`]).

pub mod book;
pub mod menu;
pub mod trade;
pub mod train;
pub mod wait;

use std::collections::HashMap;

use engine::prelude::*;
use engine_rpg::horses::Steeds;
use engine_ui::color::Color;
use engine_ui::data::UiData;
use engine_ui::el::El;
use engine_ui::gilt::blocks::{self, Vital, Vitals};
use engine_ui::gilt::{self, GiltDiamond, GiltSmoke};
use engine_ui::node::{Node, Screen};
use engine_ui::screens;
use engine_ui::style::{Align, Corners, Justify, Pick, Position, pct};
use engine_ui::widgets::KeyHint;
use serde_json::Value;

/// The statuses under the bars: (id, gilt picture). Lit while they hold (`update`).
const STATUSES: [(&str, &str); 4] = [
    ("rpg_status_quest", "gilt_status_quest"),
    ("rpg_status_hurt", "gilt_status_hurt"),
    ("rpg_status_load", "gilt_status_load"),
    ("rpg_status_level", "gilt_status_level"),
];

/// Top left: the portrait in its frame, "Lv. N Name", health, magic and stamina as bars
/// that close on the frame's corner, the statuses under them (engine_ui's gilt blocks).
fn who() -> El {
    blocks::vitals(&Vitals {
        id: "rpg_who",
        portrait: "portrait:hood",
        level: "Lv. {rpg.level}",
        name: "{rpg.name}",
        epithet: "{rpg.epithet}",
        bars: [
            Vital {
                bind: "rpg.health",
                max: "rpg.health_max",
                dark: 0x4e100e,
                lit: 0x8e2822,
            },
            Vital {
                bind: "rpg.mana",
                max: "rpg.mana_max",
                dark: 0x1b2a4a,
                lit: 0x5a6690,
            },
            Vital {
                bind: "rpg.stamina",
                max: "rpg.stamina_max",
                dark: 0xa06a26,
                lit: 0xc8943f,
            },
        ],
        statuses: &STATUSES,
    })
}

/// Where the survival needs' icons start: after the four statuses under the bars.
const NEEDS_LEFT: f32 = 436.0;

/// The survival needs that are bad now, as (gilt picture, stage words): tired, cold from
/// Very cold, hot, hungry from Hungry (Survival only), wet, poisoned.
pub fn bad_needs(world: &mut World) -> Vec<(&'static str, String)> {
    use engine_rpg::survival::{CHILL_STAGES, HEAT_STAGES, HUNGER_STAGES, WEARY_STAGES};
    let hero = crate::flow::hero(world);
    // Rain soaks a body too (magic's Soaked): the wetter of the two shows.
    let rain = hero
        .and_then(|h| world.get::<engine_magic::sky::Soaked>(h))
        .map_or(0.0, |s| s.wet);
    let Some(n) = hero
        .and_then(|h| world.get::<engine_rpg::survival::Needs>(h))
        .cloned()
    else {
        return Vec::new();
    };
    let now = engine_rpg::reputation::game_hours(world);
    let mut out = Vec::new();
    if n.weary_stage() >= 1 {
        out.push(("gilt_need_tired", WEARY_STAGES[n.weary_stage()].to_string()));
    }
    if n.chill_stage() >= 3 {
        out.push((
            "gilt_need_cold",
            CHILL_STAGES[n.chill_stage()].1.to_string(),
        ));
    }
    if n.heat_stage() >= 1 {
        out.push(("gilt_need_hot", HEAT_STAGES[n.heat_stage()].1.to_string()));
    }
    if n.survival && n.hunger_stage() >= 3 {
        out.push((
            "gilt_need_hungry",
            HUNGER_STAGES[n.hunger_stage()].1.to_string(),
        ));
    }
    let wet = n.wet.max(rain);
    if wet > 0.3 {
        out.push((
            "gilt_need_wet",
            if wet > 0.75 { "Soaked" } else { "Wet" }.to_string(),
        ));
    }
    if n.poisoned(now) {
        out.push(("gilt_need_poison", "Poisoned".to_string()));
    }
    out
}

/// The row the bad needs' icons stand in, beside the statuses (filled by `update`).
fn needs_row() -> El {
    El::new().id("rpg_needs").class("row").with_style(|s| {
        s.position(Position::Absolute)
            .left(NEEDS_LEFT)
            .top(194.0)
            .gap(15.0)
            .pick(Pick::Ignore)
    })
}

/// The needs and effects shown now (their keys), so the row is rebuilt only when they
/// change.
#[derive(Resource, Default)]
struct NeedsShown(Vec<String>);

/// An effect as the status row shows it.
#[derive(Debug, Clone, PartialEq)]
struct FxShown {
    key: String,
    icon: &'static str,
    harmful: bool,
    /// Time left, 1..0 (below 0: it lasts).
    left: f32,
    count: u32,
}

/// The longest time left seen for each effect (its full ring), by id.
#[derive(Resource, Default)]
struct FxLongest(HashMap<String, f64>);

/// What is on the hero (potions' effects_json): effects with their time left, bars
/// building toward one, the blade's coating; and whether the health number is hidden.
fn effects_now(world: &mut World) -> (Vec<FxShown>, Vec<(String, f64)>, bool) {
    let Some(h) = crate::flow::hero(world) else {
        return (Vec::new(), Vec::new(), false);
    };
    let fx = engine_rpg::potions::effects_json(world, h);
    let now = engine_rpg::reputation::game_hours(world);
    let mut longest = world.remove_resource::<FxLongest>().unwrap_or_default();
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for x in fx["on"].as_array().into_iter().flatten() {
        let id = x["id"].as_str().unwrap_or("").to_string();
        let harmful = x["harmful"].as_bool().unwrap_or(false);
        // Seconds left, or game hours left as seconds; nothing: it lasts.
        let left = match (x["left_s"].as_f64(), x["until_h"].as_f64()) {
            (Some(s), _) if s > 0.0 => Some(s),
            (_, Some(u)) if u > now => Some((u - now) * 3600.0),
            _ => None,
        };
        let frac = match left {
            Some(l) => {
                let top = longest.0.entry(id.clone()).or_insert(l);
                *top = top.max(l);
                (l / top.max(1e-6)) as f32
            }
            None => -1.0,
        };
        seen.push(id.clone());
        out.push(FxShown {
            key: format!("rpg_fx_{id}"),
            icon: if harmful {
                "gilt_fx_venom"
            } else {
                "gilt_fx_draught"
            },
            harmful,
            left: frac,
            count: 0,
        });
    }
    longest.0.retain(|k, _| seen.contains(k));
    world.insert_resource(longest);
    if let Some(c) = fx["coat"].as_object() {
        out.push(FxShown {
            key: "rpg_fx_coat".into(),
            icon: "gilt_fx_coat",
            harmful: false,
            left: -1.0,
            count: c.get("doses").and_then(Value::as_u64).unwrap_or(0) as u32,
        });
    }
    let build = fx["build"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| {
            (
                b["name"].as_str().unwrap_or("").to_string(),
                b["bar"].as_f64().unwrap_or(0.0),
            )
        })
        .filter(|(_, v)| *v > 0.0)
        .collect();
    (out, build, fx["hides_health"].as_bool().unwrap_or(false))
}

/// Under the statuses: a thin bar filling toward an effect (a poison, a smoke), with its
/// name (`rpg.build_name`, `rpg.build`), shown by `update` while one fills.
fn build_bar() -> El {
    El::new()
        .id("rpg_build")
        .class("row")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(218.0)
                .top(246.0)
                .gap(12.0)
                .align_items(Align::Center)
                .opacity(0.0)
                .pick(Pick::Ignore)
        })
        .child(
            El::text("{rpg.build_name}")
                .text_style(|t| t.nowrap().italic().shadow())
                .with_style(|s| {
                    s.font_size(19.0)
                        .font_family(engine_ui::text::BOOK_FONT)
                        .color(Color::hex(0xf0b0a0))
                })
                .pick_ignore(),
        )
        .child(
            El::new()
                .paint("gilt_bar")
                .attach(
                    "GiltBar",
                    &gilt::GiltBar {
                        numbers: false,
                        ..gilt::GiltBar::bound("rpg.build", "rpg.build_max", 0x3a1210, 0xb0443a)
                            .slant(1.0)
                    },
                )
                .with_style(|s| s.size(230.0, 14.0).pick(Pick::Ignore)),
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
                    s.gap(13.0)
                        .padding([9.0, 30.0, 9.0, 26.0])
                        .align_items(Align::Center)
                        .opacity(0.0)
                        .transition(0.15)
                })
                // Smoke behind the words, a gold rule over and under it, as the HUD's bands.
                .child(
                    El::new()
                        .paint("gilt_smoke")
                        .attach("GiltSmoke", &GiltSmoke::new(0, 0.74, 3))
                        .with_style(|s| {
                            s.position(Position::Absolute)
                                .left(-14.0)
                                .right(-14.0)
                                .top(0.0)
                                .bottom(0.0)
                                .pick(Pick::Ignore)
                        }),
                )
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
                        .with_style(|s| {
                            s.min_width(30.0)
                                .height(30.0)
                                .font_size(15.0)
                                .radius(Corners::all(2.0))
                                .background(Color::hexa(0x0b0a08e0))
                                .border(1.2, gilt::gold())
                                .color(gilt::gold_light())
                        }),
                )
                .child(blocks::words("{rpg.prompt}", 20.0, gilt::bright())),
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
        .child(blocks::compass("rpg_compass"))
        .child(who())
        .child(needs_row())
        .child(build_bar())
        .child(blocks::mount("rpg_mount", "mount").with_style(|s| s.opacity(0.0)))
        .child(blocks::map_block(
            "rpg_when",
            "rpg_minimap",
            "rpg_sky",
            "{rpg.time}",
            "{rpg.place}",
        ))
        .child(blocks::quest(
            "rpg_quest",
            "rpg_quest_dist",
            "{quest.title}",
            "{quest.step}",
            "{rpg.quest_dist}",
        ))
        .child(blocks::foe_frame("rpg_foe", "rpg.foe"))
        .child(blocks::boss_bar("rpg_boss", "rpg.boss"))
        .child(prompt())
        .child(sight());
    // A new HUD fills its needs' row afresh.
    world.remove_resource::<NeedsShown>();
    // Speech bubbles stay under the compass band.
    if let Some(mut b) = world.get_resource_mut::<engine_ui::bubbles::SpeechBubbles>() {
        b.top_px = 150.0;
    }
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
    // The newest worn title after the name, in italic gold.
    let epithet = crate::flow::hero(world)
        .and_then(|h| world.get::<engine_rpg::titles::Titles>(h))
        .and_then(|t| t.worn.last().cloned())
        .and_then(|id| {
            world
                .get_resource::<engine_rpg::RpgRecords>()
                .and_then(|r| r.titles.get(&id).map(|d| d.name.clone()))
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
            ("player.portrait", "portrait:hood".to_string()),
            ("rpg.epithet", epithet),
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
    // A drawn bow or an aimed gun has its own gilt reticle: the grapple's sight steps back.
    let aiming = screens::find_screen(world, crate::archery::AIM_SCREEN)
        .and_then(|r| screens::find_in(world, r, "rpg_aim"))
        .and_then(|e| world.get::<Node>(e))
        .is_some_and(|n| n.style.opacity == Some(1.0));
    let sight_alpha = if aiming { 0.0 } else { 1.0 };
    if let Some(e) = screens::find_in(world, root, "rpg_sight")
        && let Some(mut n) = world.get_mut::<Node>(e)
        && n.style.opacity != Some(sight_alpha)
    {
        n.style.opacity = Some(sight_alpha);
        n.style.transition = Some(0.12);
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
    let (foe, boss) = foes_in_sight(world);
    {
        let mut d = world.resource_mut::<UiData>();
        for (prefix, shown) in [("rpg.foe", &foe), ("rpg.boss", &boss)] {
            if let Some(f) = shown {
                for (k, v) in [
                    ("level", Value::from(f.level)),
                    ("health", Value::from(f.health.round())),
                    ("max", Value::from(f.max.round())),
                ] {
                    let path = format!("{prefix}.{k}");
                    if d.get(&path) != Some(&v) {
                        d.set(&path, v);
                    }
                }
                let path = format!("{prefix}.name");
                if d.get_str(&path) != Some(f.name.as_str()) {
                    d.set(&path, f.name.clone());
                }
            }
        }
    }
    let foe_on = if foe.is_some() { 1.0 } else { 0.0 };
    let boss_on = if boss.is_some() { 1.0 } else { 0.0 };
    for (id, want) in [
        ("rpg_prompt", on),
        ("rpg_quest", quest_on),
        ("rpg_quest_dist", dist_on),
        ("rpg_foe", foe_on),
        ("rpg_boss", boss_on),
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
    // The survival needs that are bad now, and what is on the body, lit beside the
    // statuses (rebuilt only when which ones changes; the effects' rings each frame).
    let needs: Vec<&'static str> = bad_needs(world).into_iter().map(|(i, _)| i).collect();
    let (fx, build, hides_health) = effects_now(world);
    let keys: Vec<String> = needs
        .iter()
        .map(|n| n.to_string())
        .chain(fx.iter().map(|f| f.key.clone()))
        .collect();
    if world
        .get_resource::<NeedsShown>()
        .is_none_or(|s| s.0 != keys)
        && let Some(row) = screens::find_in(world, root, "rpg_needs")
    {
        let mut icons: Vec<El> = needs
            .iter()
            .map(|icon| {
                El::new()
                    .paint("gilt_diamond")
                    .attach(
                        "GiltDiamond",
                        &GiltDiamond {
                            icon: (*icon).into(),
                            lit: true,
                            tint: None,
                        },
                    )
                    .with_style(|s| s.size(40.0, 40.0).pick(Pick::Ignore))
            })
            .collect();
        for f in &fx {
            icons.push(
                El::new()
                    .id(&f.key)
                    .paint("gilt_effect")
                    .attach(
                        "GiltEffect",
                        &gilt::GiltEffect {
                            icon: f.icon.into(),
                            harmful: f.harmful,
                            left: f.left,
                            count: f.count,
                        },
                    )
                    .with_style(|s| s.size(40.0, 40.0).pick(Pick::Ignore)),
            );
        }
        if engine_ui::el::replace_children(world, row, &icons).is_ok() {
            world.insert_resource(NeedsShown(keys));
        }
    }
    for f in &fx {
        if let Some(e) = screens::find_in(world, root, &f.key)
            && let Some(mut g) = world.get_mut::<gilt::GiltEffect>(e)
            && (g.left != f.left || g.count != f.count)
        {
            g.left = f.left;
            g.count = f.count;
        }
    }
    // A bar filling toward an effect: the fullest one, under the statuses (lower while the
    // riding block is there).
    let fullest = build.iter().max_by(|a, b| a.1.total_cmp(&b.1)).cloned();
    let riding_now = screens::find_in(world, root, "rpg_mount")
        .and_then(|e| world.get::<Node>(e))
        .is_some_and(|n| n.style.opacity.unwrap_or(1.0) > 0.5);
    if let Some((name, v)) = &fullest {
        let mut d = world.resource_mut::<UiData>();
        for (k, val) in [
            ("rpg.build", Value::from((v * 100.0).round())),
            ("rpg.build_max", Value::from(100.0)),
            ("rpg.build_name", Value::from(name.clone())),
        ] {
            if d.get(k) != Some(&val) {
                d.set(k, val);
            }
        }
    }
    if let Some(e) = screens::find_in(world, root, "rpg_build")
        && let Some(mut n) = world.get_mut::<Node>(e)
    {
        let want = if fullest.is_some() { 1.0 } else { 0.0 };
        let top = if riding_now { 318.0 } else { 246.0 };
        if n.style.opacity != Some(want) || n.style.top != Some(engine_ui::style::Val::Px(top)) {
            n.style.opacity = Some(want);
            n.style.top = Some(engine_ui::style::Val::Px(top));
        }
    }
    // Unfeeling (stoneblood): the body can't tell how hurt it is, so health shows no number
    // and reads full.
    {
        let (hp, hp_max) = {
            let d = world.resource::<UiData>();
            (
                d.get_f64("rpg.health").unwrap_or(0.0),
                d.get_f64("rpg.health_max").unwrap_or(1.0),
            )
        };
        let shown = if hides_health { hp_max } else { hp };
        let mut d = world.resource_mut::<UiData>();
        if d.get_f64("rpg.health_shown") != Some(shown) {
            d.set("rpg.health_shown", shown);
        }
    }
    if let Some(who) = screens::find_in(world, root, "rpg_who") {
        let bars: Vec<Entity> = world
            .get::<Children>(who)
            .map(|c| c.iter().collect())
            .unwrap_or_default();
        for b in bars {
            if let Some(mut g) = world.get_mut::<gilt::GiltBar>(b)
                && (g.bind == "rpg.health" || g.bind == "rpg.health_shown")
            {
                let bind = if hides_health {
                    "rpg.health_shown"
                } else {
                    "rpg.health"
                };
                if g.bind != bind || g.numbers == hides_health {
                    g.bind = bind.into();
                    g.numbers = !hides_health;
                }
            }
        }
    }
    riding(world, root);
    // The sun by day, the moon by night, over the clock's shoulder.
    if let Some(h) = hour {
        let sky = if (5..21).contains(&h) {
            "gilt_sun"
        } else {
            "gilt_moon"
        };
        if let Some(e) = screens::find_in(world, root, "rpg_sky")
            && let Some(mut i) = world.get_mut::<GiltDiamond>(e)
            && i.icon != sky
        {
            i.icon = sky.into();
        }
    }
}

/// Your horses' map markers by record id: the marker, and the horse it follows.
#[derive(Resource, Default)]
struct HorseMarks(HashMap<String, (Entity, Entity)>);

/// While riding, the riding block under the vitals shows the horse's name, gait and wind;
/// your other horses about are marked on the compass, minimap and map (`update`).
fn riding(world: &mut World, root: Entity) {
    let hero = crate::flow::hero(world);
    let steeds = hero
        .and_then(|h| world.get::<Steeds>(h))
        .cloned()
        .unwrap_or_default();
    let ridden = hero
        .and_then(|h| world.get::<crate::riding::Mounted>(h))
        .map(|m| m.horse);
    let shown = ridden
        .and_then(|e| world.get::<crate::riding::Horse>(e))
        .map(|h| (h.def.id.clone(), h.def.name.clone(), h.gait));
    if let Some((id, name, gait)) = &shown {
        let steed = steeds.get(id);
        let wind = steed.map_or(1.0, |s| s.wind.clamp(0.0, 1.0));
        let blown = steed.is_some_and(|s| s.blown);
        let mut word = gait.word().to_string();
        if blown {
            word = format!("blown, {word}");
        }
        if let Some(first) = word.get(..1) {
            word = first.to_uppercase() + &word[1..];
        }
        let mut d = world.resource_mut::<UiData>();
        for (k, v) in [
            ("mount.name", Value::from(name.clone())),
            ("mount.gait_word", Value::from(word)),
            ("mount.gait", Value::from(gait.index() as f64)),
            ("mount.wind", Value::from((wind * 100.0).round() as f64)),
            ("mount.wind_max", Value::from(100.0)),
            ("mount.blown", Value::from(if blown { 1.0 } else { 0.0 })),
        ] {
            if d.get(k) != Some(&v) {
                d.set(k, v);
            }
        }
    }
    let want = if shown.is_some() { 1.0 } else { 0.0 };
    if let Some(e) = screens::find_in(world, root, "rpg_mount")
        && let Some(mut n) = world.get_mut::<Node>(e)
        && n.style.opacity != Some(want)
    {
        n.style.opacity = Some(want);
        n.style.transition = Some(0.25);
    }
    horse_marks(world, ridden, &steeds);
}

/// Keeps a map marker (a horseshoe) on each of your horses in the world that you are not
/// riding: the compass, the minimap and the map draw it; nothing shows over the horse.
fn horse_marks(world: &mut World, ridden: Option<Entity>, steeds: &Steeds) {
    let mut q = world.query::<(Entity, &crate::riding::Horse)>();
    let mut want: HashMap<String, (Entity, String, bool)> = HashMap::new();
    for (e, h) in q.iter(world) {
        if Some(e) == ridden {
            continue;
        }
        if let Some(s) = steeds.get(&h.def.id) {
            want.insert(h.def.id.clone(), (e, h.def.name.clone(), s.lent));
        }
    }
    let mut marks = world.remove_resource::<HorseMarks>().unwrap_or_default();
    marks.0.retain(|id, (marker, horse)| {
        let keep = want.get(id).is_some_and(|w| w.0 == *horse) && world.get_entity(*marker).is_ok();
        if !keep && let Ok(m) = world.get_entity_mut(*marker) {
            m.despawn();
        }
        keep
    });
    for (id, (horse, name, lent)) in want {
        if marks.0.contains_key(&id) {
            continue;
        }
        let m = engine_ui::hud::Marker {
            title: name,
            subtitle: if lent { "Lent" } else { "Your horse" }.into(),
            icon: "gilt_status_horse".into(),
            show_distance: false,
            style: "map".into(),
            ..Default::default()
        };
        let anchor = engine_ui::node::WorldAnchor {
            entity: Some(horse),
            offset: Vec3::Y * 1.6,
            ..Default::default()
        };
        if let Ok(marker) = engine_ui::hud::spawn_marker(world, &m, anchor) {
            marks.0.insert(id, (marker, horse));
        }
    }
    world.insert_resource(marks);
}

/// A foe as the HUD shows it.
#[derive(Debug, Clone, PartialEq)]
struct FoeShown {
    name: String,
    level: u32,
    health: f32,
    max: f32,
}

/// How near a foe you look at must be to name it, m, and how far off the view's middle,
/// degrees; how near a hurt one stays named, m.
const LOOK_M: f64 = 14.0;
const LOOK_DEG: f32 = 12.0;
const HURT_M: f64 = 30.0;
/// A boss's bar shows while it is hurt within this, m, or this near untouched.
const BOSS_FIGHT_M: f64 = 45.0;
const BOSS_NEAR_M: f64 = 22.0;

/// The foe in hand (one looked at close up, else the nearest hurt one) and a boss in a fight
/// (hurt within reach, or near): read from the bestiary's level and NPC AI's health. A boss
/// shows on its bar only, not also under the compass.
fn foes_in_sight(world: &mut World) -> (Option<FoeShown>, Option<FoeShown>) {
    let Some(at) = crate::flow::hero(world)
        .and_then(|h| world.get::<GlobalTransform>(h))
        .map(|t| t.translation())
    else {
        return (None, None);
    };
    let view = engine_ui::localmap::camera_heading(world);
    let mut q = world.query::<(
        &engine_rpg::foes::FoeLevel,
        &engine_npc::NpcVitals,
        &GlobalTransform,
    )>();
    // (score, shown): lower is better.
    let mut looked: Option<(f32, FoeShown)> = None;
    let mut hurt: Option<(f64, FoeShown)> = None;
    let mut boss: Option<(f64, FoeShown)> = None;
    for (f, v, t) in q.iter(world) {
        if v.downed || v.health <= 0.0 || f.name.is_empty() {
            continue;
        }
        let p = t.translation();
        let d = ((p.x - at.x).powi(2) + (p.z - at.z).powi(2)).sqrt();
        let shown = FoeShown {
            name: f.name.clone(),
            level: f.level,
            health: v.health,
            max: v.max_health.max(v.health),
        };
        let is_hurt = v.health < v.max_health - 0.5;
        if f.boss {
            if ((is_hurt && d < BOSS_FIGHT_M) || d < BOSS_NEAR_M)
                && boss.as_ref().is_none_or(|(bd, _)| d < *bd)
            {
                boss = Some((d, shown));
            }
            continue;
        }
        if let Some((heading, eye)) = view
            && d < LOOK_M
        {
            let off =
                (engine_ui::localmap::bearing(eye, p) - heading + 540.0).rem_euclid(360.0) - 180.0;
            if off.abs() < LOOK_DEG && looked.as_ref().is_none_or(|(o, _)| off.abs() < *o) {
                looked = Some((off.abs(), shown.clone()));
            }
        }
        if is_hurt && d < HURT_M && hurt.as_ref().is_none_or(|(hd, _)| d < *hd) {
            hurt = Some((d, shown));
        }
    }
    (
        looked.map(|(_, s)| s).or(hurt.map(|(_, s)| s)),
        boss.map(|(_, s)| s),
    )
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
            journal_calendar,
        )
            .after(crate::flow::keys),
    );
}

/// Keeps the journal's calendar on today: the date on its top row, and this month's page
/// (each day, its festivals, market and rest days shaded). Rebuilt when the day turns.
pub fn journal_calendar(world: &mut World, mut shown: Local<Option<String>>) {
    use engine_ui::quests::{CalendarDay, CalendarPage, JournalCalendar};
    let Some((words, note)) = wait::today(world) else {
        return;
    };
    if shown.as_deref() == Some(words.as_str()) {
        return;
    }
    let Some((cal, d)) = engine_rpg::calendar::today(world) else {
        return;
    };
    let m = engine_rpg::calendar::month_json(world, None);
    let week = cal.weekdays.len().max(1);
    let first_column =
        (d.weekday + week * 8 - (d.day_of_month as usize).saturating_sub(1) % week) % week;
    let days = m
        .get("days")
        .and_then(Value::as_array)
        .map(|days| {
            days.iter()
                .map(|v| CalendarDay {
                    n: v.get("day_of_month").and_then(Value::as_u64).unwrap_or(0) as u32,
                    today: v.get("today").and_then(Value::as_bool).unwrap_or(false),
                    festivals: v
                        .get("festivals")
                        .and_then(Value::as_array)
                        .map(|f| {
                            f.iter()
                                .filter_map(|n| n.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    let season = m.get("season").and_then(Value::as_str).unwrap_or("");
    let mut season = season.to_string();
    if let Some(c) = season.get_mut(0..1) {
        c.make_ascii_uppercase();
    }
    let page = CalendarPage {
        name: m
            .get("month")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        sub: format!("{season}, the year {}", d.year),
        weekdays: cal.weekdays.iter().map(|w| w.name.clone()).collect(),
        marked: cal
            .weekdays
            .iter()
            .enumerate()
            .filter(|(_, w)| w.market || w.rest)
            .map(|(i, _)| i)
            .collect(),
        first_column,
        days,
    };
    world.insert_resource(JournalCalendar {
        today: words.clone(),
        note,
        month: Some(page),
    });
    *shown = Some(words);
}
