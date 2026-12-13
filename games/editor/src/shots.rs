//! Scripted headless runs that drive the editor like a person would and save screenshots of
//! the whole window: `editor --headless --size 1600x900 --shots <dir>`. Used for the gallery
//! (Tobias reviews the editor from these images) and as an end-to-end smoke test.

use std::collections::VecDeque;
use std::path::PathBuf;

use engine::prelude::*;

use crate::editor::{self, Create, Editor, Tab, Tool};
use crate::landscape::SculptOp;
use crate::ui::EditorDock;

/// One step of a script.
pub enum Step {
    /// Let this many frames render (egui lays out, TAA settles).
    Wait(u32),
    /// Save the window to `<dir>/<name>.png`.
    Shot(&'static str),
    /// Select the scene entity with this name (empty: nothing).
    Select(&'static str),
    Tool(Tool),
    /// Put the editor camera at a point looking at another.
    Camera(DVec3, DVec3),
    /// Bring a dock tab to the front.
    Tab(Tab),
    /// Anything else.
    Do(Box<Action>),
}

/// A scripted step that does anything with the world and the editor.
pub type Action = dyn Fn(&mut World, &mut Editor) + Send + Sync;

/// The running script.
#[derive(Resource)]
pub struct ShotScript {
    steps: VecDeque<Step>,
    dir: PathBuf,
    wait: u32,
}

impl ShotScript {
    pub fn new(dir: impl Into<PathBuf>, steps: Vec<Step>) -> Self {
        Self {
            steps: steps.into(),
            dir: dir.into(),
            wait: 0,
        }
    }

    /// This script with `more` steps after its own.
    pub fn then(mut self, more: Vec<Step>) -> Self {
        self.steps.extend(more);
        self
    }
}

/// Advance the script by one step per frame (Update, exclusive, after the UI).
pub fn run_script(world: &mut World) {
    let Some(mut script) = world.remove_resource::<ShotScript>() else {
        return;
    };
    if script.wait > 0 {
        script.wait -= 1;
        world.insert_resource(script);
        return;
    }
    let Some(step) = script.steps.pop_front() else {
        engine::core::log::info!("shot script finished");
        world.write_message(AppExit::Success);
        return;
    };
    world.resource_scope(|world, mut editor: Mut<Editor>| {
        let editor = &mut *editor;
        match step {
            Step::Wait(n) => script.wait = n,
            Step::Shot(name) => {
                let path = script.dir.join(format!("{name}.png"));
                engine::core::log::info!("shot {}", path.display());
                world
                    .resource_mut::<engine::render::Screenshots>()
                    .request(path.to_string_lossy().to_string());
                // The screenshot is read back at the end of this frame's render.
                script.wait = 1;
            }
            Step::Select(name) => {
                let found = find(world, name);
                editor.select(found);
                if found.is_none() && !name.is_empty() {
                    editor.error(editor::now(world), format!("script: no entity '{name}'"));
                }
            }
            Step::Tool(t) => editor.tool = t,
            Step::Camera(at, target) => {
                if let Some(mut t) = world.get_mut::<Transform>(editor.camera) {
                    *t = Transform::from_translation(at).looking_at(target, Vec3::Y);
                    let fwd = t.forward();
                    if let Some(mut cam) =
                        world.get_mut::<crate::camera::EditorCamera>(editor.camera)
                    {
                        *cam = crate::camera::EditorCamera::looking(fwd);
                    }
                }
            }
            Step::Tab(tab) => {
                let mut dock = world.resource_mut::<EditorDock>();
                if let Some(path) = dock.0.find_tab(&tab) {
                    let _ = dock.0.set_active_tab(path);
                }
            }
            Step::Do(f) => f(world, editor),
        }
    });
    world.insert_resource(script);
}

/// The scene entity with this name.
pub fn find(world: &mut World, name: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Name)>();
    q.iter(world)
        .filter(|(e, n)| n.as_str() == name && world.get::<crate::scene_ops::InScene>(*e).is_some())
        .map(|(e, _)| e)
        .next()
}

fn translate(world: &mut World, editor: &mut Editor, name: &str, by: DVec3) {
    let Some(e) = find(world, name) else { return };
    let Some(before) = world.get::<Transform>(e).copied() else {
        return;
    };
    let mut after = before;
    after.translation += by;
    editor::apply(
        world,
        editor,
        crate::undo::Command::Component {
            entity: e,
            name: "Transform".into(),
            before: serde_json::to_value(before).ok(),
            after: serde_json::to_value(after).ok(),
        },
    );
    editor.history.interaction += 1;
}

/// The gallery tour: overview, selection with each gizmo, the inspector on a light, editing
/// with undo, a module demo, play and stop, and saving.
pub fn gallery(dir: impl Into<PathBuf>) -> ShotScript {
    let overview_cam = (DVec3::new(9.5, 6.0, 9.0), DVec3::new(-0.5, 0.6, -2.0));
    let steps = vec![
        Step::Camera(overview_cam.0, overview_cam.1),
        Step::Wait(6),
        Step::Shot("01_editor_overview"),
        Step::Select("Crate 6"),
        Step::Tool(Tool::Move),
        Step::Wait(3),
        Step::Shot("02_select_move_gizmo"),
        Step::Select("Barrel"),
        Step::Tool(Tool::Rotate),
        Step::Wait(3),
        Step::Shot("03_rotate_gizmo_and_details"),
        Step::Select("Lamp"),
        Step::Tool(Tool::Scale),
        Step::Do(Box::new(|world, editor| {
            // Unfold the lamp post in the outliner by selecting through it.
            let _ = world;
            editor.local_space = true;
        })),
        Step::Wait(3),
        Step::Shot("04_light_inspector_scale_gizmo"),
        // Edit, then undo.
        Step::Select("Boulder"),
        Step::Tool(Tool::Move),
        Step::Do(Box::new(|world, editor| {
            translate(world, editor, "Boulder", DVec3::new(2.5, 0.0, 1.0));
        })),
        Step::Tab(Tab::History),
        Step::Wait(3),
        Step::Shot("05_moved_boulder_history"),
        Step::Do(Box::new(editor::undo)),
        Step::Wait(3),
        Step::Shot("06_after_undo"),
        // A module demo placed as one object.
        Step::Do(Box::new(|world, editor| {
            editor::create(
                world,
                editor,
                Create::Demo("physics"),
                DVec3::new(0.0, 0.0, 26.0),
            );
        })),
        Step::Tab(Tab::Content),
        Step::Camera(DVec3::new(18.0, 14.0, 48.0), DVec3::new(0.0, 1.0, 26.0)),
        Step::Wait(8),
        Step::Shot("07_physics_demo_placed"),
        // Play: crates and the ball are physics bodies.
        Step::Select(""),
        Step::Camera(overview_cam.0, overview_cam.1),
        Step::Do(Box::new(|world, editor| {
            translate(world, editor, "Crate 6", DVec3::new(0.0, 1.5, 0.0));
            editor::play(world, editor);
        })),
        Step::Tab(Tab::Console),
        Step::Wait(40),
        Step::Shot("08_playing"),
        Step::Do(Box::new(editor::stop)),
        Step::Wait(4),
        Step::Shot("09_stopped_restored"),
        Step::Do(Box::new(|world, editor| {
            editor::save_scene(world, editor, "scenes/courtyard.scene.json");
        })),
        Step::Select("Crate stack"),
        Step::Tab(Tab::Content),
        Step::Wait(3),
        Step::Shot("10_saved_scene"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 2's features: box select, copy and paste, prefabs.
pub fn round2(dir: impl Into<PathBuf>) -> ShotScript {
    let overview_cam = (DVec3::new(9.5, 6.0, 9.0), DVec3::new(-0.5, 0.6, -2.0));
    let (from, to) = (egui::pos2(690.0, 290.0), egui::pos2(1000.0, 480.0));
    let steps = vec![
        Step::Camera(overview_cam.0, overview_cam.1),
        Step::Wait(6),
        // Box select: the box as it is dragged, then what it selected.
        Step::Do(Box::new(move |world, editor| {
            editor.box_start = Some(from);
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::PointerMoved(to));
        })),
        Step::Wait(2),
        Step::Shot("11_box_select_drag"),
        Step::Do(Box::new(move |world, editor| {
            editor.box_start = None;
            if let Some(view) = editor.view {
                let area = egui::Rect::from_two_pos(from, to);
                editor.selection = crate::viewport::entities_in_box(world, &view, area);
            }
        })),
        Step::Wait(3),
        Step::Shot("12_box_selected"),
        // Copy and paste the barrel, then move the copy aside.
        Step::Select("Barrel"),
        Step::Do(Box::new(|world, editor| {
            editor::copy_selection(world, editor);
            editor::paste(world, editor);
            move_selection(world, editor, DVec3::new(-1.3, 0.0, 1.0));
        })),
        Step::Tab(Tab::History),
        Step::Wait(3),
        Step::Shot("13_copy_paste"),
        // Prefabs: save the lamp post, place two more, change one, apply to all.
        Step::Do(Box::new(|world, editor| {
            if let Some(post) = find(world, "Lamp post") {
                crate::prefab::create(world, editor, post);
                let path = crate::prefab::path_for("Lamp post");
                for at in [DVec3::new(-3.0, 0.0, 2.5), DVec3::new(0.5, 0.0, 4.0)] {
                    crate::prefab::place(world, editor, &path, None, None);
                    move_selection_to(world, editor, at);
                }
            }
        })),
        Step::Select(""),
        Step::Tab(Tab::Content),
        Step::Wait(4),
        Step::Shot("14_prefab_instances"),
        Step::Do(Box::new(|world, editor| {
            // The original post (still where the starter scene put it): a blue, bigger lamp.
            let mut q = world.query::<(Entity, &Name, &Transform, &Children)>();
            let original = q
                .iter(world)
                .find(|(_, n, t, _)| {
                    n.as_str() == "Lamp post" && (t.translation.x - 2.5).abs() < 0.01
                })
                .map(|(e, _, _, c)| (e, c.iter().next()));
            let Some((post, Some(lamp))) = original else {
                return;
            };
            if let Some(mut light) = world.get_mut::<PointLight>(lamp) {
                light.color = [0.35, 0.6, 1.0];
            }
            if let Some(mut t) = world.get_mut::<Transform>(lamp) {
                t.scale = Vec3::splat(1.8);
            }
            editor.select(Some(post));
            crate::prefab::apply_all(world, editor, post);
        })),
        Step::Tab(Tab::History),
        Step::Wait(4),
        Step::Shot("15_prefab_applied"),
    ];
    ShotScript::new(dir, steps)
}

/// Move every selected entity by `by` (one undo step per entity is fine for scripts).
fn move_selection(world: &mut World, editor: &mut Editor, by: DVec3) {
    for e in editor.selection.clone() {
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation += by;
        }
    }
}

/// Put the selected entities at `at` across the ground, keeping their height.
fn move_selection_to(world: &mut World, editor: &mut Editor, at: DVec3) {
    for e in editor.selection.clone() {
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation.x = at.x;
            t.translation.z = at.z;
        }
    }
}

/// Round 3: a landscape, sculpted and painted.
pub fn round3(dir: impl Into<PathBuf>) -> ShotScript {
    let cam = (DVec3::new(42.0, 16.0, -46.0), DVec3::new(-8.0, 2.0, -6.0));
    let steps = vec![
        Step::Camera(cam.0, cam.1),
        Step::Do(Box::new(crate::landscape::create)),
        Step::Select(""),
        Step::Wait(14),
        Step::Shot("16_landscape_created"),
        // A hill behind the courtyard.
        Step::Do(Box::new(|world, editor| {
            // Dabs in one frame all see the ground as it was, so each one starts where the
            // last one left off (the live brush gets that from the ground itself).
            for k in 0..14 {
                let at = DVec3::new(-22.0, 0.8 * k as f64, -24.0);
                sculpt(world, editor, at, 14.0, 0.8, SculptOp::Raise);
            }
        })),
        // Far enough apart in time to be separate undo steps.
        Step::Wait(16),
        // A trench down the right side.
        Step::Do(Box::new(|world, editor| {
            for pass in 0..4 {
                for i in 0..=24 {
                    let t = i as f64 / 24.0;
                    let at = DVec3::new(16.0 + 6.0 * t, -0.6 * pass as f64, -24.0 + 40.0 * t);
                    sculpt(world, editor, at, 3.5, 0.6, SculptOp::Lower);
                }
            }
        })),
        Step::Wait(16),
        // A dirt path from the courtyard to the hill, and sand around the trench.
        Step::Do(Box::new(|world, editor| {
            for i in 0..=30 {
                let t = i as f64 / 30.0;
                let at = DVec3::new(
                    -6.0 - 14.0 * t,
                    0.0,
                    -2.0 - 18.0 * t + 6.0 * (t * 3.0).sin(),
                );
                sculpt(world, editor, at, 2.2, 1.0, SculptOp::Paint("dirt".into()));
            }
            for i in 0..=12 {
                let t = i as f64 / 12.0;
                let at = DVec3::new(16.0 + 6.0 * t, 0.0, -24.0 + 40.0 * t);
                sculpt(world, editor, at, 7.0, 1.0, SculptOp::Paint("sand".into()));
            }
        })),
        Step::Tool(Tool::Sculpt),
        Step::Do(Box::new(|world, _| {
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::PointerMoved(egui::pos2(640.0, 520.0)));
        })),
        Step::Tab(Tab::History),
        Step::Wait(14),
        Step::Do(Box::new(|world, editor| {
            let fog = world.resource::<FogSettings>();
            editor.info(
                editor::now(world),
                format!("fog density {} at {} m", fog.density, fog.base_height),
            );
            let ground = world.resource::<engine::world::Ground>().0.clone();
            for (what, x, z) in [
                ("hill", -22.0, -24.0),
                ("trench", 19.0, -4.0),
                ("pad", 5.0, 10.0),
            ] {
                let h = ground
                    .sample(DVec3::new(x, 0.0, z))
                    .map_or(f64::NAN, |s| s.height);
                editor.info(
                    editor::now(world),
                    format!("ground at the {what}: {h:.2} m"),
                );
            }
        })),
        Step::Shot("17_sculpted_and_painted"),
        Step::Do(Box::new(editor::undo)),
        Step::Wait(14),
        Step::Shot("18_undo_paint"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 4: models from the asset folder, placed by click and by drag, saved and reopened.
pub fn round4(dir: impl Into<PathBuf>) -> ShotScript {
    const HORSE: &str = "fetched/anim/animals/horse/Horse.gltf";
    const CAR: &str = "fetched/anim/vehicles/car_concept.glb";
    const WALKER: &str = "fetched/anim/characters/walker.glb";
    const SCENE: &str = "scenes/round4_models.scene.json";
    let steps = vec![
        Step::Camera(DVec3::new(9.0, 3.2, 13.0), DVec3::new(2.0, 0.8, 2.0)),
        Step::Select(""),
        Step::Tab(Tab::Content),
        Step::Do(Box::new(|world, editor| {
            crate::models::place(world, editor, CAR, DVec3::new(5.0, 0.0, 0.0));
            crate::models::place(world, editor, WALKER, DVec3::new(0.5, 0.0, 4.0));
        })),
        // Textures stream in over a few frames.
        Step::Wait(12),
        // Drag the horse in: a payload held over the scene view, then released.
        Step::Do(Box::new(|world, _| {
            let ctx = world.resource::<crate::egui_bridge::Egui>().ctx.clone();
            egui::DragAndDrop::set_payload(&ctx, crate::models::Dragged::Model(HORSE.into()));
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::PointerMoved(egui::pos2(560.0, 470.0)));
        })),
        Step::Wait(3),
        Step::Shot("19_drag_model"),
        Step::Do(Box::new(|world, _| {
            let mut input = world.resource_mut::<crate::egui_bridge::EguiInput>();
            input.injected.push(egui::Event::PointerButton {
                pos: egui::pos2(560.0, 470.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
        })),
        Step::Wait(14),
        Step::Shot("20_models_placed"),
        // The car's file changes on disk: the editor notices and rebuilds it in place.
        Step::Do(Box::new(|world, _| {
            let root = world
                .resource::<engine::assets::AssetServer>()
                .root()
                .join(CAR);
            if let Ok(file) = std::fs::File::options().append(true).open(root) {
                let _ = file.set_modified(std::time::SystemTime::now());
            }
        })),
        Step::Wait(40),
        // A file dragged from the desktop onto the scene view: copied in and placed where it
        // lands.
        Step::Do(Box::new(|world, _| {
            let root = world.resource::<engine::assets::AssetServer>().root();
            let downloads = std::env::temp_dir().join("Downloads");
            let _ = std::fs::create_dir_all(&downloads);
            let source = downloads.join("Lifter.glb");
            let _ = std::fs::copy(root.join("fetched/anim/characters/lifter.glb"), &source);
            world.write_message(engine::input::FileDrop::Hovered(source));
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::PointerMoved(egui::pos2(900.0, 520.0)));
        })),
        Step::Wait(3),
        Step::Shot("21_drop_file"),
        Step::Do(Box::new(|world, _| {
            let source = std::env::temp_dir().join("Downloads/Lifter.glb");
            world.write_message(engine::input::FileDrop::Dropped(source));
        })),
        Step::Wait(30),
        Step::Shot("21_imported"),
        // Save, clear, and open the scene again: the models come back from their asset keys.
        Step::Do(Box::new(|world, editor| {
            editor::save_scene(world, editor, SCENE);
            editor::new_scene(world, editor);
        })),
        Step::Wait(4),
        Step::Do(Box::new(|world, editor| {
            editor::load_scene(world, editor, SCENE);
            let mut q = world.query_filtered::<(), (
                With<crate::scene_ops::InScene>,
                With<engine::render::MeshRenderer>,
            )>();
            let meshes = q.iter(world).count();
            editor.info(
                editor::now(world),
                format!("reopened {SCENE}: {meshes} mesh entities"),
            );
        })),
        Step::Tab(Tab::Console),
        Step::Wait(14),
        Step::Shot("22_reopened"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 5: FBX import beside the glTF original, import settings, Blender-style scale fix.
pub fn round5(dir: impl Into<PathBuf>) -> ShotScript {
    const CAR: &str = "fetched/anim/vehicles/car_concept.glb";
    fn drop_file(at: egui::Pos2, path: &'static str) -> Vec<Step> {
        vec![
            Step::Do(Box::new(move |world, _| {
                world
                    .resource_mut::<crate::egui_bridge::EguiInput>()
                    .injected
                    .push(egui::Event::PointerMoved(at));
            })),
            Step::Wait(2),
            Step::Do(Box::new(move |world, _| {
                let source = std::env::var("ROUND5_FILES").unwrap_or_default();
                world.write_message(engine::input::FileDrop::Dropped(
                    PathBuf::from(source).join(path),
                ));
            })),
            Step::Wait(2),
        ]
    }
    let mut steps = vec![
        Step::Camera(DVec3::new(10.0, 4.0, 14.0), DVec3::new(1.0, 0.6, 3.0)),
        Step::Select(""),
        Step::Tab(Tab::Console),
        Step::Do(Box::new(|world, editor| {
            crate::models::place(world, editor, CAR, DVec3::new(-1.0, 0.0, 6.0));
        })),
    ];
    steps.extend(drop_file(egui::pos2(900.0, 470.0), "car/Sports Car.fbx"));
    steps.extend(drop_file(egui::pos2(470.0, 560.0), "horse/Horse.fbx"));
    steps.extend([
        Step::Do(Box::new(|world, editor| {
            let mut q = world.query_filtered::<(Entity, &crate::models::Model), ()>();
            let car = q
                .iter(world)
                .find(|(_, m)| m.path.ends_with("Sports Car.glb"))
                .map(|(e, _)| e);
            editor.selection = car.into_iter().collect();
        })),
        Step::Wait(40),
        Step::Shot("23_fbx_imported"),
        // The settings panel: scale the imported horse up, apply, reimport.
        Step::Do(Box::new(|world, editor| {
            let root = world.resource::<engine::assets::AssetServer>().root();
            let key = "imported/horse/Horse.glb";
            if let Some(mut settings) = crate::import::settings_for(&root, key) {
                settings.scale = 1.4;
                let _ = crate::import::save_settings(&root, key, &settings);
            }
            crate::models::reimport(world, editor, key);
            let mut q = world.query_filtered::<(Entity, &crate::models::Model), ()>();
            editor.selection = q
                .iter(world)
                .filter(|(_, m)| m.path == key)
                .map(|(e, _)| e)
                .collect();
        })),
        Step::Wait(30),
        Step::Shot("24_import_settings"),
    ]);
    ShotScript::new(dir, steps)
}

/// Round 6: rigs. The glTF horse and the same horse converted from FBX (skin and takes) play
/// in edit mode; a clip file dragged onto a Rocketbox character makes it walk; the clip picker
/// switches the FBX horse to its trot; the scene saves and reopens with its rigs playing.
pub fn round6(dir: impl Into<PathBuf>) -> ShotScript {
    const HORSE: &str = "fetched/anim/animals/horse/Horse.gltf";
    const WALKER: &str = "fetched/anim/characters/walker.glb";
    const CLIP: &str = "fetched/anim/clips/m_walk_neutral_01.glb";
    const FBX_HORSE: &str = "imported/horse/Horse.glb";
    const SCENE: &str = "scenes/round6_rigs.scene.json";
    fn find(world: &mut World, key: &str) -> Option<Entity> {
        let mut q = world.query::<(Entity, &crate::models::Model)>();
        q.iter(world).find(|(_, m)| m.path == key).map(|(e, _)| e)
    }
    /// Switch the rig `key` to its clip `clip`, through the history like the clip picker.
    fn play(world: &mut World, editor: &mut Editor, key: &str, clip: &str) {
        let Some(rig) = find(world, key) else {
            return;
        };
        let Some(before) = world.get::<engine_anim::AnimatorSettings>(rig).cloned() else {
            return;
        };
        let mut after = before.clone();
        if let Some((id, _)) = before.graph.split_once('#') {
            after.graph = format!("{id}#{clip}");
        }
        editor::apply(
            world,
            editor,
            crate::undo::Command::Component {
                entity: rig,
                name: "AnimatorSettings".into(),
                before: serde_json::to_value(&before).ok(),
                after: serde_json::to_value(&after).ok(),
            },
        );
    }
    /// Where the walker's chest is on screen.
    fn walker_on_screen(world: &mut World, editor: &Editor) -> egui::Pos2 {
        let at = find(world, WALKER)
            .and_then(|e| world.get::<GlobalTransform>(e))
            .map_or(DVec3::ZERO, |g| g.translation());
        editor
            .view
            .and_then(|v| v.project(at + DVec3::Y * 1.1))
            .unwrap_or(egui::pos2(640.0, 400.0))
    }
    let steps = vec![
        Step::Camera(DVec3::new(0.3, 1.9, 6.2), DVec3::new(0.0, 0.8, 0.0)),
        Step::Select(""),
        Step::Tab(Tab::Console),
        Step::Do(Box::new(|world, editor| {
            crate::models::place(world, editor, HORSE, DVec3::new(-2.0, 0.0, 0.0));
            crate::models::place(world, editor, WALKER, DVec3::new(0.0, 0.0, 1.2));
            // The FBX horse comes in as a file dropped from the desktop.
            let source = std::env::var("ROUND6_FILES").unwrap_or_default();
            crate::import::import_and_place(
                world,
                editor,
                &PathBuf::from(source).join("horse/Horse.fbx"),
                Some(DVec3::new(2.0, 0.0, 0.0)),
            );
            // Both horses walk, in step: the converted one should move like the original.
            play(world, editor, FBX_HORSE, "Armature|Walk");
            editor.selection = find(world, FBX_HORSE).into_iter().collect();
        })),
        Step::Wait(40),
        Step::Shot("25_rigs_playing"),
        Step::Tab(Tab::Content),
        // Drag the walk clip from Content onto the standing character.
        Step::Do(Box::new(|world, editor| {
            let at = walker_on_screen(world, editor);
            let ctx = world.resource::<crate::egui_bridge::Egui>().ctx.clone();
            egui::DragAndDrop::set_payload(&ctx, crate::models::Dragged::Model(CLIP.into()));
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::PointerMoved(at));
        })),
        Step::Wait(3),
        Step::Shot("26_drag_clip"),
        Step::Do(Box::new(|world, editor| {
            let at = walker_on_screen(world, editor);
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
        })),
        Step::Wait(2),
        Step::Do(Box::new(|world, editor| {
            editor.selection = find(world, WALKER).into_iter().collect();
        })),
        Step::Tab(Tab::Console),
        Step::Wait(30),
        Step::Shot("27_clip_dropped"),
        // The clip picker: the FBX horse trots.
        Step::Do(Box::new(|world, editor| {
            play(world, editor, FBX_HORSE, "Armature|Trot");
            editor.selection = find(world, FBX_HORSE).into_iter().collect();
        })),
        Step::Wait(17),
        Step::Shot("28_trot"),
        // Save, clear, reopen: the rigs come back from their files, still playing their clips.
        Step::Do(Box::new(|world, editor| {
            editor::save_scene(world, editor, SCENE);
            editor::new_scene(world, editor);
        })),
        Step::Wait(4),
        Step::Do(Box::new(|world, editor| {
            editor::load_scene(world, editor, SCENE);
            editor.selection = find(world, WALKER).into_iter().collect();
        })),
        Step::Wait(30),
        Step::Shot("29_reopened"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 7: the animation timeline. A Rocketbox walker plays a walk clip in place; the clip
/// is scrubbed to four moments of one stride (a filmstrip); the horse behind keeps walking.
pub fn round7(dir: impl Into<PathBuf>) -> ShotScript {
    const WALKER: &str = "fetched/anim/characters/walker.glb";
    const CLIP: &str = "fetched/anim/clips/m_walk_neutral_01.glb";
    const HORSE: &str = "fetched/anim/animals/horse/Horse.gltf";
    fn find(world: &mut World, key: &str) -> Option<Entity> {
        let mut q = world.query::<(Entity, &crate::models::Model)>();
        q.iter(world).find(|(_, m)| m.path == key).map(|(e, _)| e)
    }
    fn scrub_to(secs: f32) -> Step {
        Step::Do(Box::new(move |world, _| {
            if let Some(walker) = find(world, WALKER) {
                crate::rigs::scrub(world, walker, secs);
            }
        }))
    }
    let mut steps = vec![
        // From the side, so the stride reads.
        Step::Camera(DVec3::new(3.4, 1.2, 0.3), DVec3::new(0.0, 0.9, 0.3)),
        Step::Select(""),
        Step::Tab(Tab::Console),
        Step::Do(Box::new(|world, editor| {
            crate::models::place(world, editor, WALKER, DVec3::ZERO);
            crate::models::place(world, editor, HORSE, DVec3::new(0.0, 0.0, -3.0));
            if let Some(walker) = find(world, WALKER) {
                crate::rigs::add_clip_file(world, editor, walker, CLIP);
            }
        })),
        Step::Wait(4),
        Step::Do(Box::new(|world, editor| {
            if let Some(walker) = find(world, WALKER) {
                crate::rigs::play_in_place(world, editor, walker, true);
                editor.selection = vec![walker];
            }
        })),
        Step::Wait(30),
        Step::Shot("30_in_place_playing"),
    ];
    for (secs, name) in [
        (0.0, "31_scrub_a"),
        (0.25, "31_scrub_b"),
        (0.5, "31_scrub_c"),
        (0.75, "31_scrub_d"),
    ] {
        steps.extend([scrub_to(secs), Step::Wait(6), Step::Shot(name)]);
    }
    ShotScript::new(dir, steps)
}

/// Round 8: the Content panel's model grid with thumbnails drawn on a worker thread.
pub fn round8(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Camera(DVec3::new(9.0, 3.2, 13.0), DVec3::new(2.0, 0.8, 2.0)),
        Step::Select(""),
        // A taller Content panel, as one would drag it while browsing assets.
        Step::Do(Box::new(|world, _| {
            world.insert_resource(crate::ui::EditorDock(crate::ui::layout(0.45)));
        })),
        Step::Tab(Tab::Content),
        // Every model in the asset folder is drawn once; later sessions read the cache.
        Step::Wait(60),
        Step::Shot("34_content_thumbnails"),
        Step::Do(Box::new(|world, _| {
            if let Some(mut thumbs) = world.get_resource_mut::<crate::thumbs::Thumbs>() {
                thumbs.tile = 120.0;
            }
        })),
        Step::Wait(4),
        Step::Shot("35_large_thumbnails"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 9: selection outlines. A rig, a model behind a wall, a parent with children and a
/// multiple selection.
pub fn round9(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Camera(DVec3::new(5.5, 2.6, 7.5), DVec3::new(-0.5, 0.9, 0.0)),
        Step::Tab(Tab::Inspector),
        Step::Do(Box::new(|world, editor| {
            crate::models::place(
                world,
                editor,
                "fetched/anim/animals/horse/Horse.gltf",
                DVec3::new(-1.0, 0.0, 1.0),
            );
            crate::models::place(
                world,
                editor,
                "fetched/anim/characters/walker.glb",
                DVec3::new(-1.5, 0.0, -8.0),
            );
        })),
        Step::Select("Horse"),
        Step::Wait(30),
        Step::Shot("36_outline_rig"),
        // The walker stands behind the back wall: a faint line shows where.
        Step::Camera(DVec3::new(0.8, 1.7, -1.5), DVec3::new(-1.5, 1.0, -8.0)),
        Step::Select("walker"),
        Step::Wait(30),
        Step::Shot("37_outline_behind_wall"),
        // A parent outlines its children with it.
        Step::Camera(DVec3::new(3.5, 3.0, 4.5), DVec3::new(-2.5, 0.8, -3.5)),
        Step::Select("Crate stack"),
        Step::Wait(30),
        Step::Shot("38_outline_children"),
        // Several selected: the active one (picked last) is lighter.
        Step::Camera(DVec3::new(6.0, 4.0, 8.0), DVec3::new(-0.5, 0.6, -1.0)),
        Step::Do(Box::new(|world, editor| {
            editor.selection = ["Barrel", "Boulder", "Lamp post", "Horse"]
                .into_iter()
                .filter_map(|name| find(world, name))
                .collect();
        })),
        Step::Wait(30),
        Step::Shot("39_outline_multiple"),
        Step::Select("Horse"),
        Step::Camera(DVec3::new(4.0, 2.2, 5.5), DVec3::new(-1.0, 0.9, 0.5)),
        Step::Do(Box::new(editor::play)),
        Step::Wait(60),
        Step::Shot("40_outline_playing"),
        Step::Do(Box::new(editor::stop)),
    ];
    ShotScript::new(dir, steps)
}

/// Round 10: a camera's preview, pinned while the horse is selected, then piloted.
pub fn round10(dir: impl Into<PathBuf>) -> ShotScript {
    let shot_from =
        Transform::from_xyz(5.5, 1.6, 5.0).looking_at(DVec3::new(-1.0, 0.9, 0.5), Vec3::Y);
    let steps = vec![
        Step::Camera(DVec3::new(-7.0, 4.5, 9.0), DVec3::new(1.5, 0.8, 0.5)),
        Step::Tab(Tab::Inspector),
        Step::Do(Box::new(move |world, editor| {
            crate::models::place(
                world,
                editor,
                "fetched/anim/animals/horse/Horse.gltf",
                DVec3::new(-1.0, 0.0, 1.0),
            );
            let camera = editor::create(world, editor, editor::Create::Camera, DVec3::ZERO);
            if let Some(mut t) = world.get_mut::<Transform>(camera) {
                *t = shot_from;
            }
            editor.select(Some(camera));
        })),
        Step::Wait(40),
        Step::Shot("41_camera_preview"),
        // A longer lens shows at once.
        Step::Do(Box::new(|world, editor| {
            if let Some(e) = editor.primary()
                && let Some(mut c) = world.get_mut::<Camera>(e)
            {
                c.projection = Projection::Perspective {
                    fov_y_deg: 28.0,
                    near: 0.05,
                };
            }
        })),
        Step::Wait(20),
        Step::Shot("42_camera_preview_long_lens"),
        // Pinned, it stays while the horse is selected.
        Step::Do(Box::new(|world, editor| {
            let camera = editor.primary();
            world
                .resource_mut::<crate::camera_preview::CameraPreview>()
                .pinned = camera;
        })),
        Step::Select("Horse"),
        Step::Wait(20),
        Step::Shot("43_camera_preview_pinned"),
        // Pilot: the view looks through the camera, and flying moves it.
        Step::Select("Camera"),
        Step::Do(Box::new(|world, editor| {
            world
                .resource_mut::<crate::camera_preview::CameraPreview>()
                .pinned = None;
            if let Some(camera) = editor.primary() {
                crate::camera_preview::start_pilot(world, editor, camera);
            }
        })),
        Step::Wait(20),
        Step::Shot("44_pilot_through_camera"),
        Step::Camera(DVec3::new(2.5, 1.2, 3.5), DVec3::new(-1.0, 1.0, 0.5)),
        Step::Wait(20),
        Step::Shot("45_pilot_moved_in"),
        Step::Do(Box::new(|world, editor| {
            crate::camera_preview::stop_pilot(world, editor);
        })),
        Step::Camera(DVec3::new(-7.0, 4.5, 9.0), DVec3::new(1.5, 0.8, 0.5)),
        Step::Wait(30),
        Step::Shot("46_after_eject"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 11: four texture sets from different tools (a folder dropped on the editor) become
/// materials, then go onto the courtyard. `ROUND11_SETS` is the folder.
pub fn round11(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Camera(DVec3::new(7.5, 3.2, 8.5), DVec3::new(-1.0, 0.8, -1.5)),
        Step::Select(""),
        Step::Do(Box::new(|world, editor| {
            let sphere = editor::shape_presets()
                .into_iter()
                .find(|(name, _)| *name == "Sphere")
                .map(|(name, shape)| editor::Create::Shape(name, shape));
            if let Some(what) = sphere {
                let e = editor::create(world, editor, what, DVec3::new(0.5, 0.0, 1.5));
                if let Some(mut t) = world.get_mut::<Transform>(e) {
                    t.translation.y = 0.8;
                    t.scale = Vec3::splat(1.6);
                }
            }
            let cube = editor::shape_presets()
                .into_iter()
                .find(|(name, _)| *name == "Cube")
                .map(|(name, shape)| editor::Create::Shape(name, shape));
            if let Some(what) = cube {
                let e = editor::create(world, editor, what, DVec3::new(-1.2, 0.0, 1.0));
                if let Some(mut t) = world.get_mut::<Transform>(e) {
                    t.translation.y = 0.5;
                }
            }
            editor.select(None);
        })),
        Step::Wait(30),
        Step::Shot("47_before_materials"),
        // The folder of texture sets, dropped on the editor.
        Step::Do(Box::new(|world, editor| {
            let source = PathBuf::from(std::env::var("ROUND11_SETS").unwrap_or_default());
            crate::import::import_paths(world, editor, &[source], None, None);
            editor.browser.search = "materials/".into();
            world.insert_resource(crate::ui::EditorDock(crate::ui::layout(0.5)));
        })),
        Step::Tab(Tab::Content),
        Step::Wait(80),
        Step::Shot("48_texture_sets_to_materials"),
        Step::Tab(Tab::Console),
        Step::Wait(4),
        Step::Shot("49_what_each_set_became"),
        // Onto the courtyard: one each, and one on all six crates from the selection.
        Step::Do(Box::new(|world, editor| {
            world.insert_resource(crate::ui::EditorDock(crate::ui::default_layout()));
            for (material, object) in [
                ("ground054", "Courtyard floor"),
                ("cliff_rock", "Back wall"),
                ("cliff_rock", "Side wall"),
                ("mud_wet_ukmkdc2", "Ramp"),
                ("rock_face", "Sphere"),
                ("rock_face", "Cube"),
                ("rock_face", "Barrel"),
            ] {
                let key = format!("imported/materials/{material}/{material}.material.gltf");
                if let Some(e) = find(world, object) {
                    crate::materials::apply(world, editor, &key, &[e]);
                }
            }
            editor.selection = find(world, "Crate stack").into_iter().collect();
            let crates = crate::materials::selected_meshes(world, editor);
            crate::materials::apply(
                world,
                editor,
                "imported/materials/rock_face/rock_face.material.gltf",
                &crates,
            );
        })),
        Step::Tab(Tab::History),
        Step::Wait(60),
        Step::Shot("50_materials_on_the_courtyard"),
        Step::Camera(DVec3::new(-1.2, 1.3, -1.6), DVec3::new(-2.5, 0.9, -3.5)),
        Step::Wait(20),
        Step::Shot("52_crates_close"),
        Step::Select("Sphere"),
        Step::Camera(DVec3::new(3.0, 1.6, 3.6), DVec3::new(0.3, 0.8, 1.2)),
        Step::Tab(Tab::Content),
        Step::Wait(30),
        Step::Shot("51_close_up"),
    ];
    ShotScript::new(dir, steps)
}

/// The well model round 12 imports.
const WELL: &str = "imported/stonewell/StoneWell.glb";

/// The well's import settings as saved.
fn well_settings(world: &World) -> crate::import::ImportSettings {
    let root = world
        .get_resource::<engine::assets::AssetServer>()
        .map(|s| s.root())
        .unwrap_or_default();
    crate::import::settings_for(&root, WELL).unwrap_or_default()
}

/// Round 12: a model's materials find their textures by name. `ROUND12_MODEL` is a folder
/// holding `StoneWell.fbx` (named materials, no textures, as Blender exports for Substance
/// Painter) and `Textures/StoneWell_<material>_<map>` texture sets.
pub fn round12(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Camera(DVec3::new(5.2, 2.9, 6.4), DVec3::new(1.6, 1.0, 1.8)),
        Step::Select(""),
        // The folder dropped on the editor; then the well the way the file alone draws it.
        Step::Do(Box::new(|world, editor| {
            let folder = PathBuf::from(std::env::var("ROUND12_MODEL").unwrap_or_default());
            crate::import::import_paths(
                world,
                editor,
                &[folder],
                Some(DVec3::new(1.6, 0.0, 1.8)),
                None,
            );
            let mut settings = well_settings(world);
            settings.materials.clear();
            settings.summary = settings
                .summary
                .split("; ")
                .next()
                .unwrap_or_default()
                .into();
            editor.browser.search = "stonewell".into();
            crate::import::save_remaps(world, editor, WELL, &settings);
        })),
        Step::Tab(Tab::Console),
        Step::Wait(60),
        Step::Shot("53_as_the_file_has_it"),
        // Search and remap: the Painter texture sets beside it, by material name.
        Step::Do(Box::new(|world, editor| {
            let settings = well_settings(world);
            crate::import::search_textures(world, editor, WELL, settings);
        })),
        Step::Wait(80),
        Step::Shot("54_textures_found_by_name"),
        // A remap by hand in the Details list: the cobbles get round 11's ground.
        Step::Do(Box::new(|world, editor| {
            let ground = "imported/materials/ground054/ground054.material.gltf";
            let mut settings = well_settings(world);
            settings.materials.insert("Cobbles".into(), ground.into());
            crate::import::save_remaps(world, editor, WELL, &settings);
        })),
        Step::Tab(Tab::History),
        Step::Wait(60),
        Step::Shot("55_remapped_by_hand"),
        Step::Camera(DVec3::new(3.2, 1.9, 3.9), DVec3::new(1.6, 1.0, 1.8)),
        Step::Tab(Tab::Content),
        Step::Wait(30),
        Step::Shot("56_close_up"),
    ];
    ShotScript::new(dir, steps)
}

/// Where round 13's wells stand: a box collider, convex parts.
const BOX_WELL: DVec3 = DVec3::new(2.4, 0.0, 2.2);
const PARTS_WELL: DVec3 = DVec3::new(-1.2, 0.0, 2.6);

/// Round 13: colliders that fit a model. Two copies of round 12's well (`ROUND12_MODEL`),
/// one made solid with a box, one with convex parts; balls dropped into each in play.
pub fn round13(dir: impl Into<PathBuf>) -> ShotScript {
    fn well(world: &mut World, editor: &mut Editor, kind: &str, at: DVec3, name: &'static str) {
        let mut settings = well_settings(world);
        settings.collider = kind.into();
        let root = world
            .get_resource::<engine::assets::AssetServer>()
            .map(|s| s.root())
            .unwrap_or_default();
        crate::import::save_settings(&root, WELL, &settings).ok();
        if let Some(e) = crate::models::place(world, editor, WELL, at) {
            world.entity_mut(e).insert(Name::new(name));
            crate::inspector::add_physics(world, editor, e, false);
        }
    }
    fn balls(world: &mut World, editor: &mut Editor, at: DVec3) {
        let sphere = editor::shape_presets()
            .into_iter()
            .find(|(name, _)| *name == "Sphere");
        for (i, (dx, dz)) in [(-0.3, -0.15), (0.25, 0.2), (0.0, 0.35), (-0.2, 0.3)]
            .into_iter()
            .enumerate()
        {
            let Some((name, shape)) = sphere else {
                return;
            };
            let p = at + DVec3::new(dx, 1.35 + 0.25 * i as f64, dz);
            let e = editor::create(world, editor, Create::Shape(name, shape), p);
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation = p;
                t.scale = Vec3::splat(0.26);
            }
            world.entity_mut(e).insert((
                engine::world::physics::RigidBody::dynamic(),
                engine::world::physics::Collider::sphere(0.5),
            ));
        }
    }
    let steps = vec![
        Step::Camera(DVec3::new(0.7, 4.2, 8.6), DVec3::new(0.6, 0.9, 2.3)),
        Step::Select(""),
        Step::Do(Box::new(|world, editor| {
            let folder = PathBuf::from(std::env::var("ROUND12_MODEL").unwrap_or_default());
            crate::import::import_file(
                &world
                    .get_resource::<engine::assets::AssetServer>()
                    .map(|s| s.root())
                    .unwrap_or_default(),
                &folder.join("StoneWell.fbx"),
            )
            .ok();
            well(world, editor, "box", BOX_WELL, "Well (box)");
            well(
                world,
                editor,
                "convex parts",
                PARTS_WELL,
                "Well (convex parts)",
            );
            balls(world, editor, BOX_WELL);
            balls(world, editor, PARTS_WELL);
            editor.selection = ["Well (box)", "Well (convex parts)"]
                .into_iter()
                .filter_map(|n| find(world, n))
                .collect();
        })),
        Step::Tab(Tab::Console),
        Step::Wait(60),
        Step::Shot("57_box_and_convex_parts"),
        Step::Do(Box::new(editor::play)),
        Step::Wait(120),
        Step::Shot("58_balls_dropped_in"),
        Step::Do(Box::new(editor::stop)),
        Step::Select("Well (convex parts)"),
        Step::Camera(
            DVec3::new(-0.6, 2.6, 4.9),
            PARTS_WELL + DVec3::new(0.0, 0.7, 0.0),
        ),
        Step::Wait(40),
        Step::Shot("59_convex_parts_close"),
    ];
    ShotScript::new(dir, steps)
}

/// The entity called `name` under `root`.
fn find_under(world: &World, root: Entity, name: &str) -> Option<Entity> {
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        if world.get::<Name>(e).is_some_and(|n| n.as_str() == name) {
            return Some(e);
        }
        if let Some(children) = world.get::<Children>(e) {
            stack.extend(children.iter());
        }
    }
    None
}

/// Select the part called `part` of the placed well.
fn select_part(world: &mut World, editor: &mut Editor, part: &str) {
    editor.selection = find(world, "StoneWell")
        .and_then(|well| find_under(world, well, part))
        .into_iter()
        .collect();
}

/// Edit material file `key` through the history, as the Details panel does.
fn edit_material(
    world: &mut World,
    editor: &mut Editor,
    key: &str,
    change: impl FnOnce(&mut crate::material_edit::Params),
) {
    let root = world
        .get_resource::<engine::assets::AssetServer>()
        .map(|s| s.root())
        .unwrap_or_default();
    let Ok((before, _)) = crate::material_edit::read(&root, key) else {
        return;
    };
    let mut after = before.clone();
    change(&mut after);
    let (Ok(before), Ok(after)) = (serde_json::to_value(before), serde_json::to_value(after))
    else {
        return;
    };
    editor::apply(
        world,
        editor,
        crate::undo::Command::Material {
            key: key.into(),
            before,
            after,
        },
    );
    crate::material_edit::flush_all(world);
}

const STONE: &str = "imported/materials/stonewell_stone/stonewell_stone.material.gltf";

/// Round 14: materials edited in Details. Round 12's well (`ROUND12_MODEL`): its stone gets
/// tiled and toned down, and the water and bucket, which live inside the model file, are made
/// editable and turned into water and metal.
pub fn round14(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Camera(DVec3::new(4.0, 2.3, 4.7), DVec3::new(1.6, 0.8, 1.8)),
        Step::Select(""),
        // The well as round 12 left it: stone untiled, water and bucket the file's own.
        Step::Do(Box::new(|world, editor| {
            let root = world
                .get_resource::<engine::assets::AssetServer>()
                .map(|s| s.root())
                .unwrap_or_default();
            let folder = PathBuf::from(std::env::var("ROUND12_MODEL").unwrap_or_default());
            crate::import::import_file(&root, &folder.join("StoneWell.fbx")).ok();
            if let Ok((mut p, _)) = crate::material_edit::read(&root, STONE) {
                p.tiling = [1.0, 1.0];
                p.tint = [1.0; 4];
                p.normal_strength = 1.0;
                crate::material_edit::save(&root, STONE, &p).ok();
            }
            let mut settings = well_settings(world);
            settings
                .materials
                .retain(|name, _| ["Cobbles", "Stone", "Wood"].contains(&name.as_str()));
            settings.collider = "box".into();
            crate::import::save_settings(&root, WELL, &settings).ok();
            crate::models::place(world, editor, WELL, DVec3::new(1.6, 0.0, 1.8));
            select_part(world, editor, "Wall");
        })),
        Step::Tab(Tab::History),
        Step::Wait(60),
        Step::Shot("60_stone_before"),
        Step::Do(Box::new(|world, editor| {
            edit_material(world, editor, STONE, |p| {
                p.tiling = [4.0, 1.5];
                p.tint = [0.8, 0.78, 0.76, 1.0];
                p.normal_strength = 1.6;
            });
        })),
        Step::Wait(50),
        Step::Shot("61_stone_tiled"),
        // Water and bucket out of the model, then edited.
        Step::Do(Box::new(|world, editor| {
            let root = world
                .get_resource::<engine::assets::AssetServer>()
                .map(|s| s.root())
                .unwrap_or_default();
            let names = crate::remap::file_materials(&root.join(WELL));
            let index = |n: &str| names.iter().position(|m| m.name == n);
            if let Some(i) = index("Water")
                && let Some(key) = crate::material_edit::make_editable(world, editor, WELL, i)
            {
                edit_material(world, editor, &key, |p| {
                    p.tint = [0.02, 0.07, 0.08, 1.0];
                    p.roughness = 0.03;
                    p.metallic = 0.0;
                });
            }
            if let Some(i) = index("Bucket_Metal")
                && let Some(key) = crate::material_edit::make_editable(world, editor, WELL, i)
            {
                edit_material(world, editor, &key, |p| {
                    p.tint = [0.62, 0.6, 0.56, 1.0];
                    p.roughness = 0.32;
                    p.metallic = 1.0;
                });
            }
            select_part(world, editor, "Bucket");
        })),
        Step::Wait(80),
        Step::Shot("62_water_and_bucket"),
        Step::Camera(DVec3::new(2.6, 1.7, 3.4), DVec3::new(1.6, 0.7, 1.8)),
        Step::Do(Box::new(|world, editor| {
            select_part(world, editor, "Water")
        })),
        Step::Wait(40),
        Step::Shot("63_close_up"),
    ];
    ShotScript::new(dir, steps)
}

/// Imported keys of round 15's models, by file stem.
fn nature(world: &World, stem: &str) -> String {
    let root = world
        .get_resource::<engine::assets::AssetServer>()
        .map(|s| s.root())
        .unwrap_or_default();
    let folder = PathBuf::from(std::env::var("ROUND15_MODELS").unwrap_or_default());
    crate::import::import_file(&root, &folder.join(format!("{stem}.fbx"))).unwrap_or_default()
}

/// One brush stroke through `points` (x, z), as the scatter brush paints while dragging.
fn stroke(world: &mut World, editor: &mut Editor, points: &[(f64, f64)], erase: bool) {
    for &(x, z) in points {
        crate::scatter::dab(world, editor, DVec3::new(x, 0.0, z), erase);
    }
    crate::scatter::end_stroke(world, editor);
}

/// Round 15: the scatter brush. Rocks, stumps and small pines made in Blender
/// (`ROUND15_MODELS`: Rock_A/B/C, Stump, Pine .fbx and a Textures folder) painted onto the
/// ground beside the courtyard, then a patch erased.
pub fn round15(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Camera(DVec3::new(15.0, 7.5, 23.0), DVec3::new(7.0, 0.0, 9.0)),
        Step::Select(""),
        Step::Do(Box::new(|world, editor| {
            let rocks: Vec<String> = ["Rock_A", "Rock_B", "Rock_C"]
                .iter()
                .map(|s| nature(world, s))
                .collect();
            nature(world, "Stump");
            nature(world, "Pine");
            editor.models = None;
            editor.browser.search = "imported".into();
            editor.tool = Tool::Scatter;
            editor.scatter.palette = rocks;
        })),
        Step::Tab(Tab::History),
        Step::Wait(40),
        Step::Shot("64_scatter_brush"),
        Step::Do(Box::new(|world, editor| {
            let s = &mut editor.scatter;
            s.radius = 4.5;
            s.density = 14.0;
            s.scale = [0.5, 1.5];
            s.align = true;
            s.sink = 0.08;
            let path: Vec<(f64, f64)> = (0..8)
                .map(|i| (1.5 + 2.0 * i as f64, 7.5 + (i as f64 * 0.9).sin() * 1.5))
                .collect();
            stroke(world, editor, &path, false);
            let pine = nature(world, "Pine");
            let stump = nature(world, "Stump");
            let s = &mut editor.scatter;
            s.palette = vec![pine.clone(), pine, stump];
            s.radius = 3.5;
            s.density = 9.0;
            s.scale = [0.6, 1.2];
            s.align = false;
            s.sink = 0.02;
            let path: Vec<(f64, f64)> = (0..6).map(|i| (3.0 + 2.6 * i as f64, 2.5)).collect();
            stroke(world, editor, &path, false);
        })),
        Step::Wait(90),
        Step::Shot("65_painted"),
        Step::Do(Box::new(|world, editor| {
            // Erase only the rocks: the picked models are the ones erased.
            let mut groups = world.query::<&crate::scatter::ScatterGroup>();
            editor.scatter.palette = groups
                .iter(world)
                .map(|g| g.model.clone())
                .filter(|m| m.contains("Rock_"))
                .collect();
            editor.scatter.radius = 3.0;
            stroke(world, editor, &[(9.0, 8.5), (10.0, 9.5)], true);
        })),
        Step::Wait(40),
        Step::Shot("66_patch_erased"),
        Step::Camera(DVec3::new(5.0, 1.5, 12.0), DVec3::new(10.0, 0.6, 5.0)),
        Step::Wait(40),
        Step::Shot("67_close_up"),
    ];
    ShotScript::new(dir, steps)
}

/// The corner of `name`'s mesh bounds furthest along `dir`.
fn corner(world: &mut World, name: &str, dir: DVec3) -> DVec3 {
    let e = find(world, name).expect("entity");
    crate::snap::box_corners(world, e)
        .into_iter()
        .max_by(|a, b| a.dot(dir).total_cmp(&b.dot(dir)))
        .unwrap_or_default()
}

/// Where `at` is on screen.
fn screen(editor: &Editor, at: DVec3) -> egui::Pos2 {
    editor
        .view
        .and_then(|v| v.project(at))
        .unwrap_or(egui::pos2(800.0, 450.0))
}

/// Queue input events for the next frame, as a user's hands would make them.
fn inject(world: &mut World, events: Vec<egui::Event>) {
    world
        .resource_mut::<crate::egui_bridge::EguiInput>()
        .injected
        .extend(events);
}

fn key_v(pressed: bool) -> egui::Event {
    egui::Event::Key {
        key: egui::Key::V,
        physical_key: Some(egui::Key::V),
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn button(at: egui::Pos2, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    }
}

/// Round 16: snapping. A crate's corner dragged onto another crate's corner with V held, then
/// the barrel dragged up the ramp with Ctrl+Shift, tilted to its slope.
pub fn round16(dir: impl Into<PathBuf>) -> ShotScript {
    // The front-left-bottom corner of the loose crate onto the front-right-bottom of Crate 3.
    const GRAB: DVec3 = DVec3::new(-1.0, -1.0, 1.0);
    const ONTO: DVec3 = DVec3::new(1.0, -1.0, 1.0);
    let both = egui::Modifiers {
        ctrl: true,
        shift: true,
        command: true,
        ..egui::Modifiers::NONE
    };
    let steps = vec![
        Step::Camera(DVec3::new(1.2, 2.4, 3.2), DVec3::new(-0.9, 0.5, -3.0)),
        Step::Select("Crate 6"),
        Step::Tool(Tool::Move),
        Step::Tab(Tab::History),
        Step::Do(Box::new(|world, _| {
            // Crate 6 off the stack, loose on the ground to the right.
            let e = find(world, "Crate 6").expect("crate");
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation = DVec3::new(2.9, 0.45, 1.6);
                t.rotation = Quat::from_rotation_y(0.35);
            }
        })),
        Step::Wait(30),
        Step::Do(Box::new(|world, editor| {
            let at = screen(editor, corner(world, "Crate 6", GRAB));
            inject(world, vec![egui::Event::PointerMoved(at), key_v(true)]);
        })),
        Step::Wait(4),
        Step::Shot("68_hold_v_grabs_a_corner"),
        Step::Do(Box::new(|world, editor| {
            let at = screen(editor, corner(world, "Crate 6", GRAB));
            inject(world, vec![button(at, true, egui::Modifiers::NONE)]);
        })),
        Step::Wait(2),
        Step::Do(Box::new(|world, editor| {
            // Near the other crate's corner, not on it: the snap pulls it in.
            let at = screen(editor, corner(world, "Crate 3", ONTO)) + egui::vec2(9.0, -6.0);
            inject(world, vec![egui::Event::PointerMoved(at)]);
        })),
        Step::Wait(4),
        Step::Shot("69_dragged_onto_a_corner"),
        Step::Do(Box::new(|world, editor| {
            let at = screen(editor, corner(world, "Crate 3", ONTO)) + egui::vec2(9.0, -6.0);
            inject(
                world,
                vec![button(at, false, egui::Modifiers::NONE), key_v(false)],
            );
        })),
        Step::Wait(4),
        Step::Do(Box::new(|world, _| {
            let a = corner(world, "Crate 6", GRAB);
            let b = corner(world, "Crate 3", ONTO);
            engine::core::log::info!("corner gap after the snap: {:.4} m", (a - b).length());
        })),
        Step::Camera(DVec3::new(-0.4, 1.3, -1.2), DVec3::new(-1.3, 0.4, -2.9)),
        Step::Wait(30),
        Step::Shot("70_corners_meet"),
        // Surface snap: the barrel up onto the ramp.
        Step::Camera(DVec3::new(9.5, 3.4, 3.0), DVec3::new(3.2, 0.6, -2.6)),
        Step::Select("Barrel"),
        Step::Do(Box::new(|_, editor| {
            editor.surface_align = true;
        })),
        Step::Wait(30),
        Step::Do(Box::new(move |world, editor| {
            let e = find(world, "Barrel").expect("barrel");
            let at = world
                .get::<GlobalTransform>(e)
                .map(|g| screen(editor, g.translation()))
                .unwrap_or_default();
            inject(
                world,
                vec![
                    egui::Event::PointerMoved(at),
                    egui::Event::ModifiersChanged(both),
                ],
            );
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            let e = find(world, "Barrel").expect("barrel");
            let at = world
                .get::<GlobalTransform>(e)
                .map(|g| screen(editor, g.translation()))
                .unwrap_or_default();
            inject(world, vec![button(at, true, both)]);
        })),
        Step::Wait(2),
        Step::Do(Box::new(|world, editor| {
            let ramp = find(world, "Ramp").expect("ramp");
            let at = world
                .get::<GlobalTransform>(ramp)
                .map(|g| screen(editor, g.translation() + DVec3::new(0.6, 0.0, 0.0)))
                .unwrap_or_default();
            inject(world, vec![egui::Event::PointerMoved(at)]);
        })),
        Step::Wait(4),
        Step::Shot("71_ctrl_shift_slides_onto_the_ramp"),
        Step::Do(Box::new(move |world, editor| {
            let ramp = find(world, "Ramp").expect("ramp");
            let at = world
                .get::<GlobalTransform>(ramp)
                .map(|g| screen(editor, g.translation() + DVec3::new(0.6, 0.0, 0.0)))
                .unwrap_or_default();
            inject(
                world,
                vec![
                    button(at, false, both),
                    egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                ],
            );
        })),
        Step::Select(""),
        Step::Wait(30),
        Step::Shot("72_barrel_on_the_slope"),
    ];
    ShotScript::new(dir, steps)
}

/// Click the axis widget: the end of `axis` (or the middle), as a mouse would.
fn click_axis_widget(axis: Option<Vec3>) -> Vec<Step> {
    let at = move |editor: &Editor| {
        let view = editor.view.expect("a scene view");
        let center = crate::viewport::axis_widget_center(view.screen);
        match axis {
            Some(a) => {
                let v = view.rotation.inverse() * a;
                center + egui::vec2(v.x, -v.y) * 30.0
            }
            None => center,
        }
    };
    vec![
        Step::Do(Box::new(move |world, editor| {
            let p = at(editor);
            inject(world, vec![egui::Event::PointerMoved(p)]);
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            let p = at(editor);
            inject(world, vec![button(p, true, egui::Modifiers::NONE)]);
        })),
        Step::Wait(1),
        Step::Do(Box::new(move |world, editor| {
            let p = at(editor);
            inject(world, vec![button(p, false, egui::Modifiers::NONE)]);
        })),
        Step::Wait(30),
    ]
}

/// Round 17: orthographic views from the axis widget. The courtyard in perspective, then a
/// click on the widget's Y for the top view, Z for the front, X for the right side, and the
/// middle back to perspective.
pub fn round17(dir: impl Into<PathBuf>) -> ShotScript {
    let mut steps = vec![
        Step::Camera(DVec3::new(9.0, 6.5, 9.0), DVec3::new(0.0, 0.6, -2.0)),
        Step::Select("Barrel"),
        Step::Tool(Tool::Move),
        Step::Wait(30),
        Step::Shot("73_perspective"),
    ];
    steps.extend(click_axis_widget(Some(Vec3::Y)));
    steps.push(Step::Shot("74_top"));
    steps.extend(click_axis_widget(Some(Vec3::Z)));
    steps.push(Step::Shot("75_front"));
    steps.extend(click_axis_widget(Some(Vec3::X)));
    steps.push(Step::Shot("76_right"));
    steps.extend(click_axis_widget(None));
    steps.push(Step::Shot("77_right_in_perspective"));
    ShotScript::new(dir, steps)
}

/// Finds a screen position when a scripted step runs.
type ScreenPointFn = dyn Fn(&mut World, &Editor) -> egui::Pos2 + Send + Sync;
type ScreenPoint = Box<ScreenPointFn>;

/// A primary-button drag through `points` (screen positions found when each step runs), with
/// `modifiers` held, as a hand on the mouse would make it.
fn drag(points: Vec<ScreenPoint>, modifiers: egui::Modifiers) -> Vec<Step> {
    let points: Vec<std::sync::Arc<ScreenPointFn>> =
        points.into_iter().map(std::sync::Arc::from).collect();
    let mut steps = Vec::new();
    let first = points[0].clone();
    steps.push(Step::Do(Box::new(move |world, editor| {
        let p = first(world, editor);
        inject(
            world,
            vec![
                egui::Event::PointerMoved(p),
                egui::Event::ModifiersChanged(modifiers),
            ],
        );
    })));
    steps.push(Step::Wait(3));
    let first = points[0].clone();
    steps.push(Step::Do(Box::new(move |world, editor| {
        let p = first(world, editor);
        inject(world, vec![button(p, true, modifiers)]);
    })));
    steps.push(Step::Wait(2));
    for point in points.iter().skip(1) {
        let point = point.clone();
        steps.push(Step::Do(Box::new(move |world, editor| {
            let p = point(world, editor);
            inject(world, vec![egui::Event::PointerMoved(p)]);
        })));
        steps.push(Step::Wait(2));
    }
    let last = points[points.len() - 1].clone();
    steps.push(Step::Do(Box::new(move |world, editor| {
        let p = last(world, editor);
        inject(
            world,
            vec![
                button(p, false, modifiers),
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            ],
        );
    })));
    steps.push(Step::Wait(3));
    steps
}

/// Round 18: Alt+drag on the move gizmo leaves copies behind (a row of lamp posts), then the
/// Measure tool: the posts' spacing, and the crate stack's height in the front view.
pub fn round18(dir: impl Into<PathBuf>) -> ShotScript {
    // The gizmo's X arrow, about 55 points out from its middle, on a post standing `start`
    // meters east of the first one, pulled `step` meters further.
    fn x_arrow(start: f64, step: f64) -> ScreenPoint {
        Box::new(move |world, editor| {
            let first = find(world, "Lamp post").expect("lamp post");
            let p = world
                .get::<GlobalTransform>(first)
                .map(|g| g.translation())
                .unwrap_or_default()
                + DVec3::X * start;
            let a = screen(editor, p);
            let b = screen(editor, p + DVec3::X);
            let arrow = a + (b - a).normalized() * 55.0;
            arrow + (screen(editor, p + DVec3::X * step) - a)
        })
    }
    let alt = egui::Modifiers {
        alt: true,
        ..egui::Modifiers::NONE
    };
    let mut steps = vec![
        Step::Camera(DVec3::new(9.5, 4.2, 9.0), DVec3::new(1.5, 1.0, 0.5)),
        Step::Select("Lamp post"),
        Step::Tool(Tool::Move),
        Step::Tab(Tab::History),
        Step::Wait(30),
        Step::Shot("78_one_lamp_post"),
    ];
    // Each drag leaves a copy and moves the selection (the newest copy) on by 3.5 m.
    for i in 0..2 {
        let start = 3.5 * i as f64;
        steps.extend(drag(
            vec![
                x_arrow(start, 0.0),
                x_arrow(start, 1.5),
                x_arrow(start, 3.5),
            ],
            alt,
        ));
    }
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("79_alt_drag_left_copies"));
    steps.push(Step::Tool(Tool::Measure));
    steps.push(Step::Select(""));
    steps.extend(drag(
        vec![
            Box::new(|world, editor| {
                // The ground at the foot of each post.
                let posts = lamp_posts(world);
                screen(editor, posts[0] * DVec3::new(1.0, 0.0, 1.0))
            }),
            Box::new(|world, editor| {
                let posts = lamp_posts(world);
                screen(editor, posts[posts.len() - 1] * DVec3::new(1.0, 0.0, 1.0))
            }),
        ],
        egui::Modifiers::NONE,
    ));
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("80_measure_post_spacing"));
    // The crate stack's height, corner to corner, in the front view.
    steps.push(Step::Camera(
        DVec3::new(-2.5, 1.4, 4.0),
        DVec3::new(-2.5, 1.4, -3.5),
    ));
    steps.push(Step::Do(Box::new(|_, editor| {
        editor.view_request = Some(crate::camera::ViewRequest::Along(Vec3::NEG_Z));
    })));
    steps.push(Step::Wait(20));
    steps.extend(drag(
        vec![
            Box::new(|world, editor| {
                screen(
                    editor,
                    corner(world, "Crate 1", DVec3::new(-1.0, -1.0, 1.0)),
                )
            }),
            Box::new(|world, editor| {
                screen(editor, corner(world, "Crate 6", DVec3::new(-1.0, 1.0, 1.0)))
            }),
        ],
        egui::Modifiers::NONE,
    ));
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("81_measure_stack_height_front"));
    ShotScript::new(dir, steps)
}

/// Where the lamp posts stand, west to east.
fn lamp_posts(world: &mut World) -> Vec<DVec3> {
    let mut q = world.query::<(&Name, &GlobalTransform)>();
    let mut posts: Vec<DVec3> = q
        .iter(world)
        .filter(|(n, _)| n.as_str().starts_with("Lamp post"))
        .map(|(_, g)| g.translation())
        .collect();
    posts.sort_by(|a, b| a.x.total_cmp(&b.x));
    posts
}

/// Click a toolbar button whose rect the toolbar recorded (`pick` finds it in the editor).
fn click_toolbar(pick: fn(&Editor) -> Option<egui::Rect>) -> Vec<Step> {
    let at = move |editor: &Editor| pick(editor).map_or(egui::pos2(0.0, 0.0), |r| r.center());
    vec![
        Step::Do(Box::new(move |world, editor| {
            let p = at(editor);
            inject(world, vec![egui::Event::PointerMoved(p)]);
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            let p = at(editor);
            inject(world, vec![button(p, true, egui::Modifiers::NONE)]);
        })),
        Step::Wait(1),
        Step::Do(Box::new(move |world, editor| {
            let p = at(editor);
            inject(world, vec![button(p, false, egui::Modifiers::NONE)]);
        })),
        Step::Wait(4),
    ]
}

/// Round 19: the View and Show menus. The lit courtyard, the View menu open, the normals and
/// ambient occlusion buffers, the Show menu with physics colliders and wind on, what they draw,
/// and Game view with every editor helper hidden.
pub fn round19(dir: impl Into<PathBuf>) -> ShotScript {
    use engine::render::DebugView;
    let mut steps = vec![
        Step::Camera(DVec3::new(9.0, 6.5, 9.0), DVec3::new(0.0, 0.6, -2.0)),
        Step::Select("Barrel"),
        Step::Tool(Tool::Move),
        Step::Wait(30),
        Step::Shot("82_lit"),
    ];
    steps.extend(click_toolbar(|e| e.view_button));
    steps.push(Step::Shot("83_view_menu"));
    // Close it with a second click, then pick views as its items would.
    steps.extend(click_toolbar(|e| e.view_button));
    steps.push(Step::Do(Box::new(|world, _| {
        crate::show::set_view(world, DebugView::Normals);
    })));
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("84_normals"));
    steps.push(Step::Do(Box::new(|world, _| {
        crate::show::set_view(world, DebugView::AmbientOcclusion);
    })));
    steps.push(Step::Wait(30));
    steps.push(Step::Shot("85_ambient_occlusion"));
    steps.push(Step::Do(Box::new(|world, _| {
        crate::show::set_view(world, DebugView::None);
        crate::show::set_flag(world, "PhysicsDebug", &["colliders"], true);
        crate::show::set_flag(world, "DebugViews", &["wind", "enabled"], true);
    })));
    steps.extend(click_toolbar(|e| e.show_button));
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("86_show_menu"));
    steps.extend(click_toolbar(|e| e.show_button));
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("87_colliders_and_wind"));
    steps.push(Step::Do(Box::new(|world, editor| {
        crate::show::set_flag(world, "PhysicsDebug", &["colliders"], false);
        crate::show::set_flag(world, "DebugViews", &["wind", "enabled"], false);
        editor.game_view = true;
    })));
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("88_game_view"));
    ShotScript::new(dir, steps)
}

