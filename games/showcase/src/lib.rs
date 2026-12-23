//! The engine's tech showcase as a library: the Valley (landscape, village, lake, roads, sky,
//! the planet it lies on) that other games load with [`Valley`], and the showcase app itself
//! ([`run`], what the `showcase` binary calls).
//!
//! A game that wants the Valley adds `DefaultPlugins`, then `Valley { .. }`: the module plugins
//! the Valley's content needs (unless `modules: false`), the world build, the showcase camera
//! and the `showcase.*` APIs, with the zones' module demos optional (`zones: Some(vec![])` for
//! none, the default for games) and the showcase's own play (the walk, the bag, the weather
//! panel) off unless `showcase_play` is set. A game with its own camera sets `camera: false`;
//! one that builds in the valley names its `footprints` (no grass, trees or rocks there) and
//! the `roads` to its places (laid into the landscape like the Valley's own);
//! [`Valley::lean`] trims the world for headless shots on a small machine.
//!
//! The engine's tech showcase: one map with a zone per system, a camera that flies from the
//! ground to the Moon, a day–night cycle and an automated screenshot tour.
//!
//! ```sh
//! cargo run -p showcase --release                       # fly around (see camera.rs for keys)
//! cargo run -p showcase --release -- --headless --tour  # writes screenshots/tour/*.png
//! cargo run -p showcase --release -- --headless --tour plaza,orbit
//! cargo run -p showcase --release -- --headless --tour paddock_car,yard   # loads 2 zones
//! cargo run -p showcase --release -- --headless --film overview,plaza,falls --secs 6
//! cargo run -p showcase --release -- --headless --film footsteps --follow "Trail hiker" --secs 60
//! cargo run -p showcase --release -- --route --profile  # the free-flight route (route.rs)
//! cargo run -p showcase --release -- --route up           # only the climb to orbit (route.rs)
//! ```
//!
//! `--film` saves frames and sound for a video (see `film.rs`); `--follow` films an entity, found
//! by its `Name`, from behind. The valley lies on a real planet (`planet.rs`); `--no-planet`
//! draws it as the landscape's own mesh on an empty ground instead. A tour or film whose stops
//! all belong to zones spawns only those zones' demos; `--zones a,b` (or `none`, `all`) picks
//! them (see `zones::demo_zones`). `--exe` starts as the exe does (built a step a frame, then
//! the start screen), also headless. Everything runs at 2560x1440 unless `--size WxH` says
//! otherwise; the exe opens borderless fullscreen (F11 or `--windowed` for a window).
//!
//! The map is a valley ringed by snowy mountains: a village around the market square, woods,
//! a lake, and one zone per engine feature. Each zone shows placeholder content until its module
//! ships a `demo::spawn_demo` (see `zones.rs`); `TEST_CASES.md` lists every test case and its
//! owner.

pub mod bonekit;
mod build;
mod camera;
pub mod campkit;
mod census;
pub mod cottage;
mod film;
mod forest;
pub mod furniture;
pub mod garden;
mod ground_cache;
/// The Valley's ground; the editor's places map reads it (read-only).
pub mod landscape;
mod loops;
mod meshgen;
mod npc_roads;
pub mod outbuilding;
mod pack;
mod paddock;
mod paint_cache;
mod placeholders;
mod places;
mod planet;
mod plaza;
mod rock_textures;
mod rocks;
pub mod roomkit;
mod route;
mod scenery;
mod solids;
mod spawn_costs;
mod texgen;
pub mod tombkit;
mod tour;
mod tower;
pub mod tradekit;
mod village;
mod walk;
mod walls;
pub mod waykit;
mod weather_panel;
pub mod workshop;
mod zones;

use engine::prelude::*;

pub use camera::ShowcaseCamera;
pub use scenery::{Meadow, grass_over};
pub use zones::{Footprint, GameRoad, den_mouth};

