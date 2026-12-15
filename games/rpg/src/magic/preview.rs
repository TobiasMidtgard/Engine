//! `rpg --spells-preview <dir> [--size WxH] [--spells-backdrop <picture>]`: the weave screen
//! ([`super::weave`]) and the Spells page ([`super::page`]) on their own over a picture,
//! drawn in seconds (no world is loaded), for judging their look before a film of the game is
//! rendered. Writes `weave_1_effects.png`, `weave_2_cast.png`, `weave_3_refused.png`,
//! `weave_4_power.png`, `weave_5_learnt.png`, `spells_page.png` and `spells_forget.png`.
//!
//! The weaver is a stand-in: level 9, an Adept of Evocation and an Apprentice of Vitalism who
//! has learnt fire, frost, storm, heal and light, as the film's hero has.

use std::path::{Path, PathBuf};

use engine::core::time::TimeSource;
use engine::prelude::*;
use engine::render::{RenderDisabled, RenderPlugin, capture_now};
use engine_magic::caster::Skill;
use engine_magic::crafter::{self, Crafter};
use engine_magic::player::SpellBar;
use engine_magic::spellbook::{self, Spellbook, SpellsKnown};
use engine_magic::{MagicCaster, Mastery, Subclass};
use engine_ui::data::UiData;
use engine_ui::el::El;
use engine_ui::node::Screen;
use engine_ui::screens;
use engine_ui::style::{Fill, Pick, Position};

use super::{bar, film, page, weave};

/// `--spells-preview <dir>` on the command line.
pub fn asked() -> Option<PathBuf> {
    film::arg("--spells-preview").map(PathBuf::from)
}

fn screen(key: &str, layer: i32) -> Screen {
    Screen {
        key: key.into(),
        modal: false,
        layer,
        closable: false,
        ..Default::default()
    }
}

/// The ground behind the screens: a dusk gradient, or the picture in four quarters (one
/// picture as large as the window would not fit the icon atlas).
fn backdrop(picture: bool, wide: f32) -> El {
    let mut root = El::new().with_style(|s| {
        s.fill_parent()
            .pick(Pick::Ignore)
            .background(Fill::vertical(
                engine_ui::color::Color::hex(0x6f7f96),
                engine_ui::color::Color::hex(0x3b3a2c),
            ))
    });
    if picture {
        let (w, h) = (wide / 2.0, 540.0);
        for i in 0..4 {
            let (x, y) = ((i % 2) as f32 * w, (i / 2) as f32 * h);
            root = root.child(
                El::icon(format!("preview_backdrop_{i}")).with_style(move |s| {
                    s.position(Position::Absolute)
                        .left(x)
                        .top(y)
                        .size(w, h)
                        .pick(Pick::Ignore)
                }),
            );
        }
    }
    root
}

/// What the bar holds, as the game's bar writes it.
fn fill_bar(world: &mut World, h: Entity) {
    let (Some(bar), Some(caster)) = (
        world.get::<SpellBar>(h).cloned(),
        world.get::<MagicCaster>(h).cloned(),
    ) else {
        return;
    };
    let view = spellbook::bar_view(&bar, &caster, world.get_resource::<Spellbook>());
    let icons: Vec<String> = (0..view.len())
        .map(|i| {
            bar.slots
                .get(i)
                .copied()
                .flatten()
                .and_then(|g| caster.grimoire.get(g))
                .map_or(String::new(), |k| bar::picture(world, k))
        })
        .collect();
    let mut d = world.resource_mut::<UiData>();
    d.set("spells.count", view.len() as f64);
    for (i, v) in view.iter().enumerate() {
        d.set(&format!("spells.{i}.icon"), icons[i].clone());
        d.set(&format!("spells.{i}.name"), v.name.clone());
        d.set(&format!("spells.{i}.key"), v.key.clone());
        for k in ["cooldown", "total", "flash", "short", "held"] {
            d.set(&format!("spells.{i}.{k}"), 0.0);
        }
    }
}

/// Runs crafter actions on the stand-in, as the screen's buttons would.
fn weave_steps(world: &mut World, h: Entity, actions: &[&str]) {
    let Some(mut c) = world.remove_resource::<Crafter>() else {
        return;
    };
    let (Some(mut caster), mut bar) = (
        world.get::<MagicCaster>(h).cloned(),
        world.get::<SpellBar>(h).cloned(),
    ) else {
        world.insert_resource(c);
        return;
    };
    for a in actions {
        crafter::apply(&mut c, &mut caster, bar.as_mut(), a);
    }
    world.entity_mut(h).insert(caster);
    if let Some(bar) = bar {
        world.entity_mut(h).insert(bar);
    }
    world.insert_resource(c);
}

/// Draws `el` as a screen over the backdrop and the bar, and writes it.
fn shoot(app: &mut App, dir: &Path, name: &str, el: El) {
    // `--spells-only <part of a name>`: draw only the pictures whose file name has it.
    if film::arg("--spells-only").is_some_and(|only| !name.contains(&only)) {
        return;
    }
    let spawned = screens::spawn_screen(
        &mut app.world,
        screen("preview", 22),
        &El::new().class("screen").child(el),
    );
    let root = match spawned {
        Ok(s) => s.root,
        Err(e) => {
            eprintln!("{name}: {e}");
            return;
        }
    };
    app.update_n(40);
    let path = dir.join(name);
    match capture_now(&mut app.world, &path) {
        Ok(_) => println!("wrote {}", path.display()),
        Err(e) => eprintln!("{name}: {e}"),
    }
    if let Some(root) = root {
        screens::close_screen(&mut app.world, root, true);
    }
    app.update_n(3);
}

