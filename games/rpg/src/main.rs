//! The RPG. `cargo run -p rpg --release` opens the title; New Game makes a character (one of
//! thirteen origins, two free attribute points, a keepsake and a face) and puts them in the
//! world. The rules are `engine_rpg`'s; this crate is the game around them: the screens, the
//! world, the saves.
//!
//! The world is the showcase's Valley, loaded as a library, with the farm (`stage`) on the
//! flat pad east of the village; `--yard` starts the farm alone on open grass instead (quick,
//! for tests).
//!
//! Keys in play: I inventory, K character sheet, J journal, M map, T wait, Esc pause, F5 quicksave, F9
//! quickload, E take, search, open. Saves are the engine's save games, in the platform's save
//! folder (`--saves <dir>` puts them elsewhere).
//!
//! Command line:
//! - `--tour <dir>`: headless shots of every screen at 2560x1440 (`--size WxH` overrides).
//! - `--shots 05,09`: with `--tour`, shoot only the steps whose names start so (the rest
//!   still run).
//! - `--from 32`: with `--tour`, start at that step: the ones before it are left out, but for
//!   making a character and starting play (less in memory for the later places).
//! - `--yard`: the farm alone, without the Valley.
//! - `--lean`: a lighter Valley (no planet, trees only near, no kitchen gardens).
//! - `--no-people`: no villagers at the start (with `--lean`, the Valley's places shot on the
//!   cloud machine, which hasn't the memory for everyone).
//! - `--origin <id>`: skip the title and start as that origin (`valley_hand`, `lamplighter`, ...).
//! - `--load <slot>`: skip the title and load a save (`quicksave`, `autosave`, `save_1`, ...).
//! - Play from here (the editor): `--quest <id> [--stage <stage>]` starts that quest there,
//!   `--give <item> [--count <n>]` puts it in the pack, `--near <person>` starts beside them,
//!   `--at <place id>` starts at a story place (its room, or its middle).
//! - `--footprints <file>`: writes what the game builds (world footprints, JSON) and quits.
//! - `--film <dir>`: the Valley opening played and filmed by the scripting module's director,
//!   headless, every frame a JPEG in `<dir>` (see [`film`]; `--png` keeps PNGs): `--film-name`,
//!   `--fps`, `--every`, `--speed`, `--max-mins`, `--film-from` (a part). A new game as the Valley hand unless
//!   `--origin` says otherwise.

mod above;
mod acts;
mod ailments;
mod alarm;
mod alehouse;
mod alms;
mod archery;
mod arena;
mod barrow;
mod bearers;
mod beds;
mod bell;
mod beyond;
mod blame;
mod bodies;
mod body;
mod bound;
mod brews;
mod builder;
mod busking;
mod cave;
mod chapel;
mod craft;
mod cries;
mod cutpurse;
mod dancing;
mod delve;
mod dice;
mod dining;
mod dogs;
mod doors;
mod doorstep;
mod down;
mod drag;
mod enchanter;
mod escort;
mod farmer;
mod film;
mod firepit;
mod fishing;
mod flocks;
mod flow;
mod foes;
mod footing;
mod frisk;
mod gates;
mod goodturns;
mod goodword;
mod gunners;
mod guns;
mod haggle;
mod halfbell;
mod hands;
mod hearing;
mod held;
mod helped;
mod hide;
mod homes;
mod horsethief;
mod hud;
mod hunt;
mod killcam;
mod knock;
mod lake;
mod lamps;
mod lids;
mod limewashing;
mod magic;
mod map;
mod mill;
mod mirror;
mod notices;
mod onguard;
mod owned;
mod party;
mod patrols;
mod people;
mod power;
mod raising;
mod reactions;
mod rest;
mod riding;
mod roads;
mod rumours;
mod saves;
mod screens;
mod searches;
mod seen;
mod sheepfold;
mod shelter;
mod shopfront;
mod smithy;
mod sneak;
mod sounds;
mod stage;
mod standing;
mod stocks;
mod street;
mod strikes;
mod strip;
mod suppers;
mod takedown;
mod tavern;
mod tend;
mod thief;
mod threaten;
mod tinker;
mod titles;
mod torch;
mod tour;
mod towns;
mod traces;
mod travel;
mod turn_over;
mod uneasy;
mod veins;
mod view;
mod village;
mod wanted;
mod washday;
mod watch;
mod wedding;
mod wells;
mod woodcut;
mod workfront;
mod wounded;
mod wounds;

use std::path::PathBuf;

use engine::prelude::*;

