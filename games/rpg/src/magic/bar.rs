//! The spell bar on the HUD: the spells on keys 1-8 along the bottom, in the HUD's gilt
//! (`engine_ui::gilt::blocks::hotbar`). Each slot shows its spell's picture and key, sweeps
//! while it cools, dims while the pool is too low for it and lights while its key is down; a
//! spell names itself over the bar as it is cast. Shown once the character knows a spell, and
//! put away with the rest of the HUD while a menu is open.
//!
//! This side only says what the bar holds: `spells.N.{icon,key,name,cooldown,total,flash,
//! short,held}` and `spells.count` in the UI's data.

use engine::prelude::*;
use engine_magic::player::{SLOTS, SpellBar};
use engine_magic::spellbook::{self, SlotView, Spellbook};
use engine_magic::{KnownSpell, MagicCaster, SpellDesign};
use engine_ui::data::UiData;
use engine_ui::el::El;
use engine_ui::gilt::blocks;
use engine_ui::icons::IconLibrary;
use engine_ui::node::Screen;
use engine_ui::screens;
use engine_ui::style::{Pick, Position};

use crate::Phase;
use crate::flow::hero;

/// The screen's key.
pub const SCREEN: &str = "rpg_spells";
/// The data the bar reads.
const BIND: &str = "spells";
/// Seconds a cast's glow and name take to fade.
const FLASH_SECS: f64 = 1.4;

