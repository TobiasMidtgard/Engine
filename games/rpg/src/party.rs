//! Companions in the game (G10): the rules' party ([`engine_rpg::party`]) handed to NPC AI
//! (`npc.companion`, `npc.approve`), the orders wheel and the party screen.
//!
//! * **Who will come.** People whose record has `companion` get [`Hireable`] at spawn
//!   ([`crate::people`]); the story hires them (`rpg.recruit`) from a talk.
//! * **Handing across.** Each join tells NPC AI to follow, each parting to go home, each change
//!   of approval moves theirs; their warnings and walking off at −50 stay theirs, and the
//!   rules let a member go when NPC AI says they left.
//! * **Orders** (hold G): a wheel of Follow me, Wait here, Attack (the one in front of you) and
//!   the party screen. A tap of G opens the party screen at once.
//! * **The party screen** (`rpg_party`): each member's approval and its tier, what they are
//!   owed, the deeds they were seen to like or mind, orders and wages; the chosen member's
//!   pack beside yours, to give and take.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine_npc::companion::{Companion, CompanionCommand};
use engine_rpg::party;
use engine_rpg::{Belongings, RpgEvent, RpgRecords};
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

use crate::Phase;
use crate::flow::{self, hero};
use crate::standing::{bar, display, heading, line, small};

/// The party screen's key.
pub const PARTY_SCREEN: &str = "rpg_party";
/// G held this long opens the orders wheel; let go sooner, the party screen (real s).
pub const HOLD_S: f64 = 0.22;
/// Attack: the one in front of you within this (m) ...
pub const MARK_M: f64 = 30.0;
/// ... and within this of straight ahead (cos of the angle, about 35°).
pub const MARK_COS: f64 = 0.82;
/// Pack rows shown on each side of the screen.
const PACK_ROWS: usize = 11;

/// G's state: when it went down, and whether the wheel opened for it.
#[derive(Resource, Debug, Default)]
pub struct OrdersKey {
    down_at: Option<f64>,
    wheel: bool,
}

/// The member the party screen shows the pack of.
#[derive(Resource, Debug, Default)]
pub struct PartyScreen {
    pub sel: usize,
}

fn npc(world: &mut World, api: &str, args: Value) {
    if let Err(e) = engine::core::registry::call_api(world, api, args) {
        tracing::warn!("party: {api}: {e}");
    }
}

/// Tells NPC AI what the rules decided: joins, partings and approval (`Update`, after the
/// rules).
pub fn hand_across(world: &mut World, mut cursor: Local<MessageCursor<RpgEvent>>) {
    let evs: Vec<RpgEvent> = match world.get_resource::<Messages<RpgEvent>>() {
        Some(m) => cursor.read(m).cloned().collect(),
        None => return,
    };
    for ev in evs {
        match ev {
            RpgEvent::Joined { who, member, .. } => {
                arm(world, member);
                let essential = essential(world);
                npc(
                    world,
                    "npc.companion",
                    json!({"who": member.to_bits(), "leader": who.to_bits(), "command": "follow",
                           "essential": essential}),
                );
            }
            // NPC AI let them go itself when they left.
            RpgEvent::Parted { member, why, .. } if why != "left" => npc(
                world,
                "npc.companion",
                json!({"who": member.to_bits(), "command": "dismiss"}),
            ),
            RpgEvent::Approval { member, delta, .. } => npc(
                world,
                "npc.approve",
                json!({"who": member.to_bits(), "delta": delta}),
            ),
            _ => {}
        }
    }
}

/// A person who joins fights for the one they follow: NPC AI's fighter on their body (asleep
/// until they are told to follow: their day goes on until then), with the weapon of their
/// style. A person spawned as a fighter keeps theirs.
pub(crate) fn arm(world: &mut World, e: Entity) {
    use engine_npc::agent::{Npc, NpcWeapon};
    use engine_npc::skills::NpcSkills;
    if world.get::<Npc>(e).is_some() {
        return;
    }
    let style = world
        .get::<engine_rpg::Hireable>(e)
        .map(|h| h.style.clone())
        .unwrap_or_default();
    let weapon = match style.as_str() {
        "tank" => "sword_and_shield",
        "archer" => "bow",
        "healer" | "mage" => "fists",
        _ => "sword",
    };
    let home = world.get::<Transform>(e).map(|t| t.translation);
    let Ok(mut ent) = world.get_entity_mut(e) else {
        return;
    };
    ent.insert((
        Npc {
            home,
            active: false,
            ..Default::default()
        },
        NpcSkills::preset("soldier").unwrap_or_default(),
        NpcWeapon::preset(weapon).unwrap_or_else(NpcWeapon::sword),
    ));
}

