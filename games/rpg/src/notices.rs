//! Notice boards: notices pinned where travellers stop (Halfbell's, outside its gate). Each
//! notice is a record (`assets/records/rpg/notices.json`: board, sort, title, text, from, a
//! reward, a quest); the story pins more and takes them down with `game.notice`. Using a
//! board opens it on the screen (`rpg_notices`); the story hears the `use` of the board by
//! its name, as with anything used. Taking a job or a bounty off the board is a `take` of
//! `notice.<id>`, sets the fact `notice_<id>_taken` and starts its quest if it has one and
//! that hasn't started. What was taken, and what the story pinned, are kept in saves.
//!
//! A bounty on a dungeon (`dungeon`: its id) is done when that dungeon is cleared, its boss
//! beaten or laid to rest however the dungeon allows; it then hangs on the board again with
//! its reward to collect (the story hears `bounty_done`, then `bounty_paid`, and the Valley
//! hears of it as a deed). Once the dungeon has filled again it is put up afresh. A reward of
//! 0 is set by the dungeon's levels.

use std::collections::{BTreeMap, BTreeSet};

use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use engine::world::records::Records;
use engine_ui::color::Color;
use engine_ui::el::{self, El};
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens;
use engine_ui::style::{Align, Corners, Fill, Material, MaterialKind, Pick, Shadow, Val};
use engine_ui::text::{BOOK_FONT, DISPLAY_FONT, HAND_FONT, TITLE_FONT};
use engine_ui::widgets;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const BASE: &str = include_str!("../../../assets/records/rpg/notices.json");
/// The screen.
pub const SCREEN: &str = "rpg_notices";

/// A notice on a board.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Notice {
    pub id: String,
    /// The board it hangs on (`halfbell`).
    pub board: String,
    /// `job`, `bounty`, `notice` or `news`: jobs and bounties can be taken. (Not `kind`: in
    /// the records a record's own `kind` names its record kind.)
    pub sort: String,
    pub title: String,
    pub text: String,
    /// Who put it up.
    pub from: String,
    /// Chits offered.
    pub reward: u32,
    /// A quest that starts when it is taken (if it hasn't).
    pub quest: Option<String>,
    /// A bounty on a dungeon: done when it is cleared, paid at the board, put up again when
    /// it fills.
    pub dungeon: Option<String>,
    /// A bounty on people: what the watch pays for each brought in, alive or dead (bound.rs).
    pub heads: Vec<Head>,
}

/// Who a bounty names and what each is worth brought in to the watch.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Head {
    /// A person record's id, or `faction.<id>` for any of a faction (`faction.bandit`).
    pub who: String,
    /// As the sheet names them.
    pub name: String,
    /// Chits, brought in alive (tied) and dead.
    pub alive: u32,
    pub dead: u32,
}

impl Notice {
    pub fn can_take(&self) -> bool {
        matches!(self.sort.as_str(), "job" | "bounty")
    }
}

/// A board in the world, by its id.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct NoticeBoard(pub String);

/// What changed on the boards (saved): notices the story pinned, notices taken down, how the
/// dungeon bounties stand.
#[derive(Resource, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Notices {
    pub pinned: Vec<Notice>,
    pub taken: BTreeSet<String>,
    pub bounties: BTreeMap<String, Bounty>,
}

/// A dungeon bounty taken off a board.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bounty {
    /// The game hour it was taken.
    pub taken_h: f64,
    /// Its dungeon is cleared: the reward waits at the board.
    pub done: bool,
    /// Collected (it comes down until the dungeon fills again).
    pub paid: bool,
    /// The dungeon's fills (`Visit::resets`) when it was last paid: that clearing is spent.
    pub paid_fill: Option<u32>,
}

/// How a notice hangs on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hanging {
    /// To read (and take, if it is work).
    Up,
    /// A dungeon bounty done: its reward to collect, chits.
    Collect(u32),
}

/// The board on the screen now.
#[derive(Resource, Debug, Clone, Default)]
pub struct OpenBoard(pub String);