/// The Valley as a plugin. See the [crate docs](crate).
#[derive(Debug, Clone)]
pub struct Valley {
    /// Add the module plugins the Valley's content needs (physics, terrain, water, weather,
    /// foliage, NPCs, UI, …). Off when the game adds them itself, before this.
    pub modules: bool,
    /// The zones whose module demos spawn, by key (`showcase.zones`); `None` for all of them,
    /// an empty list for none (the landscape, village, lake and roads are always built).
    pub zones: Option<Vec<String>>,
    /// The valley lies on a real planet you can fly up from (`planet.rs`); off draws it as
    /// the landscape's own mesh on an empty ground.
    pub planet: bool,
    /// The showcase's own play: the walk with its start screen, the bag and map, the weather
    /// panel. A game with its own player and screens leaves it off.
    pub showcase_play: bool,
    /// With `showcase_play`: open on the start screen (the exe) instead of the free camera.
    pub start_screen: bool,
    /// The showcase's free camera ([`ShowcaseCamera`]: it flies on the keys and mouse and its
    /// `SimulationFocus` streams the world round it). A game with its own camera turns it off.
    pub camera: bool,
    /// Rectangles the game builds on: no scenery grass, trees, bushes or rocks there.
    pub footprints: Vec<Footprint>,
    /// Roads the game lays to its places, laid into the landscape like the Valley's own.
    pub roads: Vec<GameRoad>,
    /// Plant the valley's trees only within this of the walk and the viewpoints, m (`None`
    /// keeps the showcase's 250 m; `f64::INFINITY` plants all of them). The far woods draw the
    /// rest either way.
    pub trees_within: Option<f64>,
    /// The village's kitchen gardens.
    pub gardens: bool,
    /// Set the valley into the continent traced from the world map (`engine_continent`): its
    /// coasts, regions, rivers, roads and places at real scale on the planet, the Bell Road
    /// leaving the valley to the south. Needs `planet`. Off draws the planet's own ground
    /// beyond the valley's mountains, as the showcase does.
    pub continent: bool,
}

impl Default for Valley {
    fn default() -> Self {
        Self {
            modules: true,
            zones: Some(Vec::new()),
            planet: true,
            showcase_play: false,
            start_screen: false,
            camera: true,
            footprints: Vec::new(),
            roads: Vec::new(),
            trees_within: None,
            gardens: true,
            continent: false,
        }
    }
}

impl Valley {
    /// The Valley lighter on memory, for headless shots on a small machine: no planet under it
    /// (an empty ground beyond the landscape), trees planted only within 120 m of the walk and
    /// the viewpoints, no kitchen gardens. About what `--no-planet --trees-within 120
    /// --gardens off` does for the showcase.
    pub fn lean() -> Self {
        Self {
            planet: false,
            trees_within: Some(120.0),
            gardens: false,
            ..Default::default()
        }
    }
}

/// Whether the Valley is still being built (it builds a step a frame after `Startup`).
pub fn building(world: &World) -> bool {
    build::building(world)
}

/// Every module plugin the showcase runs, with the showcase's settings for them.
pub fn add_modules(app: &mut App) {
    app.add_plugins((
        engine_physics::PhysicsPlugin,
        engine_vehicles::VehiclesPlugin,
        engine_space::SpacePlugin,
        engine_terrain::TerrainPlugin,
        engine_water::WaterPlugin,
        engine_weather::WeatherPlugin,
        engine_fire::FirePlugin,
        engine_smoke::SmokePlugin,
    ))
    .add_plugins((
        engine_vfx::VfxPlugin,
        engine_foliage::FoliagePlugin,
        engine_anim::AnimationPlugin,
        engine_npc::NpcPlugin,
        engine_ui::UiPlugin,
        engine_destruction::DestructionPlugin,
        engine_movement::MovementPlugin,
        engine_audio::AudioPlugin,
    ))
    .add_plugins(engine_softbody::SoftBodyPlugin)
    // People with an Appearance are drawn by the character creator's module (faces that
    // blink, look around and wince); anim still poses them.
    .add_plugins(engine_character::CharacterPlugin)
    // Luau scripts from assets/scripts, hot reloaded (the Script courtyard runs on them).
    .add_plugins(engine_script::ScriptPlugin)
    // Combinable spells: casting, carriers, statuses, reactions (the Weaving hall).
    .add_plugins(engine_magic::MagicPlugin)
    // One melee rule set: aim where you look, body parts, skill, wounds (the Combat yard).
    .add_plugins(engine_combat::CombatPlugin);
    // The engine's default UI theme is plain; the showcase's menus wear the glass design.
    engine_ui::kit::glass::install(&mut app.world.resource_mut::<engine_ui::Theme>());
    // Rapier's step runs beside Extract, Render and Last instead of inside the fixed step
    // (engine_physics `PhysicsSettings::overlap_frame`; ENGINE_PHYSICS_OVERLAP=0 turns it off
    // to compare in one build).
    app.world
        .resource_mut::<engine_physics::PhysicsSettings>()
        .overlap_frame = true;
}

