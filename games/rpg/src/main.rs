//! The RPG. `cargo run -p rpg --release` opens the title; New Game makes a character (one of
//! thirteen origins, two free attribute points, a keepsake and a face) and puts them in the
//! world. The rules are `engine_rpg`'s; this crate is the game around them: the screens, the
//! world, the saves.
//!
//! The world is a farm yard (`stage`) until the showcase's Valley can be loaded as a library;
//! then the yard goes and the Valley takes its place.
//!
//! Keys in play: I inventory, K character sheet, J journal, Esc pause, F5 quicksave, F9
//! quickload, E take, search, open. Saves are the engine's save games, in the platform's save
//! folder (`--saves <dir>` puts them elsewhere).
//!
//! Command line:
//! - `--tour <dir>`: headless shots of every screen at 2560x1440 (`--size WxH` overrides).
//! - `--origin <id>`: skip the title and start as that origin (`valley_hand`, `lamplighter`, ...).
//! - `--load <slot>`: skip the title and load a save (`quicksave`, `autosave`, `save_1`, ...).

mod flow;
mod hud;
mod mirror;
mod saves;
mod screens;
mod stage;
mod tour;

use std::path::PathBuf;

use engine::prelude::*;

/// Tobias plays at 2560x1440: shots and the exe default to it (`--size WxH` overrides).
pub const SIZE: (u32, u32) = (2560, 1440);

/// Where the game is.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    /// The title screen over the yard.
    #[default]
    Title,
    /// Making a character: the creation screen, the person in front of the camera.
    Create,
    /// Playing.
    Play,
}

/// The player's body (the movement module's pilot, with the rules' components).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Hero;

/// What the command line asked for.
#[derive(Resource, Debug, Clone, Default)]
pub struct GameArgs {
    pub tour: Option<PathBuf>,
    pub origin: Option<String>,
    pub load: Option<String>,
    /// Where saves go (None: the platform's save folder).
    pub saves: Option<PathBuf>,
}

impl GameArgs {
    fn from_env() -> Self {
        let args: Vec<String> = std::env::args().collect();
        let value = |flag: &str| {
            args.iter()
                .position(|a| a == flag)
                .and_then(|i| args.get(i + 1))
                .cloned()
        };
        Self {
            tour: value("--tour").map(PathBuf::from),
            origin: value("--origin"),
            load: value("--load"),
            saves: value("--saves").map(PathBuf::from),
        }
    }
}

fn main() {
    let mut app = App::new();
    engine::core::log::init("info,wgpu=warn,naga=warn");
    let args = GameArgs::from_env();
    {
        let mut config = app.world.resource_mut::<EngineConfig>();
        config.app_name = "RPG".into();
        config.width = SIZE.0;
        config.height = SIZE.1;
        if args.tour.is_some() {
            config.headless = true;
        }
    }
    engine::apply_cli_args(&mut app);

    app.add_plugins(DefaultPlugins).add_plugins((
        engine_physics::PhysicsPlugin,
        engine_weather::WeatherPlugin,
        engine_foliage::FoliagePlugin,
        engine_anim::AnimationPlugin,
        engine_ui::UiPlugin,
        engine_movement::MovementPlugin,
        engine_softbody::SoftBodyPlugin,
        engine_character::CharacterPlugin,
        engine_combat::CombatPlugin,
        engine_rpg::RpgPlugin::default(),
    ));
    // The game keeps time: the sun follows the clock, waits and sleep jump it. A new game
    // starts at half past eight in the morning.
    app.insert_resource(engine::world::GameClock::at(0, 8.5));
    app.insert_resource(args.clone())
        .init_resource::<Phase>()
        .init_resource::<flow::MenuPause>()
        .init_resource::<mirror::InvMirror>()
        .init_resource::<saves::Playtime>();
    // The look: parchment, brass and a display serif.
    engine_ui::kit::brass::install(&mut app.world.resource_mut::<engine_ui::Theme>());
    screens::register(&mut app);
    saves::register(&mut app);
    app.add_systems(Startup, (stage::build, flow::start).chain())
        .add_systems(
            Update,
            (
                flow::actions,
                flow::keys,
                mirror::item_looks,
                mirror::weapon_look,
                mirror::sync_inventory,
                mirror::hud_data,
                hud::update,
                mirror::events,
                saves::answers,
                saves::tick,
            )
                .chain(),
        )
        .add_systems(Update, (flow::title_camera, flow::create_camera))
        .add_systems(Last, flow::menu_pause);
    if let Some(dir) = args.tour.clone() {
        tour::install(&mut app, dir);
    }
    app.run();
}