/// Every spell's own picture, so two spells of one effect don't share one on the bar or the
/// Spells page. Each is kept as `spell_<name>`; a spell without one (a later record, a mod's)
/// shows its record's icon. Drawn by `icons/make_icons.py`, the first seven by hand.
const PICTURES: [(&str, &str); 63] = [
    ("spell_spark", include_str!("icons/spark.svg")),
    ("spell_rime", include_str!("icons/rime.svg")),
    ("spell_ice_floe", include_str!("icons/ice_floe.svg")),
    ("spell_frozen_road", include_str!("icons/frozen_road.svg")),
    ("spell_frost_step", include_str!("icons/frost_step.svg")),
    ("spell_jolt", include_str!("icons/jolt.svg")),
    ("spell_warmth", include_str!("icons/warmth.svg")),
    ("spell_flame_jet", include_str!("icons/flame_jet.svg")),
    ("spell_frost_wall", include_str!("icons/frost_wall.svg")),
    ("spell_snowfall", include_str!("icons/snowfall.svg")),
    ("spell_call_storm", include_str!("icons/call_storm.svg")),
    (
        "spell_chain_lightning",
        include_str!("icons/chain_lightning.svg"),
    ),
    ("spell_mend", include_str!("icons/mend.svg")),
    ("spell_soothe", include_str!("icons/soothe.svg")),
    ("spell_kitchen_ward", include_str!("icons/kitchen_ward.svg")),
    (
        "spell_healing_circle",
        include_str!("icons/healing_circle.svg"),
    ),
    ("spell_quicken", include_str!("icons/quicken.svg")),
    ("spell_bark_skin", include_str!("icons/bark_skin.svg")),
    ("spell_candle", include_str!("icons/candle.svg")),
    ("spell_firefly", include_str!("icons/firefly.svg")),
    ("spell_daybreak", include_str!("icons/daybreak.svg")),
    ("spell_clear_skies", include_str!("icons/clear_skies.svg")),
    ("spell_veil", include_str!("icons/veil.svg")),
    ("spell_call_mist", include_str!("icons/call_mist.svg")),
    ("spell_lull", include_str!("icons/lull.svg")),
    ("spell_breeze", include_str!("icons/breeze.svg")),
    ("spell_gust", include_str!("icons/gust.svg")),
    ("spell_wind_leap", include_str!("icons/wind_leap.svg")),
    ("spell_updraft", include_str!("icons/updraft.svg")),
    ("spell_wind_wall", include_str!("icons/wind_wall.svg")),
    ("spell_windride", include_str!("icons/windride.svg")),
    ("spell_cyclone", include_str!("icons/cyclone.svg")),
    ("spell_pillar", include_str!("icons/pillar.svg")),
    ("spell_telekinesis", include_str!("icons/telekinesis.svg")),
    ("spell_stone_wall", include_str!("icons/stone_wall.svg")),
    ("spell_blood_dart", include_str!("icons/blood_dart.svg")),
    ("spell_blight", include_str!("icons/blight.svg")),
    ("spell_shadow_bolt", include_str!("icons/shadow_bolt.svg")),
    ("spell_leech", include_str!("icons/leech.svg")),
    ("spell_bone_spear", include_str!("icons/bone_spear.svg")),
    ("spell_raise_dead", include_str!("icons/raise_dead.svg")),
    ("spell_fetter", include_str!("icons/fetter.svg")),
    ("spell_mire", include_str!("icons/mire.svg")),
    ("spell_dread", include_str!("icons/dread.svg")),
    ("spell_goad", include_str!("icons/goad.svg")),
    ("spell_flame_blade", include_str!("icons/flame_blade.svg")),
    ("spell_frost_blade", include_str!("icons/frost_blade.svg")),
    ("spell_storm_blade", include_str!("icons/storm_blade.svg")),
    // The high shelf (round 28).
    ("spell_wall_of_fire", include_str!("icons/wall_of_fire.svg")),
    ("spell_rain_of_fire", include_str!("icons/rain_of_fire.svg")),
    ("spell_blink", include_str!("icons/blink.svg")),
    ("spell_recall", include_str!("icons/recall.svg")),
    ("spell_gate", include_str!("icons/gate.svg")),
    ("spell_fault_line", include_str!("icons/fault_line.svg")),
    ("spell_meteor", include_str!("icons/meteor.svg")),
    ("spell_entangle", include_str!("icons/entangle.svg")),
    ("spell_sanctuary", include_str!("icons/sanctuary.svg")),
    ("spell_bone_prison", include_str!("icons/bone_prison.svg")),
    ("spell_bone_dragon", include_str!("icons/bone_dragon.svg")),
    ("spell_hellgate", include_str!("icons/hellgate.svg")),
    ("spell_mirror_image", include_str!("icons/mirror_image.svg")),
    ("spell_decoy", include_str!("icons/decoy.svg")),
    ("spell_command", include_str!("icons/command.svg")),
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

/// The picture of a weaving of the player's own: by what is woven into it.
pub fn woven_picture(design: &SpellDesign) -> &'static str {
    let has = |k: &str| design.all_effects().iter().any(|e| e == k);
    if has("heal") {
        "gilt_spell_heal"
    } else if has("ward") {
        "gilt_spell_ward"
    } else if has("storm") {
        "gilt_spell_storm"
    } else if has("frost") && !has("fire") {
        "gilt_spell_frost"
    } else if has("fire") {
        "gilt_spell_fire"
    } else if has("light") {
        "gilt_spell_light"
    } else if has("stone") || has("lift") || has("push") || has("pull") {
        "gilt_spell_stone"
    } else if design.is_dark() {
        "gilt_spell_shadow"
    } else {
        "spellbook"
    }
}

/// The picture a spell shows on the bar and on the Spells page: its own where it has one, a
/// weaving's by what is woven into it, else its record's.
pub fn picture(world: &World, known: &KnownSpell) -> String {
    let own = picture_name(&known.design.name);
    if world
        .get_resource::<IconLibrary>()
        .is_some_and(|i| i.contains(&own))
    {
        return own;
    }
    if known.woven {
        return woven_picture(&known.design).to_string();
    }
    world
        .get_resource::<Spellbook>()
        .and_then(|b| b.named(&known.design.name))
        .map_or_else(
            || engine_magic::player::icon_of(&known.design).to_string(),
            |r| r.icon().to_string(),
        )
}