/// After a load (or anything that lost them): every member with a body is armed and following
/// again, unless NPC AI already has them (every second).
pub fn keep_up(world: &mut World, mut next: Local<f64>) {
    let now = world.resource::<Time>().elapsed_secs_f64();
    if now < *next {
        return;
    }
    *next = now + 1.0;
    let Some(h) = hero(world) else { return };
    for (e, _) in members(world, h) {
        if world.get::<Companion>(e).is_some() {
            continue;
        }
        arm(world, e);
        let essential = essential(world);
        npc(
            world,
            "npc.companion",
            json!({"who": e.to_bits(), "leader": h.to_bits(), "command": "follow",
                   "essential": essential}),
        );
    }
}

/// Below Hard, a companion can't die: at no health they go down, and get up once the fight
/// has moved on (NPC AI's essential companions). On Hard and up they can be killed.
fn essential(world: &World) -> bool {
    world
        .get_resource::<engine::world::CombatDifficulty>()
        .is_none_or(|d| d.tier < engine::world::DifficultyTier::Hard)
}

/// A companion down, and up again, said as a toast (`Update`).
pub fn downed(world: &mut World, mut cursor: Local<MessageCursor<engine::world::StoryEvent>>) {
    let Some(msgs) = world.get_resource::<Messages<engine::world::StoryEvent>>() else {
        return;
    };
    let evs: Vec<(String, Option<Entity>)> = cursor
        .read(msgs)
        .filter(|e| e.kind == "companion_down" || e.kind == "companion_up")
        .map(|e| (e.kind.clone(), e.actor))
        .collect();
    for (kind, who) in evs {
        let Some(name) = who
            .and_then(|e| world.get::<Name>(e))
            .map(|n| n.as_str().to_string())
        else {
            continue;
        };
        if kind == "companion_down" {
            toast::notify(
                world,
                ToastKind::Bad,
                "heart",
                "Down",
                &format!("{name} is down"),
                4.0,
            );
        } else {
            toast::notify(
                world,
                ToastKind::Good,
                "heart",
                "",
                &format!("{name} gets up"),
                3.5,
            );
        }
    }
}