/// The notice records: from the loaded records, else the file in the game.
pub fn records(world: &World) -> Vec<Notice> {
    let mut out: Vec<Notice> = world
        .get_resource::<Records>()
        .map(|r| {
            r.of_kind("notice")
                .filter_map(|rec| {
                    let mut v = Value::Object(rec.data.clone());
                    v["id"] = json!(rec.id);
                    serde_json::from_value(v)
                        .map_err(|e| tracing::warn!("notice.{}: {e}", rec.id))
                        .ok()
                })
                .collect()
        })
        .unwrap_or_default();
    if out.is_empty() {
        let file: Value = serde_json::from_str(BASE).unwrap_or_default();
        out = file["records"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect();
    }
    out
}

/// Every notice there is: the records and what the story pinned.
pub(crate) fn all_notices(world: &World) -> Vec<Notice> {
    let state = world.get_resource::<Notices>();
    let pinned = state.map(|s| s.pinned.clone()).unwrap_or_default();
    let mut out: Vec<Notice> = records(world)
        .into_iter()
        .filter(|n| !pinned.iter().any(|p| p.id == n.id))
        .collect();
    out.extend(pinned);
    out
}

/// What hangs on `board` now: its records and what the story pinned, less what was taken
/// (but with the dungeon bounties done, to collect).
pub fn on_board(world: &World, board: &str) -> Vec<Notice> {
    hanging(world, board).into_iter().map(|(n, _)| n).collect()
}

/// What hangs on `board` now, and how.
pub fn hanging(world: &World, board: &str) -> Vec<(Notice, Hanging)> {
    let state = world.get_resource::<Notices>().cloned().unwrap_or_default();
    let mut out: Vec<(Notice, Hanging)> = all_notices(world)
        .into_iter()
        .filter(|n| n.board == board)
        .filter_map(|n| {
            if !state.taken.contains(&n.id) {
                return Some((n, Hanging::Up));
            }
            let b = state.bounties.get(&n.id)?;
            (b.done && !b.paid).then(|| {
                let r = reward(world, &n);
                (n, Hanging::Collect(r))
            })
        })
        .collect();
    // Rewards to collect first, then wanted posters ([`crate::wanted`]), then jobs and
    // bounties, then the rest; each as it was put up.
    out.sort_by_key(|(n, h)| match h {
        Hanging::Collect(_) => 0,
        Hanging::Up if n.sort == "wanted" => 1,
        Hanging::Up if n.can_take() => 2,
        Hanging::Up => 3,
    });
    out
}

/// A notice's reward, chits: its own, else (a dungeon bounty's 0) set by the dungeon's levels.
pub fn reward(world: &World, n: &Notice) -> u32 {
    if n.reward > 0 {
        return n.reward;
    }
    let Some(id) = &n.dungeon else {
        return 0;
    };
    let levels = world
        .get_resource::<engine_rpg::RpgRecords>()
        .and_then(|r| {
            let d = r.dungeons.get(id)?;
            d.levels.or_else(|| r.zones.get(&d.zone).map(|z| z.levels))
        })
        .unwrap_or([1, 1]);
    let mid = (levels[0] + levels[1].max(levels[0])) as f32 * 0.5;
    // Two marks and a bit a level, to the nearest five chits.
    ((20.0 + 12.0 * mid) / 5.0).round() as u32 * 5
}

/// The hero's visit to `dungeon`.
fn visit_of(world: &mut World, dungeon: &str) -> engine_rpg::dungeons::Visit {
    crate::flow::hero(world)
        .map(|h| engine_rpg::dungeons::visit(world, h, dungeon))
        .unwrap_or_default()
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn toast(world: &mut World, icon: &str, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        engine_ui::toast::notify(
            world,
            engine_ui::toast::ToastKind::Info,
            icon,
            title,
            text,
            2.8,
        );
    }
}

/// Takes a notice off its board: the story hears it, its quest starts.
pub fn take(world: &mut World, id: &str) -> Result<(), String> {
    let board = world
        .get_resource::<OpenBoard>()
        .map(|b| b.0.clone())
        .unwrap_or_default();
    let notice = on_board(world, &board)
        .into_iter()
        .chain(records(world))
        .find(|n| n.id == id)
        .ok_or_else(|| format!("no notice '{id}'"))?;
    if !notice.can_take() {
        return Err(format!("{} stays on the board", notice.title));
    }
    let now = hours(world);
    {
        let mut st = world.get_resource_or_insert_with(Notices::default);
        st.taken.insert(id.to_string());
        if notice.dungeon.is_some() {
            let b = st.bounties.entry(id.to_string()).or_default();
            b.taken_h = now;
            b.done = false;
            b.paid = false;
        }
    }
    let hero = crate::flow::hero(world);
    world.write_message(engine::world::StoryEvent {
        kind: "take".into(),
        actor: hero,
        item: format!("notice.{id}"),
        amount: 1.0,
        ..Default::default()
    });
    let has = |w: &World, api: &str| {
        w.get_resource::<engine::core::registry::ApiRegistry>()
            .is_some_and(|r| r.get(api).is_some())
    };
    if has(world, "story.facts") {
        let _ = engine::core::registry::call_api(
            world,
            "story.facts",
            json!({"set": {format!("notice_{id}_taken"): true}}),
        );
    }
    if let Some(q) = &notice.quest
        && has(world, "story.quests")
    {
        let all = engine::core::registry::call_api(world, "story.quests", json!({}))?;
        let state = all
            .as_array()
            .and_then(|l| l.iter().find(|x| x["id"] == q.as_str()))
            .and_then(|x| x["state"].as_str().map(str::to_string));
        if state.as_deref() == Some("inactive") {
            engine::core::registry::call_api(world, "story.quests", json!({"start": q}))?;
        }
    }
    if world.contains_resource::<screens::ScreenRegistry>() {
        engine_ui::toast::notify(
            world,
            engine_ui::toast::ToastKind::Info,
            "scroll",
            "Taken from the board",
            &notice.title,
            2.4,
        );
    }
    // A dungeon already cleared (and not paid for): done as soon as it is taken.
    bounties(world);
    refresh(world);
    Ok(())
}

/// Collects a dungeon bounty's reward at the board: chits, a deed the Valley hears of, and
/// the story's `bounty_paid`.
pub fn collect(world: &mut World, id: &str) -> Result<u32, String> {
    let notice = all_notices(world)
        .into_iter()
        .find(|n| n.id == id)
        .ok_or_else(|| format!("no notice '{id}'"))?;
    let dungeon = notice
        .dungeon
        .clone()
        .ok_or_else(|| format!("{} pays nothing at the board", notice.title))?;
    let ready = world
        .get_resource::<Notices>()
        .and_then(|s| s.bounties.get(id))
        .is_some_and(|b| b.done && !b.paid);
    if !ready {
        return Err(format!("{}: nothing to collect yet", notice.title));
    }
    let amount = reward(world, &notice);
    let fill = visit_of(world, &dungeon).resets;
    if let Some(b) = world
        .get_resource_mut::<Notices>()
        .and_then(|s| s.into_inner().bounties.get_mut(id))
    {
        b.paid = true;
        b.paid_fill = Some(fill);
    }
    let hero = crate::flow::hero(world);
    let has = |w: &World, api: &str| {
        w.get_resource::<engine::core::registry::ApiRegistry>()
            .is_some_and(|r| r.get(api).is_some())
    };
    if amount > 0 && has(world, "rpg.give") {
        engine::core::registry::call_api(
            world,
            "rpg.give",
            json!({"item": "chit", "count": amount}),
        )?;
    }
    if has(world, "rpg.deed") {
        let _ = engine::core::registry::call_api(
            world,
            "rpg.deed",
            json!({"kind": "help", "text": format!("Ended {}", lower_first(&notice.title)),
                   "known_by": 0}),
        );
    }
    world.write_message(engine::world::StoryEvent {
        kind: "bounty_paid".into(),
        actor: hero,
        item: format!("notice.{id}"),
        place: dungeon,
        amount: f64::from(amount),
        ..Default::default()
    });
    toast(
        world,
        "coin",
        "Bounty paid",
        &format!(
            "{}: {}",
            notice.title,
            engine_rpg::items::money_text(u64::from(amount))
        ),
    );
    refresh(world);
    Ok(amount)
}

fn lower_first(s: &str) -> String {
    let s = s.strip_prefix("Wanted: ").unwrap_or(s);
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_lowercase().chain(c).collect())
        .unwrap_or_default()
}