/// The game's scripts folder under the asset root (its quests are in `quests/`).
pub const SCRIPTS: &str = "rpg/scripts";
/// The music library under the asset root (engine_audio's `MusicLibrary`).
pub const MUSIC: &str = "audio/music.json";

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
    /// The farm alone on open grass, without the Valley.
    pub yard: bool,
    /// A lighter Valley (no planet, trees only near, no kitchen gardens).
    pub lean: bool,
    /// No villagers at the start (the story still brings its people): shots of places on a
    /// machine without the memory for everyone (the cloud VM).
    pub no_people: bool,
    pub origin: Option<String>,
    pub load: Option<String>,
    /// Where saves go (None: the platform's save folder).
    pub saves: Option<PathBuf>,
    /// Play from here (the editor's button): start this quest, at this stage.
    pub quest: Option<String>,
    pub stage: Option<String>,
    /// Put this item in the pack, `count` of it.
    pub give: Option<String>,
    pub count: u32,
    /// Start beside this person (a person record's id or a name).
    pub near: Option<String>,
    /// Start at this story place (an id from places/*.places: its room, or its middle).
    pub at: Option<String>,
    /// Write the footprints of what the game builds (JSON) to this file and quit.
    pub footprints: Option<PathBuf>,
    /// Film the opening into this folder.
    pub film: Option<PathBuf>,
    /// Combat difficulty: easy, medium, hard, very_hard, extreme.
    pub difficulty: Option<String>,
    /// One life for a new character: one save the game keeps, and death ends the story.
    pub one_life: bool,
}

impl GameArgs {
    /// Whether the editor's Play from here asked for anything.
    pub fn plays_from_here(&self) -> bool {
        self.quest.is_some() || self.give.is_some() || self.near.is_some() || self.at.is_some()
    }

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
            yard: args.iter().any(|a| a == "--yard"),
            lean: args.iter().any(|a| a == "--lean"),
            no_people: args.iter().any(|a| a == "--no-people"),
            load: value("--load"),
            saves: value("--saves").map(PathBuf::from),
            quest: value("--quest"),
            stage: value("--stage"),
            give: value("--give"),
            count: value("--count").and_then(|c| c.parse().ok()).unwrap_or(1),
            near: value("--near"),
            at: value("--at"),
            footprints: value("--footprints").map(PathBuf::from),
            film: value("--film").map(PathBuf::from),
            difficulty: value("--difficulty"),
            one_life: args.iter().any(|a| a == "--one-life"),
            // A film is a new game as the Valley hand, whose dawn the opening begins with.
            origin: value("--origin")
                .or_else(|| value("--film").map(|_| "valley_hand".to_string())),
        }
    }
}