/// Round 20: prefabs. Lamp posts as copies of one prefab: one copy's changes marked and
/// listed, one applied to all; a street of lamp posts nesting the prefab; the prefab edited in
/// place reaching every copy, nested ones too; a variant that follows its base.
pub fn round20(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::prefab::{self, Item};
    const POST: &str = "prefabs/lamp_post.prefab.json";
    // Loose lamp post copies (not inside the street), west to east.
    fn loose(world: &mut World) -> Vec<Entity> {
        let mut q = world.query_filtered::<(Entity, &prefab::PrefabInstance, &GlobalTransform), Without<ChildOf>>();
        let mut found: Vec<(f64, Entity)> = q
            .iter(world)
            .filter(|(_, l, _)| l.path.starts_with("prefabs/lamp_post"))
            .map(|(e, _, g)| (g.translation().x, e))
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, e)| e).collect()
    }
    fn lamp(world: &World, root: Entity) -> Entity {
        prefab::part_entities(world, root)
            .get("lamp")
            .copied()
            .unwrap_or(root)
    }
    // A lamp's light and its glowing bulb.
    fn light_color(world: &mut World, e: Entity, color: [f32; 3]) {
        if let Some(mut l) = world.get_mut::<PointLight>(e) {
            l.color = color;
        }
        let [r, g, b] = color;
        let patch = world
            .resource::<TypeRegistry>()
            .component("MeshRenderer")
            .map(|c| c.patch);
        if let Some(patch) = patch {
            let _ = patch(
                world,
                e,
                serde_json::json!({"material": {"inline": {
                    "base_color": [r, g, b, 1.0],
                    "emissive": [r, g, b],
                    "emissive_strength": 8.0,
                }}}),
            );
        }
    }
    let mut steps = vec![
        Step::Do(Box::new(|world, editor| {
            // This script's own files from an earlier run.
            // Dusk, so the lamps' colors show; no icons over the bulbs.
            editor.icons = false;
            let sky = world
                .resource::<TypeRegistry>()
                .resource("Sky")
                .map(|r| r.patch);
            if let Some(patch) = sky {
                let _ = patch(
                    world,
                    serde_json::json!({"hour": 19.3, "hours_per_second": 0.0}),
                );
            }
            for f in prefab::prefab_files() {
                let name = f.rsplit('/').next().unwrap_or("");
                if name.starts_with("lamp_post") || name.starts_with("street_lamps") {
                    let _ = std::fs::remove_file(&f);
                }
            }
            let Some(post) = find(world, "Lamp post") else {
                return;
            };
            prefab::create(world, editor, post);
            for x in [-0.5, -3.5] {
                prefab::place(world, editor, POST, Some(DVec3::new(x, 0.0, 1.5)), None);
            }
            // The middle copy: a red, bigger lamp of its own.
            let middle = loose(world)[1];
            let l = lamp(world, middle);
            light_color(world, l, [1.0, 0.3, 0.15]);
            if let Some(mut t) = world.get_mut::<Transform>(l) {
                t.scale = Vec3::splat(1.6);
            }
            editor.select(Some(l));
        })),
        Step::Camera(DVec3::new(2.0, 5.0, 12.0), DVec3::new(-0.8, 1.7, 3.0)),
        Step::Tab(Tab::History),
        Step::Wait(40),
        Step::Shot("89_overrides_marked"),
        Step::Do(Box::new(|world, editor| {
            let middle = loose(world)[1];
            editor.select(Some(middle));
        })),
        Step::Wait(4),
    ];
    steps.extend(click_toolbar(|e| e.overrides_button));
    steps.push(Step::Wait(6));
    steps.push(Step::Shot("90_overrides_list"));
    steps.extend(click_toolbar(|e| e.overrides_button));
    // Apply the red light and bulb (as the list's ✔ would): every copy turns red, the size
    // stays the middle one's own.
    steps.push(Step::Do(Box::new(|world, editor| {
        let middle = loose(world)[1];
        for component in ["PointLight", "MeshRenderer"] {
            let item = Item::Field {
                part: "lamp".into(),
                component: component.into(),
                field: String::new(),
            };
            if let Some(target) = prefab::targets(world, middle, "lamp", component).first() {
                prefab::apply_item(world, editor, middle, &item, target);
            }
        }
    })));
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("91_color_applied_to_all"));
    // A street: three lamp posts inside one entity, saved as a prefab that nests them, and a
    // second street placed behind.
    steps.push(Step::Do(Box::new(|world, editor| {
        let street = world
            .spawn((
                crate::scene_ops::InScene,
                crate::scene_ops::SceneOrder::next(),
                Name::new("Street lamps"),
                Transform::from_xyz(-1.0, 0.0, 4.0),
            ))
            .id();
        for x in [-3.0, 0.0, 3.0] {
            if let Some(p) = prefab::place(world, editor, POST, None, Some(street))
                && let Some(mut t) = world.get_mut::<Transform>(p)
            {
                t.translation.x = x;
            }
        }
        prefab::create(world, editor, street);
        prefab::place(
            world,
            editor,
            "prefabs/street_lamps.prefab.json",
            Some(DVec3::new(-1.0, 0.0, 6.5)),
            None,
        );
    })));
    // Edit the lamp post prefab in place: a blue lamp and a sign.
    steps.push(Step::Do(Box::new(|world, editor| {
        let east = *loose(world).last().expect("posts");
        prefab::enter(world, editor, east);
        let l = lamp(world, east);
        light_color(world, l, [0.4, 0.7, 1.0]);
        let sign = editor::create(
            world,
            editor,
            editor::Create::Shape(
                "Cube",
                Shape::Cuboid {
                    size: [0.6, 0.36, 0.06],
                },
            ),
            DVec3::ZERO,
        );
        editor::reparent(world, editor, sign, Some(east));
        if let Some(mut t) = world.get_mut::<Transform>(sign) {
            *t = Transform::from_xyz(0.33, 0.2, 0.0);
        }
        world.entity_mut(sign).insert(Name::new("Sign"));
        editor.select(Some(sign));
    })));
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("92_editing_the_prefab"));
    steps.push(Step::Do(Box::new(|world, editor| {
        prefab::exit(world, editor);
        editor.select(None);
    })));
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("93_every_copy_updated"));
    // A variant: the west copy goes green without its sign and is saved as a variant; then the
    // base gets a bigger lamp, which the variant takes while staying green.
    steps.push(Step::Do(Box::new(|world, editor| {
        let west = loose(world)[0];
        let l = lamp(world, west);
        light_color(world, l, [0.3, 1.0, 0.35]);
        if let Some(sign) = prefab::part_entities(world, west).get("sign").copied() {
            world.entity_mut(sign).despawn();
        }
        prefab::save_variant(world, editor, west);
        let east = *loose(world).last().expect("posts");
        prefab::enter(world, editor, east);
        let l = lamp(world, east);
        if let Some(mut t) = world.get_mut::<Transform>(l) {
            t.scale = Vec3::splat(1.5);
        }
        prefab::exit(world, editor);
        editor.select(Some(west));
    })));
    steps.push(Step::Wait(20));
    steps.push(Step::Shot("94_variant_follows_base"));
    ShotScript::new(dir, steps)
}