/// The dungeon bounties kept up to date: done once their dungeon is cleared (a clearing not
/// yet paid for), put up afresh once a paid one's dungeon has filled again or is due to.
pub fn bounties(world: &mut World) {
    let Some(state) = world.get_resource::<Notices>() else {
        return;
    };
    if state.bounties.is_empty() {
        return;
    }
    let state = state.clone();
    let hero = crate::flow::hero(world);
    let notices = all_notices(world);
    for (id, b) in &state.bounties {
        let Some(n) = notices.iter().find(|n| &n.id == id) else {
            continue;
        };
        let Some(dungeon) = &n.dungeon else {
            continue;
        };
        let v = visit_of(world, dungeon);
        let taken = state.taken.contains(id);
        if taken && !b.done && !b.paid && !v.cleared.is_empty() && b.paid_fill != Some(v.resets) {
            if let Some(mut s) = world.get_resource_mut::<Notices>()
                && let Some(b) = s.bounties.get_mut(id)
            {
                b.done = true;
            }
            world.write_message(engine::world::StoryEvent {
                kind: "bounty_done".into(),
                actor: hero,
                item: format!("notice.{id}"),
                place: dungeon.clone(),
                amount: 1.0,
                ..Default::default()
            });
            toast(
                world,
                "scroll",
                "Bounty done",
                &format!(
                    "{}: the reward waits at {}'s notice board",
                    n.title,
                    board_title(&n.board)
                ),
            );
            refresh(world);
        }
        let filled = b.paid_fill.is_some_and(|f| v.resets > f)
            || hero.is_some_and(|h| engine_rpg::dungeons::due_reset(world, h, dungeon));
        if b.paid && filled {
            if let Some(mut s) = world.get_resource_mut::<Notices>() {
                s.taken.remove(id);
                if let Some(b) = s.bounties.get_mut(id) {
                    b.done = false;
                    b.paid = false;
                }
            }
            refresh(world);
        }
    }
}

/// `bounties` twice a second.
fn keep_bounties(world: &mut World, mut frames: Local<u32>) {
    *frames += 1;
    if *frames % 30 == 1 {
        bounties(world);
    }
}

/// Opens a board on the screen.
pub fn open(world: &mut World, board: &str) -> Result<Entity, String> {
    world.insert_resource(OpenBoard(board.to_string()));
    if let Some(e) = screens::find_screen(world, SCREEN) {
        screens::close_screen(world, e, false);
    }
    screens::show(world, SCREEN, &json!({"board": board}))
}

/// Writes the open board again (after a notice was taken).
pub fn refresh(world: &mut World) {
    let Some(root) = screens::find_screen(world, SCREEN) else {
        return;
    };
    let board = world
        .get_resource::<OpenBoard>()
        .map(|b| b.0.clone())
        .unwrap_or_default();
    let content = content(world, &board);
    let _ = el::replace_children(world, root, &[content]);
}

