//! Enchanting in the game (`engine_rpg::enchanting`): the enchanter's bench at the farmhouse's
//! east gable, its screen (what you carry, the vessel's room as gems filled by what you choose,
//! what you know), the glow and light of an enchanted blade in the hand, what each enchantment
//! does on a blow (flames, frost, a storm's arc, a thrown glint), burning and frozen bodies, a
//! worn Glow's light, and cards for binding, unmaking and a hungry blade.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::render::PointLight;
use engine::world::animation::SkeletonPose;
use engine::world::magic::{SpellCue, SpellLook, SpellRole};
use engine::world::{Interact, Interactable};
use engine_rpg::craft::Tier;
use engine_rpg::enchanting::{self, EnchantMoment, Struck, Worn};
use engine_rpg::{Belongings, RpgRecords, Skills, Slot, Station};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Justify};
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde_json::{Value, json};

use crate::beyond::{Card, card};
use crate::flow::hero;
use crate::stage;
use crate::standing::{display, heading, line, small};

/// The bench screen's key.
pub const SCREEN: &str = "rpg_enchanting";
/// The bench's name and where it stands in the farm's frame: against the farmhouse's east
/// gable, its worktop facing the yard.
pub const BENCH_NAME: &str = "yard.enchanters_bench";
pub const BENCH_AT: [f64; 3] = [-3.3, 0.0, -9.0];
/// Where you stand to work at it (farm frame), facing west.
pub const WORK_AT: [f64; 3] = [-2.2, 0.0, -9.0];

/// The bench.
#[derive(Component, Debug, Clone, Copy)]
pub struct EnchantBench;

/// The light on an enchanted blade in the hand.
#[derive(Component, Debug, Clone, Copy)]
struct BladeGlow;

/// A worn Glow's light, over the wearer's head.
#[derive(Component, Debug, Clone, Copy)]
struct WornLight;

/// Flames or frost on a struck body.
#[derive(Component, Debug, Clone, Copy)]
struct StatusLook {
    on: Entity,
    frost: bool,
}

/// The bench screen's state: which item, which enchantment, what is chosen, what was said.
#[derive(Resource, Debug, Clone, Default)]
pub struct Bench {
    pub item: usize,
    pub pick: usize,
    pub chosen: Vec<String>,
    pub said: String,
    pub good: bool,
}

fn records(world: &World) -> &RpgRecords {
    world.resource::<RpgRecords>()
}

fn colour(c: [f32; 3]) -> Color {
    Color::srgb(c[0], c[1], c[2], 1.0)
}

fn at_of(world: &World, e: Entity) -> DVec3 {
    world
        .get::<Transform>(e)
        .map_or(DVec3::ZERO, |t| t.translation)
}

fn call(world: &mut World, name: &str, args: Value) -> Value {
    engine::core::registry::call_api(world, name, args).unwrap_or_else(|e| json!({"why": e}))
}

/// The look vfx draws for an enchantment's kind.
fn look_of(element: &str) -> &'static str {
    match element {
        "fire" => "fire",
        "frost" => "frost",
        "storm" => "storm",
        "clean" => "light",
        "life" => "life",
        "dark" => "blood",
        "mind" => "phantasm",
        _ => "light",
    }
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, kind, "sparkle", title, text, 4.0);
    }
}

// ---------------------------------------------------------------- the bench