pub fn run(dir: PathBuf) {
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("--spells-preview {}: {e}", dir.display());
        return;
    }
    let (w, h) = film::arg("--size")
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
        })
        .unwrap_or((2560, 1440));
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut win = app.world.resource_mut::<Window>();
        win.width = w;
        win.height = h;
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((
        RenderPlugin,
        engine::input::InputPlugin,
        engine_ui::UiPlugin,
    ));
    app.update_n(2);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("no GPU: {}", d.0);
        return;
    }
    engine_ui::kit::use_preset(&mut app.world, engine_ui::kit::Preset::Meridian);
    let picture = film::arg("--spells-backdrop").map(image::open);
    let has_picture = match picture {
        Some(Ok(img)) => {
            let img = img.to_rgba8();
            let (iw, ih) = (img.width() / 2, img.height() / 2);
            let mut lib = app.world.resource_mut::<engine_ui::icons::IconLibrary>();
            for i in 0..4u32 {
                let part = image::imageops::crop_imm(&img, (i % 2) * iw, (i / 2) * ih, iw, ih);
                lib.add_picture(&format!("preview_backdrop_{i}"), part.to_image());
            }
            true
        }
        Some(Err(e)) => {
            eprintln!("backdrop: {e}");
            false
        }
        None => false,
    };
    if let Some(mut icons) = app
        .world
        .get_resource_mut::<engine_ui::icons::IconLibrary>()
    {
        bar::add_pictures(&mut icons);
    }

    // The stand-in weaver, with the common spells their effects and skills open.
    let book = Spellbook::base();
    let mut caster = MagicCaster::new(9.0, Mastery::Novice);
    caster
        .skills
        .insert(Subclass::Evocation, Skill::at(Mastery::Adept));
    caster
        .skills
        .insert(Subclass::Vitalism, Skill::at(Mastery::Apprentice));
    let mut known = SpellsKnown::default();
    known.learn(["fire", "frost", "storm", "heal", "light"]);
    let mut bar_now = spellbook::empty_bar();
    spellbook::take_up(&book, &mut known, &mut caster, Some(&mut bar_now));
    let effects = known.effects.clone();
    let design = crafter::first_design(&caster, Some(&effects));
    let hero = app
        .world
        .spawn((crate::Hero, Name::new("Wren"), caster, bar_now, known))
        .id();
    app.world.insert_resource(book);
    app.world.insert_resource(Crafter {
        open: true,
        weaver: Some(hero),
        design,
        known: Some(effects),
        host: Some(weave::SCREEN.into()),
        most_woven: weave::MOST_WOVEN,
        ..Default::default()
    });
    app.world.init_resource::<page::PageState>();

    let wide = w as f32 * 1080.0 / h as f32;
    if let Err(e) = screens::spawn_screen(
        &mut app.world,
        screen("preview_back", -10),
        &backdrop(has_picture, wide),
    ) {
        eprintln!("backdrop: {e}");
    }
    // (Beside the weave plate, as the game draws it while the stones are open.)
    let hotbar = |beside: bool| {
        El::new()
            .class("screen")
            .with_style(|s| s.pick(Pick::Ignore))
            .child(super::bar::bar_el(beside))
    };
    let bar_screen =
        match screens::spawn_screen(&mut app.world, screen("preview_bar", 5), &hotbar(true)) {
            Ok(s) => s.root,
            Err(e) => {
                eprintln!("bar: {e}");
                None
            }
        };
    fill_bar(&mut app.world, hero);

    // The weave, step by step, as the film weaves it.
    let steps: [(&str, &[&str]); 5] = [
        ("weave_1_effects.png", &["effect:frost"]),
        ("weave_2_cast.png", &["step:cast", "cast:lob"]),
        (
            "weave_3_refused.png",
            &["step:modifiers", "mod:blast", "mod:linger", "mod:seek"],
        ),
        ("weave_4_power.png", &["step:power", "mod:charge"]),
        ("weave_5_learnt.png", &["mod:charge", "learn", "key:6"]),
    ];
    for (name, actions) in steps {
        weave_steps(&mut app.world, hero, actions);
        fill_bar(&mut app.world, hero);
        let el = weave::content(&mut app.world, false);
        shoot(&mut app, &dir, name, el);
    }

    // The Spells page is a menu like any other: no bar under it.
    if let Some(e) = bar_screen {
        screens::close_screen(&mut app.world, e, false);
    }
    // The Spells page: the weaving chosen, then asked about forgetting it.
    let woven = app
        .world
        .get::<MagicCaster>(hero)
        .and_then(|c| c.grimoire.iter().position(|k| k.woven));
    app.world.resource_mut::<page::PageState>().selected = woven.or(Some(0));
    let el = page::content(&mut app.world);
    shoot(&mut app, &dir, "spells_page.png", el);
    app.world.resource_mut::<page::PageState>().forgetting = woven;
    let el = page::content(&mut app.world);
    shoot(&mut app, &dir, "spells_forget.png", el);
}
