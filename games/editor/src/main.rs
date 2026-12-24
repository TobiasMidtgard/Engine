//! The engine's editor.
//!
//! ```sh
//! cargo run -p editor --release                          # open the editor
//! cargo run -p editor --release -- --scene scenes/courtyard.scene.json
//! cargo run -p editor --release -- --headless --size 1600x900 --shots shots/
//! ```
//!
//! A scene view with an Unreal-style fly camera, an outliner, a details panel that edits any
//! registered component of any module, move/rotate/scale gizmos, undo and redo, scenes saved
//! as the engine's JSON scene documents, and play in editor (the world runs from a snapshot
//! and Stop puts the scene back). Every module's showcase demo can be placed as one object.
//!
//! The UI is egui, drawn as a render overlay on top of the scene (`egui_bridge`), and talks to
//! the world only through the type registry and the engine's contracts, like the AI bridge.

mod balance;
mod balance_ui;
mod bookmarks;
mod browser;
mod build_ui;
mod camera;
mod camera_preview;
mod city_fill;
mod city_people;
mod collision;
mod content;
mod continent;
mod continent_ui;
mod convert;
mod creation_ui;
mod curves;
mod demos;
mod editor;
mod egui_bridge;
mod factions;
mod factions_ui;
mod folder;
mod graphs;
mod grips;
mod hide;
mod import;
mod inspector;
mod items_ui;
mod journey;
mod journey_ui;
mod kit;
mod landscape;
mod loot_ui;
mod material_edit;
mod materials;
mod matrix;
mod measure;
mod models;
mod mods;
mod mods_ui;
mod notices_ui;
mod ojson;
mod origins_ui;
mod outline;
mod partition;
mod people_ui;
mod picking;
mod places;
mod places_ui;
mod prefab;
mod prefab_ui;
mod records;
mod records_ui;
mod remap;
mod rewind;
mod rigs;
mod road_lay;
mod road_ui;
mod sample;
mod scatter;
mod scene_ops;
mod scripts;
mod sequencer;
mod sheet;
mod sheet_ui;
mod shops_ui;
mod shots;
mod shots_arena_city;
mod shots_draw;
mod shots_harbour;
mod shots_highroad;
mod shots_home;
mod shots_house;
mod shots_keth_veyra;
mod shots_kit;
mod shots_mill;
mod shots_orath;
mod shots_part;
mod shots_ruin;
mod shots_second_city;
mod shots_settle;
mod shots_sifting_basin;
mod shots_tessara;
mod shots_vantress;
mod shots_vantress_city;
mod shots_veyrhold;
mod show;
mod skills_ui;
mod snap;
mod standins;
mod standins_ui;
mod states;
mod story;
mod theme;
mod thumbs;
mod town;
mod town_blueprints;
mod town_clear;
mod town_days;
mod town_dress;
mod town_file;
mod town_folk;
mod town_house;
mod town_icons;
mod town_keep;
mod town_lines;
mod town_mood;
mod town_paint;
mod town_part;
mod town_ruin;
mod town_run;
mod town_settle;
mod town_shape;
mod town_sketch;
mod town_start;
mod town_ui;
mod ui;
mod undo;
mod vantress_eaves;
mod vantress_houses;
mod vantress_roofs;
mod view;
mod viewport;

use engine::prelude::*;
use engine::render::RenderAppExt;