impl Plugin for Valley {
    fn build(&self, app: &mut App) {
        if self.modules {
            add_modules(app);
        }
        zones::set_game_footprints(self.footprints.clone());
        zones::set_demo_zones(self.zones.clone());
        zones::set_game_roads(self.roads.clone());
        if self.continent && self.planet {
            app.add_plugins(engine_continent::ContinentPlugin);
            // NPCs plan long trips along the map's roads.
            if self.modules {
                npc_roads::add(app);
            }
        }
        if let Some(m) = self.trees_within {
            app.insert_resource(scenery::TreeReach(m));
        }
        if !self.gardens {
            app.insert_resource(garden::NoGardens);
        }
        if !self.camera {
            app.insert_resource(camera::NoCamera);
        }
        app.add_systems(Startup, build::start)
            // The showcase's `&mut World` systems run only while they have work, so the rest
            // of the frame isn't held up behind them (AGENTS.md "Let systems run side by side").
            .init_resource::<build::Uploads>()
            .add_systems(
                Update,
                (
                    build::watch_uploads,
                    build::step.run_if(resource_exists::<build::WorldBuild>),
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    camera::fly.run_if(not(resource_exists::<camera::NoCamera>)),
                    places::run_pending.run_if(resource_exists::<places::PendingVisit>),
                    scenery::update_lods,
                )
                    .chain(),
            )
            .add_systems(Update, forest::install)
            .add_systems(Update, paint_cache::track_eye.after(camera::fly))
            // The ground near the focus from baked tiles, once the terrain has installed it.
            .add_systems(
                PostUpdate,
                ground_cache::update.after(UpdateSet::AfterPropagate),
            )
            .add_systems(Update, scenery::stream_near_solids)
            .add_systems(
                Update,
                (scenery::stream_wall_heroes, scenery::pilot_interacts),
            )
            .add_systems(Update, report_assets)
            .add_systems(
                Update,
                planet::ground_near_planets.run_if(resource_exists::<planet::UsePlanet>),
            );
        register_apis(app);
        if self.planet {
            app.insert_resource(planet::UsePlanet);
            // The world re-anchors on the Moon or Mars when the camera gets there, and moves
            // its origin under it when it lands far from the valley, so every landing is as
            // steady as at home; jumps to places laid out in the valley take the world home
            // first (`camera::go_to`). North is +Z, as for the weather.
            let mut frame = app.world.resource_mut::<engine_space::SpaceFrame>();
            frame.home_heading_deg = planet::HEADING_DEG;
            // The weather runs the day; the Sun, the Moon and the planets keep to its clock.
            app.world
                .resource_mut::<engine_space::SpaceSettings>()
                .follow_world_clock = true;
        }
        if let Some(zones) = &self.zones {
            app.insert_resource(zones::DemoZones(zones.clone()));
        }
        if self.showcase_play {
            walk::install(app, self.start_screen);
            pack::install(app);
            weather_panel::install(app);
        }
    }
}

