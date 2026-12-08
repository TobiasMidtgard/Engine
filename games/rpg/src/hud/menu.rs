//! The menu Esc opens, in gilt (Tobias's picture of 12-07): a column down the left over the
//! scene, an icon and a serif word per row, the row under the pointer or the keys in a gold
//! bracketed box. Character, Inventory, Skills, Quests, Map, Codex, Save, Settings and Main
//! Menu. It takes engine_ui's `pause` key, so it stops game time the same way and the HUD
//! stays beside it.

use engine::prelude::*;
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::gilt;
use engine_ui::menus::{PauseMenu, PauseState};
use engine_ui::node::{Interaction, Screen};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Pick, Position};
use serde_json::Value;

/// The screen's key (engine_ui's pause menu's, which it replaces in the RPG).
pub const SCREEN: &str = "pause";

/// The rows: (id, icon, word, action).
const ROWS: [(&str, &str, &str, &str); 9] = [
    (
        "menu_character",
        "ui_character",
        "Character",
        "pause.open:skills",
    ),
    (
        "menu_inventory",
        "backpack",
        "Inventory",
        "pause.open:inventory",
    ),
    ("menu_skills", "star", "Skills", "pause.open:skills"),
    (
        "menu_quests",
        "marker_quest",
        "Quests",
        "pause.open:journal",
    ),
    ("menu_map", "map_scroll", "Map", "pause.open:rpg_map"),
    ("menu_codex", "ui_codex", "Codex", "pause.open:rpg_book"),
    ("menu_save", "scroll", "Save Game", "pause.save"),
    (
        "menu_settings",
        "ui_settings",
        "Settings",
        "pause.open:settings",
    ),
    ("menu_quit", "ui_exit", "Main Menu", "pause.quit"),
];

/// Registers the menu under the `pause` key (after the UI plugin, so it wins).
pub fn register(app: &mut App) {
    app.world.resource_mut::<ScreenRegistry>().add(
        SCREEN,
        "The RPG's menu down the left: Character, Inventory, Skills, Quests, Map, Codex, Save, Settings, Main Menu. Stops game time.",
        "{}",
        build_screen,
    );
}

fn row(id: &str, icon: &str, word: &str, action: &str, first: bool) -> El {
    El::new()
        .id(id)
        .class("row")
        .on_click(action)
        .selected(first)
        .with_style(|s| {
            s.width(262.0)
                .height(56.0)
                .gap(18.0)
                .padding([0.0, 16.0, 0.0, 26.0])
                .align_items(Align::Center)
        })
        .paint("gilt_row")
        .child(
            El::icon(icon)
                .with_style(|s| s.size(28.0, 28.0).color(gilt::gold_light()))
                .pick_ignore(),
        )
        .child(
            El::text(word)
                .text_style(|t| t.nowrap().shadow())
                .with_style(|s| {
                    s.font_size(23.0)
                        .font_family(engine_ui::text::BOOK_FONT)
                        .color(gilt::ivory())
                })
                .pick_ignore(),
        )
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let rows = ROWS.iter().enumerate().fold(
        El::new().id("menu_rows").class("col").with_style(|s| {
            s.position(Position::Absolute)
                .left(34.0)
                .top(330.0)
                .gap(5.0)
        }),
        |col, (i, (id, icon, word, action))| col.child(row(id, icon, word, action, i == 0)),
    );
    // Smoke down the left so the words read over a bright scene; the rest of the view stays.
    let shade = El::new().with_style(|s| {
        s.position(Position::Absolute)
            .left(0.0)
            .top(0.0)
            .bottom(0.0)
            .width(520.0)
            .background(engine_ui::style::Fill::Linear {
                from: Color::hexa(0x0e0c09b0),
                to: Color::hexa(0x0e0c0900),
                angle_deg: 0.0,
            })
            .pick(Pick::Ignore)
    });
    let el = El::new()
        .class("screen")
        .with_style(|s| s.pick(Pick::Ignore))
        .child(shade)
        .child(rows);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: SCREEN.into(),
            modal: true,
            layer: 50,
            closable: true,
            ..Default::default()
        },
        &el,
    )?;
    let root = sp.root.ok_or("The menu is empty.")?;
    world.entity_mut(root).insert(PauseMenu);
    // Game time stops while it is open (engine_ui gives it back when the screen closes).
    let mut state = world
        .get_resource::<PauseState>()
        .copied()
        .unwrap_or_default();
    if state.resume_scale.is_none()
        && let Some(mut t) = world.get_resource_mut::<Time>()
    {
        state.resume_scale = Some(t.base_scale());
        t.set_base_scale(0.0);
    }
    world.insert_resource(state);
    Ok(root)
}

/// One row lit at a time: the one under the pointer or the keys, else the last one lit
/// (`Update`).
pub fn update(world: &mut World) {
    let Some(root) = screens::find_screen(world, SCREEN) else {
        return;
    };
    let rows: Vec<(Entity, Interaction)> = ROWS
        .iter()
        .filter_map(|(id, ..)| {
            let e = screens::find_in(world, root, id)?;
            Some((e, world.get::<Interaction>(e).copied()?))
        })
        .collect();
    let Some(&(want, _)) = rows
        .iter()
        .find(|(_, i)| i.focused)
        .or_else(|| rows.iter().find(|(_, i)| i.hovered))
    else {
        return;
    };
    for (e, i) in rows {
        let lit = e == want;
        if i.selected != lit
            && let Some(mut i) = world.get_mut::<Interaction>(e)
        {
            i.selected = lit;
        }
    }
}