/// What the bar was last told, to tell a cast from a frame of cooling.
#[derive(Resource, Debug, Clone, Default)]
pub struct BarShown {
    /// Each slot's cooldown last frame (one that rose: that spell was just cast).
    cooldowns: Vec<f32>,
    /// When each slot was last cast (world seconds).
    cast_at: Vec<Option<f64>>,
    /// The bar is drawn beside the weave plate (in the screen right of it), not mid-screen.
    beside: bool,
}

/// How bright a slot's glow is: full while its key is down, fading after a cast.
fn flash(held: bool, cast_at: Option<f64>, now: f64) -> f64 {
    if held {
        return 1.0;
    }
    cast_at.map_or(0.0, |t| (1.0 - (now - t) / FLASH_SECS).clamp(0.0, 1.0))
}

/// The bar: in the middle of the screen's foot, or (`beside`) in the middle of what the weave
/// plate leaves of it.
pub(super) fn bar_el(beside: bool) -> El {
    let left = if beside {
        super::weave::PLATE_RIGHT
    } else {
        0.0
    };
    El::new()
        .with_style(move |s| {
            s.position(Position::Absolute)
                .left(left)
                .right(0.0)
                .top(0.0)
                .bottom(0.0)
                .pick(Pick::Ignore)
        })
        .child(blocks::hotbar("rpg_spellbar", BIND, SLOTS))
}

fn build(world: &mut World, beside: bool) -> Result<Entity, String> {
    let root = El::new()
        .with_style(|s| s.fill_parent().pick(Pick::Ignore))
        .child(bar_el(beside));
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
    // Nothing to show (a character who knows no magic sees none of this), or a menu is up
    // (the weave screen aside: a weaving lands on its key in view).
    let beside = super::weave::alone(world);
    let menu = crate::flow::menu_open(world) && !beside;
    // The weave plate came or went: the bar moves out from behind it, or back.
    let found = if found.is_some() && world.resource::<BarShown>().beside != beside {
        if let Some(e) = found {
            screens::close_screen(world, e, false);
        }
        None
    } else {
        found
    };
    world.resource_mut::<BarShown>().beside = beside;
    if known == 0 || menu {
        if let Some(e) = found {
            screens::close_screen(world, e, false);
        }
        if known == 0 {
            *world.resource_mut::<BarShown>() = BarShown::default();
        }
        return;
    }
    if found.is_none()
        && let Err(e) = build(world, beside)
    {
        tracing::warn!("spell bar: {e}");
        return;
    }
    // A weaving of the player's own shows what is woven into it.
    if let Some(h) = hero(world)
        && let (Some(bar), Some(caster)) = (world.get::<SpellBar>(h), world.get::<MagicCaster>(h))
    {
        for (i, v) in view.iter_mut().enumerate() {
            let known = bar
                .slots
                .get(i)
                .copied()
                .flatten()
                .and_then(|g| caster.grimoire.get(g));
            if let Some(k) = known.filter(|k| k.woven) {
                v.icon = woven_picture(&k.design).to_string();
            }
        }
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

/// Adds the spells' own pictures to the icons.
pub fn add_pictures(icons: &mut IconLibrary) {
    for (name, svg) in PICTURES {
        if let Err(e) = icons.add(name, svg) {
            tracing::warn!("spell picture {name}: {e}");
        }
    }
}

pub fn register(app: &mut App) {
    if let Some(mut icons) = app.world.get_resource_mut::<IconLibrary>() {
        add_pictures(&mut icons);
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
        // Every spell of the book has one.
        let book = Spellbook::base();
        assert!(book.spells.len() >= 30);
        for spell in &book.spells {
            let name = &spell.design.name;
            assert!(icons.contains(&picture_name(name)), "{name}");
        }
        assert!(
            !icons.contains(&picture_name("Steam bolt")),
            "a weaving has none"
        );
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