/// Round 21: the Content Browser. Tiles with pictures for every kind of asset beside the
/// folder tree and favorites, a search across everything, a prefab's users, renaming it while
/// its copies and the prefab nesting it follow, the right-click menu, and a delete that first
/// says what still uses the asset.
pub fn round21(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::browser::{self, Act};
    use crate::content::{Asset, Root};
    use crate::prefab;
    const ROCK: &str = "imported/materials/rock_face/rock_face.material.gltf";
    fn post() -> Asset {
        Asset::new(Root::Prefabs, "lamp_post.prefab.json")
    }
    fn renamed() -> Asset {
        Asset::new(Root::Prefabs, "street_light.prefab.json")
    }
    fn mouse(world: &mut World, at: egui::Pos2, button: egui::PointerButton, pressed: bool) {
        inject(
            world,
            vec![egui::Event::PointerButton {
                pos: at,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    fn tile(editor: &Editor, a: &Asset) -> egui::Pos2 {
        editor
            .browser
            .tile_rects
            .get(a)
            .map_or(egui::pos2(0.0, 0.0), |r| r.center())
    }
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            // This script's own files from an earlier run.
            for f in prefab::prefab_files() {
                let name = f.rsplit('/').next().unwrap_or("");
                if ["lamp_post", "street_lamps", "street_light"]
                    .iter()
                    .any(|p| name.starts_with(p))
                {
                    let _ = std::fs::remove_file(&f);
                }
            }
            // A lamp post prefab, a loose copy, and a street of three that nests it.
            if let Some(lamp) = find(world, "Lamp post") {
                prefab::create(world, editor, lamp);
            }
            let path = post().key();
            prefab::place(world, editor, &path, Some(DVec3::new(-1.0, 0.0, 1.5)), None);
            let street = world
                .spawn((
                    crate::scene_ops::InScene,
                    crate::scene_ops::SceneOrder::next(),
                    Name::new("Street lamps"),
                    Transform::from_xyz(-1.0, 0.0, 5.0),
                ))
                .id();
            for x in [-3.0, 0.0, 3.0] {
                if let Some(p) = prefab::place(world, editor, &path, None, Some(street))
                    && let Some(mut t) = world.get_mut::<Transform>(p)
                {
                    t.translation.x = x;
                }
            }
            prefab::create(world, editor, street);
            // The rock material on three objects.
            for object in ["Sphere", "Barrel", "Boulder"] {
                if let Some(e) = find(world, object) {
                    crate::materials::apply(world, editor, ROCK, &[e]);
                }
            }
            editor.select(None);
            let favorites = editor.browser.favorites();
            *favorites = vec![
                Asset::new(Root::Assets, "imported/materials"),
                Asset::new(Root::Assets, "imported/rock_b/Rock_B.glb"),
                post(),
            ];
            crate::content::save_favorites(favorites);
            world.insert_resource(crate::ui::EditorDock(crate::ui::layout(0.42)));
            let rock = Asset::new(Root::Assets, ROCK);
            editor.browser.go(rock.parent());
            editor.browser.selected = Some(rock);
        })),
        Step::Camera(DVec3::new(6.0, 4.5, 11.0), DVec3::new(0.0, 0.8, 1.0)),
        Step::Tab(Tab::Content),
        Step::Wait(80),
        Step::Shot("95_tiles_tree_and_details"),
        Step::Do(Box::new(|_, editor| {
            editor.browser.search = "rock".into();
            editor.browser.types =
                vec![crate::content::Kind::Material, crate::content::Kind::Model];
            editor.browser.selected = Some(Asset::new(Root::Assets, "imported/rock_b/Rock_B.glb"));
        })),
        Step::Wait(80),
        Step::Shot("96_search_everything"),
        Step::Do(Box::new(|_, editor| {
            editor.browser.types.clear();
            editor.browser.go(Asset::new(Root::Prefabs, ""));
            editor.browser.selected = Some(post());
        })),
        Step::Wait(60),
        Step::Shot("97_prefab_and_its_users"),
        Step::Do(Box::new(|_, editor| {
            editor.browser.renaming = Some((post(), "street_light.prefab.json".into()));
        })),
        Step::Wait(6),
        Step::Shot("98_renaming"),
        Step::Do(Box::new(|world, editor| {
            editor.browser.renaming = None;
            browser::act(world, editor, Act::Rename(post(), "street_light".into()));
            editor.browser.selected = Some(renamed());
        })),
        Step::Wait(40),
        Step::Shot("99_renamed_and_users_follow"),
        Step::Do(Box::new(|_, editor| {
            let rock = Asset::new(Root::Assets, ROCK);
            editor.browser.go(rock.parent());
            editor.browser.selected = Some(rock);
        })),
        Step::Wait(20),
        Step::Do(Box::new(|world, editor| {
            let at = tile(editor, &Asset::new(Root::Assets, ROCK));
            inject(world, vec![egui::Event::PointerMoved(at)]);
        })),
        Step::Wait(2),
        Step::Do(Box::new(|world, editor| {
            let at = tile(editor, &Asset::new(Root::Assets, ROCK));
            mouse(world, at, egui::PointerButton::Secondary, true);
        })),
        Step::Wait(1),
        Step::Do(Box::new(|world, editor| {
            let at = tile(editor, &Asset::new(Root::Assets, ROCK));
            mouse(world, at, egui::PointerButton::Secondary, false);
        })),
        Step::Wait(6),
        Step::Shot("100_right_click_menu"),
        Step::Do(Box::new(|world, editor| {
            inject(
                world,
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: Some(egui::Key::Escape),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            browser::act(
                world,
                editor,
                Act::AskDelete(Asset::new(Root::Assets, ROCK)),
            );
        })),
        Step::Wait(10),
        Step::Shot("101_delete_says_what_uses_it"),
        Step::Do(Box::new(|_, editor| {
            editor.browser.deleting = None;
        })),
        Step::Wait(2),
    ];
    ShotScript::new(dir, steps)
}

/// Round 22: the outliner. A folder holding the loose props, the crate stack hidden with its
/// eye and the ramp locked, the props isolated, a type filter, renaming in place, and Play
/// showing what the editor hides (hiding is the editor's, not the game's).
pub fn round22(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::hide;
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            editor.selection = ["Barrel", "Boulder", "Stone", "Marble ball"]
                .iter()
                .filter_map(|n| find(world, n))
                .collect();
            let folder = crate::folder::create(world, editor);
            world.entity_mut(folder).insert(Name::new("Props"));
            if let Some(e) = find(world, "Crate stack") {
                editor.hide.hidden.insert(e);
            }
            if let Some(e) = find(world, "Ramp") {
                editor.hide.locked.insert(e);
            }
            editor.select(find(world, "Ramp"));
        })),
        Step::Camera(DVec3::new(9.5, 6.0, 9.0), DVec3::new(-0.5, 0.6, -2.0)),
        Step::Wait(40),
        Step::Shot("102_folder_hidden_and_locked"),
        Step::Do(Box::new(|world, editor| {
            editor.select(find(world, "Props"));
            hide::toggle_isolation(world, editor);
        })),
        Step::Wait(30),
        Step::Shot("103_isolated"),
        Step::Do(Box::new(|world, editor| {
            hide::toggle_isolation(world, editor);
            editor.outliner_types = vec!["Lights", "Locked"];
            editor.select(None);
        })),
        Step::Wait(30),
        Step::Shot("104_type_filter"),
        Step::Do(Box::new(|world, editor| {
            editor.outliner_types.clear();
            if let Some(e) = find(world, "Props") {
                editor.select(Some(e));
                editor.outliner_rename = Some((e, "Rocks and props".into(), true));
            }
        })),
        Step::Wait(6),
        Step::Shot("105_rename_in_place"),
        Step::Do(Box::new(|world, editor| {
            editor.outliner_rename = None;
            editor.select(None);
            editor::play(world, editor);
        })),
        Step::Wait(30),
        Step::Shot("106_play_shows_everything"),
        Step::Do(Box::new(|world, editor| {
            editor::stop(world, editor);
        })),
        Step::Wait(20),
        Step::Shot("107_back_in_edit_still_hidden"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 23: several scene views. One view, then four (top, front, right, perspective, as 3ds
/// Max and Blender's quad view), the top view active, maximized, and two side by side.
pub fn round23(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::editor::Layout;
    use crate::viewport::{set_layout, toggle_maximized};
    let at = DVec3::new(9.5, 6.0, 9.0);
    let target = DVec3::new(-0.5, 0.6, -2.0);
    let steps = vec![
        Step::Camera(at, target),
        Step::Do(Box::new(move |world, editor| {
            editor.icons = false;
            editor.tool = Tool::Move;
            editor.select(find(world, "Crate stack"));
            if let Some(mut cam) = world.get_mut::<crate::camera::EditorCamera>(editor.camera) {
                cam.pivot_distance = (target - at).length();
            }
        })),
        Step::Wait(40),
        Step::Shot("108_one_view"),
        Step::Do(Box::new(|world, editor| {
            set_layout(world, editor, Layout::Four)
        })),
        Step::Wait(60),
        Step::Shot("109_four_views"),
        Step::Do(Box::new(|_, editor| editor.activate_pane(1))),
        Step::Wait(20),
        Step::Shot("110_top_view_active"),
        Step::Do(Box::new(toggle_maximized)),
        Step::Wait(40),
        Step::Shot("111_top_view_maximized"),
        Step::Do(Box::new(|world, editor| {
            toggle_maximized(world, editor);
            set_layout(world, editor, Layout::Two);
            editor.activate_pane(0);
        })),
        Step::Wait(40),
        Step::Shot("112_two_views"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 24: Details edits several objects at once. Six crates (differing positions dashed),
/// all made taller in one edit, then a mixed selection that hides what not all of them have.
pub fn round24(dir: impl Into<PathBuf>) -> ShotScript {
    let crates = |world: &mut World| -> Vec<Entity> {
        (1..=6)
            .filter_map(|i| find(world, &format!("Crate {i}")))
            .collect()
    };
    let steps = vec![
        Step::Camera(DVec3::new(6.5, 4.0, 6.0), DVec3::new(-2.5, 0.8, -3.5)),
        Step::Do(Box::new(move |world, editor| {
            editor.icons = false;
            editor.select(find(world, "Crate 1"));
        })),
        Step::Wait(40),
        Step::Shot("113_one_crate"),
        Step::Do(Box::new(move |world, editor| {
            editor.selection = crates(world);
        })),
        Step::Wait(20),
        Step::Shot("114_six_crates_differing_dashed"),
        Step::Do(Box::new(move |world, editor| {
            let all = crates(world);
            crate::inspector::set_on_all(
                world,
                editor,
                &all,
                "Transform",
                "/scale/1",
                serde_json::json!(1.6),
            );
        })),
        Step::Wait(30),
        Step::Shot("115_all_taller_in_one_edit"),
        Step::Do(Box::new(editor::undo)),
        Step::Wait(30),
        Step::Shot("116_one_undo_puts_all_back"),
        Step::Do(Box::new(|world, editor| {
            editor.selection = ["Barrel", "Boulder", "Lamp post", "Crate 3"]
                .iter()
                .filter_map(|n| find(world, n))
                .collect();
        })),
        Step::Wait(20),
        Step::Shot("117_mixed_selection_shared_only"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 25: the World Partition panel. A level 1.4 km wide (props every ~110 m and a keep big
/// enough for a coarser cell) cut into 128 m cells, then Play streaming it around the view as
/// the view travels east, and Stop putting the whole level back.
pub fn round25(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            let shapes = editor::shape_presets();
            let mut n = 0usize;
            for i in 0..13 {
                for j in 0..6 {
                    // A little jitter, so props don't line up with the cells.
                    let jx = ((i * 7 + j * 3) % 11) as f64 * 6.0 - 30.0;
                    let jz = ((i * 5 + j * 9) % 13) as f64 * 5.0 - 30.0;
                    let at = DVec3::new(
                        -700.0 + i as f64 * 115.0 + jx,
                        0.0,
                        -330.0 + j as f64 * 120.0 + jz,
                    );
                    let (label, shape) = shapes[n % shapes.len()];
                    let e = editor::create(world, editor, Create::Shape(label, shape), at);
                    world.entity_mut(e).insert(Name::new(format!("Prop {n}")));
                    n += 1;
                }
            }
            let (label, shape) = shapes[0];
            let keep = editor::create(
                world,
                editor,
                Create::Shape(label, shape),
                DVec3::new(420.0, 0.0, -260.0),
            );
            let mut t = *world.get::<Transform>(keep).unwrap();
            t.scale = Vec3::new(60.0, 30.0, 60.0);
            world.entity_mut(keep).insert((
                Name::new("Keep"),
                t,
                engine::world::StreamPlacement {
                    radius: 150.0,
                    ..Default::default()
                },
            ));
            editor.select(None);
        })),
        Step::Tab(Tab::Partition),
        Step::Camera(DVec3::new(-560.0, 25.0, 60.0), DVec3::new(-480.0, 0.0, 0.0)),
        Step::Wait(40),
        Step::Shot("118_level_cut_into_cells"),
        Step::Do(Box::new(|world, editor| {
            editor.partition.stream_play = true;
            editor::play(world, editor);
        })),
        Step::Wait(70),
        Step::Shot("119_play_streams_around_the_view"),
        Step::Camera(
            DVec3::new(330.0, 25.0, -140.0),
            DVec3::new(420.0, 0.0, -220.0),
        ),
        Step::Wait(90),
        Step::Shot("120_view_moved_east_cells_follow"),
        Step::Do(Box::new(editor::stop)),
        Step::Wait(30),
        Step::Shot("121_stop_puts_the_level_back"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 26: the Property Matrix. Six crates as rows with their transform as columns, sorted
/// by height, then four props compared on their MeshRenderer fields.
pub fn round26(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Camera(DVec3::new(6.5, 4.0, 6.0), DVec3::new(-2.5, 0.8, -3.5)),
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            editor.selection = (1..=6)
                .filter_map(|i| find(world, &format!("Crate {i}")))
                .collect();
        })),
        Step::Tab(Tab::Matrix),
        Step::Wait(40),
        Step::Shot("122_matrix_six_crates"),
        Step::Do(Box::new(|_, editor| {
            editor.matrix.sort = Some(("/translation/1".into(), false));
        })),
        Step::Wait(10),
        Step::Shot("123_sorted_by_height"),
        Step::Do(Box::new(|world, editor| {
            editor.selection = ["Barrel", "Boulder", "Stone", "Marble ball"]
                .iter()
                .filter_map(|n| find(world, n))
                .collect();
            editor.matrix.component = Some("MeshRenderer".into());
        })),
        Step::Wait(20),
        Step::Shot("124_props_mesh_renderer_compared"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 27: camera bookmarks. Bookmark 1 on the crates, a view across the courtyard, then
/// back to bookmark 1.
pub fn round27(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Camera(DVec3::new(1.5, 2.5, 2.5), DVec3::new(-2.5, 0.8, -3.5)),
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            crate::bookmarks::clear(editor, 1);
            crate::bookmarks::set(world, editor, 1);
        })),
        Step::Wait(40),
        Step::Shot("125_bookmark_1_set"),
        Step::Camera(DVec3::new(9.5, 6.0, 9.0), DVec3::new(-0.5, 0.6, -2.0)),
        Step::Wait(30),
        Step::Shot("126_somewhere_else"),
        Step::Do(Box::new(|world, editor| {
            crate::bookmarks::jump(world, editor, 1)
        })),
        Step::Wait(30),
        Step::Shot("127_back_at_bookmark_1"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 27b: Shift+double-click on the World Partition map plays from that spot, streaming.
pub fn round27b(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Tab(Tab::Partition),
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            crate::partition::play_at(world, editor, DVec3::new(-2.0, 0.0, -3.0));
        })),
        Step::Wait(60),
        Step::Shot("128_play_from_the_map"),
    ];
    ShotScript::new(dir, steps)
}

/// Play in editor with a window: rigs and the physics courtyard play, stop puts the scene
/// back. For checking the windowed renderer (run under a real or virtual display).
pub fn play_in_editor(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Camera(DVec3::new(6.5, 3.0, 9.5), DVec3::new(0.5, 0.8, 0.0)),
        Step::Select(""),
        Step::Tab(Tab::Console),
        Step::Do(Box::new(|world, editor| {
            crate::models::place(
                world,
                editor,
                "fetched/anim/animals/horse/Horse.gltf",
                DVec3::new(-2.0, 0.0, 1.0),
            );
            crate::models::place(
                world,
                editor,
                "fetched/anim/characters/walker.glb",
                DVec3::new(1.0, 0.0, 2.0),
            );
        })),
        Step::Wait(20),
        Step::Shot("pie_1_edit"),
        Step::Do(Box::new(editor::play)),
        Step::Wait(90),
        Step::Shot("pie_2_playing"),
        Step::Do(Box::new(editor::stop)),
        Step::Wait(20),
        Step::Shot("pie_3_stopped"),
    ];
    ShotScript::new(dir, steps)
}

/// One brush dab at ground level under `at` (x, z).
fn sculpt(
    world: &mut World,
    editor: &mut Editor,
    at: DVec3,
    radius: f32,
    amount: f32,
    op: SculptOp,
) {
    let Some(landscape) = crate::landscape::find(world) else {
        return;
    };
    let ground = world.resource::<engine::world::Ground>().0.clone();
    let y = ground.sample(at).map_or(0.0, |s| s.height) + at.y;
    let dab = crate::landscape::Dab {
        at: [at.x, y, at.z],
        radius,
        amount,
        op,
    };
    crate::landscape::dab(world, editor, landscape, dab);
}

/// Copies the records and quests into a folder of their own, with two stand-in plugins (a few
/// of the slice's people, a pitchfork changed twice) so the pictures show a load order, links,
/// a broken link and a conflict without touching the game's files.
fn records_stage(world: &mut World) {
    use std::fs;
    let assets = crate::records::records_root(world);
    let root = std::env::temp_dir().join("editor-records-shots");
    let _ = fs::remove_dir_all(&root);
    let copy = |from: PathBuf, to: PathBuf, exts: &[&str]| {
        for f in crate::records::files_with(&from, exts) {
            let dest = to.join(f.strip_prefix(&from).unwrap_or(&f));
            let _ = fs::create_dir_all(dest.parent().unwrap_or(&to));
            let _ = fs::copy(&f, &dest);
        }
    };
    copy(assets.join("records"), root.join("records"), &["json"]);
    copy(
        assets.join("rpg/scripts"),
        root.join("rpg/scripts"),
        &["quest", "yarn", "luau", "places"],
    );
    let _ = fs::copy(
        assets.join("rpg/footprints.json"),
        root.join("rpg/footprints.json"),
    );
    let plugins = root.join("plugins");
    let _ = fs::create_dir_all(&plugins);
    let _ = fs::write(
        plugins.join("load_order.txt"),
        "# Stand-ins for the editor's pictures, not the game's data.\nvalley_people.json\nharder_valley.json\n",
    );
    // Stand-ins in the RPG thread's person format (its people.json replaces them when it lands).
    let day = |blocks: serde_json::Value| serde_json::json!({"week": 7, "blocks": blocks});
    let mut people = vec![
        serde_json::json!({"id": "ostrow", "name": "Ostrow", "role": "Farmer", "talk": "farmer",
         "household": "household.ostrow", "home": "yard.farmhouse", "work": "yard.farmhouse", "at": "farm",
         "faction": "villager", "items": [{"item": "hatchet", "count": 1}, {"item": "pitchfork", "count": 1}],
         "look": {"seed": 359950, "sex": 1.0, "age": [56, 64], "outfit": {"top": "shirt", "top_color": [0.2, 0.15, 0.09], "bottom": "trousers", "bottom_color": [0.06, 0.05, 0.045], "accent_on": "none"}, "headgear": "none"},
         "day": day(serde_json::json!([
            {"from": 22, "to": 5.5, "activity": "sleep", "room": "yard.farmhouse"},
            {"from": 5.5, "to": 6.5, "activity": "eat", "room": "yard.farmhouse", "spots": ["hearth"]},
            {"from": 7, "to": 12, "activity": "work", "spots": ["workbench"]},
            {"from": 12, "to": 13, "activity": "eat", "room": "yard.farmhouse"},
            {"from": 13, "to": 18, "activity": "work", "spots": ["field"], "shelter_in_rain": true},
            {"from": 19, "to": 21.5, "activity": "inn", "room": "tavern", "days": [4, 5]}]))}),
        serde_json::json!({"id": "kit_fenn", "name": "Kit Fenn", "role": "Courier", "talk": "courier",
         "home": "tavern.upstairs", "at": "tavern", "faction": "registry",
         "items": [{"item": "dirk", "count": 1}, {"item": "kits_case", "count": 1}],
         "look": {"seed": 18822, "sex": 1.0, "age": [27, 33], "outfit": {"top": "coat", "top_color": [0.12, 0.1, 0.16], "bottom": "trousers", "bottom_color": [0.05, 0.05, 0.06]}},
         "day": day(serde_json::json!([
            {"from": 0, "to": 7, "activity": "sleep", "room": "tavern.upstairs"},
            {"from": 18, "to": 23, "activity": "inn", "room": "tavern.common", "spots": ["chair"]}]))}),
        serde_json::json!({"id": "marta_hale", "name": "Marta Hale", "role": "Innkeeper", "talk": "innkeeper",
         "home": "tavern.upstairs", "work": "tavern.common", "at": "tavern", "faction": "villager",
         "look": {"seed": 51, "sex": 0.0, "age": [44, 50], "outfit": {"top": "dress", "top_color": [0.35, 0.12, 0.1], "bottom": "skirt", "bottom_color": [0.2, 0.16, 0.12]}},
         "day": day(serde_json::json!([
            {"from": 1, "to": 8, "activity": "sleep", "room": "tavern.upstairs"},
            {"from": 8, "to": 11, "activity": "work", "room": "tavern.kitchen", "spots": ["hearth"]},
            {"from": 10, "to": 24, "activity": "work", "room": "tavern.common", "spots": ["counter"]}]))}),
        serde_json::json!({"id": "tomas_reed", "name": "Tomas Reed", "role": "Shepherd", "talk": "shepherd",
         "home": "reed_cottage", "work": "sheepfold", "at": "sheepfold", "faction": "villager",
         "day": day(serde_json::json!([
            {"from": 21, "to": 4.5, "activity": "sleep", "room": "reed_cottage"},
            {"from": 4.5, "to": 11, "activity": "work", "spots": ["post"], "room": "sheepfold"},
            {"from": 11, "to": 12, "activity": "eat"},
            {"from": 12, "to": 19, "activity": "work", "room": "sheepfold", "shelter_in_rain": true},
            {"from": 19, "to": 21, "activity": "wander", "spots": [{"other": "well"}]}]))}),
        serde_json::json!({"id": "brother_aldo", "name": "Brother Aldo", "role": "Priest", "talk": "priest",
         "home": "chapel", "work": "chapel", "faction": "villager",
         "day": day(serde_json::json!([
            {"from": 21, "to": 5, "activity": "sleep", "room": "chapel"},
            {"from": 5, "to": 7, "activity": "worship", "spots": ["altar"]},
            {"from": 9, "to": 12, "activity": "worship", "spots": ["altar"], "days": [6]},
            {"from": 13, "to": 17, "activity": "wander", "room": "farm"}]))}),
        serde_json::json!({"id": "warden_ines", "name": "Ines Val", "role": "Seal Warden", "talk": "seal_warden",
         "home": "halfbell", "at": "tavern", "faction": "seal_wardens",
         "items": [{"item": "arming_sword", "count": 1}],
         "day": day(serde_json::json!([
            {"from": 0, "to": 6, "activity": "sleep", "room": "halfbell"},
            {"from": 6, "to": 18, "activity": "guard", "spots": ["post"], "room": "tavern"},
            {"from": 18, "to": 24, "activity": "inn", "room": "tavern.common"}]))}),
        serde_json::json!({"id": "old_sorrel", "name": "Old Sorrel", "role": "Bandit chief", "talk": "sorrel",
         "home": "burnt_mill", "at": "burnt_mill", "faction": "mill_bandits",
         "items": [{"item": "short_spear", "count": 1}],
         "day": day(serde_json::json!([
            {"from": 2, "to": 10, "activity": "sleep", "room": "burnt_mill.cellar"},
            {"from": 10, "to": 2, "activity": "guard", "room": "burnt_mill", "spots": ["post"], "shelter_in_rain": true}]))}),
    ];
    for p in &mut people {
        p["kind"] = serde_json::json!("person");
    }
    let mut list: Vec<serde_json::Value> = Vec::new();
    if !root.join("records/rpg/people.json").exists() {
        list.extend(people);
    }
    list.push(
        serde_json::json!({"kind": "item", "id": "pitchfork", "damage": 16, "weight_kg": 2.4}),
    );
    let people = serde_json::json!({"records": list});
    let places = root.join("rpg/scripts/places");
    if !places.join("valley.places").exists() {
        let _ = fs::create_dir_all(&places);
        let _ = fs::write(
            places.join("valley.places"),
            "// Stand-in for the editor's pictures.\n{\"places\": [\n {\"id\": \"farm\"}, {\"id\": \"sheepfold\"}, {\"id\": \"tavern\"}, {\"id\": \"chapel\"}, {\"id\": \"halfbell\"}, {\"id\": \"burnt_mill\"}, {\"id\": \"river_road\"}\n]}\n",
        );
    }
    let harder = serde_json::json!({"kind": "item", "records": [
        {"id": "pitchfork", "damage": 12, "value_chits": 9},
        {"id": "hatchet", "name": "Wood hatchet"}
    ]});
    let _ = fs::write(
        plugins.join("valley_people.json"),
        serde_json::to_string_pretty(&people).unwrap_or_default(),
    );
    let _ = fs::write(
        plugins.join("harder_valley.json"),
        serde_json::to_string_pretty(&harder).unwrap_or_default(),
    );
    world.insert_resource(engine::world::records::RecordsConfig {
        load_at_startup: true,
        root: Some(root.to_string_lossy().into()),
    });
    engine::world::records::reload(world);
    let mut tab = crate::records_ui::RecordsTab::default();
    tab.dry_run = true;
    crate::records_ui::rebuild(world, &mut tab);
    world.insert_resource(tab);
}

fn records_do(f: impl Fn(&mut crate::records_ui::RecordsTab) + Send + Sync + 'static) -> Step {
    Step::Do(Box::new(move |world, _| {
        if let Some(mut tab) = world.get_resource_mut::<crate::records_ui::RecordsTab>() {
            f(&mut tab);
        }
    }))
}

fn records_pick(kind: &'static str, id: &'static str) -> Step {
    use crate::records_ui::{Act, View};
    records_do(move |tab| {
        tab.pending.push(Act::Show(View::Kind(kind.into())));
        tab.pending.push(Act::Select(kind.into(), id.into()));
    })
}

/// RPG wave 2: the Records tab (record editors over the load order).
pub fn records(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::records_ui::{Act, View};
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            editor.browser.folder = Some(crate::content::Asset {
                root: crate::content::Root::Assets,
                rel: "records/rpg".into(),
            });
        })),
        Step::Tab(Tab::Content),
        Step::Wait(40),
        Step::Shot("140_before_records_are_only_files"),
        Step::Tab(Tab::Records),
        records_pick("item", "pitchfork"),
        Step::Wait(30),
        Step::Shot("141_records_tab_in_the_editor"),
        // The tab alone, as it is used for long edits (any tab can be dragged out like this).
        Step::Do(Box::new(|world, _| {
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        Step::Wait(20),
        Step::Shot("142_item_pitchfork_load_order_and_conflict"),
        records_pick("person", "ostrow"),
        Step::Wait(20),
        Step::Shot("143_people_ostrow"),
        records_pick("person", "kit_fenn"),
        Step::Wait(20),
        Step::Shot("144_kit_fenn_broken_link"),
        records_pick("origin", "valley_hand"),
        records_do(|tab| {
            tab.pending
                .push(Act::Play("origin".into(), "valley_hand".into()))
        }),
        Step::Wait(20),
        Step::Shot("145_origin_play_from_here"),
        records_pick("loot", "weapon_common"),
        records_do(|tab| tab.loot_level = 8),
        Step::Wait(20),
        Step::Shot("146_loot_list_rolled_at_level_8"),
        records_pick("quest", "board_and_bed"),
        Step::Wait(20),
        Step::Shot("147_quest_board_and_bed_links"),
        records_do(|tab| tab.pending.push(Act::Show(View::Problems))),
        Step::Wait(20),
        Step::Shot("148_problems"),
        records_pick("item", "hatchet"),
        records_do(|tab| {
            let key = ("item".to_string(), "hatchet".to_string());
            if let Some(rec) = tab.record(&key.0, &key.1) {
                let mut d = rec.data.clone();
                d.insert("damage".into(), serde_json::json!(19.0));
                d.insert("weight_kg".into(), serde_json::json!(1.2));
                tab.drafts.insert(key, d);
            }
        }),
        Step::Wait(20),
        Step::Shot("149_hatchet_edited_not_saved"),
        records_do(|tab| tab.pending.push(Act::Save)),
        Step::Wait(20),
        Step::Shot("150_hatchet_saved_into_the_plugin"),
        records_do(|tab| {
            tab.pending
                .push(Act::Show(View::File("plugins/editor.json".into())))
        }),
        Step::Wait(20),
        Step::Shot("151_what_the_editor_plugin_changes"),
    ];
    ShotScript::new(dir, steps)
}

/// Play for a moment and Stop, headless: for reading the log Stop leaves (no pictures needed).
pub fn play_stop(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Wait(20),
        Step::Do(Box::new(editor::play)),
        Step::Wait(90),
        Step::Do(Box::new(|world, editor| {
            engine::core::log::info!("play-stop: stopping");
            editor::stop(world, editor);
        })),
        Step::Wait(30),
        Step::Shot("after_stop"),
    ];
    ShotScript::new(dir, steps)
}