/// A board's title: the place it is at.
fn board_title(board: &str) -> String {
    let mut c = board.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

// The paper's inks: iron-gall brown, a faded brown for asides, red for wanted and money,
// green for honest work.
const INK: u32 = 0x2b1d11;
const INK_DIM: u32 = 0x6e5838;
const INK_RED: u32 = 0x8e2716;
const INK_GREEN: u32 = 0x3d5a26;

/// A sheet's head: its sort in small capitals, the title, a printer's rule.
fn sheet_head(label: &str, label_ink: u32, title: &str) -> El {
    El::new()
        .class("col")
        .with_style(|s| s.gap(5.0).align_items(Align::Center))
        .pick_ignore()
        .child(
            El::text(label)
                .text_style(|t| t.bold().nowrap().caps(0.22))
                .with_style(move |s| {
                    s.font_size(12.0)
                        .font_family(TITLE_FONT)
                        .color(Color::hex(label_ink))
                        .align_self(Align::Center)
                })
                .pick_ignore(),
        )
        .child(
            El::text(title)
                .text_style(|t| t.bold().center())
                .with_style(|s| {
                    s.font_size(21.0)
                        .font_family(DISPLAY_FONT)
                        .color(Color::hex(INK))
                        .align_self(Align::Center)
                })
                .pick_ignore(),
        )
        // A printer's rule under the title.
        .child(
            El::new()
                .with_style(|s| {
                    s.height(1.0)
                        .width(Val::Percent(70.0))
                        .align_self(Align::Center)
                        .background(Color::hexa(0x2b1d1166))
                        .margin([2.0, 0.0, 4.0, 0.0])
                })
                .pick_ignore(),
        )
}

/// A printer's rule across the sheet, `w` thick.
fn ink_rule(w: f32, above: f32, below: f32) -> El {
    El::new()
        .with_style(move |s| {
            s.height(w)
                .width(Val::Percent(100.0))
                .background(Color::hexa(0x2b1d11d0))
                .margin([above, 0.0, below, 0.0])
        })
        .pick_ignore()
}

/// The wanted bill's head: WANTED across the top in the printer's heaviest letters between
/// two rules, the likeness in a ruled frame under it, and what for.
fn bill_head(title: &str) -> El {
    let rule = |w: f32, top: f32| ink_rule(w, top, 0.0);
    El::new()
        .class("col")
        .with_style(|s| s.gap(0.0).align_items(Align::Center))
        .pick_ignore()
        .child(rule(2.0, 0.0))
        .child(rule(0.8, 2.0))
        .child(
            El::text("WANTED")
                .text_style(|t| t.bold().nowrap().caps(0.16))
                .with_style(|s| {
                    s.font_size(44.0)
                        .font_family(DISPLAY_FONT)
                        .color(Color::hex(INK))
                        .margin([2.0, 0.0, -2.0, 0.0])
                })
                .pick_ignore(),
        )
        .child(rule(0.8, 0.0))
        .child(rule(2.0, 2.0))
        // The likeness, as the witness told it to the watch's cutter: an inked block in a
        // double rule.
        .child(
            El::new()
                .with_style(|s| {
                    s.padding(3.0)
                        .border(1.6, Color::hexa(0x2b1d11e0))
                        .margin([12.0, 0.0, 8.0, 0.0])
                })
                .pick_ignore()
                .child(
                    El::new()
                        .with_style(|s| {
                            s.padding(2.0)
                                .border(0.8, Color::hexa(0x2b1d11b0))
                                .background(Color::hexa(0xf4ead21c))
                        })
                        .pick_ignore()
                        .child(
                            El::icon("portrait:hood_ink")
                                .icon_tint(Color::WHITE)
                                .with_style(|s| s.size(196.0, 196.0))
                                .pick_ignore(),
                        ),
                ),
        )
        .child(
            El::text(title)
                .text_style(|t| t.bold().nowrap().caps(0.26))
                .with_style(|s| {
                    s.font_size(19.0)
                        .font_family(TITLE_FONT)
                        .color(Color::hex(INK_RED))
                        .margin([0.0, 0.0, 6.0, 0.0])
                })
                .pick_ignore(),
        )
}

/// A pinned sheet: its sort, title, text, who put it up, the reward, and Take for a job (or
/// Collect, for a dungeon bounty done). Cream paper on the dark board, a brass tack at the
/// top; a wanted poster is printed, work and news are written in a hand.
fn sheet(n: &Notice, how: Hanging, reward: u32, i: usize) -> El {
    let (label, label_ink) = match n.sort.as_str() {
        "bounty" | "wanted" => ("WANTED", INK_RED),
        "job" => ("WORK", INK_GREEN),
        "news" => ("NEWS", INK_DIM),
        _ => ("NOTICE", INK_DIM),
    };
    let printed = matches!(n.sort.as_str(), "bounty" | "wanted")
        || n.from.contains("order")
        || n.from.contains("Seal");
    // Each sheet hangs a little askew, never the same way twice in a row.
    let tilt = [-2.2_f32, 1.6, -0.8, 2.4, -1.5, 0.9][i % 6];
    // Paper a shade apart from its neighbours, as sheets put up at different times are.
    let (top, bottom) = [
        (0xece0c2, 0xd8c69e),
        (0xe6d8b4, 0xcfbb8e),
        (0xefe4c8, 0xdccaa4),
        (0xe3d3ac, 0xcab48a),
    ][i % 4];
    let text = n.text.trim_start_matches("STAND-IN. ").to_string();
    // The watch's bill on the one it wants (the player): printed big, with the likeness.
    let bill = n.sort == "wanted";
    let mut card = El::new()
        .class("col")
        .id(format!("notice_{}", n.id))
        .with_style(move |s| {
            s.width(if bill { 300.0 } else { 252.0 })
                .padding([12.0, 18.0, 14.0, 18.0])
                .gap(5.0)
                .rotate_deg(tilt)
                .radius(Corners::all(1.5))
                .background(Fill::vertical(Color::hex(top), Color::hex(bottom)))
                .material(
                    Material::new(MaterialKind::Paper)
                        .seed(i as f32 * 3.7)
                        .strength(1.3),
                )
                .border(1.0, Color::hexa(0x3a26124a))
                .shadow(Shadow::new(Color::hexa(0x000000a8), 16.0, 6.0))
                .color(Color::hex(INK))
                .pick(Pick::Block)
        })
        // The tack.
        .child(
            El::new()
                .with_style(|s| {
                    s.size(14.0, 14.0)
                        .align_self(Align::Center)
                        .radius(Corners::all(7.0))
                        .background(Fill::Radial {
                            inner: Color::hex(0xfff0c4),
                            outer: Color::hex(0x7a5a26),
                        })
                        .border(1.0, Color::hexa(0x1a1008d0))
                        .shadow(Shadow::new(Color::hexa(0x00000090), 4.0, 2.0))
                        .margin([-4.0, 0.0, 2.0, 0.0])
                })
                .pick_ignore(),
        )
        .child(if bill {
            bill_head(&n.title)
        } else {
            sheet_head(label, label_ink, &n.title)
        })
        .child(if printed {
            El::text(text)
                .with_style(|s| {
                    s.font_size(15.0)
                        .font_family(BOOK_FONT)
                        .color(Color::hex(INK))
                })
                .pick_ignore()
        } else {
            El::text(text)
                .with_style(|s| {
                    s.font_size(19.0)
                        .font_family(HAND_FONT)
                        .color(Color::hex(0x2a2238))
                })
                .text_style(|t| t.line_height(1.05))
                .pick_ignore()
        });
    if reward > 0 && bill {
        // The bill's reward, set big between rules as the printer sets the price on a head.
        card = card.child(
            El::new()
                .class("col")
                .with_style(|s| {
                    s.gap(0.0)
                        .align_items(Align::Center)
                        .margin([6.0, 0.0, 2.0, 0.0])
                })
                .pick_ignore()
                .child(ink_rule(1.2, 0.0, 5.0))
                .child(
                    El::text("Reward")
                        .text_style(|t| t.bold().nowrap().caps(0.3))
                        .with_style(|s| {
                            s.font_size(13.0)
                                .font_family(TITLE_FONT)
                                .color(Color::hex(INK))
                        })
                        .pick_ignore(),
                )
                .child(
                    El::text(engine_rpg::items::money_text(u64::from(reward)))
                        .text_style(|t| t.bold().nowrap())
                        .with_style(|s| {
                            s.font_size(28.0)
                                .font_family(DISPLAY_FONT)
                                .color(Color::hex(INK_RED))
                        })
                        .pick_ignore(),
                )
                .child(ink_rule(1.2, 3.0, 0.0)),
        );
    } else if reward > 0 {
        card = card.child(
            El::text(format!(
                "Reward: {}",
                engine_rpg::items::money_text(u64::from(reward))
            ))
            .text_style(|t| t.bold().nowrap())
            .with_style(|s| {
                s.font_size(16.0)
                    .font_family(BOOK_FONT)
                    .color(Color::hex(INK_RED))
                    .margin([4.0, 0.0, 0.0, 0.0])
            })
            .pick_ignore(),
        );
    }
    for h in &n.heads {
        // What each is worth to the watch, alive and dead.
        let line = format!(
            "{}: {} alive, {} dead",
            h.name,
            engine_rpg::items::money_text(u64::from(h.alive)),
            engine_rpg::items::money_text(u64::from(h.dead))
        );
        card = card.child(
            El::text(line)
                .text_style(|t| t.bold())
                .with_style(|s| {
                    s.font_size(14.0)
                        .font_family(BOOK_FONT)
                        .color(Color::hex(INK_RED))
                })
                .pick_ignore(),
        );
    }
    card = card.child(
        El::text(format!("— {}", n.from))
            .text_style(|t| t.italic())
            .with_style(|s| {
                s.font_size(13.0)
                    .font_family(BOOK_FONT)
                    .color(Color::hex(INK_DIM))
            })
            .pick_ignore(),
    );
    if let Hanging::Collect(amount) = how {
        // Done: the reeve's red stamp across it.
        card = card.child(
            El::text("PAID ON SIGHT")
                .text_style(|t| t.bold().nowrap().caps(0.18))
                .with_style(|s| {
                    s.font_size(14.0)
                        .font_family(TITLE_FONT)
                        .color(Color::hexa(0x9a2a18e0))
                        .align_self(Align::Center)
                        .padding([3.0, 10.0])
                        .border(2.0, Color::hexa(0x9a2a18c0))
                        .radius(Corners::all(3.0))
                        .rotate_deg(-7.0)
                        .margin([4.0, 0.0, 2.0, 0.0])
                })
                .pick_ignore(),
        );
        card = card.child(
            El::new()
                .class("m_button_dark")
                .id(format!("collect_{}", n.id))
                .on_click(format!("rpg.notice.collect:{}", n.id))
                .focusable(true)
                .with_style(|s| s.align_self(Align::End).margin([4.0, 0.0, 0.0, 0.0]))
                .child(
                    El::text(format!(
                        "Collect {}",
                        engine_rpg::items::money_text(u64::from(amount))
                    ))
                    .text_style(|t| t.semibold().nowrap())
                    .pick_ignore(),
                ),
        );
    } else if n.can_take() {
        card = card.child(
            El::new()
                .class("m_button_dark")
                .id(format!("take_{}", n.id))
                .on_click(format!("rpg.notice.take:{}", n.id))
                .focusable(true)
                .with_style(|s| s.align_self(Align::End).margin([4.0, 0.0, 0.0, 0.0]))
                .child(
                    El::text("Take it")
                        .text_style(|t| t.semibold().nowrap())
                        .pick_ignore(),
                ),
        );
    }
    card
}

/// About how tall a sheet stands on the board, to share them out between the columns.
fn sheet_height(n: &Notice, how: Hanging) -> f32 {
    let bill = n.sort == "wanted";
    let lines = (n.text.len() as f32 / if bill { 36.0 } else { 30.0 }).ceil();
    let mut h = 130.0 + lines * 21.0 + n.heads.len() as f32 * 38.0;
    if bill {
        h += 330.0;
    }
    if n.reward > 0 {
        h += 24.0;
    }
    if matches!(how, Hanging::Collect(_)) || n.can_take() {
        h += 44.0;
    }
    h + 26.0
}

/// The board on the screen: its name in gilt over a dark oak board in a gilt frame, the
/// sheets pinned on it.
pub fn content(world: &World, board: &str) -> El {
    let notices = hanging(world, board);
    // Pinned in columns, each sheet under the one before it as a busy board fills, up to
    // five across; a crowded board scrolls inside its frame so its name and the way back
    // always show.
    let cols = notices.len().clamp(1, 5);
    let mut columns: Vec<El> = (0..cols)
        .map(|_| {
            El::new()
                .class("col")
                .with_style(|s| s.gap(26.0).align_items(Align::Center))
        })
        .collect();
    // Each sheet goes up in the shortest column so far, by a rough measure of its height.
    let mut tall = vec![0.0_f32; cols];
    for (i, (n, how)) in notices.iter().enumerate() {
        let c = (0..cols)
            .min_by(|a, b| tall[*a].total_cmp(&tall[*b]))
            .unwrap_or(0);
        tall[c] += sheet_height(n, *how);
        let col = &mut columns[c];
        *col = std::mem::take(col).child(sheet(n, *how, reward(world, n), i));
    }
    let mut sheets = El::new().class("row").with_style(|s| {
        s.gap(24.0)
            .justify(engine_ui::style::Justify::Center)
            .align_items(Align::Start)
    });
    if notices.is_empty() {
        sheets = sheets.child(
            El::text("Nothing pinned up but old nail holes.")
                .with_style(|s| s.font_size(17.0).color(Colors::text_dim()))
                .pick_ignore(),
        );
    } else {
        for c in columns {
            sheets = sheets.child(c);
        }
    }
    let sheets = El::new()
        .class("scroll")
        .id("notices_scroll")
        .with_style(|s| {
            s.max_height(Val::Px(800.0))
                .padding([16.0, 18.0, 22.0, 18.0])
        })
        .child(sheets);
    let jobs = notices.iter().filter(|(n, _)| n.can_take()).count();
    let note = match jobs {
        0 => "Nothing to take up today".to_string(),
        1 => "One to take up".to_string(),
        n => format!("{n} to take up"),
    };
    // The oak: dark boards with the grain running across, a gold hairline inside the frame.
    let oak = El::new()
        .class("col")
        .with_style(|s| {
            s.padding([12.0, 12.0, 8.0, 12.0])
                .align_items(Align::Center)
                .radius(Corners::all(2.0))
                .background(Fill::vertical(Color::hex(0x3a2717), Color::hex(0x24170d)))
                .material(Material::new(MaterialKind::Wood).strength(1.4))
                .border(1.0, Color::hexa(0xe8c27a55))
                .shadow(Shadow::new(Color::hexa(0x00000090), 18.0, 4.0))
        })
        .child(sheets);
    let frame = meridian::plate()
        .class("col")
        .with_style(|s| s.padding([14.0, 14.0]))
        .child(oak);
    El::new()
        .with_style(|s| {
            s.fill_parent()
                .column()
                .center()
                .gap(12.0)
                .pick(Pick::Ignore)
        })
        .child(El::new().with_style(|_| widgets::scrim(0.75)))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(16.0).align_items(Align::Center))
                .child(
                    El::text(format!("{} notice board", board_title(board)))
                        .text_style(|t| t.nowrap().shadow())
                        .with_style(|s| {
                            s.font_size(34.0)
                                .font_family(TITLE_FONT)
                                .color(Colors::text())
                        })
                        .pick_ignore(),
                )
                .child(
                    El::text(note)
                        .text_style(|t| t.nowrap().shadow())
                        .with_style(|s| s.font_size(15.0).color(Colors::text_dim()))
                        .pick_ignore(),
                ),
        )
        .child(frame)
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([6.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint("Esc", "", "Step back")),
        )
}