fn main() {
    let mut app = App::new();
    engine::core::log::init("info,wgpu=warn,naga=warn");
    let args = GameArgs::from_env();
    // The magic screens on their own, drawn in seconds (no world).
    if let Some(dir) = magic::preview::asked() {
        magic::preview::run(dir);
        return;
    }
    if let Some(file) = &args.footprints {
        let text = serde_json::to_string_pretty(&stage::footprints(&stage::Site::VALLEY))
            .unwrap_or_default();
        if let Err(e) = std::fs::write(file, text + "\n") {
            eprintln!("--footprints {}: {e}", file.display());
            std::process::exit(1);
        }
        return;
    }
    {
        let mut config = app.world.resource_mut::<EngineConfig>();
        config.app_name = "RPG".into();
        config.width = SIZE.0;
        config.height = SIZE.1;
        if args.tour.is_some() || args.film.is_some() {
            config.headless = true;
        }
    }
    engine::apply_cli_args(&mut app);

    // The game's own scripts and quests (assets/rpg/scripts), apart from the engine demos'.
    app.insert_resource(engine_script::ScriptSettings {
        folder: SCRIPTS.into(),
        ..Default::default()
    });
    // The Valley's score (dawn, the village, the tavern's band, the silent cellar, fights, the
    // night road), steered by the scripts' `audio.music`; the audio plugin keeps this.
    app.insert_resource(engine_audio::AudioSettings {
        music_library: MUSIC.into(),
        ..Default::default()
    });
    app.add_plugins(DefaultPlugins);
    if args.yard {
        app.add_plugins((
            engine_physics::PhysicsPlugin,
            engine_weather::WeatherPlugin,
            engine_foliage::FoliagePlugin,
            engine_anim::AnimationPlugin,
            engine_ui::UiPlugin,
            engine_movement::MovementPlugin,
            engine_softbody::SoftBodyPlugin,
            engine_character::CharacterPlugin,
            engine_combat::CombatPlugin,
        ))
        .add_plugins((
            engine_npc::NpcPlugin,
            engine_script::ScriptPlugin,
            engine_audio::AudioPlugin,
            // Kept fires in the hearths and the forge, their smoke up the chimneys; the
            // tavern burning.
            engine_fire::FirePlugin,
            engine_smoke::SmokePlugin,
        ))
        .insert_resource(stage::Site::ALONE);
    } else {
        // The Valley with every module its world needs (no module demos, no showcase play,
        // no camera of its own), no grass through what the farm builds. `--lean`: no planet,
        // fewer trees, no kitchen gardens (the cloud machine's memory).
        let site = stage::Site::VALLEY;
        let footprints = stage::built_over()
            .into_iter()
            .map(|(c, h, yaw)| showcase::Footprint {
                center: DVec2::new(site.origin.x + c[0], site.origin.z + c[1]),
                half: DVec2::from_array(h),
                yaw,
            })
            .collect();
        let base = if args.lean {
            showcase::Valley::lean()
        } else {
            showcase::Valley::default()
        };
        // `RPG_LEANER=1` (headless shots on a machine with less memory still): trees planted
        // only within 60 m of the walk, and no market square.
        let leaner = std::env::var("RPG_LEANER").is_ok_and(|v| v == "1");
        let base = if leaner {
            showcase::Valley {
                trees_within: Some(60.0),
                ..base
            }
        } else {
            base
        };
        app.add_plugins(showcase::Valley {
            camera: false,
            footprints,
            // The market square (its fountain, maypole and five stalls, whose keepers live in
            // the West End); no module's demo.
            zones: Some(if leaner {
                Vec::new()
            } else {
                vec!["plaza".into()]
            }),
            // The river road and the Bell Road, laid into the ground like the Valley's own.
            // The West End's lane and paths, and Halfbell's yard, worn into the ground.
            roads: roads::ROADS
                .iter()
                .map(|r| roads::game_road(&site, r))
                .chain(
                    village::worn_ways()
                        .into_iter()
                        .chain(halfbell::yard_ways())
                        .chain(chapel::ways())
                        .map(|(points, width)| showcase::GameRoad {
                            points: points
                                .iter()
                                .map(|p| [p[0] + site.origin.x, p[1] + site.origin.z])
                                .collect(),
                            width,
                            paved: false,
                        }),
                )
                .collect(),
            ..base
        })
        .insert_resource(site);
    }
    // The West End's cottages in the village's timber, plaster and thatch (alone on the yard,
    // the game makes those materials itself).
    app.add_plugins(showcase::cottage::CottagePlugin { own_kit: args.yard });
    app.add_plugins(engine_rpg::RpgPlugin::default());
    // The game keeps time: the sun follows the clock, waits and sleep jump it. A new game
    // starts at half past eight in the morning.
    app.insert_resource(engine::world::GameClock::at(0, 8.5));
    // `--difficulty`: how hard enemies fight, and who kills rather than robs.
    if let Some(tier) = args
        .difficulty
        .as_deref()
        .and_then(engine_rpg::defeat::tier_from)
    {
        app.world
            .get_resource_or_insert_with(engine::world::combat::CombatDifficulty::default)
            .tier = tier;
    }
    app.insert_resource(args.clone())
        .init_resource::<Phase>()
        .init_resource::<flow::MenuPause>()
        .init_resource::<mirror::InvMirror>()
        .init_resource::<saves::Playtime>();
    // The look: meridian (smoke, ivory, one accent from the city; brass stays Brightsund's).
    engine_ui::kit::use_preset(&mut app.world, engine_ui::kit::Preset::Meridian);
    screens::register(&mut app);
    saves::register(&mut app);
    map::register(&mut app);
    hud::register(&mut app);
    sheepfold::register(&mut app);
    people::register(&mut app);
    doors::register(&mut app);
    beds::register(&mut app);
    arena::register(&mut app);
    mill::register(&mut app);
    barrow::register(&mut app);
    cave::register(&mut app);
    veins::register(&mut app);
    fishing::register(&mut app);
    dice::register(&mut app);
    dining::register(&mut app);
    reactions::register(&mut app);
    woodcut::register(&mut app);
    wells::register(&mut app);
    stocks::register(&mut app);
    street::register(&mut app);
    dancing::register(&mut app);
    chapel::register(&mut app);
    wedding::register(&mut app);
    firepit::register(&mut app);
    suppers::register(&mut app);
    raising::register(&mut app);
    alms::register(&mut app);
    busking::register(&mut app);
    cutpurse::register(&mut app);
    shopfront::register(&mut app);
    workfront::register(&mut app);
    doorstep::register(&mut app);
    shelter::register(&mut app);
    rumours::register(&mut app);
    cries::register(&mut app);
    goodturns::register(&mut app);
    goodword::register(&mut app);
    onguard::register(&mut app);
    limewashing::register(&mut app);
    washday::register(&mut app);
    alehouse::register(&mut app);
    riding::register(&mut app);
    titles::register(&mut app);
    beyond::register(&mut app);
    ailments::register(&mut app);
    enchanter::register(&mut app);
    tinker::register(&mut app);
    delve::register(&mut app);
    lids::register(&mut app);
    smithy::register(&mut app);
    takedown::register(&mut app);
    above::register(&mut app);
    alarm::register(&mut app);
    bell::register(&mut app);
    searches::register(&mut app);
    hide::register(&mut app);
    watch::register(&mut app);
    patrols::register(&mut app);
    bodies::register(&mut app);
    drag::register(&mut app);
    helped::register(&mut app);
    strip::register(&mut app);
    frisk::register(&mut app);
    bound::register(&mut app);
    escort::register(&mut app);
    tend::register(&mut app);
    threaten::register(&mut app);
    knock::register(&mut app);
    wounded::register(&mut app);
    bearers::register(&mut app);
    dogs::register(&mut app);
    turn_over::register(&mut app);
    flocks::register(&mut app);
    gates::register(&mut app);
    uneasy::register(&mut app);
    horsethief::register(&mut app);
    hearing::register(&mut app);
    traces::register(&mut app);
    owned::register(&mut app);
    blame::register(&mut app);
    wanted::register(&mut app);
    strikes::register(&mut app);
    power::register(&mut app);
    archery::register(&mut app);
    guns::register(&mut app);
    gunners::register(&mut app);
    killcam::register(&mut app);
    torch::register(&mut app);
    acts::register(&mut app);
    lake::register(&mut app);
    held::register(&mut app);
    hands::register(&mut app);
    body::register(&mut app);
    brews::register(&mut app);
    view::register(&mut app);
    wounds::register(&mut app);
    lamps::register(&mut app);
    notices::register(&mut app);
    thief::register(&mut app);
    sneak::register(&mut app);
    standing::register(&mut app);
    down::register(&mut app);
    footing::register(&mut app);
    craft::register(&mut app);
    party::register(&mut app);
    sounds::register(&mut app);
    travel::register(&mut app);
    haggle::register(&mut app);
    homes::register(&mut app);
    foes::register(&mut app);
    hunt::register(&mut app);
    rest::register(&mut app);
    magic::register(&mut app);
    app.add_systems(
        Startup,
        (
            stage::build,
            towns::load_all,
            roads::join_up,
            flow::read_places,
            people::spawn_all,
            map::fill,
            flow::start,
        )
            .chain(),
    )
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
            saves::autosave_moments,
        )
            .chain(),
    )
    .add_systems(
        Update,
        (
            flow::title_camera,
            flow::create_camera,
            flow::places_follow_the_site,
        ),
    )
    .add_systems(Update, (map::update, map::pages).chain().after(flow::keys))
    .add_systems(Update, builder::furniture_looks)
    .add_systems(Last, flow::menu_pause);
    if let Some(dir) = args.tour.clone() {
        let only = std::env::args()
            .skip_while(|a| a != "--shots")
            .nth(1)
            .map(|v| v.split(',').map(str::to_string).collect())
            .unwrap_or_default();
        let from = std::env::args().skip_while(|a| a != "--from").nth(1);
        tour::install(&mut app, dir, only, from);
    }
    if let Some(dir) = args.film.clone() {
        let arg = |flag: &str| std::env::args().skip_while(|a| a != flag).nth(1);
        let num = |flag: &str, or: f32| arg(flag).and_then(|v| v.parse().ok()).unwrap_or(or);
        let mut run = film::FilmRun::new(
            dir,
            arg("--film-name").unwrap_or_else(|| "opening".into()),
            num("--fps", 30.0),
            num("--every", 1.0) as u32,
            arg("--speed").and_then(|v| v.parse().ok()),
            num("--max-mins", 45.0),
        );
        if std::env::args().any(|a| a == "--png") {
            run.jpeg = None;
        }
        run.from = arg("--film-from").and_then(|v| v.parse().ok()).unwrap_or(0);
        film::install(&mut app, run);
    }
    // A film or tour that fails says so in the exit code (scripts and the PC queue read it).
    if let engine::core::app::AppExit::Error(code) = app.run() {
        std::process::exit(i32::from(code.max(1)));
    }
}