/// The showcase app: parses the command line (see the [crate docs](crate)) and runs.
pub fn run() {
    let mut app = App::new();
    engine::core::log::init("info,wgpu=warn,naga=warn");
    {
        // Tobias plays at 2560x1440, so shots, films, routes and the exe default to it
        // (`--size WxH` overrides); the engine's own default stays small for tests.
        let mut config = app.world.resource_mut::<EngineConfig>();
        config.app_name = "Engine showcase".into();
        config.width = SIZE.0;
        config.height = SIZE.1;
    }
    engine::apply_cli_args(&mut app);

    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .filter(|a| !a.starts_with("--"))
            .map(String::as_str)
    };
    let film_keys = value("--film").unwrap_or("overview");
    let stops = if args.iter().any(|a| a == "--tour") {
        value("--tour")
    } else if args.iter().any(|a| a == "--film") {
        Some(film_keys)
    } else {
        None
    };
    let headless = app.world.resource::<EngineConfig>().headless;
    let scripted = ["--tour", "--film", "--fly", "--loops", "--route"]
        .iter()
        .any(|f| args.iter().any(|a| a == f));
    // `--exe` builds the way the exe does (a step a frame, then the start screen) in a headless
    // run too, to measure its start.
    let exe = (!headless && !scripted) || args.iter().any(|a| a == "--exe");
    let trees_within = value("--trees-within").map(|m| {
        if m == "all" {
            f64::INFINITY
        } else {
            m.parse().expect("--trees-within <m>|all")
        }
    });
    let gardens = match value("--gardens") {
        Some("off") => false,
        Some("on") | None => true,
        Some(other) => panic!("--gardens on|off, not {other}"),
    };
    app.add_plugins(DefaultPlugins).add_plugins(Valley {
        modules: true,
        zones: zones::demo_zones(value("--zones"), stops).map(|z| z.0),
        planet: !args.iter().any(|a| a == "--no-planet"),
        continent: args.iter().any(|a| a == "--continent"),
        showcase_play: true,
        start_screen: exe,
        trees_within,
        gardens,
        ..Default::default()
    });
    if exe && !args.iter().any(|a| a == "--windowed") {
        // Borderless fullscreen at the monitor's size; F11 (or `--windowed`) for a window.
        app.world.resource_mut::<Window>().fullscreen = true;
    }
    if exe {
        app.add_systems(Update, toggle_fullscreen);
    }
    if exe {
        // The window draws a loading screen at once while the world builds a step a frame,
        // and Movement's look bakes on its own thread meanwhile.
        app.insert_resource(build::Staged)
            .init_resource::<build::HeldJump>()
            .init_resource::<build::CoverOrder>()
            .add_systems(
                Update,
                (
                    build::track_jumps,
                    build::apply_cover.run_if(build::cover_ordered),
                )
                    .chain()
                    .after(camera::fly)
                    .after(build::watch_uploads),
            );
        app.insert_resource(engine_movement::look::LookSettings {
            background: true,
            ..Default::default()
        });
    }
    app.insert_resource(scenery::LodScale(
        value("--lod-scale").map_or(scenery::LodScale::default().0, |k| {
            k.parse().expect("--lod-scale <x>")
        }),
    ));
    if let Some(spec) = value("--loops") {
        loops::install(&mut app, spec);
    }
    if args.iter().any(|a| a == "--route") {
        route::install(&mut app, value("--route"));
    }
    if args.iter().any(|a| a == "--tour") {
        tour::install(&mut app, value("--tour"));
    } else if args.iter().any(|a| a == "--film") {
        let num = |flag: &str, default: f32| {
            args.iter()
                .position(|a| a == flag)
                .and_then(|i| args.get(i + 1))
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        let follow = args
            .iter()
            .position(|a| a == "--follow")
            .and_then(|i| args.get(i + 1))
            .cloned();
        film::install(
            &mut app,
            film_keys,
            num("--secs", 8.0),
            num("--fps", 30.0),
            follow,
        );
    }
    // `SHOWCASE_COLLIDERS=1`: Physics' collider wireframes over the scene, to see what you
    // can stand on and run along (playtest 3 item 13).
    if std::env::var_os("SHOWCASE_COLLIDERS").is_some()
        && let Some(mut debug) = app.world.get_resource_mut::<engine_physics::PhysicsDebug>()
    {
        debug.colliders = true;
        debug.radius_m = 60.0;
    }
    app.run();
}

/// Log how much memory the meshes and images hold, by owner (the first part of each asset's
/// key: `vehicles/cars/…` is the vehicles', `trail:planks` the trail's) and the biggest, at
/// frames 2 and 10 (a tour stop's first and last) and every 600. The renderer keeps a GPU copy
/// of each as well, in system memory under a software renderer.
fn report_assets(meshes: Res<Assets<Mesh>>, images: Res<Assets<Image>>, mut frames: Local<u32>) {
    *frames += 1;
    if ![2, 10].contains(&*frames) && !frames.is_multiple_of(600) {
        return;
    }
    let vertex = std::mem::size_of::<engine::render::Vertex>();
    log_assets(&meshes, "meshes", |m| {
        m.vertices.len() * vertex + m.indices.len() * 4
    });
    log_assets(&images, "images", |i| {
        i.data.len() + i.mips.iter().map(Vec::len).sum::<usize>()
    });
}

fn log_assets<T: Asset>(assets: &Assets<T>, what: &str, bytes: impl Fn(&T) -> usize) {
    const MB: f64 = 1024.0 * 1024.0;
    let mb = |b: usize| format!("{:.0} MB", b as f64 / MB);
    let keys: std::collections::HashMap<u32, &str> =
        assets.keys().map(|(k, h)| (h.index(), k)).collect();
    let mut sizes: Vec<(usize, u32)> = assets.iter().map(|(h, a)| (bytes(a), h.index())).collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    let mut owners: std::collections::HashMap<&str, usize> = Default::default();
    for (b, i) in &sizes {
        let owner = keys
            .get(i)
            .map_or("unnamed", |k| k.split(['/', ':']).next().unwrap_or(k));
        *owners.entry(owner).or_default() += b;
    }
    let mut owners: Vec<(&str, usize)> = owners.into_iter().filter(|o| o.1 as f64 >= MB).collect();
    owners.sort_unstable_by_key(|o| std::cmp::Reverse(o.1));
    let owners: Vec<String> = owners
        .iter()
        .map(|(o, b)| format!("{o} {}", mb(*b)))
        .collect();
    let biggest: Vec<String> = sizes
        .iter()
        .take(12)
        .map(|(b, i)| match keys.get(i) {
            Some(k) => format!("{k} {}", mb(*b)),
            None => format!("#{i} {}", mb(*b)),
        })
        .collect();
    engine::core::log::info!(
        "memory: {} {what}, {}; by owner: {}; biggest: {}",
        sizes.len(),
        mb(sizes.iter().map(|s| s.0).sum()),
        owners.join(", "),
        biggest.join(", ")
    );
}