/// Builds the bench once the farm's frame is known (`Update`).
fn place_bench(
    mut commands: Commands,
    site: Option<Res<stage::Site>>,
    have: Query<(), With<EnchantBench>>,
) {
    let Some(site) = site else { return };
    if !have.is_empty() {
        return;
    }
    let o = site.at(DVec3::from_array(BENCH_AT));
    let mut b = crate::builder::Builder::at(&mut commands, o);
    // A heavy worktop on trestles, its back to the wall, with the tools of the trade on it.
    let top = b.furniture(
        "enchanters bench",
        [-0.45, 0.0, -0.8],
        [0.45, 0.88, 0.8],
        40.0,
        true,
    );
    b.c.entity(top).insert(EnchantBench);
    let slate = StandardMaterial::color(0.16, 0.17, 0.19).with_roughness(0.55);
    b.deco(
        "enchanters slate",
        [-0.3, 0.88, -0.35],
        [0.25, 0.9, 0.35],
        slate,
    );
    for (k, (z, h, c)) in [
        (-0.6, 0.18, [0.95, 0.55, 0.2]),
        (-0.45, 0.12, [0.55, 0.8, 1.0]),
        (0.55, 0.15, [0.78, 0.6, 1.0]),
    ]
    .into_iter()
    .enumerate()
    {
        let p = b.p(-0.2 + 0.12 * k as f64, 0.88 + h * 0.5, z);
        let glass = StandardMaterial::color(c[0] * 0.5, c[1] * 0.5, c[2] * 0.5)
            .with_roughness(0.1)
            .with_emissive(c, 6.0);
        b.c.spawn((
            Name::new("enchanters vial"),
            Transform::from_translation(p),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.035,
                    height: h as f32,
                    segments: 10,
                },
                glass,
            ),
        ));
    }
    let lamp = b.p(0.0, 1.45, 0.0);
    b.c.spawn((
        Name::new("enchanters bench light"),
        Transform::from_translation(lamp),
        PointLight {
            color: [0.85, 0.75, 1.0],
            intensity_lm: 350.0,
            range: 3.0,
            radius: 0.05,
        },
    ));
    let at = b.p(0.0, 1.1, 0.0);
    b.c.spawn((
        Name::new(BENCH_NAME),
        Transform::from_translation(at),
        GlobalTransform::from(Transform::from_translation(at)),
        Station::new("The enchanter's bench", Tier::Public, &["enchanting"]),
        Interactable::new("Enchant").reach(2.4),
        EnchantBench,
    ));
}

/// E at the bench opens its screen (`Update`).
fn use_bench(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let presses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for p in presses {
        if p.actor == h
            && world
                .get::<Station>(p.target)
                .is_some_and(|s| s.offers(enchanting::SKILL))
        {
            open(world, None, &[]);
        }
    }
}

/// Opens the bench screen, on `item` if named, with `chosen` picked.
pub fn open(world: &mut World, item: Option<&str>, chosen: &[&str]) {
    let items = items_of(world);
    let at = item
        .and_then(|i| {
            items
                .iter()
                .position(|v| v["item"] == i && v["enchant"].is_null())
                .or_else(|| items.iter().position(|v| v["item"] == i))
        })
        .unwrap_or(0);
    world.insert_resource(Bench {
        item: at,
        pick: 0,
        chosen: chosen.iter().map(|c| c.to_string()).collect(),
        said: "Choose a thing to bind into, and what to bind.".into(),
        good: true,
    });
    show(world);
}

fn show(world: &mut World) {
    if let Some(e) = screens::find_screen(world, SCREEN) {
        screens::close_screen(world, e, true);
    }
    if world.contains_resource::<ScreenRegistry>()
        && let Err(e) = screens::show(world, SCREEN, &json!({}))
    {
        tracing::warn!("enchanting screen: {e}");
    }
}