fn main() {
    // `editor --convert <model.fbx|.obj> <out.glb>`: the import converter on its own.
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--convert") {
        let (Some(src), Some(out)) = (args.get(i + 1), args.get(i + 2)) else {
            eprintln!("usage: editor --convert <model.fbx|model.obj> <out.glb>");
            std::process::exit(2);
        };
        match convert::to_glb(std::path::Path::new(src), std::path::Path::new(out)) {
            Ok(summary) => println!("{out}: {}", summary.describe()),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let mut app = App::new();
    engine::core::log::init("info,wgpu=warn,naga=warn");
    {
        let mut config = app.world.resource_mut::<EngineConfig>();
        config.app_name = "Engine editor".into();
    }
    {
        let mut window = app.world.resource_mut::<Window>();
        window.title = "Engine editor".into();
    }
    engine::apply_cli_args(&mut app);

    app.add_plugins(DefaultPlugins)
        .add_plugins((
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
            engine_destruction::DestructionPlugin,
            engine_movement::MovementPlugin,
            engine_audio::AudioPlugin,
            engine_softbody::SoftBodyPlugin,
            engine_kit::KitPlugin,
            kit_moves::KitMovesPlugin,
        ))
        .add_plugins((
            engine_script::ScriptPlugin,
            scripts::ScriptsTabPlugin,
            graphs::GraphsTabPlugin,
            rewind::RewindTabPlugin,
            curves::CurvesTabPlugin,
            sequencer::SequencerTabPlugin,
            story::StoryTabPlugin,
            grips::GripsTabPlugin,
        ))
        .add_plugins(EditorPlugin);

    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    if let Some(path) = value("--scene") {
        app.insert_resource(StartScene(path));
    }
    if let Some(dir) = value("--shots") {
        let script = match value("--script").as_deref() {
            Some("round2") => shots::round2(dir),
            Some("round3") => shots::round3(dir),
            Some("round4") => shots::round4(dir),
            Some("round5") => shots::round5(dir),
            Some("round6") => shots::round6(dir),
            Some("round7") => shots::round7(dir),
            Some("round8") => shots::round8(dir),
            Some("round9") => shots::round9(dir),
            Some("round10") => shots::round10(dir),
            Some("round11") => shots::round11(dir),
            Some("round12") => shots::round12(dir),
            Some("round13") => shots::round13(dir),
            Some("round14") => shots::round14(dir),
            Some("round15") => shots::round15(dir),
            Some("round16") => shots::round16(dir),
            Some("round17") => shots::round17(dir),
            Some("round18") => shots::round18(dir),
            Some("round19") => shots::round19(dir),
            Some("round20") => shots::round20(dir),
            Some("round21") => shots::round21(dir),
            Some("round22") => shots::round22(dir),
            Some("round23") => shots::round23(dir),
            Some("round24") => shots::round24(dir),
            Some("round25") => shots::round25(dir),
            Some("round26") => shots::round26(dir),
            Some("round27") => shots::round27(dir),
            Some("round27b") => shots::round27b(dir),
            Some("records") => shots::records(dir),
            Some("people") => shots::people(dir),
            Some("sheets") => shots::sheets(dir),
            Some("balance") => shots::balance(dir),
            Some("places") => shots::places(dir),
            Some("loot_shops") => shots::loot_shops(dir),
            Some("valley_day") => shots::valley_day(dir),
            Some("skills") => shots::skills(dir),
            Some("origins") => shots::origins(dir),
            Some("items") => shots::items(dir),
            Some("notices") => shots::notices(dir),
            Some("problems") => shots::problems(dir),
            Some("standins") => shots::standins(dir),
            Some("creation") => shots::creation(dir),
            Some("factions") => shots::factions(dir),
            Some("worldmap") => shots::worldmap(dir),
            Some("journeys") => shots::journeys(dir),
            Some("mods") => shots::mods(dir),
            Some("roads") => shots::roads(dir),
            Some("build") => shots::build(dir),
            Some("town") => shots::town(dir),
            Some("town_roads") => shots::town_roads(dir),
            Some("town_roofs") => shots::town_roofs(dir),
            Some("kit_gallery") => shots_kit::kit_gallery(dir),
            Some("kit_props") => shots_kit::kit_props(dir),
            Some("kit_compare") => shots_kit::kit_compare(dir),
            Some("kit_village") => shots_kit::kit_village(dir),
            Some("kit_spans") => shots_kit::kit_spans(dir),
            Some("kit_models") => shots_kit::kit_models(dir),
            Some("kit_wards") => shots_kit::kit_wards(dir),
            Some("kit_street") => shots_kit::kit_street(dir),
            Some("kit_rain") => shots_kit::kit_rain(dir),
            Some("kit_dress") => shots_kit::kit_dress(dir),
            Some("kit_draw") => shots_draw::kit_draw(dir),
            Some("kit_home") => shots_home::kit_home(dir),
            Some("kit_house") => shots_house::kit_house(dir),
            Some("kit_part") => shots_part::kit_part(dir),
            Some("kit_mills") => shots_mill::kit_mills(dir),
            Some("kit_paint") => shots_home::kit_paint(dir),
            Some("kit_ruin") => shots_ruin::kit_ruin(dir),
            Some("kit_settle") => shots_settle::kit_settle(dir),
            Some("kit_places") => shots_settle::kit_places(dir),
            Some("kit_harbour") => shots_harbour::kit_harbour(dir),
            Some("kit_quarter") => shots_settle::kit_quarter(dir),
            Some("kit_start") => shots_settle::kit_start(dir),
            Some("kit_landmarks") => shots_kit::kit_landmarks(dir),
            Some("vantress") => shots_vantress::vantress(dir),
            Some("vantress_rafts") => shots_vantress::rafts(dir),
            Some("vantress_city") => {
                shots_vantress_city::startup(&mut app.world);
                shots_vantress_city::city(dir)
            }
            Some("vantress_models") => shots_vantress_city::models(dir),
            Some("arena_city") => shots_arena_city::city(dir),
            Some("arena_models") => shots_arena_city::models(dir),
            Some("sifting_basin") => shots_sifting_basin::city(dir),
            Some("veyrhold") => shots_veyrhold::city(dir),
            Some("orath") => shots_orath::city(dir),
            Some("keth_veyra") => shots_keth_veyra::city(dir),
            Some("second_city") => shots_second_city::city(dir),
            Some("tessara") => shots_tessara::city(dir),
            Some("vantress_highroad") => {
                shots_vantress_city::startup(&mut app.world);
                shots_highroad::highroad(shots_vantress_city::city(dir.clone()), dir)
            }
            // The same films in the cities after Vantress (`SECOND_ONLY=0` / `ARENA_ONLY=0`
            // leave the city's own views out).
            Some("second_highroad") => {
                shots_highroad::highroad(shots_second_city::city(dir.clone()), dir)
            }
            Some("arena_highroad") => {
                shots_highroad::highroad(shots_arena_city::city(dir.clone()), dir)
            }
            Some("town_names") => shots::town_names(dir),
            Some("town_crowd") => shots::town_crowd(dir),
            Some("play_stop") => shots::play_stop(dir),
            Some("play") => shots::play_in_editor(dir),
            Some("scripts") => scripts::shots(dir),
            Some("props") => scripts::props_shots(dir),
            Some("types") => scripts::types_shots(dir),
            Some("signals") => scripts::signals_shots(dir),
            Some("tests") => scripts::tests_shots(dir),
            Some("states") => scripts::states_shots(dir),
            Some("gizmos") => scripts::gizmos_shots(dir),
            Some("tools") => scripts::tools_shots(dir),
            Some("rewind") => scripts::rewind_shots(dir),
            Some("tweens") => scripts::tweens_shots(dir),
            Some("cutscenes") => scripts::cutscenes_shots(dir),
            Some("story") => scripts::story_shots(dir),
            Some("jobs") => scripts::jobs_shots(dir),
            Some("opening") => scripts::opening_shots(dir),
            Some("translate") => scripts::translate_shots(dir),
            Some("lines") => scripts::lines_shots(dir),
            Some("live") => scripts::live_shots(dir),
            Some("errands") => scripts::errand_shots(dir),
            Some("hand_over") => scripts::hand_over_shots(dir),
            Some("run_away") => scripts::run_away_shots(dir),
            Some("film") => scripts::film_shots(dir),
            Some("film_room") => scripts::film_room_shots(dir),
            Some("film_compose") => scripts::film_compose_shots(dir),
            Some("law") => scripts::law_shots(dir, false),
            Some("law_before") => scripts::law_shots(dir, true),
            Some("escort") => scripts::escort_shots(dir),
            Some("sanctuary") => scripts::sanctuary_shots(dir),
            Some("night_watch") => scripts::night_watch_shots(dir, false),
            Some("night_watch_before") => scripts::night_watch_shots(dir, true),
            Some("fence") => scripts::fence_shots(dir, false),
            Some("fence_before") => scripts::fence_shots(dir, true),
            Some("dead") => scripts::dead_shots(dir, false),
            Some("dead_before") => scripts::dead_shots(dir, true),
            Some("standing") => scripts::standing_shots(dir, false),
            Some("standing_before") => scripts::standing_shots(dir, true),
            Some("robbed") => scripts::robbed_shots(dir, false),
            Some("robbed_before") => scripts::robbed_shots(dir, true),
            Some("bout") => scripts::bout_shots(dir, false),
            Some("bout_before") => scripts::bout_shots(dir, true),
            Some("disguise") => scripts::disguise_shots(dir, false),
            Some("disguise_before") => scripts::disguise_shots(dir, true),
            Some("case") => scripts::case_shots(dir, false),
            Some("word") => scripts::word_shots(dir, false),
            Some("word_before") => scripts::word_shots(dir, true),
            Some("purge") => scripts::purge_shots(dir, false),
            Some("purge_before") => scripts::purge_shots(dir, true),
            Some("purge_hob") => scripts::purge_hob_shots(dir),
            Some("road") => scripts::road_shots(dir, false),
            Some("road_before") => scripts::road_shots(dir, true),
            Some("market") => scripts::market_shots(dir, false),
            Some("market_before") => scripts::market_shots(dir, true),
            Some("lodge") => scripts::lodge_shots(dir, false),
            Some("lodge_before") => scripts::lodge_shots(dir, true),
            Some("lodge_master") => scripts::lodge_master_shots(dir),
            Some("chase") => scripts::chase_shots(dir, false),
            Some("chase_before") => scripts::chase_shots(dir, true),
            Some("stranger") => scripts::stranger_shots(dir, false),
            Some("stranger_before") => scripts::stranger_shots(dir, true),
            Some("warrant") => scripts::warrant_shots(dir, false),
            Some("warrant_before") => scripts::warrant_shots(dir, true),
            Some("fish") => scripts::fish_shots(dir, false),
            Some("fish_before") => scripts::fish_shots(dir, true),
            Some("bones") => scripts::bones_shots(dir, false),
            Some("bones_before") => scripts::bones_shots(dir, true),
            Some("sick") => scripts::sick_shots(dir, false),
            Some("sick_before") => scripts::sick_shots(dir, true),
            Some("wounds") => scripts::wounds_shots(dir, false),
            Some("wounds_before") => scripts::wounds_shots(dir, true),
            Some("arms") => scripts::arms_shots(dir, false),
            Some("arms_before") => scripts::arms_shots(dir, true),
            Some("offices") => scripts::offices_shots(dir, false),
            Some("offices_before") => scripts::offices_shots(dir, true),
            Some("curfew") => scripts::curfew_shots(dir, false),
            Some("curfew_before") => scripts::curfew_shots(dir, true),
            Some("necromancer") => scripts::necro_shots(dir, false),
            Some("necromancer_before") => scripts::necro_shots(dir, true),
            Some("revenant") => scripts::rev_shots(dir, false),
            Some("revenant_before") => scripts::rev_shots(dir, true),
            Some("constable") => scripts::con_shots(dir, false),
            Some("constable_before") => scripts::con_shots(dir, true),
            Some("shrine_ale") => scripts::sa_shots(dir, false),
            Some("shrine_ale_before") => scripts::sa_shots(dir, true),
            Some("bounds") => scripts::bd_shots(dir, false),
            Some("bounds_before") => scripts::bd_shots(dir, true),
            Some("harvest") => scripts::hv_shots(dir, false),
            Some("harvest_before") => scripts::hv_shots(dir, true),
            Some("michaelmas") => scripts::mc_shots(dir, false),
            Some("michaelmas_before") => scripts::mc_shots(dir, true),
            Some("martinmas") => scripts::mt_shots(dir, false),
            Some("martinmas_before") => scripts::mt_shots(dir, true),
            Some("christmas") => scripts::ch_shots(dir, false),
            Some("christmas_before") => scripts::ch_shots(dir, true),
            Some("candlemas") => scripts::cm_shots(dir, false),
            Some("candlemas_before") => scripts::cm_shots(dir, true),
            Some("lady_day") => scripts::ld_shots(dir, false),
            Some("lady_day_before") => scripts::ld_shots(dir, true),
            Some("case_before") => scripts::case_shots(dir, true),
            Some("film_floors") => scripts::film_floors_shots(dir),
            Some("film_from") => scripts::film_from_shots(dir, true),
            Some("film_from_before") => scripts::film_from_shots(dir, false),
            Some("sweep") => scripts::sweep_shots(dir),
            Some("report") => scripts::report_shots(dir),
            Some("story_mods") => scripts::mods_shots(dir),
            Some("sneak") => scripts::sneak_shots(dir),
            Some("graphs") => graphs::shots(dir),
            Some("grips") => grips::shots(dir),
            Some("graph_signals") => graphs::signals_shots(dir),
            _ => shots::gallery(dir),
        };
        app.insert_resource(script);
    }
    app.run();
}

/// A scene file to open at start instead of the starter courtyard.
#[derive(Resource)]
struct StartScene(String);

/// Everything the editor adds to an app.
pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        let egui = egui_bridge::Egui::default();
        theme::apply(&egui.ctx);
        app.insert_resource(egui)
            .init_resource::<egui_bridge::EguiInput>()
            .init_resource::<egui_bridge::EguiFrame>()
            .init_resource::<ui::EditorDock>()
            .init_resource::<camera_preview::CameraPreview>()
            .register_component::<demos::ModuleDemo>(
                "Places one module's showcase demo here (module: physics, destruction, \
                 softbody, vehicles, fire, smoke, vfx, water, weather, foliage, terrain, anim, \
                 npc, movement, audio). The editor spawns it; the scene stores only this.",
            )
            .register_component::<landscape::Sculpt>(
                "A landscape's brush dabs (raise, lower, restore, paint), replayed onto its terrain.",
            )
            .register_component::<models::Model>(
                "Placed from the glTF file at `path` (relative to the asset root); its nodes are \
                 this entity's children, or a file with a skin plays here as a rig.",
            )
            .register_component::<rigs::ModelClips>(
                "Animation files (asset keys) whose clips this rigged model plays too, bones \
                 matched by name.",
            )
            .register_component::<scatter::ScatterGroup>(
                "Holds the copies of `model` painted with the scatter brush (one group per model).",
            )
            .register_component::<prefab::PrefabInstance>(
                "Placed from the prefab file at `path`; `overrides` and `removed` are what this \
                 copy changes, by part. Nested inside a prefab file: a nested prefab (at the \
                 root: the base of a variant).",
            )
            .register_component::<prefab::PrefabPart>(
                "Which part of its prefab file this entity is (its key there; \"\" for the root).",
            )
            .register_component::<folder::Folder>(
                "An outliner folder: sorts the scene, holds what is inside it, is not a thing in \
                 the world (the editor keeps its transform at identity).",
            )
            .add_systems(PostUpdate, hide::switch_off)
            .add_systems(Last, hide::switch_on)
            .add_render_feature(egui_bridge::EguiFeature::default())
            .add_render_feature(outline::OutlineFeature::default())
            .add_systems(Startup, setup)
            .add_systems(
                PreUpdate,
                (
                    town_clear::mild_country,
                    town_clear::give_way,
                    town_folk::live,
                ),
            )
            .add_systems(
                Update,
                (
                    egui_bridge::gather_input,
                    import::file_drops,
                    camera::editor_camera,
                    ui::editor_ui,
                    camera_preview::sync,
                    rigs::sync,
                    rigs::preview,
                    demos::sync_demos,
                    landscape::sync_sculpt,
                    models::watch_files,
                    prefab::track,
                    material_edit::flush,
                    step_frames,
                    shots::run_script,
                )
                    .chain(),
            );
    }
}

