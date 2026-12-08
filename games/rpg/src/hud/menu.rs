//! The menu Esc opens, in gilt (Tobias's picture of 12-07, engine_ui's gilt blocks): a column
//! down the left over the scene, a gold glyph and a serif word per row, the row under the
//! pointer or the keys in a dark box with a lit gold edge. Character, Inventory, Skills,
//! Quests, Map, Codex, Save, Settings and Main Menu. It takes engine_ui's `pause` key, so it
//! stops game time the same way and the HUD stays beside it.

use engine::prelude::*;
use engine_ui::el::El;
use engine_ui::gilt::blocks;
use engine_ui::menus::{PauseMenu, PauseState};
use engine_ui::node::{Interaction, Screen};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::Pick;
use serde_json::Value;

/// The screen's key (engine_ui's pause menu's, which it replaces in the RPG).
pub const SCREEN: &str = "pause";

/// The rows: (id, gilt picture, word, action). A rule sets Settings and Main Menu apart.
const ROWS: [(&str, &str, &str, &str); 9] = [
    (
        "menu_character",
        "gilt_character",
        "Character",
        "pause.open:skills",
    ),
    (
        "menu_inventory",
        "gilt_bag",
        "Inventory",
        "pause.open:inventory",
    ),
    ("menu_skills", "gilt_skills", "Skills", "pause.open:skills"),
    (
        "menu_quests",
        "gilt_quest_mark",
        "Quests",
        "pause.open:journal",
    ),
    ("menu_map", "gilt_map", "Map", "pause.open:rpg_map"),
    ("menu_codex", "gilt_codex", "Codex", "pause.open:rpg_book"),
    ("menu_save", "gilt_save", "Save Game", "pause.save"),
    (
        "menu_settings",
        "gilt_settings",
        "Settings",
        "pause.open:settings",
    ),
    ("menu_quit", "gilt_exit", "Main Menu", "pause.quit"),
];
const SETTINGS_ROW: usize = 7;

/// Registers the menu under the `pause` key (after the UI plugin, so it wins).
pub fn register(app: &mut App) {
    app.world.resource_mut::<ScreenRegistry>().add(
        SCREEN,
        "The RPG's menu down the left: Character, Inventory, Skills, Quests, Map, Codex, Save, Settings, Main Menu. Stops game time.",
        "{}",
        build_screen,
    );
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    // Smoke down the left so the words read over a bright scene; the rest of the view and
    // the HUD stay as they are.
    let el = El::new()
        .class("screen")
        .with_style(|s| s.pick(Pick::Ignore))
        .child(blocks::menu_ground(ROWS.len()))
        .child(blocks::menu("menu_rows", &ROWS, SETTINGS_ROW));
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