fn items_of(world: &mut World) -> Vec<Value> {
    call(world, "rpg.enchanting", json!({}))["items"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn known_of(world: &mut World) -> Vec<Value> {
    call(world, "rpg.enchanting", json!({}))["known"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Keys at the bench (`Update`): W/S what you know, A/D what you carry, Space choose, Enter
/// bind, X unmake, R recharge from your mana.
fn bench_keys(world: &mut World) {
    let Some(mut b) = world.get_resource::<Bench>().cloned() else {
        return;
    };
    if screens::find_screen(world, SCREEN).is_none() {
        world.remove_resource::<Bench>();
        return;
    }
    let key = |k: KeyCode| {
        world
            .get_resource::<ButtonInput<KeyCode>>()
            .is_some_and(|i| i.just_pressed(k))
    };
    let (up, down, left, right, choose, bind, unmake, recharge) = (
        key(KeyCode::W) || key(KeyCode::ArrowUp),
        key(KeyCode::S) || key(KeyCode::ArrowDown),
        key(KeyCode::A) || key(KeyCode::ArrowLeft),
        key(KeyCode::D) || key(KeyCode::ArrowRight),
        key(KeyCode::Space),
        key(KeyCode::Enter) || key(KeyCode::E),
        key(KeyCode::X),
        key(KeyCode::R),
    );
    if !(up || down || left || right || choose || bind || unmake || recharge) {
        return;
    }
    let items = items_of(world);
    let known = known_of(world);
    if left || right {
        let n = items.len().max(1);
        b.item = if left {
            (b.item + n - 1) % n
        } else {
            (b.item + 1) % n
        };
        b.chosen.clear();
    }
    if up || down {
        let n = known.len().max(1);
        b.pick = if up {
            (b.pick + n - 1) % n
        } else {
            (b.pick + 1) % n
        };
    }
    if choose && let Some(id) = known.get(b.pick).and_then(|k| k["id"].as_str()) {
        if let Some(i) = b.chosen.iter().position(|c| c == id) {
            b.chosen.remove(i);
        } else {
            b.chosen.push(id.to_string());
        }
    }
    let item = items
        .get(b.item)
        .and_then(|v| v["item"].as_str())
        .map(str::to_string);
    if let Some(item) = item {
        let r = if bind {
            Some(call(
                world,
                "rpg.enchant",
                json!({"item": item, "enchantments": b.chosen}),
            ))
        } else if unmake {
            Some(call(world, "rpg.unmake", json!({"item": item})))
        } else if recharge {
            Some(call(
                world,
                "rpg.recharge",
                json!({"item": item, "how": "bench"}),
            ))
        } else {
            None
        };
        if let Some(r) = r {
            b.good = r["ok"] == true;
            b.said = if b.good {
                if bind {
                    b.chosen.clear();
                    format!("Bound: {}.", r["name"].as_str().unwrap_or(""))
                } else if unmake {
                    let learned: Vec<String> = r["learned"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    if learned.is_empty() {
                        "Unmade; it taught you nothing new.".into()
                    } else {
                        format!("Unmade; you learned {}.", names(world, &learned))
                    }
                } else {
                    format!(
                        "Charge {:.0} of {:.0}.",
                        r["charge"].as_f64().unwrap_or(0.0),
                        r["max_charge"].as_f64().unwrap_or(0.0)
                    )
                }
            } else {
                r["why"].as_str().unwrap_or("It won't take.").to_string()
            };
        }
    }
    world.insert_resource(b);
    show(world);
}

fn names(world: &World, ids: &[String]) -> String {
    let r = records(world);
    ids.iter()
        .map(|i| r.enchantments.get(i).map_or(i.clone(), |d| d.name.clone()))
        .collect::<Vec<_>>()
        .join(" and ")
}

// ---------------------------------------------------------------- the screen

fn plate(title: &str, width: f32) -> El {
    meridian::plate()
        .class("col")
        .with_style(move |s| s.width(width).padding([18.0, 22.0]).gap(6.0))
        .child(heading(title))
}

/// One of the vessel's room: a gilt setting, with a cut gem in the enchantment's colour
/// once filled.
fn gem(fill: Option<[f32; 3]>) -> El {
    let mut el = El::icon("gilt_gem_socket").with_style(|s| s.size(40.0, 40.0));
    if let Some(c) = fill {
        el = el.child(
            El::icon("gilt_gem_fill")
                .icon_tint(colour(c))
                .with_style(|s| s.at(5.0, 5.0).size(30.0, 30.0)),
        );
    }
    el
}

fn row() -> El {
    El::new()
        .class("row")
        .with_style(|s| s.gap(12.0).align_items(Align::Center))
}

fn screen_content(world: &mut World) -> El {
    let Some(h) = hero(world) else {
        return El::new();
    };
    let b = world.get_resource::<Bench>().cloned().unwrap_or_default();
    let info = call(world, "rpg.enchanting", json!({}));
    let items = info["items"].as_array().cloned().unwrap_or_default();
    let known = info["known"].as_array().cloned().unwrap_or_default();
    let level = world
        .get::<Skills>(h)
        .map_or(0, |s| s.level(enchanting::SKILL));
    let r = records(world).clone();
    let sel = items
        .get(b.item.min(items.len().saturating_sub(1)))
        .cloned();
    // What you carry.
    let mut carry = plate("What you carry", 470.0);
    if items.is_empty() {
        carry = carry.child(small(
            "Nothing that will hold a binding: weapons, armour, clothes, rings, tools, blank \
             scrolls and wands do.",
            15.0,
            Colors::text_faint(),
        ));
    }
    for (i, it) in items.iter().enumerate().take(12) {
        let on = i == b.item;
        let ench = !it["enchant"].is_null();
        let c = if on {
            Colors::accent_light()
        } else if ench {
            colour(serde_json::from_value(it["enchant"]["colour"].clone()).unwrap_or([1.0; 3]))
        } else {
            Colors::text()
        };
        carry = carry.child(
            row()
                .child(line(
                    format!(
                        "{}{}",
                        if on { "› " } else { "  " },
                        it["name"].as_str().unwrap_or("")
                    ),
                    if on { 19.0 } else { 16.0 },
                    c,
                ))
                .child(small(
                    format!(
                        "{}, holds {}{}",
                        it["vessel"].as_str().unwrap_or(""),
                        it["room"],
                        if it["worn"] == true { ", worn" } else { "" }
                    ),
                    13.0,
                    Colors::text_faint(),
                )),
        );
    }
    // The vessel.
    let mut vessel = plate("The vessel", 520.0);
    if let Some(it) = &sel {
        let room = it["room"].as_u64().unwrap_or(0) as usize;
        let id = it["item"].as_str().unwrap_or("");
        vessel = vessel.child(display(
            it["name"].as_str().unwrap_or("").to_string(),
            30.0,
            Colors::accent_light(),
        ));
        let def = r.items.get(id).cloned();
        let vdef = def
            .as_ref()
            .and_then(|d| r.vessels.get(enchanting::vessel_of(d)).cloned());
        if let Some(v) = &vdef {
            vessel = vessel.child(small(
                format!("{}: {}", v.name, v.holds.to_lowercase()),
                15.0,
                Colors::text_dim(),
            ));
        }
        let mut fills: Vec<Option<[f32; 3]>> = Vec::new();
        let filled_by: Vec<String> = if it["enchant"].is_null() {
            b.chosen.clone()
        } else {
            serde_json::from_value(it["enchant"]["ids"].clone()).unwrap_or_default()
        };
        for e in &filled_by {
            if let Some(d) = r.enchantments.get(e) {
                for _ in 0..d.size {
                    fills.push(Some(d.colour));
                }
            }
        }
        let used = fills.len();
        while fills.len() < room {
            fills.push(None);
        }
        vessel = vessel.child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(8.0).margin([10.0, 0.0, 6.0, 0.0]))
                .children(fills.into_iter().take(14).map(gem)),
        );
        let over = used > room;
        vessel = vessel.child(line(
            if over {
                format!("{used} of {room}: too much for it")
            } else {
                format!("{used} of {room} filled")
            },
            16.0,
            if over { Colors::bad() } else { Colors::text() },
        ));
        if let Some(e) = it["enchant"].as_object() {
            if e["max_charge"].as_f64().unwrap_or(0.0) > 0.0 {
                vessel = vessel.child(line(
                    format!(
                        "Charge {:.0} of {:.0}",
                        e["charge"].as_f64().unwrap_or(0.0),
                        e["max_charge"].as_f64().unwrap_or(0.0)
                    ),
                    16.0,
                    Colors::text(),
                ));
            }
            let accent = e["accent"].as_str().unwrap_or("");
            vessel = vessel.child(small(
                if accent.is_empty() {
                    "No accent: the maker hid their hand.".to_string()
                } else {
                    format!(
                        "{}'s hand: {accent}",
                        e["maker"].as_str().unwrap_or("Someone")
                    )
                },
                14.0,
                Colors::text_faint(),
            ));
            if e["cursed"] == true {
                vessel = vessel.child(line("Cursed: it will not come off", 16.0, Colors::bad()));
            }
        } else if let (Some(d), Some(v)) = (&def, &vdef) {
            let best = b.chosen.iter().any(|c| {
                r.enchantments
                    .get(c)
                    .is_some_and(|e| v.best.contains(&e.element))
            });
            let p = enchanting::strength(level, best, engine_rpg::Quality::Common, false);
            vessel = vessel.child(line(
                format!("Your hand binds at {:.0}% strength", p * 100.0),
                16.0,
                Colors::text(),
            ));
            if matches!(enchanting::item_kind(d), "weapon" | "tool" | "wand") {
                vessel = vessel.child(small(
                    format!(
                        "It will hold {:.0} charge; each enchantment spends its size a use.",
                        room as f32 * enchanting::CHARGE_PER_ROOM
                    ),
                    14.0,
                    Colors::text_faint(),
                ));
            }
        }
    }
    // What you know.
    let mut know = plate("What you know", 520.0);
    if known.is_empty() {
        know = know.child(small(
            "Nothing yet. Unmake something enchanted at the bench to learn what it carried, or \
             learn the spell it is made of.",
            15.0,
            Colors::text_faint(),
        ));
    }
    let kind = sel
        .as_ref()
        .and_then(|it| it["kind"].as_str())
        .unwrap_or("")
        .to_string();
    for (i, k) in known.iter().enumerate().take(10) {
        let on = i == b.pick;
        let id = k["id"].as_str().unwrap_or("");
        let chosen = b.chosen.iter().any(|c| c == id);
        let fits = k["items"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(kind.as_str())))
            || (matches!(kind.as_str(), "scroll" | "wand")
                && r.enchantments.get(id).is_some_and(|d| !d.bolt.is_empty()));
        let c: [f32; 3] = serde_json::from_value(k["colour"].clone()).unwrap_or([1.0; 3]);
        let size = k["size"].as_u64().unwrap_or(1) as usize;
        know = know.child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(2.0))
                .child(
                    row()
                        .child(line(
                            format!(
                                "{}{}{}",
                                if on { "› " } else { "  " },
                                if chosen { "✓ " } else { "" },
                                k["name"].as_str().unwrap_or("")
                            ),
                            if on { 19.0 } else { 16.0 },
                            if fits {
                                colour(c)
                            } else {
                                Colors::text_faint()
                            },
                        ))
                        .child(small(
                            format!(
                                "{} · {}",
                                capital(k["rank"].as_str().unwrap_or("")),
                                "◆".repeat(size)
                            ),
                            13.0,
                            Colors::text_faint(),
                        )),
                )
                .child_opt(on.then(|| {
                    small(
                        k["does"].as_str().unwrap_or("").to_string(),
                        14.0,
                        Colors::text_dim(),
                    )
                })),
        );
    }
    let rank = info["rank"].as_str().unwrap_or("Novice").to_string();
    let header = El::new()
        .class("col")
        .with_style(|s| s.gap(4.0).align_items(Align::Center))
        .child(display(
            "The enchanter's bench",
            42.0,
            Colors::accent_light(),
        ))
        .child(small(
            format!("Enchanting {level} ({rank}): bind what you know into what will hold it"),
            16.0,
            Colors::text(),
        ));
    let said = line(
        b.said.clone(),
        18.0,
        if b.good {
            Colors::good()
        } else {
            Colors::bad()
        },
    );
    let hints = row()
        .with_style(|s| s.gap(22.0))
        .child(widgets::key_hint("A D", "", "Thing"))
        .child(widgets::key_hint("W S", "", "Enchantment"))
        .child(widgets::key_hint("Space", "", "Choose"))
        .child(widgets::key_hint("Enter", "", "Bind"))
        .child(widgets::key_hint("X", "", "Unmake"))
        .child(widgets::key_hint("R", "", "Recharge"))
        .child(widgets::key_hint("Esc", "", "Leave"));
    El::new()
        .with_style(|s| {
            s.fill_parent()
                .column()
                .justify(Justify::Center)
                .align_items(Align::Center)
                .gap(18.0)
        })
        .child(El::new().with_style(|_| widgets::scrim(0.78)))
        .child(header)
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).align_items(Align::Start))
                .child(carry)
                .child(vessel)
                .child(know),
        )
        .child(said)
        .child(hints)
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = screen_content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: SCREEN.into(),
            modal: true,
            layer: 20,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(c),
    )?;
    sp.root
        .ok_or_else(|| "the enchanting screen is empty".into())
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- what it looks like

