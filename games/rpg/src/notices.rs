//! Notice boards: notices pinned where travellers stop (Halfbell's, outside its gate). Each
//! notice is a record (`assets/records/rpg/notices.json`: board, sort, title, text, from, a
//! reward, a quest); the story pins more and takes them down with `game.notice`. Using a
//! board opens it on the screen (`rpg_notices`); the story hears the `use` of the board by
//! its name, as with anything used. Taking a job or a bounty off the board is a `take` of
//! `notice.<id>`, sets the fact `notice_<id>_taken` and starts its quest if it has one and
//! that hasn't started. What was taken, and what the story pinned, are kept in saves.

use std::collections::BTreeSet;

use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use engine::world::records::Records;
use engine_ui::color::Color;
use engine_ui::el::{self, El};
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens;
use engine_ui::style::{Align, Corners, Material, MaterialKind, Pick, Shadow};
use engine_ui::text::{DISPLAY_FONT, HUMANIST_FONT};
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
}

impl Notice {
    pub fn can_take(&self) -> bool {
        matches!(self.sort.as_str(), "job" | "bounty")
    }
}

/// A board in the world, by its id.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct NoticeBoard(pub String);

/// What changed on the boards (saved): notices the story pinned, notices taken down.
#[derive(Resource, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Notices {
    pub pinned: Vec<Notice>,
    pub taken: BTreeSet<String>,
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

/// What hangs on `board` now: its records and what the story pinned, less what was taken.
pub fn on_board(world: &World, board: &str) -> Vec<Notice> {
    let state = world.get_resource::<Notices>().cloned().unwrap_or_default();
    let mut out: Vec<Notice> = records(world)
        .into_iter()
        .filter(|n| !state.pinned.iter().any(|p| p.id == n.id))
        .chain(state.pinned.iter().cloned())
        .filter(|n| n.board == board && !state.taken.contains(&n.id))
        .collect();
    // Jobs and bounties first, then the rest; each as it was put up.
    out.sort_by_key(|n| !n.can_take());
    out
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
    world
        .get_resource_or_insert_with(Notices::default)
        .taken
        .insert(id.to_string());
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
    refresh(world);
    Ok(())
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

/// A pinned sheet: its sort, title, text, who put it up, the reward, and Take for a job.
fn sheet(n: &Notice, i: usize) -> El {
    let (label, label_color) = match n.sort.as_str() {
        "bounty" => ("WANTED", Colors::bad_ink()),
        "job" => ("WORK", Colors::good_ink()),
        "news" => ("NEWS", Colors::ink_dim()),
        _ => ("NOTICE", Colors::ink_dim()),
    };
    // Each sheet hangs a little askew, never the same way twice in a row.
    let tilt = [-2.2_f32, 1.6, -0.8, 2.4, -1.5, 0.9][i % 6];
    let text = n.text.trim_start_matches("STAND-IN. ").to_string();
    let mut card = meridian::parchment()
        .class("col")
        .id(format!("notice_{}", n.id))
        .with_style(move |s| {
            s.width(250.0)
                .padding([16.0, 18.0, 14.0, 18.0])
                .gap(6.0)
                .rotate_deg(tilt)
                .material(Material::new(MaterialKind::Paper).seed(i as f32 * 3.7))
                .shadow(Shadow::new(Color::hexa(0x00000080), 14.0, 4.0))
        })
        // The pin.
        .child(
            El::new()
                .with_style(|s| {
                    s.size(12.0, 12.0)
                        .align_self(Align::Center)
                        .radius(Corners::all(6.0))
                        .background(Color::hex(0x8a2a1c))
                        .border(1.0, Color::hexa(0x00000060))
                        .margin([-8.0, 0.0, 2.0, 0.0])
                })
                .pick_ignore(),
        )
        .child(
            El::text(label)
                .text_style(|t| t.bold().nowrap())
                .with_style(move |s| s.font_size(12.0).color(label_color))
                .pick_ignore(),
        )
        .child(
            El::text(&n.title)
                .text_style(|t| t.bold())
                .with_style(|s| {
                    s.font_size(21.0)
                        .font_family(DISPLAY_FONT)
                        .color(Colors::ink())
                })
                .pick_ignore(),
        )
        .child(
            El::text(text)
                .with_style(|s| {
                    s.font_size(15.0)
                        .font_family(HUMANIST_FONT)
                        .color(Colors::ink())
                })
                .pick_ignore(),
        );
    if n.reward > 0 {
        card = card.child(
            El::text(format!(
                "Reward: {}",
                engine_rpg::items::money_text(u64::from(n.reward))
            ))
            .text_style(|t| t.semibold().nowrap())
            .with_style(|s| s.font_size(15.0).color(Colors::bad_ink()))
            .pick_ignore(),
        );
    }
    card = card.child(
        El::text(format!("— {}", n.from))
            .with_style(|s| s.font_size(13.0).color(Colors::ink_dim()))
            .pick_ignore(),
    );
    if n.can_take() {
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

/// The board on the screen: a wooden board under a little roof, its sheets pinned on it.
pub fn content(world: &World, board: &str) -> El {
    let notices = on_board(world, board);
    let mut sheets = El::new().class("row").with_style(|s| {
        s.wrap(true)
            .gap(22.0)
            .justify(engine_ui::style::Justify::Center)
            .align_items(Align::Start)
            .max_width(1180.0)
    });
    for (i, n) in notices.iter().enumerate() {
        sheets = sheets.child(sheet(n, i));
    }
    if notices.is_empty() {
        sheets = sheets.child(
            El::text("Nothing pinned up but old nail holes.")
                .with_style(|s| s.font_size(17.0).color(Colors::text_dim()))
                .pick_ignore(),
        );
    }
    let wood = El::new()
        .class("col")
        .with_style(|s| {
            s.padding([26.0, 30.0, 30.0, 30.0])
                .gap(18.0)
                .align_items(Align::Center)
                .radius(Corners::all(6.0))
                .background(Color::hex(0x5a3b22))
                .material(Material::new(MaterialKind::Wood).strength(1.2))
                .border(6.0, Color::hex(0x3a2414))
                .shadow(Shadow::new(Color::hexa(0x000000a0), 30.0, 8.0))
        })
        .child(
            El::text(format!("{} notice board", board_title(board)))
                .text_style(|t| t.bold().nowrap().shadow())
                .with_style(|s| {
                    s.font_size(32.0)
                        .font_family(DISPLAY_FONT)
                        .color(Colors::text())
                })
                .pick_ignore(),
        )
        .child(sheets);
    El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.7)))
        .child(wood)
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([16.0, 0.0, 0.0, 0.0]))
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
        .add_systems(Update, (prompt_boards, use_boards));
    app.register_api(
        "game.notice",
        "Pins a notice on a board, or takes one down: {board: halfbell, id, sort: job | bounty | \
         notice | news, title, text, from, reward (chits), quest (started when it is taken)} \
         pins; {id, remove: true} takes it down. {board} alone lists what hangs there.",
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
}