/// RPG wave 2, people: everyone's day on one chart, a person's day as a timeline to edit. With
/// the game's people.json present the pictures show the real Valley people.
pub fn people(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::records_ui::{Act, View};
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_pick("person", "ostrow"),
        Step::Wait(30),
        Step::Shot("168_ostrow_in_the_people_editor"),
        records_do(|tab| {
            tab.pending.push(Act::Show(View::Kind("person".into())));
            tab.selected = None;
            tab.people_days = true;
            tab.hour = 19.5;
        }),
        Step::Wait(20),
        Step::Shot("169_the_valley_at_19_30"),
        records_do(|tab| tab.hour = 6.5),
        Step::Wait(20),
        Step::Shot("170_the_valley_at_06_30"),
        records_pick("person", "innkeeper"),
        records_do(|tab| {
            tab.people_days = false;
            tab.block = Some(2);
        }),
        Step::Wait(20),
        Step::Shot("171_the_innkeeper_at_her_counter"),
        records_pick("person", "imke_dunmore"),
        Step::Wait(20),
        Step::Shot("172_imke_dunmore_brought_in_by_the_quests"),
        records_pick("person", "ostrow"),
        records_do(|tab| {
            let key = ("person".to_string(), "ostrow".to_string());
            if let Some(rec) = tab.record(&key.0, &key.1) {
                let mut d = rec.data.clone();
                if let Some(blocks) = d
                    .get_mut("day")
                    .and_then(|v| v.get_mut("blocks"))
                    .and_then(|v| v.as_array_mut())
                    && blocks.len() > 2
                {
                    blocks[0]["to"] = serde_json::json!(5.5);
                    blocks[1]["from"] = serde_json::json!(5.5);
                    blocks[1]["to"] = serde_json::json!(6.5);
                    blocks[2]["from"] = serde_json::json!(6.5);
                    blocks[2]["spots"] = serde_json::json!(["workbench", "anvil"]);
                }
                if let Some(c) = d.get_mut("look").and_then(|v| v.get_mut("outfit")) {
                    c["top_color"] = serde_json::json!([0.32, 0.22, 0.1]);
                }
                tab.drafts.insert(key, d);
            }
            tab.block = Some(2);
        }),
        Step::Wait(20),
        Step::Shot("173_ostrow_up_earlier_edited"),
        records_do(|tab| {
            tab.pending.push(Act::Show(View::Kind("person".into())));
            tab.people_days = true;
            tab.hour = 6.75;
        }),
        Step::Wait(20),
        Step::Shot("174_the_change_on_the_chart"),
    ];
    ShotScript::new(dir, steps)
}