/// What enchanting did, shown (`Update`, after the rules' strike).
fn moments(world: &mut World, mut seen: Local<MessageCursor<EnchantMoment>>) {
    let ms: Vec<EnchantMoment> = match world.get_resource::<Messages<EnchantMoment>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for m in ms {
        let r = records(world).clone();
        let first = m.id.split('+').next().unwrap_or("").to_string();
        let d = r.enchantments.get(&first).cloned();
        let c = d.as_ref().map_or([0.8, 0.8, 1.0], |d| d.colour);
        let look = look_of(d.as_ref().map_or("", |d| d.element.as_str()));
        let burst = |world: &mut World, at: DVec3, look: &str, scale: f32| {
            world.write_message(SpellCue::Impact {
                at,
                normal: Vec3::Y,
                look: look.into(),
                scale,
                color: c,
            });
        };
        let beam = |world: &mut World, from: DVec3, to: DVec3, look: &str, w: f32| {
            world.write_message(SpellCue::Beam {
                from,
                to,
                look: look.into(),
                width_m: w,
                secs: 0.4,
            });
        };
        match m.what.as_str() {
            "hit" => burst(world, m.at, look, 0.55),
            "frozen" => burst(world, m.at, "frost", 1.5),
            "rend" => burst(world, m.at, "blood", 0.9),
            "radiant" => burst(world, m.at, "light", 1.1),
            "drink" => burst(world, m.at, "blood", 0.5),
            "thorns" => burst(world, m.at, "life", 0.6),
            "arc" | "glint" | "bolt" => {
                if let Some(to) = m.to {
                    let look = if m.what == "glint" { "light" } else { look };
                    beam(
                        world,
                        m.at,
                        to,
                        look,
                        if m.what == "arc" { 0.07 } else { 0.12 },
                    );
                    burst(world, to, look, 0.6);
                }
            }
            _ => {}
        }
        if m.who != h {
            continue;
        }
        let name = d.as_ref().map_or(String::new(), |d| d.name.clone());
        match m.what.as_str() {
            "bound" => {
                let ids: Vec<String> = m.id.split('+').map(str::to_string).collect();
                let all = names(world, &ids);
                let does: Vec<String> = ids
                    .iter()
                    .filter_map(|i| r.enchantments.get(i))
                    .map(|d| d.does.clone())
                    .collect();
                card(
                    world,
                    Card {
                        kicker: "Bound".into(),
                        title: all,
                        struck: None,
                        lines: does,
                        colour: c,
                    },
                );
                burst(world, m.at + DVec3::Y * 0.2, look, 1.2);
            }
            "unmade" => burst(world, m.at, "light", 1.0),
            "learned" => card(
                world,
                Card {
                    kicker: "Learned".into(),
                    title: name,
                    struck: None,
                    lines: vec![
                        d.as_ref().map_or(String::new(), |d| d.does.clone()),
                        format!(
                            "{} work, size {}: bind it at a bench.",
                            capital(d.as_ref().map_or("", |d| d.rank.as_str())),
                            d.as_ref().map_or(0, |d| d.size)
                        ),
                    ],
                    colour: c,
                },
            ),
            "starving" => card(
                world,
                Card {
                    kicker: "Hungry".into(),
                    title: "The blade wants feeding".into(),
                    struck: None,
                    lines: vec![
                        "Three days without blood: it drinks from your hand now.".into(),
                        "Strike something with it, or be rid of it.".into(),
                    ],
                    colour: c,
                },
            ),
            "second_wind" => card(
                world,
                Card {
                    kicker: "Second wind".into(),
                    title: "Still standing".into(),
                    struck: None,
                    lines: vec!["The blow should have killed you. Once a day, it can't.".into()],
                    colour: c,
                },
            ),
            "empty" => note(
                world,
                ToastKind::Warn,
                &name,
                "Run dry: recharge it at a bench.",
            ),
            "recharged" => note(world, ToastKind::Good, &name, "Full of charge again."),
            "uncursed" => note(
                world,
                ToastKind::Good,
                "The curse is lifted",
                "It will come off now.",
            ),
            _ => {}
        }
    }
}