/// The members with a body now.
pub(crate) fn members(world: &mut World, h: Entity) -> Vec<(Entity, String)> {
    let json = party::party_json(world, h);
    json["members"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| {
                    let e = Entity::try_from_bits(m["id"].as_u64()?)?;
                    Some((e, m["name"].as_str().unwrap_or("").to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The one in front of the player to set the party on: nearest to straight ahead.
fn mark(world: &mut World, h: Entity) -> Option<Entity> {
    let t = world.get::<GlobalTransform>(h)?;
    let at = t.translation();
    let fwd = {
        let f = t.forward();
        DVec3::new(f64::from(f.x), 0.0, f64::from(f.z)).normalize_or_zero()
    };
    let ours: Vec<Entity> = members(world, h).into_iter().map(|m| m.0).collect();
    let mut q = world.query_filtered::<(
        Entity,
        &GlobalTransform,
        Option<&engine_npc::agent::NpcVitals>,
    ), With<engine_npc::agent::Npc>>();
    q.iter(world)
        .filter(|(e, _, v)| *e != h && !ours.contains(e) && !v.is_some_and(|v| v.downed))
        .filter_map(|(e, g, _)| {
            let d = g.translation() - at;
            let flat = DVec3::new(d.x, 0.0, d.z);
            let dist = flat.length();
            let cos = flat.normalize_or_zero().dot(fwd);
            (dist <= MARK_M && cos >= MARK_COS).then_some((dist * (2.0 - cos), e))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

/// Gives every member an order (`follow`, `wait`, `attack`).
pub fn order(world: &mut World, command: &str) -> Result<String, String> {
    let h = hero(world).ok_or("no hero")?;
    let ms = members(world, h);
    if ms.is_empty() {
        return Err("Nobody travels with you.".into());
    }
    let target = if command == "attack" {
        Some(mark(world, h).ok_or("Nobody in front of you to set them on.")?)
    } else {
        None
    };
    for (e, _) in &ms {
        let mut args = json!({"who": e.to_bits(), "leader": h.to_bits(), "command": command});
        if let Some(t) = target {
            args["target"] = json!(t.to_bits());
        }
        npc(world, "npc.companion", args);
    }
    let who = if ms.len() == 1 {
        ms[0].1.clone()
    } else {
        "Your party".to_string()
    };
    Ok(match command {
        "wait" => format!("{who}: waiting here"),
        "attack" => {
            let name = target
                .and_then(|t| world.get::<Name>(t))
                .map_or("them".to_string(), |n| n.as_str().to_string());
            format!("{who}: after {name}")
        }
        _ => format!("{who}: with you"),
    })
}

fn wheel_items(world: &mut World, h: Entity) -> Value {
    let n = members(world, h).len();
    let who = if n == 1 { "Them" } else { "Everyone" };
    let item = |id: &str, icon: &str, label: &str, kind: &str, details: &[&str]| {
        json!({"id": id, "icon": icon, "label": label, "kind": kind, "details": details,
               "action": format!("party.order:{id}"), "instant": true})
    };
    json!([
        item(
            "follow",
            "gilt_order_follow",
            "Follow me",
            who,
            &["Walk behind you, fight beside you."]
        ),
        item(
            "wait",
            "gilt_order_wait",
            "Wait here",
            who,
            &["Hold here; home after three days."]
        ),
        item(
            "attack",
            "gilt_order_attack",
            "Attack",
            "The one in front of you",
            &["Then follow again."]
        ),
        item(
            "party",
            "gilt_character",
            "Party",
            "Approval, wages, packs",
            &["Tap G for this."]
        ),
    ])
}

/// The orders wheel (held open by G when `held`).
pub fn open_wheel(world: &mut World, h: Entity, held: bool) {
    if members(world, h).is_empty() {
        say(world, false, "Nobody travels with you.");
        return;
    }
    let mut args = json!({"items": wheel_items(world, h), "verb": "Order"});
    if held {
        args["hold"] = json!("G");
    }
    if let Err(e) = screens::show(world, "wheel", &args) {
        tracing::warn!("orders wheel: {e}");
    }
}

pub fn open_screen(world: &mut World) {
    if let Some(e) = screens::find_screen(world, PARTY_SCREEN) {
        screens::close_screen(world, e, true);
    }
    if let Err(e) = screens::show(world, PARTY_SCREEN, &json!({})) {
        tracing::warn!("party screen: {e}");
    }
}

fn say(world: &mut World, good: bool, text: &str) {
    let kind = if good {
        ToastKind::Info
    } else {
        ToastKind::Bad
    };
    toast::notify(world, kind, "gilt_character", "", text, 2.6);
}

/// G: held, the orders wheel; tapped, the party screen (`Update`, after the menu keys).
pub fn keys(world: &mut World) {
    if *world.resource::<Phase>() != Phase::Play
        || crate::down::hero_down(world)
        || crate::travel::on_the_road(world)
    {
        world.insert_resource(OrdersKey::default());
        return;
    }
    let Some(input) = world.get_resource::<ButtonInput<KeyCode>>() else {
        return;
    };
    let (pressed, held, released) = (
        input.just_pressed(KeyCode::G),
        input.pressed(KeyCode::G),
        input.just_released(KeyCode::G),
    );
    let now = world.resource::<Time>().real_elapsed_secs_f64();
    let mut k = std::mem::take(&mut *world.resource_mut::<OrdersKey>());
    if pressed {
        if let Some(e) = screens::find_screen(world, PARTY_SCREEN) {
            screens::close_screen(world, e, false);
        } else if !flow::menu_open(world) {
            k = OrdersKey {
                down_at: Some(now),
                wheel: false,
            };
        }
    }
    if let Some(t) = k.down_at {
        if held && !k.wheel && now - t >= HOLD_S {
            k.wheel = true;
            let Some(h) = hero(world) else { return };
            open_wheel(world, h, true);
        }
        if released || !held {
            if !k.wheel && now - t < HOLD_S {
                open_screen(world);
            }
            k = OrdersKey::default();
        }
    }
    world.insert_resource(k);
}

/// The wheel's and the screen's buttons (`Update`).
pub fn actions(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    let Some(h) = hero(world) else { return };
    let mut redraw = false;
    for ev in events {
        let UiEvent::Action { action, .. } = ev else {
            continue;
        };
        let Some(rest) = action.strip_prefix("party.") else {
            continue;
        };
        let (verb, arg) = rest.split_once(':').unwrap_or((rest, ""));
        let ms = members(world, h);
        let at = |i: &str| i.parse::<usize>().ok().and_then(|i| ms.get(i).cloned());
        let out: Result<String, String> = match verb {
            "order" if arg == "party" => {
                open_screen(world);
                Ok(String::new())
            }
            "order" => order(world, arg),
            "sel" => {
                if let Ok(i) = arg.parse() {
                    world.resource_mut::<PartyScreen>().sel = i;
                }
                redraw = true;
                Ok(String::new())
            }
            "follow" | "wait" => match at(arg) {
                Some((e, name)) => {
                    npc(
                        world,
                        "npc.companion",
                        json!({"who": e.to_bits(), "leader": h.to_bits(), "command": verb}),
                    );
                    redraw = true;
                    Ok(if verb == "wait" {
                        format!("{name}: waiting here")
                    } else {
                        format!("{name}: with you")
                    })
                }
                None => Err("They aren't with you.".into()),
            },
            "pay" => match at(arg) {
                Some((e, name)) => party::pay(world, h, e, 1).map(|c| {
                    redraw = true;
                    format!("Paid {name} {c} chits")
                }),
                None => Err("They aren't with you.".into()),
            },
            "part" => match at(arg) {
                Some((e, _)) => party::part(world, h, e, "dismissed").map(|_| {
                    world.resource_mut::<PartyScreen>().sel = 0;
                    redraw = true;
                    String::new()
                }),
                None => Err("They aren't with you.".into()),
            },
            "give" | "take" => {
                let sel = world
                    .resource::<PartyScreen>()
                    .sel
                    .min(ms.len().saturating_sub(1));
                match ms.get(sel) {
                    Some((e, _)) => {
                        let api = if verb == "give" {
                            "rpg.give_to"
                        } else {
                            "rpg.take_from"
                        };
                        let r = engine::core::registry::call_api(
                            world,
                            api,
                            json!({"who": e.to_bits(), "item": arg, "count": 1}),
                        );
                        redraw = true;
                        r.map(|_| String::new())
                    }
                    None => Err("Nobody travels with you.".into()),
                }
            }
            _ => continue,
        };
        match out {
            Ok(t) if !t.is_empty() => say(world, true, &t),
            Ok(_) => {}
            Err(e) => say(world, false, &e),
        }
    }
    if redraw && screens::find_screen(world, PARTY_SCREEN).is_some() {
        open_screen(world);
    }
}

// ------------------------------------------------------------------------------- the screen

fn tier_color(tier: &str) -> Color {
    match tier {
        "Wary" => Color::hex(0xd8553f),
        "Neutral" => Colors::text_dim(),
        "Friendly" => Color::hex(0xa6d27f),
        "Loyal" => Color::hex(0x86d8b4),
        _ => Color::hex(0xf2d27a),
    }
}

fn style_icon(style: &str) -> &'static str {
    match style {
        "tank" => "shield",
        "healer" => "potion_health",
        "thief" => "dagger",
        "mage" => "staff",
        "archer" => "bow",
        _ => "sword",
    }
}

fn words(list: &Value) -> Vec<String> {
    list.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|d| party::deed_words(d).to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn member_card(world: &mut World, i: usize, m: &Value, chosen: bool, role: &str) -> El {
    let name = m["name"].as_str().unwrap_or("");
    let style = m["style"].as_str().unwrap_or("");
    let tier = m["tier"].as_str().unwrap_or("Neutral");
    let approval = m["approval"].as_i64().unwrap_or(0) as f32;
    let wage = m["wage"].as_u64().unwrap_or(0);
    let follower = m["kind"] == "follower" && wage > 0;
    let color = tier_color(tier);
    let e = m["id"].as_u64().and_then(Entity::try_from_bits);
    let waiting = e
        .and_then(|e| world.get::<Companion>(e))
        .is_some_and(|c| matches!(c.command, CompanionCommand::Wait { .. }));
    let title = if chosen {
        Colors::accent_light()
    } else {
        Colors::text()
    };
    let mut card = meridian::plate()
        .class("col")
        .on_click(format!("party.sel:{i}"))
        .with_style(|s| s.width(450.0).padding([20.0, 22.0]).gap(4.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(14.0).align_items(Align::Center))
                .child(meridian::badge(style_icon(style), 46.0))
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.gap(2.0).grow(1.0))
                        .child(display(name, 26.0, title))
                        .child(small(
                            format!(
                                "{}{}{}",
                                role,
                                if role.is_empty() { "" } else { "  ·  " },
                                if style.is_empty() { "fighter" } else { style }
                            ),
                            14.0,
                            Colors::text_dim(),
                        )),
                )
                .child(small(
                    if waiting { "Waiting" } else { "With you" },
                    14.0,
                    if waiting {
                        Colors::warn()
                    } else {
                        Colors::good()
                    },
                )),
        )
        .child(heading("What they think of you"))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(10.0).align_items(Align::Center))
                .child(
                    El::text(tier)
                        .text_style(|t| t.bold().nowrap())
                        .with_style(move |s| s.font_size(18.0).grow(1.0).color(color))
                        .pick_ignore(),
                )
                .child(line(format!("{approval:+.0}"), 15.0, Colors::text_dim())),
        )
        .child(bar(406.0, approval, color))
        .child(heading(if follower { "Wages" } else { "Why they came" }));
    if follower {
        let days = m["days_paid"].as_f64().unwrap_or(0.0);
        card = card.child(if m["due"].as_bool().unwrap_or(false) {
            line(
                format!("Owed {wage} chits. Unpaid a day, they go home."),
                15.0,
                Colors::bad(),
            )
        } else {
            line(
                format!("{wage} chits a day  ·  paid for {days:.1} more days"),
                15.0,
                Colors::text(),
            )
        });
    } else {
        card = card.child(line(
            "Their own reasons. They ask no wage.",
            15.0,
            Colors::text(),
        ));
    }
    let likes = words(&m["likes"]);
    let dislikes = words(&m["dislikes"]);
    card = card.child(heading("Seen to like and mind"));
    if likes.is_empty() && dislikes.is_empty() {
        card = card.child(small(
            "Nothing yet. You'll learn it on the road.",
            14.0,
            Colors::text_dim(),
        ));
    }
    if !likes.is_empty() {
        card = card.child(small(
            format!("Likes {}", likes.join(", ")),
            15.0,
            Color::hex(0xa6d27f),
        ));
    }
    if !dislikes.is_empty() {
        card = card.child(small(
            format!("Minds {}", dislikes.join(", ")),
            15.0,
            Color::hex(0xe5926a),
        ));
    }
    let mut buttons = El::new()
        .class("row")
        .with_style(|s| s.gap(8.0).margin([12.0, 0.0, 0.0, 0.0]));
    buttons = buttons.child(if waiting {
        El::button("Follow me", format!("party.follow:{i}"))
    } else {
        El::button("Wait here", format!("party.wait:{i}"))
    });
    if follower {
        buttons = buttons.child(El::button(
            format!("Pay a day ({wage})"),
            format!("party.pay:{i}"),
        ));
    }
    buttons = buttons.child(
        El::new()
            .class("button ghost")
            .on_click(format!("party.part:{i}"))
            .child(El::text("Part ways").pick_ignore()),
    );
    card.child(buttons)
}

fn pack_rows(
    records: &RpgRecords,
    bag: Option<&Belongings>,
    verb: &str,
    label: &str,
) -> (Vec<El>, usize) {
    let Some(bag) = bag else {
        return (Vec::new(), 0);
    };
    let mut seen: Vec<(String, u32)> = Vec::new();
    for s in bag.stacks.iter().filter(|s| s.worn.is_none()) {
        match seen.iter_mut().find(|x| x.0 == s.item) {
            Some(x) => x.1 += s.count,
            None => seen.push((s.item.clone(), s.count)),
        }
    }
    seen.sort_by_key(|(id, _)| records.items.get(id).map_or(id.clone(), |d| d.name.clone()));
    let more = seen.len().saturating_sub(PACK_ROWS);
    let rows = seen
        .into_iter()
        .take(PACK_ROWS)
        .map(|(id, n)| {
            let def = records.items.get(&id);
            let name = def.map_or(id.clone(), |d| d.name.clone());
            let icon = def.map_or("backpack", crate::mirror::icon_for);
            El::new()
                .class("row")
                .with_style(|s| s.gap(10.0).align_items(Align::Center).height(34.0))
                .child(
                    El::icon(icon)
                        .with_style(|s| s.size(22.0, 22.0))
                        .pick_ignore(),
                )
                .child(
                    El::text(if n > 1 {
                        format!("{name}  ×{n}")
                    } else {
                        name
                    })
                    .text_style(|t| t.nowrap())
                    .with_style(|s| s.font_size(15.0).grow(1.0).color(Colors::text()))
                    .pick_ignore(),
                )
                .child(
                    El::new()
                        .class("button ghost")
                        .on_click(format!("party.{verb}:{id}"))
                        .with_style(|s| s.padding([4.0, 12.0]))
                        .child(El::text(label).pick_ignore()),
                )
        })
        .collect();
    (rows, more)
}

fn pack_plate(title: &str, rows: Vec<El>, more: usize, empty: &str) -> El {
    let mut p = meridian::plate()
        .class("col")
        .with_style(|s| s.width(450.0).padding([18.0, 22.0]).gap(2.0))
        .child(heading(title));
    if rows.is_empty() {
        p = p.child(small(empty, 14.0, Colors::text_dim()));
    }
    for r in rows {
        p = p.child(r);
    }
    if more > 0 {
        p = p.child(small(format!("and {more} more"), 13.0, Colors::text_dim()));
    }
    p
}

fn content(world: &mut World) -> El {
    let Some(h) = hero(world) else {
        return small("No character yet.", 18.0, Colors::text());
    };
    let j = party::party_json(world, h);
    let list = j["members"].as_array().cloned().unwrap_or_default();
    let room = j["room"].as_u64().unwrap_or(1) as usize;
    let sel = world
        .resource::<PartyScreen>()
        .sel
        .min(list.len().saturating_sub(1));
    let records = world.resource::<RpgRecords>().clone();
    let people = crate::people::records(world);
    let roles: Vec<String> = list
        .iter()
        .map(|m| {
            m["id"]
                .as_u64()
                .and_then(Entity::try_from_bits)
                .and_then(|e| world.get::<crate::people::Person>(e))
                .and_then(|p| people.0.get(&p.id))
                .map(|d| d.role.clone())
                .unwrap_or_default()
        })
        .collect();
    let mut cards = El::new()
        .class("row")
        .with_style(|s| s.gap(16.0).align_items(Align::Start));
    for (i, m) in list.iter().enumerate() {
        cards = cards.child(member_card(
            world,
            i,
            m,
            i == sel && list.len() > 1,
            &roles[i],
        ));
    }
    if list.is_empty() {
        cards = cards.child(
            meridian::plate()
                .class("col")
                .with_style(|s| s.width(560.0).padding([22.0, 24.0]).gap(6.0))
                .child(heading("Nobody travels with you"))
                .child(small(
                    "Caravan guards and sellswords will come for a wage; some of the people \
                     you meet will come for their own reasons. Ask them.",
                    15.0,
                    Colors::text_dim(),
                )),
        );
    }
    let mut body = El::new()
        .class("col")
        .with_style(|s| s.gap(14.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(16.0).align_items(Align::Center))
                .child(display("Party", 34.0, Colors::text()))
                .child(small(
                    format!(
                        "{} of {room} {} taken. Presence leads more: two at 7, three at 10.",
                        list.len(),
                        if room == 1 { "place" } else { "places" }
                    ),
                    15.0,
                    Colors::text_dim(),
                )),
        )
        .child(cards);
    if let Some(m) = list.get(sel) {
        let e = m["id"].as_u64().and_then(Entity::try_from_bits);
        let name = m["name"].as_str().unwrap_or("They").to_string();
        let first = name.split_whitespace().next().unwrap_or("They").to_string();
        let (theirs, t_more) = pack_rows(
            &records,
            e.and_then(|e| world.get::<Belongings>(e)),
            "take",
            "Take",
        );
        let (yours, y_more) = pack_rows(&records, world.get::<Belongings>(h), "give", "Give");
        body = body.child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(16.0).align_items(Align::Start))
                .child(pack_plate(
                    &format!("{first} carries"),
                    theirs,
                    t_more,
                    "Nothing but what they wear.",
                ))
                .child(pack_plate("You carry", yours, y_more, "Nothing.")),
        );
    }
    body = body.child(
        El::new()
            .class("row")
            .with_style(|s| s.gap(22.0).margin([10.0, 0.0, 0.0, 0.0]))
            .child(widgets::key_hint("G", "", "Hold: orders"))
            .child(widgets::key_hint("Esc", "B", "Close"))
            .child(widgets::key_hint("R", "", "Reputation")),
    );
    El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.78)))
        .child(body)
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: PARTY_SCREEN.into(),
            modal: true,
            layer: 20,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(c),
    )?;
    sp.root.ok_or_else(|| "the party screen is empty".into())
}