fn register_apis(app: &mut App) {
    app.register_api(
        "showcase.zones",
        "List the map's zones: where each is and which module's demo belongs there.",
        "{}",
        |_, _| {
            Ok(serde_json::json!(
                zones::ZONES
                    .iter()
                    .map(|z| serde_json::json!({
                        "key": z.key, "name": z.name, "center": z.center.to_array(),
                        "radius": z.radius, "module": z.module,
                    }))
                    .collect::<Vec<_>>()
            ))
        },
    )
    .register_api(
        "showcase.places",
        "List the camera viewpoints (zones, orbit, Moon).",
        "{}",
        |_, _| {
            Ok(serde_json::json!(
                places::places()
                    .iter()
                    .map(|p| serde_json::json!({ "key": p.key, "name": p.name, "hour": p.hour }))
                    .collect::<Vec<_>>()
            ))
        },
    )
    .register_api(
        "showcase.goto",
        "Move the camera to a viewpoint. Set \"with_time\" to also use its time of day.",
        r#"{"place": "lake", "with_time": false}"#,
        |world, args| {
            let key = args
                .get("place")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let Some(place) = places::find(key) else {
                let keys: Vec<_> = places::places().iter().map(|p| p.key).collect();
                return Err(format!(
                    "Unknown place \"{key}\". Use one of: {}.",
                    keys.join(", ")
                ));
            };
            camera::go_to(world, &place);
            places::visit_soon(world, &place);
            if args
                .get("with_time")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                world.resource_mut::<engine_weather::Sky>().hour = place.hour;
            }
            Ok(serde_json::json!({ "place": place.key, "position": place.position.to_array() }))
        },
    )
    .register_api(
        "showcase.look",
        "Move the camera to a world position (x, y, z in m, home frame) looking at a target.",
        r#"{"position": [0, 3000, 2000], "target": [0, 0, -20000]}"#,
        |world, args| {
            let v = |key: &str| -> Result<DVec3, String> {
                let a: Vec<f64> = args
                    .get(key)
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .filter(|a: &Vec<f64>| a.len() == 3)
                    .ok_or_else(|| format!("\"{key}\" must be [x, y, z]"))?;
                Ok(DVec3::new(a[0], a[1], a[2]))
            };
            let place = places::Place {
                key: "look",
                name: "Look",
                position: v("position")?,
                target: v("target")?,
                hour: world.resource::<engine_weather::Sky>().hour,
                warmup_secs: 0.0,
                quick_warmup: false,
                on_arrive: Vec::new(),
                on_leave: Vec::new(),
            };
            camera::go_to(world, &place);
            Ok(serde_json::json!({ "position": place.position.to_array() }))
        },
    )
    .register_api(
        "showcase.time",
        "Set the hour of day (0–24) and optionally how many game hours pass per second.",
        r#"{"hour": 18.0, "hours_per_second": 0.0}"#,
        |world, args| {
            let mut sky = world.resource_mut::<engine_weather::Sky>();
            if let Some(h) = args.get("hour").and_then(|v| v.as_f64()) {
                sky.hour = (h as f32).rem_euclid(24.0);
            }
            if let Some(s) = args.get("hours_per_second").and_then(|v| v.as_f64()) {
                sky.hours_per_second = s as f32;
            }
            Ok(serde_json::json!({ "hour": sky.hour, "hours_per_second": sky.hours_per_second }))
        },
    );
}

/// The showcase's default size: Tobias's monitor.
const SIZE: (u32, u32) = (2560, 1440);

/// F11 switches between borderless fullscreen and a window.
fn toggle_fullscreen(keys: Option<Res<ButtonInput<KeyCode>>>, mut window: ResMut<Window>) {
    if keys.is_some_and(|k| k.just_pressed(KeyCode::F11)) {
        window.fullscreen = !window.fullscreen;
    }
}