fn setup(world: &mut World) {
    let camera = editor::spawn_camera(
        world,
        DVec3::new(9.5, 6.0, 9.0),
        DVec3::new(-0.5, 0.6, -2.0),
    );
    let mut editor = editor::Editor::new(camera);
    let start = world.remove_resource::<StartScene>();
    match start {
        Some(StartScene(path)) => {
            world.insert_resource(editor);
            world.resource_scope(|world, mut editor: Mut<editor::Editor>| {
                editor::load_scene(world, &mut editor, &path);
            });
        }
        None => {
            scene_ops::load_scene(world, &sample::starter_scene());
            editor.info(
                0.0,
                "Starter courtyard loaded. Right mouse to fly, click to select.",
            );
            world.insert_resource(editor);
        }
    }
    // Edit mode: the world holds still until Play.
    world.resource_mut::<Time>().pause();
}

/// Advance one frame when Step is pressed while paused.
fn step_frames(
    mut editor: ResMut<editor::Editor>,
    mut time: ResMut<Time>,
    mut stepping: Local<bool>,
) {
    if *stepping {
        time.pause();
        *stepping = false;
    }
    if editor.step_once && editor.mode == editor::Mode::Paused {
        editor.step_once = false;
        time.resume();
        *stepping = true;
    }
}