/// RPG wave 2, records as a spreadsheet: field tests in the search, typing into cells, a bulk
/// change previewed and applied, a sheet out to Excel and back with a three-way merge, rows
/// pasted from a spreadsheet, and Save.
pub fn sheets(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::records_ui::{Act, View};
    use crate::sheet_ui::{Bulk, BulkOp, CellEdit};
    fn item(id: &str) -> (String, String) {
        ("item".to_string(), id.to_string())
    }
    /// An unsaved edit of one item's field, as typing it would make.
    fn edit(tab: &mut crate::records_ui::RecordsTab, id: &str, field: &str, v: serde_json::Value) {
        let key = item(id);
        let Some(rec) = tab.record(&key.0, &key.1) else {
            return;
        };
        let mut d = tab
            .drafts
            .get(&key)
            .cloned()
            .unwrap_or_else(|| rec.data.clone());
        d.insert(field.into(), v);
        tab.drafts.insert(key, d);
    }
    const SPEARS: [&str; 8] = [
        "cohort_spear",
        "dory",
        "gaff_spear",
        "javelin",
        "lamplighters_pole",
        "pitchfork",
        "short_spear",
        "spear",
    ];
    let home = std::env::temp_dir().join("editor-records-shots");
    let csv = home.join("sheets/items.csv");
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_do(move |tab| {
            tab.sheets.home = std::env::temp_dir().join("editor-records-shots");
            tab.pending.push(Act::Show(View::Kind("item".into())));
            tab.columns.insert(
                "item".into(),
                [
                    "category",
                    "skill",
                    "damage",
                    "reach_m",
                    "weight_kg",
                    "value_chits",
                    "rarity",
                ]
                .map(String::from)
                .to_vec(),
            );
            tab.search = "skill=spears".into();
        }),
        Step::Wait(30),
        Step::Shot("159_spears_found_by_a_field_test"),
        records_do(|tab| {
            tab.cell = Some(CellEdit {
                key: item("gaff_spear"),
                field: "damage".into(),
                text: "23.5".into(),
                focused: false,
                error: None,
            });
        }),
        Step::Wait(20),
        Step::Shot("160_typing_into_a_cell"),
        records_do(|tab| {
            tab.cell = None;
            edit(tab, "gaff_spear", "damage", serde_json::json!(23.5));
            tab.picked = SPEARS.iter().map(|id| item(id)).collect();
            tab.bulk = Some(Bulk {
                field: "damage".into(),
                op: BulkOp::Percent,
                text: "10".into(),
                whole: true,
            });
        }),
        Step::Wait(20),
        Step::Shot("161_eight_spears_damage_plus_10_percent_preview"),
        records_do(|tab| tab.pending.push(Act::ApplyBulk)),
        Step::Wait(20),
        Step::Shot("162_applied_as_unsaved_edits"),
        records_do(|tab| {
            tab.picked.clear();
            tab.search.clear();
            tab.pending.push(Act::Export("item".into()));
        }),
        Step::Wait(20),
        Step::Shot("163_items_written_to_a_sheet"),
        // Someone edits the sheet in Excel (semicolons and decimal commas), while the editor
        // changes the hatchet's damage too.
        Step::Do(Box::new(move |_, _| {
            let Ok(text) = std::fs::read_to_string(&csv) else {
                return;
            };
            let Ok(mut table) = crate::sheet::read(&text, ';') else {
                return;
            };
            let head = table[0].clone();
            let col = |name: &str| head.iter().position(|h| h == name);
            let set = |table: &mut Vec<Vec<String>>, id: &str, field: &str, v: &str| {
                if let (Some(c), Some(row)) = (col(field), table.iter_mut().find(|r| r[0] == id)) {
                    row[c] = v.to_string();
                }
            };
            set(&mut table, "hatchet", "damage", "18");
            set(&mut table, "hatchet", "value_chits", "35");
            set(&mut table, "bearded_axe", "name", "Bearded war axe");
            set(&mut table, "javelin", "damage", "26,5");
            for id in ["ash_water", "bull_tonic", "clarity"] {
                set(&mut table, id, "value_chits", "75");
            }
            set(&mut table, "arrow", "weight_kg", "lots");
            let mut new = vec![String::new(); head.len()];
            for (field, v) in [
                ("id", "ash_spear"),
                ("name", "Ash spear"),
                ("category", "weapon"),
                ("type", "Spears"),
                ("skill", "spears"),
                ("damage", "19,5"),
                ("reach_m", "2,4"),
                ("weight_kg", "2,2"),
                ("value_chits", "40"),
                ("rarity", "Common"),
                ("stack", "1"),
            ] {
                if let Some(c) = col(field) {
                    new[c] = v.into();
                }
            }
            table.push(new);
            let _ = std::fs::write(
                &csv,
                format!("\u{feff}{}", crate::sheet::write(&table, ';')),
            );
        })),
        records_do(|tab| edit(tab, "hatchet", "damage", serde_json::json!(16.0))),
        records_do(move |tab| {
            tab.pending.push(Act::Import(
                "item".into(),
                std::env::temp_dir().join("editor-records-shots/sheets/items.csv"),
            ))
        }),
        Step::Wait(20),
        Step::Shot("164_the_sheet_read_back_three_ways"),
        records_do(|tab| {
            tab.pending.push(Act::Resolve(0, true));
            tab.pending.push(Act::Show(View::Kind("item".into())));
            tab.search = "skill=axes".into();
        }),
        Step::Wait(20),
        Step::Shot("165_conflict_decided_axes_in_the_table"),
        // Three rows pasted from Google Sheets (tabs, decimal points), without a copy to weigh
        // them against.
        records_do(|tab| {
            tab.pending.push(Act::Paste(
                "item".into(),
                "id\tname\tweight_kg\tvalue_chits\n\
                 bandage\tBandage\t0.1\t8\n\
                 rope\tRope\t1.5\t12\n\
                 lantern\tLantern\t0.9\t30\n"
                    .into(),
            ));
        }),
        Step::Wait(20),
        Step::Shot("166_rows_pasted_from_a_spreadsheet"),
        records_do(|tab| {
            tab.import_errors.clear();
            tab.search.clear();
            tab.pending.push(Act::Save);
            tab.pending
                .push(Act::Show(View::File("plugins/editor.json".into())));
        }),
        Step::Wait(30),
        Step::Shot("167_saved_into_the_plugin"),
        records_do(|tab| tab.pending.push(Act::Show(View::Problems))),
        Step::Wait(20),
        Step::Shot("zz_problems_check"),
    ];
    let _ = home;
    ShotScript::new(dir, steps)
}