/// `rpg_notices {"board": id}`.
pub fn build_screen(world: &mut World, args: &Value) -> Result<Entity, String> {
    let board = args
        .get("board")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| world.get_resource::<OpenBoard>().map(|b| b.0.clone()))
        .unwrap_or_else(|| "halfbell".into());
    world.insert_resource(OpenBoard(board.clone()));
    let c = content(world, &board);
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
    sp.root.ok_or_else(|| format!("{SCREEN} is empty"))
}

/// Boards get their prompt.
pub fn prompt_boards(
    mut commands: Commands,
    boards: Query<Entity, (With<NoticeBoard>, Without<Interactable>)>,
) {
    for e in &boards {
        commands
            .entity(e)
            .insert(Interactable::new("Read the notices").reach(2.4));
    }
}

/// Using a board opens it.
pub fn use_boards(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    boards: Query<&NoticeBoard>,
) {
    for u in used.read() {
        let Ok(b) = boards.get(u.target) else {
            continue;
        };
        let board = b.0.clone();
        commands.queue(move |world: &mut World| {
            if world.contains_resource::<screens::ScreenRegistry>()
                && let Err(e) = open(world, &board)
            {
                tracing::warn!("notice board {board}: {e}");
            }
        });
    }
}

/// The boards, `game.notice`, and the boards' state in saves.
pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.save_resource::<Notices>()
        .init_resource::<Notices>()
        .init_resource::<OpenBoard>()
        .add_systems(Update, (prompt_boards, use_boards, keep_bounties));
    app.register_api(
        "game.notice",
        "Pins a notice on a board, or takes one down: {board: halfbell, id, sort: job | bounty | \
         notice | news, title, text, from, reward (chits), quest (started when it is taken), \
         dungeon (a bounty done when it is cleared, collected at the board)} pins; {id, remove: \
         true} takes it down. {board} alone lists what hangs there.",
        r#"{"board": "halfbell", "id": "wolf_bounty", "sort": "bounty", "title": "Wolves", "text": "Two chits a pelt.", "from": "The Valley", "reward": 2}"#,
        |world, args: Value| {
            let id = args.get("id").and_then(Value::as_str).map(str::to_string);
            let remove = args.get("remove").and_then(Value::as_bool) == Some(true);
            match (id, remove) {
                (Some(id), true) => {
                    let mut n = world.get_resource_or_insert_with(Notices::default);
                    n.pinned.retain(|p| p.id != id);
                    n.taken.insert(id.clone());
                }
                (Some(id), false) if args.get("title").is_some() => {
                    let mut notice: Notice =
                        serde_json::from_value(args.clone()).map_err(|e| e.to_string())?;
                    notice.id = id.clone();
                    if notice.board.is_empty() {
                        return Err("board: the board to pin it on (halfbell)".into());
                    }
                    let mut n = world.get_resource_or_insert_with(Notices::default);
                    n.pinned.retain(|p| p.id != id);
                    n.taken.remove(&id);
                    n.pinned.push(notice);
                }
                _ => {}
            }
            refresh(world);
            let board = args.get("board").and_then(Value::as_str).unwrap_or("halfbell");
            let list: Vec<Value> = on_board(world, board)
                .iter()
                .map(|n| json!({"id": n.id, "sort": n.sort, "title": n.title}))
                .collect();
            Ok(json!({"board": board, "notices": list}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let mut w = World::new();
        w.init_resource::<Notices>();
        w.insert_resource(OpenBoard("halfbell".into()));
        w.init_resource::<Messages<engine::world::StoryEvent>>();
        w
    }

    #[test]
    fn halfbells_board_has_work_a_bounty_and_news() {
        let w = world();
        let all = on_board(&w, "halfbell");
        assert!(all.len() >= 4, "{all:?}");
        assert!(all.iter().any(|n| n.sort == "bounty" && n.reward > 0));
        assert!(
            all.iter()
                .any(|n| n.quest.as_deref() == Some("the_bell_road"))
        );
        assert!(all[0].can_take(), "jobs and bounties first");
        assert!(on_board(&w, "nowhere").is_empty());
    }

    /// Loaded as the game loads them (the records), every notice is a notice: none named
    /// its own record kind.
    #[test]
    fn every_notice_loads_as_a_notice_record() {
        let mut r = Records::default();
        r.apply(
            "records/rpg/notices.json",
            serde_json::from_str(BASE).unwrap(),
        );
        let file: Value = serde_json::from_str(BASE).unwrap();
        let mut w = world();
        w.insert_resource(r);
        assert_eq!(
            records(&w).len(),
            file["records"].as_array().unwrap().len(),
            "every notice in the file"
        );
    }

    #[test]
    fn a_taken_notice_leaves_the_board_and_the_story_hears() {
        let mut w = world();
        take(&mut w, "mill_gang").unwrap();
        assert!(!on_board(&w, "halfbell").iter().any(|n| n.id == "mill_gang"));
        assert!(take(&mut w, "ford_high").is_err(), "news stays up");
        let ev = w.resource::<Messages<engine::world::StoryEvent>>();
        let heard: Vec<String> = ev.get_cursor().read(ev).map(|e| e.item.clone()).collect();
        assert_eq!(heard, ["notice.mill_gang"]);
        // The story pins one; it hangs there and is kept in what saves.
        w.resource_mut::<Notices>().pinned.push(Notice {
            id: "wolf_pelts".into(),
            board: "halfbell".into(),
            sort: "bounty".into(),
            title: "Wolf pelts".into(),
            ..Default::default()
        });
        assert!(
            on_board(&w, "halfbell")
                .iter()
                .any(|n| n.id == "wolf_pelts")
        );
        let saved = serde_json::to_value(w.resource::<Notices>()).unwrap();
        let back: Notices = serde_json::from_value(saved).unwrap();
        assert_eq!(&back, w.resource::<Notices>());
    }

    #[test]
    fn every_dungeon_bounty_names_a_dungeon() {
        let r = engine_rpg::RpgRecords::base();
        let w = world();
        let named: Vec<Notice> = records(&w)
            .into_iter()
            .filter(|n| n.dungeon.is_some())
            .collect();
        assert!(named.len() >= 3, "{named:?}");
        for n in named {
            let d = n.dungeon.as_deref().unwrap();
            assert!(r.dungeons.contains_key(d), "{}: no dungeon {d}", n.id);
            assert_eq!(n.sort, "bounty", "{}", n.id);
        }
    }

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        register(&mut app);
        app.world.insert_resource(OpenBoard("halfbell".into()));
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
                   "points": ["agility", "endurance"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update_n(2);
        (app, h)
    }

    fn how(w: &World, id: &str) -> Option<Hanging> {
        hanging(w, "halfbell")
            .into_iter()
            .find(|(n, _)| n.id == id)
            .map(|(_, h)| h)
    }

    #[test]
    fn a_dungeon_bounty_is_done_when_its_dungeon_is_cleared_paid_once_and_put_up_again() {
        let (mut app, h) = app();
        let id = "hollowfang_bounty";
        assert_eq!(how(&app.world, id), Some(Hanging::Up));
        let n = all_notices(&app.world)
            .into_iter()
            .find(|n| n.id == id)
            .unwrap();
        let pay = reward(&app.world, &n);
        assert!(pay >= 30 && pay.is_multiple_of(5), "{pay}");
        take(&mut app.world, id).unwrap();
        app.update_n(31);
        assert_eq!(how(&app.world, id), None, "taken: off the board");
        // The den mother killed: done, and back on the board to collect.
        assert!(engine_rpg::dungeons::clear(
            &mut app.world,
            h,
            "hollowfang_den",
            "killed"
        ));
        app.update_n(31);
        assert_eq!(how(&app.world, id), Some(Hanging::Collect(pay)));
        assert_eq!(hanging(&app.world, "halfbell")[0].0.id, id, "first");
        let chits = |w: &World| w.get::<engine_rpg::Belongings>(h).unwrap().chits;
        let before = chits(&app.world);
        assert_eq!(collect(&mut app.world, id), Ok(pay));
        assert_eq!(chits(&app.world), before + u64::from(pay));
        let ev = app.world.resource::<Messages<engine::world::StoryEvent>>();
        assert!(
            ev.get_cursor()
                .read(ev)
                .any(|e| e.kind == "bounty_paid" && e.place == "hollowfang_den")
        );
        assert!(collect(&mut app.world, id).is_err(), "paid once");
        app.update_n(31);
        assert_eq!(how(&app.world, id), None);
        // Filled again: put up afresh; taken again, the old clearing doesn't count.
        let mut d = app
            .world
            .get::<engine_rpg::dungeons::Dungeons>(h)
            .cloned()
            .unwrap();
        let v = d.visits.get_mut("hollowfang_den").unwrap();
        v.resets += 1;
        v.cleared.clear();
        app.world.entity_mut(h).insert(d);
        app.update_n(31);
        assert_eq!(how(&app.world, id), Some(Hanging::Up));
        take(&mut app.world, id).unwrap();
        app.update_n(31);
        assert_eq!(how(&app.world, id), None);
        assert!(!app.world.resource::<Notices>().bounties[id].done);
        // Saved as it stands.
        let saved = serde_json::to_value(app.world.resource::<Notices>()).unwrap();
        let back: Notices = serde_json::from_value(saved).unwrap();
        assert_eq!(&back, app.world.resource::<Notices>());
    }

    #[test]
    fn a_bounty_on_a_dungeon_already_cleared_is_done_when_taken() {
        let (mut app, h) = app();
        assert!(engine_rpg::dungeons::clear(
            &mut app.world,
            h,
            "smugglers_cut",
            "killed"
        ));
        take(&mut app.world, "smugglers_bounty").unwrap();
        assert!(matches!(
            how(&app.world, "smugglers_bounty"),
            Some(Hanging::Collect(_))
        ));
        // A notice that is not a dungeon bounty pays nothing at the board.
        take(&mut app.world, "mill_gang").unwrap();
        assert!(collect(&mut app.world, "mill_gang").is_err());
    }
}