pub fn register(app: &mut App) {
    app.init_resource::<OrdersKey>()
        .init_resource::<PartyScreen>();
    app.world.resource_mut::<ScreenRegistry>().add(
        PARTY_SCREEN,
        "The party: each member's approval and tier, wages owed, the deeds they were seen to \
         like and mind, orders (wait, follow), pay, part ways; the chosen member's pack beside \
         yours to give and take.",
        "{}",
        build_screen,
    );
    app.add_systems(
        Update,
        (
            hand_across,
            keep_up,
            downed,
            keys.after(flow::keys),
            actions,
        )
            .chain(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::PersonDef;

    /// A person from the records (a resident, no fighter) taken on is armed so NPC AI will
    /// have them as a companion ("only an NPC fighter can be a companion" before).
    #[test]
    fn a_hired_person_is_armed_so_npc_ai_takes_them_as_a_companion() {
        use engine::core::time::TimeSource;
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((engine::world::WorldPlugin, engine_npc::NpcPlugin));
        let leader = app
            .world
            .spawn((Name::new("Wren"), Transform::default()))
            .id();
        let vessa = app
            .world
            .spawn((
                Name::new("Vessa Thorn"),
                Transform::from_translation(DVec3::new(3.0, 0.0, 0.0)),
                engine_rpg::Hireable {
                    style: "tank".into(),
                    ..Default::default()
                },
            ))
            .id();
        let ask = json!({"who": vessa.to_bits(), "leader": leader.to_bits(), "command": "follow"});
        assert!(
            engine::core::registry::call_api(&mut app.world, "npc.companion", ask.clone()).is_err()
        );
        arm(&mut app.world, vessa);
        let npc = app.world.get::<engine_npc::agent::Npc>(vessa).unwrap();
        assert!(!npc.active, "asleep until told to follow");
        assert_eq!(npc.home, Some(DVec3::new(3.0, 0.0, 0.0)));
        engine::core::registry::call_api(&mut app.world, "npc.companion", ask).unwrap();
        app.update();
        assert!(app.world.get::<Companion>(vessa).is_some());
    }

    #[test]
    fn the_caravan_guards_will_come_for_a_wage_and_mind_only_known_deeds() {
        let file: Value = serde_json::from_str(crate::people::BASE).unwrap();
        let people: Vec<PersonDef> = file["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| serde_json::from_value(v.clone()).unwrap())
            .collect();
        let hired: Vec<&PersonDef> = people.iter().filter(|p| p.companion.is_some()).collect();
        assert!(hired.len() >= 2, "Vessa and Hob at least");
        let vessa = people.iter().find(|p| p.id == "vessa").unwrap();
        let c = vessa.companion.as_ref().unwrap();
        assert_eq!(c.wage, 12);
        assert_eq!(c.style, "tank");
        for p in hired {
            let c = p.companion.as_ref().unwrap();
            for d in c.likes.iter().chain(&c.dislikes) {
                assert!(
                    party::DEEDS.iter().any(|x| x.0 == d),
                    "{}: '{d}' is no deed the party knows",
                    p.id
                );
            }
            assert!(
                !c.likes.iter().any(|d| c.dislikes.contains(d)),
                "{} likes and minds the same deed",
                p.id
            );
        }
        assert_eq!(style_icon("tank"), "shield");
        assert_eq!(tier_color("Wary"), Color::hex(0xd8553f));
    }
}