/// RPG wave 2, balance: items charted against each other, a loot list rolled, origins' starts.
pub fn balance(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::balance_ui::Page;
    use crate::records_ui::{Act, View};
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_do(|tab| tab.pending.push(Act::Show(View::Balance))),
        Step::Wait(30),
        Step::Shot("175_weapons_damage_against_value"),
        records_do(|tab| {
            tab.balance.category = "armour".into();
            tab.balance.x = "weight_kg".into();
            tab.balance.y = "value_chits".into();
            tab.balance.log_y = true;
        }),
        Step::Wait(20),
        Step::Shot("176_armour_weight_against_value_log"),
        // The cohort spear priced like a treasure, unsaved: its point jumps.
        records_do(|tab| {
            tab.balance.category = "weapon".into();
            tab.balance.x = "damage".into();
            tab.balance.y = "value_chits".into();
            tab.balance.log_y = false;
            let key = ("item".to_string(), "cohort_spear".to_string());
            if let Some(rec) = tab.record(&key.0, &key.1) {
                let mut d = rec.data.clone();
                d.insert("value_chits".into(), serde_json::json!(1400));
                tab.drafts.insert(key, d);
            }
        }),
        Step::Wait(20),
        Step::Shot("177_an_unsaved_price_moves_its_point"),
        records_do(|tab| {
            tab.drafts.clear();
            tab.balance.page = Page::Loot;
            tab.balance.list = "weapon_common".into();
            tab.balance.level = 8;
        }),
        Step::Wait(30),
        Step::Shot("178_common_weapons_rolled_at_level_8"),
        records_do(|tab| {
            tab.balance.list = "valley_farm_chest".into();
            tab.balance.level = 3;
        }),
        Step::Wait(30),
        Step::Shot("179_the_farm_chest_at_level_3"),
        records_do(|tab| tab.balance.page = Page::Origins),
        Step::Wait(20),
        Step::Shot("180_origins_starting_wealth"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 32: the story's places on the Valley map (Records tab, Places).
pub fn places(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::records_ui::{Act, View};
    let wait_map = || records_do(|tab| tab.places_map.wait_for_map());
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_do(|tab| tab.pending.push(Act::Show(View::Places))),
        Step::Wait(10),
        wait_map(),
        Step::Wait(20),
        Step::Shot("181_the_valley_places_on_its_ground"),
        // Round the tavern: the innkeeper's day through its rooms.
        records_do(|tab| {
            let st = &mut tab.places_map;
            st.look_at([74.0, 69.0], 26.0);
            st.selected = Some("tavern.cellar".into());
            st.person = Some("innkeeper".into());
        }),
        Step::Wait(6),
        wait_map(),
        Step::Wait(20),
        Step::Shot("182_the_innkeeper_s_day_round_the_tavern"),
        // The Bell Road stage by stage, from the tavern to the mill.
        records_do(|tab| {
            let st = &mut tab.places_map;
            st.look_at([130.0, -150.0], 1.55);
            st.selected = None;
            st.person = None;
            st.quest = Some("the_bell_road".into());
        }),
        Step::Wait(6),
        wait_map(),
        Step::Wait(20),
        Step::Shot("183_the_bell_road_stage_by_stage"),
        // The sheepfold dragged east and widened, unsaved.
        records_do(|tab| {
            let st = &mut tab.places_map;
            st.quest = None;
            st.look_at([140.0, -38.0], 7.0);
            if let Some(mut d) = st.data("sheepfold") {
                d.insert("at".into(), serde_json::json!([156.5, 0, -41]));
                d.insert("radius".into(), serde_json::json!(12.5));
                st.drafts.insert("sheepfold".into(), d);
            }
            st.selected = Some("sheepfold".into());
            st.person = Some("shepherd".into());
        }),
        Step::Wait(6),
        wait_map(),
        Step::Wait(20),
        Step::Shot("184_the_sheepfold_moved_unsaved"),
        // Ostrow's farmhouse is named by his record but no places file has it: put it down.
        records_do(|tab| {
            let st = &mut tab.places_map;
            st.drafts.clear();
            crate::places_ui::new_place(st, "yard.farmhouse", [117.0, -44.0]);
            if let Some(mut d) = st.data("yard.farmhouse") {
                d.insert("name".into(), serde_json::json!("the farmhouse"));
                d.insert("kind".into(), serde_json::json!("room"));
                d.insert("radius".into(), serde_json::json!(4.5));
                st.drafts.insert("yard.farmhouse".into(), d);
            }
            st.person = Some("ostrow".into());
        }),
        Step::Wait(20),
        Step::Shot("185_the_missing_farmhouse_put_down"),
        records_do(|tab| {
            let st = &mut tab.places_map;
            st.status = match crate::places_ui::save(st) {
                Ok(n) => Some((format!("✔ Saved {n} places"), false)),
                Err(e) => Some((e, true)),
            };
        }),
        Step::Wait(20),
        Step::Shot("186_saved_and_checked_again"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 33: loot lists edited by their odds, traders' shops, Play here from the places map.
pub fn loot_shops(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::balance_ui::Page;
    use crate::records_ui::{Act, View};
    let wait_map = || records_do(|tab| tab.places_map.wait_for_map());
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_pick("loot", "weapon_common"),
        records_do(|tab| tab.loot_level = 8),
        Step::Wait(30),
        Step::Shot("187_common_weapons_by_their_odds"),
        // A Fine sword moved down to level 3 and made rarer, unsaved.
        records_do(|tab| {
            let key = ("loot".to_string(), "weapon_common".to_string());
            if let Some(rec) = tab.record(&key.0, &key.1) {
                let mut d = rec.data.clone();
                if let Some(last) = d
                    .get_mut("entries")
                    .and_then(serde_json::Value::as_array_mut)
                    .and_then(|es| es.last_mut())
                {
                    last["level"] = serde_json::json!(3);
                    last["chance"] = serde_json::json!(0.4);
                }
                tab.drafts.insert(key, d);
            }
            tab.loot_level = 4;
        }),
        Step::Wait(20),
        Step::Shot("188_an_entry_moved_to_level_3_at_40_percent"),
        records_do(|tab| {
            tab.drafts.clear();
            tab.selected = None;
            tab.pending.push(Act::Show(View::Balance));
            tab.balance.page = Page::Shops;
            tab.balance.level = 1;
            tab.balance.shops.shop = Some("innkeeper".into());
            tab.balance.shops.origin = Some("valley_hand".into());
        }),
        Step::Wait(30),
        Step::Shot("189_the_innkeeper_s_counter_for_a_valley_hand"),
        records_do(|tab| {
            tab.balance.level = 6;
            tab.balance.shops.shop = Some("imke_dunmore".into());
            tab.balance.shops.origin = Some("dismissed_servant".into());
        }),
        Step::Wait(30),
        Step::Shot("190_the_caravan_for_a_dismissed_servant"),
        // The farm as the game builds it, under its places.
        records_do(|tab| {
            tab.pending.push(Act::Show(View::Places));
            let st = &mut tab.places_map;
            st.look_at([132.0, -40.0], 9.0);
            st.selected = Some("sheepfold".into());
            st.quest = Some("wolves_at_the_woodline".into());
        }),
        Step::Wait(10),
        wait_map(),
        Step::Wait(8),
        wait_map(),
        Step::Wait(20),
        Step::Shot("191_the_farm_built_under_its_places"),
        records_do(|tab| {
            let st = &mut tab.places_map;
            st.look_at([74.0, 69.0], 22.0);
            st.selected = None;
            st.person = None;
            st.quest = Some("a_rat_in_the_cellar".into());
            tab.pending.push(Act::PlayAt(
                "tavern.cellar".into(),
                Some(("a_rat_in_the_cellar".into(), "cellar".into())),
            ));
        }),
        Step::Wait(10),
        wait_map(),
        Step::Wait(20),
        Step::Shot("192_play_the_rat_from_the_cellar"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 34: the Valley through a day on the places map.
pub fn valley_day(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::records_ui::{Act, View};
    let wait_map = || records_do(|tab| tab.places_map.wait_for_map());
    let at = |h: f32| {
        records_do(move |tab| {
            let st = &mut tab.places_map;
            st.hour = Some(h);
            st.playing = false;
        })
    };
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_do(|tab| {
            tab.pending.push(Act::Show(View::Places));
            tab.places_map.look_at([95.0, 20.0], 4.2);
        }),
        Step::Wait(10),
        wait_map(),
        Step::Wait(8),
        wait_map(),
        at(5.5),
        Step::Wait(20),
        Step::Shot("193_the_valley_at_05_30"),
        at(12.5),
        Step::Wait(20),
        Step::Shot("194_the_valley_at_12_30"),
        // Just after the inn opens: the shepherd on the road to the tavern.
        at(18.1),
        Step::Wait(20),
        Step::Shot("195_walking_to_the_inn_at_18_05"),
        at(20.0),
        Step::Wait(20),
        Step::Shot("196_the_valley_at_20_00"),
        records_do(|tab| {
            let st = &mut tab.places_map;
            st.hour = None;
            st.quest = Some("a_rat_in_the_cellar".into());
            st.look_at([72.0, 40.0], 5.0);
        }),
        Step::Wait(8),
        wait_map(),
        Step::Wait(20),
        Step::Shot("197_what_each_stage_brings_in"),
        // Halfbell's notice board: notices name their board by its place.
        records_do(|tab| {
            let st = &mut tab.places_map;
            st.quest = None;
            st.selected = Some("halfbell".into());
            st.look_at([50.0, -248.0], 9.0);
        }),
        Step::Wait(8),
        wait_map(),
        Step::Wait(20),
        Step::Shot("198_notices_on_the_halfbell_board"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 35: skills, their perk trees and how fast they rise.
pub fn skills(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::balance_ui::Page;
    use crate::records_ui::{Act, View};
    use crate::skills_ui::SkillState;
    let state = |id: &'static str, f: fn(&mut SkillState)| {
        records_do(move |tab| {
            let mut st = SkillState {
                skill: id.into(),
                ..Default::default()
            };
            f(&mut st);
            tab.skill = st;
        })
    };
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_pick("skill", "one_handed_blades"),
        records_do(|tab| tab.raw_fields = true),
        Step::Wait(30),
        Step::Shot("199_before_a_skill_as_plain_fields"),
        records_do(|tab| tab.raw_fields = false),
        state("one_handed_blades", |_| {}),
        Step::Wait(20),
        Step::Shot("200_one_handed_blades_tree_and_climb"),
        // A Master perk reworded and the skill made to learn faster, unsaved.
        records_do(|tab| {
            let key = ("skill".to_string(), "one_handed_blades".to_string());
            if let Some(rec) = tab.record(&key.0, &key.1) {
                let mut d = rec.data.clone();
                d.insert("use_mult".into(), serde_json::json!(1.5));
                if let Some(m) = d
                    .get_mut("perks")
                    .and_then(|p| p.get_mut("master"))
                    .and_then(serde_json::Value::as_array_mut)
                    .and_then(|a| a.first_mut())
                {
                    m["name"] = serde_json::json!("Bladesong");
                    m["text"] = serde_json::json!(
                        "STAND-IN. Every third blow in a chain cannot be parried"
                    );
                }
                tab.drafts.insert(key, d);
            }
        }),
        state("one_handed_blades", |st| {
            st.perk = Some(("master".into(), 0));
            st.novelty = 2.0;
        }),
        Step::Wait(20),
        Step::Shot("201_a_master_perk_reworded_learning_faster"),
        records_do(|tab| {
            tab.drafts.clear();
        }),
        records_pick("skill", "athletics"),
        Step::Wait(10),
        state("athletics", |st| st.way = 0),
        Step::Wait(20),
        Step::Shot("202_athletics_by_the_kilometre"),
        records_pick("skill", "lockcraft"),
        Step::Wait(10),
        state("lockcraft", |st| {
            st.way = 9;
            st.custom_xp = 25.0;
            st.difficulty = Some(60.0);
            st.novelty = 2.0;
            st.from = 0;
            st.perk = Some(("adept".into(), 1));
        }),
        Step::Wait(20),
        Step::Shot("203_lockcraft_on_new_hard_locks"),
        records_pick("skill", "evocation"),
        Step::Wait(10),
        state("evocation", |st| st.perk = Some(("ascended".into(), 0))),
        Step::Wait(20),
        Step::Shot("204_evocation_and_its_branches"),
        records_do(|tab| {
            tab.pending.push(Act::Show(View::Balance));
            tab.balance.page = Page::Skills;
        }),
        Step::Wait(30),
        Step::Shot("205_every_skill_tree_side_by_side"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 36: origins, how each character starts.
pub fn origins(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_pick("origin", "valley_hand"),
        records_do(|tab| tab.raw_fields = true),
        Step::Wait(30),
        Step::Shot("206_before_an_origin_as_plain_fields"),
        records_do(|tab| tab.raw_fields = false),
        Step::Wait(30),
        Step::Shot("207_the_valley_hand_as_it_starts"),
        // A sheath knife added, more marks, and an hour later, unsaved.
        records_do(|tab| {
            let key = ("origin".to_string(), "valley_hand".to_string());
            if let Some(rec) = tab.record(&key.0, &key.1) {
                let mut d = rec.data.clone();
                if let Some(kit) = d.get_mut("kit").and_then(serde_json::Value::as_array_mut) {
                    kit.push(serde_json::json!({"item": "gutting_knife", "count": 1}));
                }
                d.insert("marks".into(), serde_json::json!(12));
                d.insert("start_hour".into(), serde_json::json!(6.5));
                tab.drafts.insert(key, d);
            }
        }),
        Step::Wait(30),
        Step::Shot("208_a_knife_more_marks_and_an_hour_later"),
        records_do(|tab| tab.drafts.clear()),
        records_pick("origin", "raft_runner"),
        Step::Wait(30),
        Step::Shot("209_the_raft_runner_and_its_checks"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 37: items against their peers.
pub fn items(dir: impl Into<PathBuf>) -> ShotScript {
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_pick("item", "sabre"),
        records_do(|tab| tab.raw_fields = true),
        Step::Wait(30),
        Step::Shot("210_before_an_item_as_plain_fields"),
        records_do(|tab| tab.raw_fields = false),
        Step::Wait(30),
        Step::Shot("211_the_sabre_among_one_handed_blades"),
        // The Sabre made harder hitting and slower, unsaved.
        records_do(|tab| {
            let key = ("item".to_string(), "sabre".to_string());
            if let Some(rec) = tab.record(&key.0, &key.1) {
                let mut d = rec.data.clone();
                d.insert("damage".into(), serde_json::json!(22));
                d.insert("swing_s".into(), serde_json::json!(1.1));
                tab.drafts.insert(key, d);
            }
        }),
        Step::Wait(30),
        Step::Shot("212_a_heavier_sabre_unsaved"),
        records_do(|tab| tab.drafts.clear()),
        records_pick("item", "ash_coat"),
        Step::Wait(30),
        Step::Shot("213_the_ash_coat_among_medium_armour"),
        records_pick("item", "pitchfork"),
        Step::Wait(30),
        Step::Shot("214_the_valley_hand_s_pitchfork"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 38: notice boards and trainers.
pub fn notices(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::balance_ui::Page;
    use crate::records_ui::{Act, View};
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            records_stage(world);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_pick("notice", "mill_gang"),
        records_do(|tab| tab.raw_fields = true),
        Step::Wait(30),
        Step::Shot("215_before_a_notice_as_plain_fields"),
        records_do(|tab| tab.raw_fields = false),
        Step::Wait(30),
        Step::Shot("216_halfbell_s_board_as_the_game_shows_it"),
        // The bounty raised and its text written, unsaved.
        records_do(|tab| {
            let key = ("notice".to_string(), "mill_gang".to_string());
            if let Some(rec) = tab.record(&key.0, &key.1) {
                let mut d = rec.data.clone();
                d.insert("reward".into(), serde_json::json!(125));
                d.insert(
                    "text".into(),
                    serde_json::json!(
                        "STAND-IN. Old Sorrel and her people stop carts on the Bell Road from the \
                         Burnt Mill. One ascent and a quarter for an end to it."
                    ),
                );
                tab.drafts.insert(key, d);
            }
        }),
        Step::Wait(30),
        Step::Shot("217_the_bounty_raised_unsaved"),
        records_do(|tab| tab.drafts.clear()),
        records_pick("notice", "dunmore_hands"),
        Step::Wait(30),
        Step::Shot("218_the_caravan_job_that_starts_the_bell_road"),
        records_do(|tab| {
            tab.pending.push(Act::Show(View::Balance));
            tab.balance.page = Page::Trainers;
        }),
        Step::Wait(30),
        Step::Shot("219_who_trains_what"),
    ];
    ShotScript::new(dir, steps)
}

/// The game's own data as it is, with no stand-ins: the records, quests, places and footprints
/// copied to a temp root (saves there change nothing), plus `extra` plugins to show a fix on.
fn real_records_stage(world: &mut World, extra: &[(&str, serde_json::Value)]) {
    use std::fs;
    // The game's records root, as first found (later stages point the world at the copy).
    static ASSETS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let assets = ASSETS
        .get_or_init(|| crate::records::records_root(world))
        .clone();
    let root = std::env::temp_dir().join("editor-problems-shots");
    let _ = fs::remove_dir_all(&root);
    for (from, exts) in [
        ("records", &["json"][..]),
        ("rpg/scripts", &["quest", "yarn", "luau", "places"][..]),
    ] {
        for f in crate::records::files_with(&assets.join(from), exts) {
            let dest = root
                .join(from)
                .join(f.strip_prefix(assets.join(from)).unwrap_or(&f));
            let _ = fs::create_dir_all(dest.parent().unwrap_or(&root));
            let _ = fs::copy(&f, &dest);
        }
    }
    let _ = fs::copy(
        assets.join("rpg/footprints.json"),
        root.join("rpg/footprints.json"),
    );
    let plugins = root.join("plugins");
    let _ = fs::create_dir_all(&plugins);
    let mut order = String::new();
    for (name, body) in extra {
        let _ = fs::write(
            plugins.join(name),
            serde_json::to_string_pretty(body).unwrap_or_default(),
        );
        order.push_str(name);
        order.push('\n');
    }
    let _ = fs::write(plugins.join("load_order.txt"), order);
    world.insert_resource(engine::world::records::RecordsConfig {
        load_at_startup: true,
        root: Some(root.to_string_lossy().into()),
    });
    engine::world::records::reload(world);
    let mut tab = crate::records_ui::RecordsTab::default();
    tab.dry_run = true;
    crate::records_ui::rebuild(world, &mut tab);
    world.insert_resource(tab);
}

/// The Problems list's "did you mean" fix for its `n`th broken link, as the button makes it.
fn fix_link(n: usize) -> Step {
    use crate::records_ui::{Act, View};
    records_do(move |tab| {
        let Some(c) = tab.catalog.clone() else {
            return;
        };
        if let Some(l) = c.broken().nth(n)
            && let Some((key, field, v)) = crate::records_ui::link_repair(&c, tab, l)
        {
            tab.pending.push(Act::SetField(key, field, v));
            tab.pending.push(Act::Show(View::Problems));
        }
    })
}

/// Round 39: the Problems list read the way the game reads the records, grouped, with fixes.
pub fn problems(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::records_ui::{Act, View};
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            real_records_stage(world, &[]);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_do(|tab| tab.pending.push(Act::Show(View::Problems))),
        Step::Wait(30),
        Step::Shot("220_the_problems_list"),
        // The one real problem: Harl's breakfast sits under his night's sleep.
        records_pick("person", "harl"),
        Step::Wait(30),
        Step::Shot("221_harl_s_day_and_its_fix"),
        records_do(|tab| {
            let Some(day) = tab
                .record("person", "harl")
                .and_then(|r| r.data.get("day"))
                .cloned()
            else {
                return;
            };
            if let Some(&b) = crate::people_ui::dead_blocks(&day).first()
                && let Some((_, _, fixed)) = crate::people_ui::dead_block_fix(&day, b)
            {
                tab.pending.push(Act::SetField(
                    ("person".into(), "harl".into()),
                    "day".into(),
                    fixed,
                ));
            }
        }),
        Step::Wait(30),
        Step::Shot("222_breakfast_moved_above_sleep"),
        records_do(|tab| tab.pending.push(Act::Show(View::Problems))),
        Step::Wait(30),
        Step::Shot("223_fixed_in_a_draft"),
        // Two typos planted in a plugin, to show "did you mean".
        Step::Do(Box::new(|world, _| {
            real_records_stage(
                world,
                &[(
                    "typo_check.json",
                    serde_json::json!({"kind": "loot", "records": [{
                        "id": "woodcutters_shed",
                        "entries": [{"level": 1, "item": "hatchit"},
                                    {"level": 2, "item": "Kitchen_Knife"}]}]}),
                )],
            );
        })),
        records_do(|tab| tab.pending.push(Act::Show(View::Problems))),
        Step::Wait(30),
        Step::Shot("224_planted_typos_and_did_you_mean"),
        fix_link(0),
        Step::Wait(10),
        fix_link(1),
        Step::Wait(30),
        Step::Shot("225_both_fixed_in_a_draft"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 40: Records › Stand-ins, what the Valley opening still fakes.
pub fn standins(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::records_ui::{Act, View};
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            real_records_stage(world, &[]);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_pick("person", "harl"),
        Step::Wait(30),
        Step::Shot("226_before_one_stand_in_tag_per_page"),
        records_do(|tab| {
            tab.selected = None;
            tab.pending.push(Act::Show(View::StandIns));
        }),
        Step::Wait(40),
        Step::Shot("227_what_the_valley_still_fakes"),
        records_do(|tab| {
            tab.pending.push(Act::Draft(
                ("person".into(), "harl".into()),
                "stand_in".into(),
                Some(false.into()),
            ))
        }),
        Step::Wait(20),
        Step::Shot("228_one_name_kept_unsaved"),
        records_do(|tab| {
            tab.search = "no:look category=armour".into();
            tab.pending.push(Act::Show(View::Kind("item".into())));
        }),
        Step::Wait(30),
        Step::Shot("229_armour_without_a_look"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 41: the level 1 character an origin and a keepsake make, tried in the editor.
pub fn creation(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::records_ui::{Act, View};
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            real_records_stage(world, &[]);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_pick("keepsake", "mothers_whetstone"),
        records_do(|tab| tab.raw_fields = true),
        Step::Wait(30),
        Step::Shot("230_before_a_keepsake_as_plain_fields"),
        records_do(|tab| {
            tab.raw_fields = false;
            tab.try_origin = "valley_hand".into();
        }),
        Step::Wait(30),
        Step::Shot("231_the_whetstone_and_the_body_it_starts"),
        records_pick("origin", "valley_hand"),
        records_do(|tab| {
            tab.try_state.points = ["strength".into(), "endurance".into()];
            tab.try_state.keepsake = "mothers_whetstone".into();
        }),
        Step::Wait(30),
        Step::Shot("232_the_valley_hand_tried"),
        // An unsaved edit: a heavier kit, seen at once in the body it makes.
        records_do(|tab| {
            let key = ("origin".to_string(), "valley_hand".to_string());
            if let Some(rec) = tab.record(&key.0, &key.1) {
                let mut d = rec.data.clone();
                if let Some(kit) = d.get_mut("kit").and_then(|k| k.as_array_mut()) {
                    kit.push(serde_json::json!({"item": "mail_shirt", "count": 1}));
                }
                tab.pending
                    .push(Act::SetField(key, "kit".into(), d["kit"].clone()));
            }
        }),
        Step::Wait(30),
        Step::Shot("233_a_mail_shirt_added_unsaved"),
        records_do(|tab| tab.pending.push(Act::Show(View::Kind("keepsake".into())))),
        Step::Wait(10),
    ];
    ShotScript::new(dir, steps)
}

/// Round 42: Records › Factions, who fights whom as the game reads it.
pub fn factions(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::records_ui::{Act, View};
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            real_records_stage(world, &[]);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_pick("person", "seal_warden"),
        Step::Wait(30),
        Step::Shot("234_before_a_faction_is_a_text_field"),
        records_do(|tab| {
            tab.selected = None;
            tab.pending.push(Act::Show(View::Factions));
        }),
        Step::Wait(40),
        Step::Shot("235_who_fights_whom"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 43: Records › 🗺 World map, the great continent's regions, ground and levels.
pub fn worldmap(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::continent_ui::{Mode, Sel};
    use crate::records_ui::{Act, View};
    let wait_relief = || records_do(|tab| tab.world_map.wait_for_relief());
    let mode = |m: Mode| records_do(move |tab| tab.world_map.mode = m);
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            real_records_stage(world, &[]);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_do(|tab| tab.pending.push(Act::Show(View::Places))),
        Step::Wait(10),
        records_do(|tab| tab.places_map.wait_for_map()),
        Step::Wait(20),
        Step::Shot("236_before_the_only_map_is_the_valley"),
        records_do(|tab| tab.pending.push(Act::Show(View::World))),
        mode(Mode::Painting),
        Step::Wait(30),
        Step::Shot("237_the_continent_over_its_painting"),
        mode(Mode::Regions),
        Step::Wait(20),
        Step::Shot("238_its_fourteen_regions"),
        mode(Mode::Levels),
        Step::Wait(20),
        Step::Shot("239_levels_from_the_wiki_and_the_bell_road"),
        mode(Mode::Relief),
        Step::Wait(4),
        wait_relief(),
        Step::Wait(20),
        Step::Shot("240_the_ground_as_the_game_bakes_it"),
        // The Bell Foothills up close, selected.
        records_do(|tab| {
            let st = &mut tab.world_map;
            st.mode = Mode::Regions;
            st.selected = st.region_index("bell_foothills").map(Sel::Region);
            st.look_at([680.0, 320.0], 3.2);
        }),
        Step::Wait(20),
        Step::Shot("241_the_bell_foothills_and_their_ground"),
        // Made into steep hills with a seed moved west, unsaved, and baked again.
        records_do(|tab| {
            let st = &mut tab.world_map;
            if let Some(i) = st.region_index("bell_foothills") {
                let r = &mut st.regions[i];
                r.relief_m = 750.0;
                r.mountain = 0.7;
                r.rough_m = 90.0;
                if let Some(s) = r.seeds.first_mut() {
                    s[0] -= 30.0;
                }
            }
            st.mode = Mode::Relief;
        }),
        Step::Wait(4),
        wait_relief(),
        Step::Wait(20),
        Step::Shot("242_steeper_foothills_baked_unsaved"),
    ];
    ShotScript::new(dir, steps)
}

/// The World map looking at road `id`, picked, with its whole line in view.
fn pick_road(id: &'static str) -> Step {
    use crate::continent_ui::Sel;
    records_do(move |tab| {
        let st = &mut tab.world_map;
        let Some(i) = st.roads.iter().position(|r| r.id == id) else {
            return;
        };
        let pts = &st.roads[i].points;
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in pts {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let size = [(hi[0] - lo[0]).max(20.0), (hi[1] - lo[1]).max(20.0)];
        // The map pane is about 1500 × 1150 points at 2560 × 1440.
        let zoom = (1350.0 / size[0]).min(1000.0 / size[1]).min(12.0) as f32;
        st.look_at(
            [
                ((lo[0] + hi[0]) * 0.5) as f32,
                ((lo[1] + hi[1]) * 0.5) as f32,
            ],
            zoom,
        );
        st.selected = Some(Sel::Road(i));
        st.road_tools.proposal = None;
    })
}

/// Lays the selected road along the ground and waits for it.
fn lay_road(max_grade: f64) -> Step {
    use crate::continent_ui::Sel;
    Step::Do(Box::new(move |world, _| {
        let Some(mut tab) = world.get_resource_mut::<crate::records_ui::RecordsTab>() else {
            return;
        };
        let st = &mut tab.world_map;
        st.wait_for_relief();
        let (Some(Sel::Road(i)), Some(src)) = (st.selected, st.src.clone()) else {
            return;
        };
        st.road_tools.max_grade = max_grade;
        if crate::road_ui::lay(&src, st, i) {
            st.road_tools.wait();
        }
    }))
}

/// Round 46: roads on the World map, picked, edited and laid along the ground.
pub fn roads(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::continent_ui::Mode;
    use crate::records_ui::{Act, View};
    let wait_bake = || records_do(|tab| tab.world_map.wait_for_relief());
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            real_records_stage(world, &[]);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_do(|tab| {
            tab.pending.push(Act::Show(View::World));
            tab.world_map.mode = Mode::Relief;
        }),
        Step::Wait(10),
        wait_bake(),
        pick_road("basin_road"),
        records_do(|tab| tab.world_map.selected = None),
        Step::Wait(20),
        Step::Shot("253_before_a_road_is_only_drawn"),
        pick_road("basin_road"),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(20),
        Step::Shot("254_the_basin_road_picked_and_measured"),
        lay_road(0.10),
        Step::Wait(20),
        Step::Shot("255_the_basin_road_laid_along_the_ground"),
        records_do(|tab| crate::road_ui::use_proposal(&mut tab.world_map)),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(20),
        Step::Shot("256_used_and_baked_again"),
        pick_road("quarry_road"),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(3),
        lay_road(0.10),
        Step::Wait(20),
        Step::Shot("257_the_quarry_road_laid_along_the_ground"),
        pick_road("crown_road"),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(3),
        lay_road(0.10),
        Step::Wait(20),
        Step::Shot("258_the_crown_road_over_the_whitecrowns"),
        // The Bell Road keeps to its river's valley: the search says the old line is better.
        pick_road("bell_road"),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(3),
        lay_road(0.10),
        Step::Wait(20),
        Step::Shot("259_the_bell_road_is_already_gentler"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 47: building on the World map: a dungeon joined to the roads, a waystation added.
pub fn build(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::continent_ui::{Mode, Sel};
    use crate::records_ui::{Act, View};
    let wait_bake = || records_do(|tab| tab.world_map.wait_for_relief());
    let place = |tab: &crate::records_ui::RecordsTab, id: &str| {
        tab.world_map.places.iter().position(|p| p.id == id)
    };
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            real_records_stage(world, &[]);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_do(|tab| {
            tab.pending.push(Act::Show(View::World));
            tab.world_map.mode = Mode::Relief;
        }),
        Step::Wait(10),
        wait_bake(),
        records_do(move |tab| {
            tab.world_map.selected = place(tab, "the_old_toll_fort").map(Sel::Place);
            tab.world_map.look_at([520.0, 770.0], 6.5);
        }),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(20),
        Step::Shot("260_before_the_old_toll_fort_has_no_road"),
        records_do(move |tab| {
            if let Some(i) = place(tab, "the_old_toll_fort") {
                crate::build_ui::join_nearest(&mut tab.world_map, i);
            }
        }),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(3),
        records_do(|tab| tab.world_map.road_tools.wait()),
        Step::Wait(20),
        Step::Shot("261_a_track_to_the_fort_laid_along_the_ground"),
        records_do(|tab| crate::road_ui::use_proposal(&mut tab.world_map)),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(3),
        records_do(move |tab| {
            let (a, b) = (place(tab, "arena_city"), place(tab, "the_old_toll_fort"));
            tab.world_map.journey = a.zip(b);
            tab.world_map.selected = None;
        }),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(20),
        Step::Shot("262_arena_city_to_the_fort_as_a_journey"),
        // A waystation halfway along the new track, on one of its points.
        records_do(|tab| {
            let st = &mut tab.world_map;
            st.journey = None;
            let Some(r) = st
                .roads
                .iter()
                .position(|r| r.id.starts_with("old_toll_fort_"))
            else {
                return;
            };
            let pts = &st.roads[r].points;
            let mid = pts[pts.len() / 2];
            let i = crate::build_ui::add_place(st, "waystation", mid);
            st.places[i].name = "Fortgate Camp".into();
            st.places[i].id = "fortgate_camp".into();
        }),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(20),
        Step::Shot("263_a_new_waystation_on_the_track"),
    ];
    ShotScript::new(dir, steps)
}

/// Writes `lines` as the stage's `plugins/load_order.txt`, then reloads the records.
fn mods_order(lines: &'static [&'static str]) -> Step {
    use crate::records_ui::Act;
    Step::Do(Box::new(move |world, _| {
        let root = crate::records::records_root(world);
        let _ = std::fs::write(
            root.join("plugins/load_order.txt"),
            lines.iter().map(|l| format!("{l}\n")).collect::<String>(),
        );
        if let Some(mut tab) = world.get_resource_mut::<crate::records_ui::RecordsTab>() {
            tab.pending.push(Act::Reload);
        }
    }))
}

/// Round 45: Records › 🔌 Mods, the plugins in load order and what each does to the game.
pub fn mods(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::records_ui::{Act, View};
    use serde_json::json;
    let pick = |file: &'static str| {
        records_do(move |tab| {
            tab.mods.selected = Some(format!("plugins/{file}"));
            tab.pending.push(Act::Show(View::Mods));
        })
    };
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            real_records_stage(
                world,
                &[
                    (
                        "harder_arrows.json",
                        json!({"kind": "item", "records": [
                            {"id": "arrow", "value_chits": 2},
                            {"id": "bodkin_arrow", "value_chits": 3, "stack": 999},
                            {"id": "broadhead_arrow", "effect": "Wounds bleed"},
                            {"id": "fletchers_knife", "name": "Fletcher's knife",
                             "category": "tool", "type": "Knife", "weight_kg": 0.2,
                             "value_chits": 8, "rarity": "Common"},
                        ]}),
                    ),
                    (
                        "cheap_market.json",
                        json!({"kind": "item", "records": [
                            {"id": "arrow", "value_chits": 4},
                            {"id": "boots", "value_chits": 4},
                        ]}),
                    ),
                    (
                        "tidy_people.json",
                        json!({"kind": "person", "records": [
                            {"id": "ostrow", "role": "Shepherd"},
                            {"id": "innkeeper", "name": "Wenna Kell"},
                            {"id": "old_miller", "delete": true},
                        ]}),
                    ),
                    (
                        "night_market.json",
                        json!({"kind": "item", "records": [
                            {"id": "boots", "value_chits": 9},
                        ]}),
                    ),
                ],
            );
            let root = crate::records::records_root(world);
            let _ = std::fs::write(
                root.join("plugins/old_overhaul.json"),
                "{\"kind\": \"item\", \"records\": [{\"id\": \"arrow\", \"stack\": 50}]}\n",
            );
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        mods_order(&[
            "# Plugins load in this order after the game's records.",
            "harder_arrows.json",
            "cheap_market.json",
            "tidy_people.json",
            "# night_market.json",
        ]),
        Step::Wait(10),
        records_do(|tab| {
            tab.pending
                .push(Act::Show(View::File("plugins/harder_arrows.json".into())));
        }),
        Step::Wait(30),
        Step::Shot("248_before_a_plugin_is_a_list_of_records"),
        pick("harder_arrows.json"),
        Step::Wait(30),
        Step::Shot("249_what_harder_arrows_does_to_the_game"),
        pick("tidy_people.json"),
        Step::Wait(20),
        Step::Shot("250_a_delete_of_nothing_and_a_no_op_name"),
        // Cleaned with one press: the no-op edits leave the file, the rest stays as written.
        Step::Do(Box::new(|world, _| {
            let root = crate::records::records_root(world);
            if let Some(mut tab) = world.get_resource_mut::<crate::records_ui::RecordsTab>() {
                let file = "plugins/harder_arrows.json";
                if let Some(r) = tab.mods.report(file) {
                    let done = crate::mods_ui::clean_file(&root, file, &r);
                    tab.mods.status = Some(match done {
                        Ok(()) => (format!("Cleaned {file}"), false),
                        Err(e) => (e, true),
                    });
                }
                tab.mods.selected = Some(file.into());
                tab.pending.push(Act::Reload);
            }
        })),
        Step::Wait(30),
        Step::Shot("251_harder_arrows_cleaned"),
        // Moved below the cheap market: now its arrow price wins.
        mods_order(&[
            "# Plugins load in this order after the game's records.",
            "cheap_market.json",
            "harder_arrows.json",
            "tidy_people.json",
            "night_market.json",
        ]),
        pick("cheap_market.json"),
        Step::Wait(30),
        Step::Shot("252_reordered_and_the_night_market_on"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 44: journeys on the World map (the Bell Road's days, hours and climbs).
pub fn journeys(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::continent_ui::Mode;
    use crate::records_ui::{Act, View};
    let wait_bake = || {
        records_do(|tab| {
            tab.world_map.wait_for_relief();
        })
    };
    let place = |tab: &crate::records_ui::RecordsTab, id: &str| {
        tab.world_map.places.iter().position(|p| p.id == id)
    };
    let steps = vec![
        Step::Do(Box::new(|world, editor| {
            editor.icons = false;
            real_records_stage(world, &[]);
            world.insert_resource(EditorDock(egui_dock::DockState::new(vec![
                Tab::Records,
                Tab::Viewport,
            ])));
        })),
        records_do(|tab| tab.pending.push(Act::Show(View::World))),
        Step::Wait(10),
        records_do(|tab| {
            let st = &mut tab.world_map;
            st.mode = Mode::Relief;
            st.look_at([690.0, 320.0], 2.7);
        }),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(20),
        Step::Shot("244_before_the_road_is_a_line"),
        records_do(move |tab| {
            let (a, b) = (place(tab, "valley"), place(tab, "gilded_ascent"));
            tab.world_map.journey = a.zip(b);
        }),
        Step::Wait(20),
        Step::Shot("245_the_bell_road_as_a_journey"),
        // The foothills made steep: the climbs and the cart's hours grow.
        records_do(|tab| {
            let st = &mut tab.world_map;
            if let Some(i) = st.region_index("bell_foothills") {
                let r = &mut st.regions[i];
                r.relief_m = 750.0;
                r.mountain = 0.7;
                r.rough_m = 90.0;
            }
        }),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(20),
        Step::Shot("246_steeper_foothills_slow_the_carts"),
        // Up into the Whitecrowns: Halfbell to Keth Veyra by the Crown Road.
        records_do(move |tab| {
            tab.world_map.revert();
            let (a, b) = (place(tab, "halfbell"), place(tab, "keth_veyra"));
            tab.world_map.journey = a.zip(b);
            tab.world_map.look_at([720.0, 170.0], 3.0);
        }),
        Step::Wait(4),
        wait_bake(),
        Step::Wait(20),
        Step::Shot("247_halfbell_to_keth_veyra_over_the_crowns"),
    ];
    ShotScript::new(dir, steps)
}

/// Put a kit piece down as a click at `hit` would: the tool's piece, style, turn and storey.
pub(crate) fn put(
    world: &mut World,
    editor: &mut Editor,
    key: &'static str,
    style: crate::kit::Style,
    turns: u8,
    level: Option<i32>,
    hit: DVec3,
) {
    let b = &mut editor.build;
    b.piece = key;
    b.style = style;
    b.turns = turns;
    b.level = level;
    let exact = crate::kit::find(key).is_some_and(|p| p.snap == crate::kit::Snap::Free);
    if let Some(p) = crate::town::placement(world, &editor.build, hit, exact) {
        crate::town::place(world, editor, &p);
    }
}

/// The building whose room is (or was first) `room`.
pub(crate) fn building_named(world: &mut World, room: &str) -> Option<Entity> {
    crate::town::buildings(world)
        .into_iter()
        .find(|(_, r)| r == room)
        .map(|(e, _)| e)
}

/// Rename a building and its room.
fn name_building(world: &mut World, editor: &mut Editor, room: &str, name: &str, new_room: &str) {
    if let Some(b) = building_named(world, room) {
        crate::town::rename_building(world, editor, b, name);
        crate::town::rename_room(world, editor, b, new_room);
    }
}

/// The shot towns' meadow: an empty scene with 160 m of grass, building in "westend".
pub(crate) fn meadow(world: &mut World, editor: &mut Editor) {
    editor::new_scene(world, editor);
    crate::scene_ops::clear_scene(world);
    let mut components = serde_json::Map::new();
    components.insert(
        "Transform".into(),
        serde_json::to_value(Transform::from_xyz(2.0, 0.0, 6.0)).unwrap_or_default(),
    );
    components.insert(
        "MeshRenderer".into(),
        serde_json::to_value(MeshRenderer::new(
            Shape::Plane {
                size: [160.0, 160.0],
                subdivisions: 1,
            },
            StandardMaterial::preset(engine::render::MaterialPreset::Grass).with_triplanar_world(),
        ))
        .unwrap_or_default(),
    );
    let doc = engine::core::scene::EntityDoc {
        name: Some("Meadow".into()),
        components,
        children: Vec::new(),
    };
    crate::scene_ops::spawn_doc_tree(world, &doc, None);
    editor.history.clear();
    editor.selection.clear();
    editor.build.town = "westend".into();
}

/// The Brisk bakery's floor and ground-floor walls.
fn bakery_walls(world: &mut World, editor: &mut Editor) {
    use crate::kit::Style::Timber;
    let v = DVec3::new;
    for x in [2.0, 6.0] {
        put(world, editor, "floor", Timber, 0, Some(0), v(x, 0.0, 2.0));
    }
    put(
        world,
        editor,
        "window",
        Timber,
        0,
        Some(0),
        v(2.0, 0.0, 3.8),
    );
    put(world, editor, "door", Timber, 0, Some(0), v(6.0, 0.0, 3.8));
    put(
        world,
        editor,
        "window",
        Timber,
        1,
        Some(0),
        v(0.2, 0.0, 2.0),
    );
    put(world, editor, "wall", Timber, 1, Some(0), v(2.0, 0.0, 0.2));
    editor.build.piece = "window";
    editor.build.turns = 1;
    editor.build.level = Some(0);
}

/// The bakery's last walls, chimney, roof and gables, and its furniture.
fn bakery_roof_and_inside(world: &mut World, editor: &mut Editor) {
    use crate::kit::Style::Timber;
    let v = DVec3::new;
    put(
        world,
        editor,
        "window",
        Timber,
        1,
        Some(0),
        v(6.0, 0.0, 0.2),
    );
    put(world, editor, "wall", Timber, 0, Some(0), v(7.8, 0.0, 2.0));
    put(
        world,
        editor,
        "chimney",
        Timber,
        0,
        Some(0),
        v(7.8, 0.0, 2.0),
    );
    for x in [2.0, 6.0] {
        put(world, editor, "roof", Timber, 0, Some(1), v(x, 3.0, 2.0));
    }
    put(world, editor, "gable", Timber, 1, Some(1), v(0.2, 3.0, 2.0));
    put(world, editor, "gable", Timber, 0, Some(1), v(7.8, 3.0, 2.0));
    // Inside: beds by the west wall, a table and chairs, the oven hearth and the
    // kneading bench.
    let floor = 0.12;
    for z in [0.8, 2.0] {
        put(world, editor, "bed", Timber, 1, None, v(1.2, floor, z));
    }
    put(world, editor, "table", Timber, 1, None, v(3.0, floor, 2.9));
    for z in [2.55, 3.25] {
        put(world, editor, "chair", Timber, 3, None, v(3.75, floor, z));
    }
    put(world, editor, "hearth", Timber, 3, None, v(7.3, floor, 2.0));
    put(
        world,
        editor,
        "workbench",
        Timber,
        0,
        None,
        v(5.4, floor, 0.65),
    );
    put(world, editor, "barrel", Timber, 0, None, v(4.5, floor, 3.4));
    editor.build.building = building_named(world, "westend.house_1");
}

/// The market square, then the bakery's beds, chairs and work places handed out.
fn square_and_furnish(world: &mut World, editor: &mut Editor) {
    use crate::kit::Style::Timber;
    let v = DVec3::new;
    // The square first, so Ama's stall is there to hand out.
    for x in [2.0, 6.0, 10.0, 14.0] {
        for z in [10.0, 14.0] {
            put(world, editor, "paving", Timber, 0, None, v(x, 0.0, z));
        }
    }
    let ground = 0.08;
    for x in [3.0, 6.4, 9.8] {
        put(world, editor, "stall", Timber, 0, None, v(x, ground, 10.0));
    }
    put(
        world,
        editor,
        "fountain",
        Timber,
        0,
        None,
        v(13.0, ground, 13.0),
    );
    put(
        world,
        editor,
        "bench",
        Timber,
        0,
        None,
        v(13.0, ground, 10.3),
    );
    put(world, editor, "well", Timber, 0, None, v(5.5, ground, 14.2));
    for at in [
        v(0.6, ground, 8.6),
        v(8.2, ground, 15.4),
        v(15.4, ground, 8.6),
    ] {
        put(world, editor, "lamp", Timber, 0, None, at);
    }
    put(
        world,
        editor,
        "brazier",
        Timber,
        0,
        None,
        v(15.3, ground, 15.3),
    );
    put(
        world,
        editor,
        "signpost",
        Timber,
        0,
        None,
        v(0.7, ground, 15.3),
    );
    name_building(world, editor, "westend.square_1", "Market square", "market");
    if let Some(b) = building_named(world, "westend.brisk") {
        crate::town::furnish(world, editor, b);
        editor.build.building = Some(b);
    }
}

/// The stone smithy and the gardens, and the people who work there.
fn smithy_and_gardens(world: &mut World, editor: &mut Editor) {
    use crate::kit::Style::{Stone, Timber};
    let v = DVec3::new;
    editor.build.cutaway = false;
    editor.build.level = None;
    // The smithy, in stone.
    for x in [14.0, 18.0] {
        put(world, editor, "floor", Stone, 0, Some(0), v(x, 0.0, 2.0));
    }
    put(world, editor, "door", Stone, 0, Some(0), v(14.0, 0.0, 3.8));
    put(
        world,
        editor,
        "window",
        Stone,
        0,
        Some(0),
        v(18.0, 0.0, 3.8),
    );
    put(world, editor, "wall", Stone, 1, Some(0), v(14.0, 0.0, 0.2));
    put(world, editor, "wall", Stone, 1, Some(0), v(18.0, 0.0, 0.2));
    put(world, editor, "wall", Stone, 1, Some(0), v(12.2, 0.0, 2.0));
    put(
        world,
        editor,
        "window",
        Stone,
        0,
        Some(0),
        v(19.8, 0.0, 2.0),
    );
    put(
        world,
        editor,
        "chimney",
        Stone,
        1,
        Some(0),
        v(18.0, 0.0, 0.2),
    );
    for x in [14.0, 18.0] {
        put(world, editor, "roof", Stone, 0, Some(1), v(x, 3.0, 2.0));
    }
    put(world, editor, "gable", Stone, 1, Some(1), v(12.2, 3.0, 2.0));
    put(world, editor, "gable", Stone, 0, Some(1), v(19.8, 3.0, 2.0));
    let floor = 0.12;
    put(world, editor, "anvil", Stone, 0, None, v(14.5, floor, 2.0));
    put(
        world,
        editor,
        "hearth",
        Stone,
        0,
        None,
        v(18.0, floor, 0.75),
    );
    put(
        world,
        editor,
        "workbench",
        Stone,
        1,
        None,
        v(19.3, floor, 2.4),
    );
    put(world, editor, "barrel", Stone, 0, None, v(13.0, floor, 0.8));
    put(world, editor, "crate", Stone, 0, None, v(13.0, floor, 3.2));
    name_building(world, editor, "westend.house_1", "Smithy", "westend.smithy");
    if let Some(b) = building_named(world, "westend.smithy") {
        for id in ["garr", "edric"] {
            crate::town::hire(world, editor, Some(b), id, "westend.smithy");
        }
    }
    // The gardens: six plots in a fence.
    for x in [-14.0, -10.0, -6.0] {
        for z in [2.0, 6.0] {
            put(world, editor, "plot", Timber, 0, None, v(x, 0.0, z));
        }
        put(world, editor, "fence", Timber, 1, None, v(x, 0.0, 0.2));
    }
    for z in [2.0, 6.0] {
        put(world, editor, "fence", Timber, 1, None, v(-15.8, 0.0, z));
    }
    name_building(
        world,
        editor,
        "westend.field_1",
        "Gardens",
        "westend.gardens",
    );
    if let Some(b) = building_named(world, "westend.gardens") {
        for id in ["cobb", "lark", "orm", "wat", "ash"] {
            crate::town::hire(world, editor, Some(b), id, "westend.gardens");
        }
    }
    if let Some(b) = building_named(world, "market") {
        for id in ["ilse", "merrit", "corwen"] {
            crate::town::hire(world, editor, Some(b), id, "market");
        }
        editor.build.building = Some(b);
    }
    editor.build.piece = "lamp";
}

/// Round 48: the city builder. A baker's house in timber, a stone smithy, a market square
/// and the gardens, built from the kit on an empty meadow, then linked to real Westend people:
/// the Brisk bakers live in the bakery, the smiths work in the smithy, the stallholders and
/// field hands get their stalls and plots, and each building's checks say what is missing.
pub fn town(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            // The scene view alone: the builder's panels float in it.
            world.resource_mut::<crate::ui::EditorDock>().0 =
                egui_dock::DockState::new(vec![Tab::Viewport]);
            meadow(world, editor);
        })),
        Step::Tool(Tool::Select),
        Step::Camera(v(22.0, 11.0, 27.0), v(2.0, 0.0, 6.0)),
        Step::Wait(40),
        Step::Shot("264_before_an_empty_meadow"),
        // The bakery: two cells of floor, walls with a door and windows.
        Step::Tool(Tool::Build),
        Step::Do(Box::new(move |world, editor| {
            bakery_walls(world, editor);
        })),
        Step::Camera(v(13.0, 6.5, 15.0), v(4.0, 1.0, 2.0)),
        Step::Wait(6),
        Step::Do(Box::new(move |world, editor| {
            // The cursor on the next edge: the ghost of a window wall shows there.
            let at = screen(editor, v(6.0, 0.6, 0.25));
            inject(world, vec![egui::Event::PointerMoved(at)]);
        })),
        Step::Wait(30),
        Step::Shot("265_walls_going_up_on_the_grid"),
        Step::Do(Box::new(move |world, editor| {
            inject(world, vec![egui::Event::PointerGone]);
            bakery_roof_and_inside(world, editor);
        })),
        Step::Camera(v(15.0, 6.0, 14.0), v(4.0, 2.2, 2.0)),
        Step::Wait(40),
        Step::Shot("266_a_timber_house_with_its_roof_and_chimney"),
        Step::Do(Box::new(|_, editor| {
            editor.build.cutaway = true;
            editor.build.level = Some(0);
        })),
        Step::Camera(v(4.2, 10.5, 9.0), v(4.0, 0.0, 2.0)),
        Step::Wait(40),
        Step::Shot("267_cut_away_to_furnish_inside"),
        Step::Do(Box::new(move |world, editor| {
            name_building(
                world,
                editor,
                "westend.house_1",
                "Brisk bakery",
                "westend.brisk",
            );
        })),
        Step::Wait(30),
        Step::Shot("268_named_westend_brisk_the_bakers_live_here"),
        Step::Do(Box::new(move |world, editor| {
            square_and_furnish(world, editor);
        })),
        Step::Wait(30),
        Step::Shot("269_beds_chairs_and_work_handed_out"),
        Step::Do(Box::new(move |world, editor| {
            smithy_and_gardens(world, editor);
        })),
        Step::Camera(v(21.0, 12.5, 27.0), v(0.0, 0.0, 6.5)),
        Step::Wait(45),
        Step::Shot("270_a_bakery_a_smithy_a_market_and_the_gardens"),
        Step::Do(Box::new(move |world, editor| {
            editor.build.building = building_named(world, "westend.smithy");
        })),
        Step::Camera(v(25.0, 4.5, 13.5), v(16.0, 2.6, 2.0)),
        Step::Wait(40),
        Step::Shot("271_the_stone_smithy_and_its_smiths"),
        Step::Do(Box::new(move |world, editor| {
            editor.build.building = building_named(world, "westend.gardens");
        })),
        Step::Camera(v(-2.0, 9.0, 14.0), v(-10.0, 0.0, 4.0)),
        Step::Wait(40),
        Step::Shot("272_the_gardens_and_who_hoes_them"),
    ];
    ShotScript::new(dir, steps)
}

/// Draw a line as the tool would on clicks at `pts`.
fn draw_line(world: &mut World, editor: &mut Editor, key: &'static str, pts: &[DVec3]) {
    editor.build.lines.kind = Some(key);
    let snapped: Vec<DVec3> = pts
        .iter()
        .map(|p| crate::town_lines::snap_point(world, *p, false, None))
        .collect();
    if let Some(kind) = crate::town_lines::find(key) {
        crate::town_lines::add(world, editor, kind, &snapped);
    }
}

/// Round 49: roads, water and town files. The round 48 town gets a cobbled street, a cart
/// track and a footpath drawn as lines, a stream with a footbridge, and a pond of real water
/// with a jetty; then it is saved as a town file for the game (each building split into the
/// plan the game keeps loaded and the look that streams) and opened again.
pub fn town_roads(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::kit::Style::Timber;
    let v = DVec3::new;
    let wide = (v(36.0, 30.0, 58.0), v(2.0, 0.0, 18.0));
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            world.resource_mut::<crate::ui::EditorDock>().0 =
                egui_dock::DockState::new(vec![Tab::Viewport]);
            meadow(world, editor);
            editor.tool = Tool::Build;
            bakery_walls(world, editor);
            put(
                world,
                editor,
                "window",
                Timber,
                1,
                Some(0),
                v(6.0, 0.0, 0.2),
            );
            bakery_roof_and_inside(world, editor);
            name_building(
                world,
                editor,
                "westend.house_1",
                "Brisk bakery",
                "westend.brisk",
            );
            square_and_furnish(world, editor);
            smithy_and_gardens(world, editor);
            editor.build.building = None;
            editor.build.piece = "lamp";
        })),
        Step::Camera(wide.0, wide.1),
        Step::Wait(45),
        Step::Shot("273_before_the_town_has_no_roads_or_water"),
        // The street being drawn: two points down, the third under the cursor.
        Step::Do(Box::new(move |_, editor| {
            editor.build.lines.kind = Some("street");
            editor.build.lines.drawing = vec![v(-20.0, 0.0, 6.0), v(10.0, 0.0, 6.0)];
        })),
        Step::Camera(v(24.0, 14.0, 26.0), v(4.0, 0.0, 6.0)),
        Step::Wait(6),
        Step::Do(Box::new(move |world, editor| {
            let at = screen(editor, v(24.0, 0.0, 6.0));
            inject(world, vec![egui::Event::PointerMoved(at)]);
        })),
        Step::Wait(30),
        Step::Shot("274_drawing_a_cobbled_street_point_by_point"),
        Step::Do(Box::new(move |world, editor| {
            inject(world, vec![egui::Event::PointerGone]);
            editor.build.lines.drawing.clear();
            crate::town_lines::clear_ghost(world, &mut editor.build.lines);
            draw_line(
                world,
                editor,
                "street",
                &[
                    v(-20.0, 0.0, 6.0),
                    v(10.0, 0.0, 6.0),
                    v(24.0, 0.0, 6.0),
                    v(30.0, 0.0, 12.0),
                ],
            );
            draw_line(
                world,
                editor,
                "track",
                &[
                    v(-20.0, 0.0, 6.0),
                    v(-28.0, 0.0, 8.0),
                    v(-35.0, 0.0, 18.0),
                    v(-38.0, 0.0, 34.0),
                ],
            );
            draw_line(
                world,
                editor,
                "path",
                &[
                    v(8.0, 0.0, 16.0),
                    v(8.0, 0.0, 34.0),
                    v(1.0, 0.0, 39.5),
                    v(-3.5, 0.0, 41.5),
                ],
            );
            draw_line(
                world,
                editor,
                "path",
                &[v(14.0, 0.0, 6.0), v(14.0, 0.0, 3.9)],
            );
            editor.build.lines.kind = Some("path");
        })),
        Step::Camera(v(-6.0, 7.5, 20.0), v(10.0, 0.5, 6.0)),
        Step::Wait(45),
        Step::Shot("275_a_street_between_the_houses_and_the_square"),
        // The stream, its footbridge, the pond and its jetty.
        Step::Do(Box::new(move |world, editor| {
            draw_line(
                world,
                editor,
                "stream",
                &[
                    v(38.0, 0.0, -8.0),
                    v(31.0, 0.0, 12.0),
                    v(18.0, 0.0, 26.0),
                    v(4.0, 0.0, 30.0),
                    v(-4.6, 0.0, 36.6),
                ],
            );
            let crossing = 26.0 + 4.0 * (10.0 / 14.0);
            put(
                world,
                editor,
                "bridge",
                Timber,
                1,
                None,
                v(8.0, 0.0, crossing),
            );
            put(world, editor, "pond", Timber, 0, None, v(-8.0, 0.0, 40.0));
            put(world, editor, "jetty", Timber, 2, None, v(-9.0, 0.0, 44.6));
            for at in [v(10.5, 0.0, 33.5), v(-12.5, 0.0, 36.0)] {
                put(world, editor, "lamp", Timber, 0, None, at);
            }
            put(world, editor, "bench", Timber, 2, None, v(-2.6, 0.0, 44.4));
            editor.build.lines.kind = Some("stream");
        })),
        Step::Camera(v(16.0, 6.0, 38.0), v(6.0, 0.4, 29.0)),
        Step::Wait(60),
        Step::Shot("276_a_stream_under_a_footbridge"),
        Step::Camera(v(1.0, 5.0, 50.0), v(-8.0, 0.0, 40.0)),
        Step::Wait(60),
        Step::Shot("277_a_pond_of_real_water_with_a_jetty"),
        Step::Do(Box::new(|_, editor| {
            editor.build.lines.kind = None;
            editor.build.piece = "pond";
        })),
        Step::Camera(wide.0, wide.1),
        Step::Wait(60),
        Step::Shot("278_the_town_with_roads_a_stream_and_a_pond"),
        // Saved for the game and opened again: the plan and look join back.
        Step::Do(Box::new(move |world, editor| {
            editor.build.example = true;
            let path = crate::town_file::town_path(world, &editor.build.town, true);
            editor::save_scene(world, editor, &path);
            let saved = editor.scene_path.clone();
            editor::load_scene(world, editor, &saved);
            editor.tool = Tool::Build;
            editor.build.cutaway = true;
            editor.build.level = Some(0);
            editor.build.building = building_named(world, "westend.brisk");
        })),
        Step::Camera(v(4.2, 10.5, 9.0), v(4.0, 0.0, 2.0)),
        Step::Wait(60),
        Step::Shot("279_saved_as_a_town_file_and_opened_again"),
    ];
    ShotScript::new(dir, steps)
}

/// The Gilded Goose: a two-storey inn three cells by two (stone below, timber above, a stair
/// up), furnished as a taproom with guest rooms, roofed cell by cell, used as a tavern.
fn gilded_goose(world: &mut World, editor: &mut Editor) {
    use crate::kit::Style::{Stone, Timber};
    let v = DVec3::new;
    // The inn: ground floor in stone.
    for x in [2.0, 6.0, 10.0] {
        for z in [2.0, 6.0] {
            put(world, editor, "floor", Stone, 0, Some(0), v(x, 0.0, z));
        }
    }
    for (key, x) in [("window", 2.0), ("door", 6.0), ("window", 10.0)] {
        put(world, editor, key, Stone, 0, Some(0), v(x, 0.0, 0.2));
    }
    for (key, x) in [("wall", 2.0), ("window", 6.0), ("door", 10.0)] {
        put(world, editor, key, Stone, 0, Some(0), v(x, 0.0, 7.8));
    }
    put(world, editor, "window", Stone, 1, Some(0), v(0.2, 0.0, 2.0));
    put(world, editor, "wall", Stone, 1, Some(0), v(0.2, 0.0, 6.0));
    put(world, editor, "wall", Stone, 1, Some(0), v(11.8, 0.0, 2.0));
    put(world, editor, "wall", Stone, 1, Some(0), v(11.8, 0.0, 6.0));
    put(
        world,
        editor,
        "chimney",
        Stone,
        1,
        Some(0),
        v(11.8, 0.0, 2.0),
    );
    put(
        world,
        editor,
        "stairs",
        Stone,
        0,
        Some(0),
        v(10.0, 0.0, 6.0),
    );
    // Upstairs in timber, the stairwell left open.
    for (x, z) in [(2.0, 2.0), (6.0, 2.0), (10.0, 2.0), (2.0, 6.0), (6.0, 6.0)] {
        put(world, editor, "floor", Timber, 0, Some(1), v(x, 3.0, z));
    }
    for x in [2.0, 6.0, 10.0] {
        put(world, editor, "window", Timber, 0, Some(1), v(x, 3.0, 0.2));
    }
    for (key, x) in [("window", 2.0), ("wall", 6.0), ("window", 10.0)] {
        put(world, editor, key, Timber, 0, Some(1), v(x, 3.0, 7.8));
    }
    put(
        world,
        editor,
        "window",
        Timber,
        1,
        Some(1),
        v(0.2, 3.0, 2.0),
    );
    put(
        world,
        editor,
        "window",
        Timber,
        1,
        Some(1),
        v(0.2, 3.0, 6.0),
    );
    put(world, editor, "wall", Timber, 1, Some(1), v(11.8, 3.0, 2.0));
    put(
        world,
        editor,
        "window",
        Timber,
        1,
        Some(1),
        v(11.8, 3.0, 6.0),
    );
    // The taproom: a counter, tables and chairs, the hearth, barrels.
    let g = 0.12;
    put(world, editor, "counter", Stone, 0, None, v(7.2, g, 5.6));
    for (x, z) in [(2.4, 2.4), (4.6, 4.8)] {
        put(world, editor, "table", Timber, 0, None, v(x, g, z));
        put(world, editor, "chair", Timber, 1, None, v(x - 0.8, g, z));
        put(world, editor, "chair", Timber, 3, None, v(x + 0.8, g, z));
    }
    put(world, editor, "bench", Timber, 0, None, v(2.4, g, 6.9));
    put(world, editor, "hearth", Stone, 3, None, v(11.2, g, 2.0));
    for z in [6.6, 7.3] {
        put(world, editor, "barrel", Timber, 0, None, v(5.4, g, z));
    }
    // Rooms upstairs: beds for guests and the innkeepers.
    let u = 3.12;
    for (x, z) in [(1.2, 1.0), (1.2, 3.0), (5.0, 1.0), (1.2, 6.8)] {
        put(world, editor, "bed", Timber, 1, None, v(x, u, z));
    }
    put(world, editor, "chair", Timber, 0, None, v(7.0, u, 1.2));
    put(world, editor, "crate", Timber, 0, None, v(3.4, u, 6.8));
    // Roofed cell by cell, as the kit did before.
    for x in [2.0, 6.0, 10.0] {
        for z in [2.0, 6.0] {
            put(world, editor, "roof", Timber, 0, Some(2), v(x, 6.0, z));
        }
    }
    for z in [2.0, 6.0] {
        put(world, editor, "gable", Timber, 1, Some(2), v(0.2, 6.0, z));
        put(world, editor, "gable", Timber, 1, Some(2), v(11.8, 6.0, z));
    }
    name_building(
        world,
        editor,
        "westend.house_1",
        "The Gilded Goose",
        "westend.goose",
    );
    if let Some(b) = building_named(world, "westend.goose") {
        if let Some(cmd) = crate::town::set_building(world, b, |x| {
            x.use_ = engine::world::BuildingUse::Tavern;
        }) {
            let t = editor::now(world);
            editor.history.record(world, cmd, t);
        }
        editor.build.building = Some(b);
    }
}

/// Round 50: roofs made to fit. A two-storey inn three cells by two (stone below, timber
/// above, a stair up) roofed cell by cell as before, then with "Roof it"; a stone granary
/// gets crow-stepped gables; cut away, each storey shows its rooms.
pub fn town_roofs(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::kit::Style::Stone;
    let v = DVec3::new;
    let front = (v(-9.0, 9.5, -15.0), v(9.0, 3.2, 4.0));
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            world.resource_mut::<crate::ui::EditorDock>().0 =
                egui_dock::DockState::new(vec![Tab::Viewport]);
            meadow(world, editor);
            editor.tool = Tool::Build;
            gilded_goose(world, editor);
            // A stone granary, two cells by two.
            for x in [18.0, 22.0] {
                for z in [2.0, 6.0] {
                    put(world, editor, "floor", Stone, 0, Some(0), v(x, 0.0, z));
                }
            }
            put(world, editor, "door", Stone, 0, Some(0), v(18.0, 0.0, 0.2));
            put(world, editor, "wall", Stone, 0, Some(0), v(22.0, 0.0, 0.2));
            for x in [18.0, 22.0] {
                put(world, editor, "wall", Stone, 0, Some(0), v(x, 0.0, 7.8));
            }
            for z in [2.0, 6.0] {
                put(world, editor, "wall", Stone, 1, Some(0), v(16.2, 0.0, z));
                put(world, editor, "window", Stone, 1, Some(0), v(23.8, 0.0, z));
            }
            for (x, z) in [(17.0, 6.8), (18.0, 6.8), (21.5, 1.2)] {
                put(world, editor, "crate", Stone, 0, None, v(x, 0.12, z));
            }
            for (x, z) in [(22.8, 6.8), (22.8, 5.9)] {
                put(world, editor, "barrel", Stone, 0, None, v(x, 0.12, z));
            }
            for x in [18.0, 22.0] {
                for z in [2.0, 6.0] {
                    put(world, editor, "roof", Stone, 0, Some(1), v(x, 3.0, z));
                }
            }
            name_building(
                world,
                editor,
                "westend.house_1",
                "Granary",
                "westend.granary",
            );
            if let Some(b) = building_named(world, "westend.granary")
                && let Some(cmd) = crate::town::set_building(world, b, |x| {
                    x.use_ = engine::world::BuildingUse::Store;
                })
            {
                let t = editor::now(world);
                editor.history.record(world, cmd, t);
            }
            editor.build.piece = "roof";
        })),
        Step::Camera(front.0, front.1),
        Step::Wait(45),
        Step::Shot("280_before_a_deep_inn_roofed_cell_by_cell"),
        Step::Do(Box::new(|world, editor| {
            if let Some(b) = building_named(world, "westend.goose") {
                crate::town::roof_building(world, editor, b);
                editor.build.building = Some(b);
            }
        })),
        Step::Wait(45),
        Step::Shot("281_roof_it_one_roof_over_the_whole_inn"),
        Step::Do(Box::new(|world, editor| {
            if let Some(b) = building_named(world, "westend.granary") {
                crate::town::roof_building(world, editor, b);
                editor.build.building = Some(b);
            }
        })),
        Step::Camera(v(31.0, 7.5, -9.0), v(18.0, 2.5, 4.0)),
        Step::Wait(45),
        Step::Shot("282_a_stone_granary_with_crow_stepped_gables"),
        Step::Do(Box::new(|world, editor| {
            editor.build.building = building_named(world, "westend.goose");
            editor.build.cutaway = true;
            editor.build.level = Some(1);
        })),
        Step::Camera(v(6.0, 17.0, -4.0), v(6.0, 3.0, 4.0)),
        Step::Wait(45),
        Step::Shot("283_cut_away_the_rooms_upstairs"),
        Step::Do(Box::new(|_, editor| {
            editor.build.level = Some(0);
        })),
        Step::Camera(v(6.0, 14.0, -3.0), v(6.0, 0.0, 4.0)),
        Step::Wait(45),
        Step::Shot("284_and_the_taproom_below"),
        Step::Do(Box::new(|_, editor| {
            editor.build.cutaway = false;
            editor.build.level = None;
        })),
        Step::Camera(v(26.0, 11.0, 24.0), v(10.0, 3.0, 4.0)),
        Step::Wait(45),
        Step::Shot("285_the_inn_and_the_granary_from_the_yard"),
    ];
    ShotScript::new(dir, steps)
}

/// Round 52: names the game's days look for, and trade days. The Gilded Goose is a tavern
/// named westend.goose, which evenings out never find (they look for an inn word in the room's
/// name); one press renames it. The market square is the same for market day. Then the
/// innkeeper and her boy, records with a home and a role but no day, show the day their
/// trade gives them.
/// Round 53: who waits for a spot, hour by hour. The Gilded Goose furnished the way the
/// hand-out did before (beds to each, chairs and the hearth to the household): the innkeeper
/// and her mother both work at the one hearth. Then the hand-out that seats everyone, and a
/// market whose stallholders get a stall each.
pub fn town_crowd(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::kit::Style::Timber;
    use serde_json::json;
    let v = DVec3::new;
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            editor.icons = false;
            real_records_stage(
                world,
                &[(
                    "goose_people.json",
                    json!({"kind": "person", "records": [
                        {"id": "hedda", "name": "Hedda Crane", "role": "Innkeeper",
                         "home": "westend.inn", "work": "westend.inn",
                         "household": "household.crane"},
                        {"id": "tam_crane", "name": "Tam Crane", "role": "Innkeeper's boy",
                         "home": "westend.inn", "household": "household.crane"},
                        {"id": "nell_crane", "name": "Nell Crane", "role": "Innkeeper's mother",
                         "home": "westend.inn", "household": "household.crane"},
                    ]}),
                )],
            );
            world.resource_mut::<crate::ui::EditorDock>().0 =
                egui_dock::DockState::new(vec![Tab::Viewport]);
            meadow(world, editor);
            editor.tool = Tool::Build;
            gilded_goose(world, editor);
            if let Some(b) = building_named(world, "westend.goose") {
                crate::town::rename_room(world, editor, b, "westend.inn");
                crate::town::roof_building(world, editor, b);
                beds_and_chairs_only(world, editor, b, "household.crane");
                editor.build.building = Some(b);
            }
            for x in [2.0, 6.0, 10.0] {
                for z in [-6.0, -10.0] {
                    put(world, editor, "paving", Timber, 0, None, v(x, 0.0, z));
                }
            }
            for x in [3.0, 6.4, 9.8] {
                put(world, editor, "stall", Timber, 2, None, v(x, 0.08, -7.0));
            }
            put(world, editor, "well", Timber, 0, None, v(6.0, 0.08, -10.5));
            if let Some(b) = building_named(world, "westend.square_1") {
                crate::town::rename_room(world, editor, b, "market");
            }
            editor.build.piece = "lamp";
            editor.build.building = building_named(world, "westend.inn");
        })),
        Step::Camera(v(-8.0, 9.0, -16.0), v(6.0, 2.0, 1.0)),
        Step::Wait(45),
        Step::Shot("294_before_two_work_at_one_hearth"),
        Step::Do(Box::new(|world, editor| {
            if let Some(b) = building_named(world, "westend.inn") {
                crate::town::furnish(world, editor, b);
                editor.build.building = Some(b);
            }
        })),
        Step::Wait(40),
        Step::Shot("295_hand_out_the_counter_goes_to_hedda"),
        Step::Do(Box::new(|world, editor| {
            editor.build.building = building_named(world, "market");
        })),
        Step::Camera(v(-4.0, 8.0, -20.0), v(6.0, 0.5, -8.0)),
        Step::Wait(40),
        Step::Shot("296_before_the_stalls_are_anyones"),
        Step::Do(Box::new(|world, editor| {
            if let Some(b) = building_named(world, "market") {
                crate::town::furnish(world, editor, b);
                editor.build.building = Some(b);
            }
        })),
        Step::Wait(40),
        Step::Shot("297_hand_out_a_stall_for_each_stallholder"),
        Step::Do(Box::new(|_, editor| {
            editor.build.chart_day = engine_npc::trades::MARKET_DAY as u64;
        })),
        Step::Wait(30),
        Step::Shot("298_market_day_at_the_market"),
    ];
    ShotScript::new(dir, steps)
}

/// What "Hand out" did before round 53: a bed to each who lives in `b`, its chairs and hearth
/// to the household. Work places stay as they are.
fn beds_and_chairs_only(world: &mut World, editor: &mut Editor, b: Entity, household: &str) {
    use engine::world::SpotKind;
    let Some(room) = world.get::<engine::world::Room>(b).map(|r| r.name.clone()) else {
        return;
    };
    let residents: Vec<String> = crate::town::people(world)
        .iter()
        .filter(|p| crate::town::in_room(&p.home, &room))
        .map(|p| p.npc())
        .collect();
    let here: Vec<crate::town::SpotAt> = crate::town::spots(world)
        .into_iter()
        .filter(|s| s.building == Some(b))
        .collect();
    let mut beds = here.iter().filter(|s| s.spot.kind == SpotKind::Bed);
    for r in &residents {
        if let Some(bed) = beds.next() {
            crate::town::give(world, editor, bed.entity, r);
        }
    }
    for s in &here {
        if matches!(s.spot.kind, SpotKind::Chair | SpotKind::Hearth) {
            crate::town::give(world, editor, s.entity, household);
        }
    }
}

pub fn town_names(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::kit::Style::Timber;
    use crate::records_ui::{Act, View};
    use serde_json::json;
    let v = DVec3::new;
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            editor.icons = false;
            real_records_stage(
                world,
                &[(
                    "goose_people.json",
                    json!({"kind": "person", "records": [
                        {"id": "hedda", "name": "Hedda Crane", "role": "Innkeeper",
                         "home": "westend.goose", "work": "westend.goose",
                         "household": "household.crane"},
                        {"id": "tam_crane", "name": "Tam Crane", "role": "Innkeeper's boy",
                         "home": "westend.goose", "household": "household.crane"},
                        {"id": "nell_crane", "name": "Nell Crane", "role": "Innkeeper's mother",
                         "home": "westend.goose", "household": "household.crane"},
                    ]}),
                )],
            );
            world.resource_mut::<crate::ui::EditorDock>().0 =
                egui_dock::DockState::new(vec![Tab::Viewport]);
            meadow(world, editor);
            editor.tool = Tool::Build;
            gilded_goose(world, editor);
            if let Some(b) = building_named(world, "westend.goose") {
                crate::town::roof_building(world, editor, b);
                crate::town::furnish(world, editor, b);
                editor.build.building = Some(b);
            }
            // A square with stalls, not yet named for market day.
            for x in [2.0, 6.0, 10.0] {
                for z in [-6.0, -10.0] {
                    put(world, editor, "paving", Timber, 0, None, v(x, 0.0, z));
                }
            }
            for x in [3.0, 6.4, 9.8] {
                put(world, editor, "stall", Timber, 2, None, v(x, 0.08, -7.0));
            }
            put(world, editor, "well", Timber, 0, None, v(6.0, 0.08, -10.5));
            editor.build.piece = "lamp";
            editor.build.building = building_named(world, "westend.goose");
        })),
        Step::Camera(v(-8.0, 9.0, -16.0), v(6.0, 2.0, 1.0)),
        Step::Wait(45),
        Step::Shot("288_before_the_inn_is_named_westend_goose"),
        Step::Do(Box::new(|world, editor| {
            if let Some(b) = building_named(world, "westend.goose") {
                crate::town::rename_room(world, editor, b, "westend.inn");
                editor.build.building = Some(b);
            }
        })),
        Step::Wait(40),
        Step::Shot("289_renamed_westend_inn_the_evenings_find_it"),
        Step::Do(Box::new(|world, editor| {
            editor.build.building = building_named(world, "westend.square_1");
        })),
        Step::Camera(v(-4.0, 8.0, -20.0), v(6.0, 0.5, -8.0)),
        Step::Wait(40),
        Step::Shot("290_before_the_square_is_not_the_market"),
        Step::Do(Box::new(|world, editor| {
            if let Some(b) = building_named(world, "westend.square_1") {
                crate::town::rename_room(world, editor, b, "market");
                editor.build.building = Some(b);
            }
        })),
        Step::Wait(40),
        Step::Shot("291_named_market_market_day_comes_here"),
        Step::Do(Box::new(|world, _| {
            world.resource_mut::<crate::ui::EditorDock>().0 =
                egui_dock::DockState::new(vec![Tab::Records, Tab::Viewport]);
        })),
        records_do(|tab| {
            tab.pending.push(Act::Show(View::Kind("person".into())));
            tab.selected = None;
            tab.people_days = true;
            tab.search = "crane".into();
            tab.hour = 19.5;
        }),
        Step::Wait(30),
        Step::Shot("292_the_cranes_days_from_their_trades"),
        records_pick("person", "hedda"),
        records_do(|tab| tab.people_days = false),
        Step::Wait(30),
        Step::Shot("293_hedda_an_innkeepers_day_ready_to_write_in"),
    ];
    ShotScript::new(dir, steps)
}