/// The blade's glow and light in the hand, a worn Glow over the head, flames and frost on
/// struck bodies (`Update`).
fn lights(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let records = records(world).clone();
    // The enchanted blade in the hand, while it holds charge.
    let blade = world.get::<Belongings>(h).and_then(|b| {
        let (_, s) = b.worn_in(&records, Slot::MainHand)?;
        let e = s.enchant.as_ref()?;
        if e.max_charge > 0.0 && e.charge <= 0.0 {
            return None;
        }
        let d = e.ids.first().and_then(|i| records.enchantments.get(i))?;
        Some((look_of(&d.element), d.colour))
    });
    let grip = {
        let t = world.get::<Transform>(h).copied().unwrap_or_default();
        let g = GlobalTransform::from(t);
        let pose = world.get::<SkeletonPose>(h);
        let hand = pose.and_then(|p| p.index_of("hand_r").and_then(|i| p.bone_world(&g, i)));
        match hand {
            Some((at, rot)) => at + (rot * Vec3::new(0.0, -0.35, 0.0)).as_dvec3(),
            None => t.translation + (t.rotation * Vec3::new(0.3, 0.1, -0.35)).as_dvec3(),
        }
    };
    let have: Option<Entity> = {
        let mut q = world.query_filtered::<Entity, With<BladeGlow>>();
        q.iter(world).next()
    };
    match (blade, have) {
        (Some((look, c)), None) => {
            world.spawn((
                Name::new("Light: an enchanted blade"),
                Transform::from_translation(grip),
                SpellLook {
                    look: look.into(),
                    role: SpellRole::Aura,
                    scale: 0.28,
                    color: c,
                    power_j: 1200.0,
                },
                PointLight {
                    color: c,
                    intensity_lm: 420.0,
                    range: 3.2,
                    radius: 0.05,
                },
                BladeGlow,
            ));
        }
        (Some((look, c)), Some(e)) => {
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation = grip;
            }
            if world.get::<SpellLook>(e).is_some_and(|l| l.look != look) {
                world.entity_mut(e).insert((
                    SpellLook {
                        look: look.into(),
                        role: SpellRole::Aura,
                        scale: 0.28,
                        color: c,
                        power_j: 1200.0,
                    },
                    PointLight {
                        color: c,
                        intensity_lm: 420.0,
                        range: 3.2,
                        radius: 0.05,
                    },
                ));
            }
        }
        (None, Some(e)) => {
            world.despawn(e);
        }
        (None, None) => {}
    }
    // A worn Glow: a soft light over the head.
    let worn = world.get::<Worn>(h).and_then(|w| w.light);
    let over = at_of(world, h) + DVec3::Y * 1.3;
    let have: Option<Entity> = {
        let mut q = world.query_filtered::<Entity, With<WornLight>>();
        q.iter(world).next()
    };
    match (worn, have) {
        (Some(c), None) => {
            world.spawn((
                Name::new("Light: worn Glow"),
                Transform::from_translation(over),
                PointLight {
                    color: c,
                    intensity_lm: 1400.0,
                    range: 9.0,
                    radius: 0.1,
                },
                SpellLook {
                    look: "light".into(),
                    role: SpellRole::Aura,
                    scale: 0.35,
                    color: c,
                    power_j: 800.0,
                },
                WornLight,
            ));
        }
        (Some(_), Some(e)) => {
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation = over;
            }
        }
        (None, Some(e)) => {
            world.despawn(e);
        }
        (None, None) => {}
    }
    // Flames on the burning, frost on the frozen.
    let struck: Vec<(Entity, bool, bool, DVec3)> = world
        .query::<(Entity, &Struck, &Transform)>()
        .iter(world)
        .map(|(e, s, t)| (e, s.burn_s > 0.0, s.frozen_s > 0.0, t.translation))
        .collect();
    let looks: Vec<(Entity, StatusLook)> = world
        .query::<(Entity, &StatusLook)>()
        .iter(world)
        .map(|(e, l)| (e, *l))
        .collect();
    for (l, s) in &looks {
        let still = struck
            .iter()
            .any(|(e, burn, frozen, _)| *e == s.on && if s.frost { *frozen } else { *burn });
        if !still {
            world.despawn(*l);
        } else if let Some((_, _, _, at)) = struck.iter().find(|(e, ..)| *e == s.on)
            && let Some(mut t) = world.get_mut::<Transform>(*l)
        {
            t.translation = *at + DVec3::Y * 0.6;
        }
    }
    for (e, burn, frozen, at) in struck {
        for (on, frost, look, c) in [
            (burn, false, "fire", [1.0, 0.45, 0.12]),
            (frozen, true, "frost", [0.55, 0.8, 1.0]),
        ] {
            if on && !looks.iter().any(|(_, l)| l.on == e && l.frost == frost) {
                world.spawn((
                    Name::new(format!("Status: {look}")),
                    Transform::from_translation(at + DVec3::Y * 0.6),
                    SpellLook {
                        look: look.into(),
                        role: SpellRole::Status,
                        scale: 1.0,
                        color: c,
                        power_j: 2500.0,
                    },
                    StatusLook { on: e, frost },
                ));
            }
        }
    }
}

