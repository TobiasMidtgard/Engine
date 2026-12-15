//! The spell bar on the HUD: the spells on keys 1-8 along the bottom, in the HUD's gilt
//! (`engine_ui::gilt::blocks::hotbar`). Each slot shows its spell's picture and key, sweeps
//! while it cools, dims while the pool is too low for it and lights while its key is down; a
//! spell names itself over the bar as it is cast. Shown once the character knows a spell, and
//! put away with the rest of the HUD while a menu is open.
//!
//! This side only says what the bar holds: `spells.N.{icon,key,name,cooldown,total,flash,
//! short,held}` and `spells.count` in the UI's data.

use engine::prelude::*;
use engine_magic::MagicCaster;
use engine_magic::player::{SLOTS, SpellBar};
use engine_magic::spellbook::{self, SlotView, Spellbook};
use engine_ui::data::UiData;
use engine_ui::el::El;
use engine_ui::gilt::blocks;
use engine_ui::icons::IconLibrary;
use engine_ui::node::Screen;
use engine_ui::screens;
use engine_ui::style::Pick;

use crate::Phase;
use crate::flow::hero;

/// The screen's key.
pub const SCREEN: &str = "rpg_spells";
/// The data the bar reads.
const BIND: &str = "spells";
/// Seconds a cast's glow and name take to fade.
const FLASH_SECS: f64 = 1.4;

/// Spells with a picture of their own, so two spells of one effect don't share one on the bar.
/// Each is kept as `spell_<name>`; a spell without one shows its record's icon.
const PICTURES: [(&str, &str); 7] = [
    ("spell_flame_jet", include_str!("icons/flame_jet.svg")),
    ("spell_frost_wall", include_str!("icons/frost_wall.svg")),
    ("spell_soothe", include_str!("icons/soothe.svg")),
    ("spell_breeze", include_str!("icons/breeze.svg")),
    ("spell_warmth", include_str!("icons/warmth.svg")),
    ("spell_firefly", include_str!("icons/firefly.svg")),
    ("spell_daybreak", include_str!("icons/daybreak.svg")),
];

/// The picture name a spell would have: "Flame jet" is `spell_flame_jet`.
fn picture_name(spell: &str) -> String {
    let mut out = String::from("spell_");
    out.extend(spell.chars().map(|c| {
        if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            '_'
        }
    }));
    out
}

/// What the bar was last told, to tell a cast from a frame of cooling.
#[derive(Resource, Debug, Clone, Default)]
pub struct BarShown {
    /// Each slot's cooldown last frame (one that rose: that spell was just cast).
    cooldowns: Vec<f32>,
    /// When each slot was last cast (world seconds).
    cast_at: Vec<Option<f64>>,
}

/// How bright a slot's glow is: full while its key is down, fading after a cast.
fn flash(held: bool, cast_at: Option<f64>, now: f64) -> f64 {
    if held {
        return 1.0;
    }
    cast_at.map_or(0.0, |t| (1.0 - (now - t) / FLASH_SECS).clamp(0.0, 1.0))
}

fn build(world: &mut World) -> Result<Entity, String> {
    let root = El::new()
        .with_style(|s| s.fill_parent().pick(Pick::Ignore))
        .child(blocks::hotbar("rpg_spellbar", BIND, SLOTS));
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: SCREEN.into(),
            modal: false,
            layer: 5,
            closable: false,
            ..Default::default()
        },
        &root,
    )?;
    sp.root.ok_or_else(|| "the spell bar is empty".into())
}

/// Tells the bar what the hero's spells are doing (`Update`).
pub fn update(world: &mut World) {
    let playing = *world.resource::<Phase>() == Phase::Play;
    let mut view: Vec<SlotView> = hero(world)
        .filter(|_| playing)
        .and_then(|h| {
            let bar = world.get::<SpellBar>(h)?;
            let caster = world.get::<MagicCaster>(h)?;
            Some(spellbook::bar_view(
                bar,
                caster,
                world.get_resource::<Spellbook>(),
            ))
        })
        .unwrap_or_default();
    let known = view.iter().filter(|v| !v.name.is_empty()).count();
    let found = screens::find_screen(world, SCREEN);
    // Nothing to show (a character who knows no magic sees none of this), or a menu is up.
    if known == 0 || crate::flow::menu_open(world) {
        if let Some(e) = found {
            screens::close_screen(world, e, false);
        }
        if known == 0 {
            *world.resource_mut::<BarShown>() = BarShown::default();
        }
        return;
    }
    if found.is_none()
        && let Err(e) = build(world)
    {
        tracing::warn!("spell bar: {e}");
        return;
    }
    // A spell with a picture of its own shows that.
    if let Some(icons) = world.get_resource::<IconLibrary>() {
        for v in view.iter_mut().filter(|v| !v.name.is_empty()) {
            let own = picture_name(&v.name);
            if icons.contains(&own) {
                v.icon = own;
            }
        }
    }

    let now = world.resource::<Time>().elapsed_secs_f64();
    let mut shown = world.resource::<BarShown>().clone();
    shown.cooldowns.resize(SLOTS, 0.0);
    shown.cast_at.resize(SLOTS, None);
    for (i, v) in view.iter().enumerate() {
        if v.cooldown > shown.cooldowns[i] + 0.05 {
            shown.cast_at[i] = Some(now);
        }
        shown.cooldowns[i] = v.cooldown;
    }

    {
        let mut d = world.resource_mut::<UiData>();
        let set_num = |d: &mut UiData, path: String, x: f64| {
            if d.get_f64(&path) != Some(x) {
                d.set(&path, x);
            }
        };
        // Every slot is drawn, the empty ones as empty squares with their keys.
        set_num(&mut d, format!("{BIND}.count"), SLOTS as f64);
        for (i, v) in view.iter().enumerate() {
            let tenth = |x: f32| (f64::from(x) * 10.0).round() / 10.0;
            let glow = (flash(v.held, shown.cast_at[i], now) * 20.0).round() / 20.0;
            for (k, x) in [
                ("cooldown", tenth(v.cooldown)),
                ("total", tenth(v.total)),
                ("flash", glow),
                ("short", f64::from(u8::from(v.short))),
                ("held", f64::from(u8::from(v.held))),
            ] {
                set_num(&mut d, format!("{BIND}.{i}.{k}"), x);
            }
            for (k, text) in [("name", &v.name), ("icon", &v.icon), ("key", &v.key)] {
                let path = format!("{BIND}.{i}.{k}");
                if d.get_str(&path) != Some(text.as_str()) {
                    d.set(&path, text.clone());
                }
            }
        }
    }
    *world.resource_mut::<BarShown>() = shown;
}

pub fn register(app: &mut App) {
    if let Some(mut icons) = app.world.get_resource_mut::<IconLibrary>() {
        for (name, svg) in PICTURES {
            if let Err(e) = icons.add(name, svg) {
                tracing::warn!("spell picture {name}: {e}");
            }
        }
    }
    app.init_resource::<BarShown>()
        .add_systems(Update, update.after(crate::hud::update));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spell_picture_parses_and_is_named_after_a_spell() {
        let mut icons = IconLibrary::default();
        for (name, svg) in PICTURES {
            icons.add(name, svg).unwrap();
        }
        assert_eq!(picture_name("Flame jet"), "spell_flame_jet");
        for spell in [
            "Flame jet",
            "Frost wall",
            "Soothe",
            "Breeze",
            "Warmth",
            "Firefly",
            "Daybreak",
        ] {
            assert!(icons.contains(&picture_name(spell)), "{spell}");
        }
        assert!(!icons.contains(&picture_name("Spark")));
    }

    #[test]
    fn a_slot_glows_while_held_and_fades_after_a_cast() {
        assert_eq!(flash(true, None, 10.0), 1.0);
        assert_eq!(flash(false, None, 10.0), 0.0);
        assert_eq!(flash(false, Some(10.0), 10.0), 1.0);
        let half = flash(false, Some(10.0), 10.0 + FLASH_SECS * 0.5);
        assert!((half - 0.5).abs() < 1e-6);
        assert_eq!(flash(false, Some(10.0), 10.0 + FLASH_SECS * 2.0), 0.0);
    }
}