pub fn register(app: &mut App) {
    if let Some(mut r) = app.world.get_resource_mut::<ScreenRegistry>() {
        r.add(
            SCREEN,
            "The enchanter's bench: what you carry, the vessel's room filled by what you choose, \
             what you know; bind, unmake, recharge (engine_rpg::enchanting).",
            "{}",
            build_screen,
        );
    }
    app.add_systems(
        Update,
        (place_bench, use_bench, bench_keys, moments, lights)
            .chain()
            .after(enchanting::tend),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::registry::call_api;
    use engine::core::time::TimeSource;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.world
            .insert_resource(engine::world::GameClock::at(1, 19.0));
        crate::beyond::register(&mut app);
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::default(),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "perception"],
                   "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, h)
    }

    /// An enchanted sword in the hand glows and lights, a blow shows its fire and leaves the
    /// body burning; binding brings its card.
    #[test]
    fn a_bound_blade_glows_in_the_hand_and_its_blows_burn() {
        let (mut app, h) = app();
        app.world.spawn((
            Station::new("The enchanter's bench", Tier::Public, &["enchanting"]),
            Transform::from_translation(DVec3::new(1.0, 0.0, 0.0)),
        ));
        call_api(
            &mut app.world,
            "rpg.learn_enchantment",
            json!({"id": "ember_edge"}),
        )
        .unwrap();
        let records = app.world.resource::<RpgRecords>().clone();
        app.world
            .get_mut::<Belongings>(h)
            .unwrap()
            .add(&records, "arming_sword", 1, None)
            .unwrap();
        let v = call_api(
            &mut app.world,
            "rpg.enchant",
            json!({"item": "arming_sword", "enchantment": "ember_edge"}),
        )
        .unwrap();
        assert_eq!(v["ok"], true, "{v}");
        call_api(&mut app.world, "rpg.equip", json!({"item": "arming_sword"})).unwrap();
        app.update_n(3);
        let cards = app.world.resource::<crate::beyond::Cards>();
        let kickers: Vec<&str> = cards
            .showing
            .iter()
            .map(|(c, _)| c)
            .chain(cards.queue.iter())
            .map(|c| c.kicker.as_str())
            .collect();
        assert_eq!(kickers, ["Learned", "Bound"]);
        let glows = app
            .world
            .query_filtered::<Entity, (With<BladeGlow>, With<PointLight>)>()
            .iter(&app.world)
            .count();
        assert_eq!(glows, 1);
        let foe = app
            .world
            .spawn((
                Name::new("A straw man"),
                engine_rpg::Vitals {
                    health: 300.0,
                    max_health: 300.0,
                    ..Default::default()
                },
                Transform::from_translation(DVec3::new(0.0, 0.0, -1.5)),
            ))
            .id();
        app.world.write_message(engine::world::DamageEvent {
            target: foe,
            amount: 10.0,
            kind: engine::world::DamageKind::Slash,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: Some(h),
        });
        app.update_n(3);
        let flames = app
            .world
            .query::<&StatusLook>()
            .iter(&app.world)
            .filter(|l| l.on == foe && !l.frost)
            .count();
        assert_eq!(flames, 1, "the struck body burns");
        app.update_n(400);
        let flames = app.world.query::<&StatusLook>().iter(&app.world).count();
        assert_eq!(flames, 0, "and stops");
    }
}
