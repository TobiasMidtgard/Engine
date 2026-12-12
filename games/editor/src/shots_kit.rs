//! Picture scripts for the building kit (`--script kit_gallery`, `kit_village`, `kit_castle`,
//! `vantress`): every piece in every style, blueprints stamped into a village and a castle,
//! and Vantress's rafts on dark water.

use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::{Cover, KitPiece, Style};

use crate::editor::{Editor, Tab};
use crate::shots::{ShotScript, Step};

pub(crate) fn viewport_only(world: &mut World) {
    world.resource_mut::<crate::ui::EditorDock>().0 =
        egui_dock::DockState::new(vec![Tab::Viewport]);
}

/// Hold the sky at `hour` (10.5 is a clear late morning, 19.5 Vantress's dusk). The sky clock
/// aims the sun in FixedUpdate, which Edit mode doesn't run, so this aims it here the same way.
pub(crate) fn hold_hour(world: &mut World, hour: f32) {
    let Some(mut sky) = world.get_resource::<engine_weather::Sky>().copied() else {
        return;
    };
    sky.hour = hour;
    sky.hours_per_second = 0.0;
    world.insert_resource(sky);
    let (Some(climate), Some(sim)) = (
        world.get_resource::<engine_weather::Climate>(),
        world.get_resource::<engine_weather::WeatherSim>(),
    ) else {
        return;
    };
    let lights = engine_weather::sky::compute_lights(&sky, climate, sim);
    let aim = |toward: Vec3| {
        let up = if toward.y.abs() > 0.99 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        Transform::default()
            .looking_at(-toward.as_dvec3(), up)
            .rotation
    };
    let mut q = world
        .query_filtered::<(&mut Transform, &mut DirectionalLight), With<engine_weather::SunLight>>(
        );
    for (mut t, mut l) in q.iter_mut(world) {
        t.rotation = aim(lights.sun_dir);
        l.illuminance = lights.sun_lux;
    }
    let mut q = world
        .query_filtered::<(&mut Transform, &mut DirectionalLight), With<engine_weather::MoonLight>>(
        );
    for (mut t, mut l) in q.iter_mut(world) {
        t.rotation = aim(lights.moon_dir);
        l.illuminance = lights.moon_lux;
    }
}

/// A loose kit piece at the scene root.
pub fn kit(world: &mut World, piece: KitPiece, at: DVec3, yaw: f64) -> Entity {
    let t = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw as f32));
    crate::town::spawn_kit(world, &piece, t, None).0
}

/// Stamp a blueprint with its frame's origin at `at`, turned `turns` quarters.
#[allow(clippy::too_many_arguments)]
pub fn stamp(
    world: &mut World,
    editor: &mut Editor,
    key: &'static str,
    size: [i32; 3],
    style: Style,
    cover: Option<Cover>,
    at: DVec3,
    turns: u8,
) -> Option<Entity> {
    stamp_varied(world, editor, key, size, style, cover, at, turns, 0)
}

/// `stamp` in one of the blueprint's variants (0 is the plain layout).
#[allow(clippy::too_many_arguments)]
pub fn stamp_varied(
    world: &mut World,
    editor: &mut Editor,
    key: &'static str,
    size: [i32; 3],
    style: Style,
    cover: Option<Cover>,
    at: DVec3,
    turns: u8,
    variant: u32,
) -> Option<Entity> {
    editor.build.variant = variant;
    editor.build.blueprint = Some(key);
    editor.build.bp_size = size;
    editor.build.style = style;
    editor.build.cover = cover;
    // `at` is the middle of the footprint, as under the cursor in the Build tool.
    let rot = Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
    let plan = crate::town_blueprints::plan(key, size, style, cover, false);
    let half = DVec3::new(plan.footprint[0] * 0.5, 0.0, plan.footprint[1] * 0.5);
    let corner = at - rot.as_dquat() * half;
    let e = crate::town::stamp(
        world,
        editor,
        Transform::from_translation(corner).with_rotation(rot),
    );
    editor.build.blueprint = None;
    editor.build.variant = 0;
    e
}

/// Still swamp water with its surface at `at.y`: a round lake `radius` wide, or endless water
/// under everything when `radius` is 0 (the meadow, a little higher, covers it on land).
pub fn lake(world: &mut World, at: DVec3, radius: f32) {
    let body = if radius > 0.0 {
        engine_water::WaterBody::lake(radius)
    } else {
        engine_water::WaterBody::ocean()
    };
    let mut body = body
        .with_bed(engine_water::WaterBed::Flat { depth_m: 6.0 })
        .with_optics(engine_water::WaterOptics::swamp());
    body.waves = engine_water::WaveSettings::lake(60.0);
    body.interactive = false;
    let mut components = serde_json::Map::new();
    components.insert(
        "Transform".into(),
        serde_json::to_value(Transform::from_translation(at)).unwrap_or_default(),
    );
    components.insert(
        "WaterBody".into(),
        serde_json::to_value(&body).unwrap_or_default(),
    );
    let doc = engine::core::scene::EntityDoc {
        name: Some("Blackwater".into()),
        components,
        children: Vec::new(),
    };
    crate::scene_ops::spawn_doc_tree(world, &doc, None);
}

/// Every piece in every style, then roofs, castle pieces, village props and Vantress's.
pub fn kit_gallery(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::shots::meadow(world, editor);
            editor.grid = false;
            editor.icons = false;
            // Walls: a row per style.
            let walls = ["wall", "door", "window", "shop", "balcony", "arch", "half"];
            for (row, style) in Style::ALL.into_iter().enumerate() {
                let z = -(row as f64) * 7.0;
                for (i, key) in walls.iter().enumerate() {
                    let x = -14.0 + i as f64 * 4.0;
                    kit(
                        world,
                        KitPiece::new(key, style).seed(i as u32 * 3 + row as u32),
                        v(x, 0.0, z),
                        0.0,
                    );
                    kit(
                        world,
                        KitPiece::new("floor", style).seed(i as u32),
                        v(x, 0.0, z - 2.0),
                        0.0,
                    );
                }
                for i in 0..=walls.len() {
                    let x = -16.0 + i as f64 * 4.0;
                    kit(world, KitPiece::new("corner", style), v(x, 0.0, z), 0.0);
                }
                // A second storey on the first three, jettied in timber and Vantress.
                for (i, key) in ["window", "balcony", "window"].iter().enumerate() {
                    let x = -14.0 + i as f64 * 4.0;
                    kit(
                        world,
                        KitPiece::new(key, style).level(1).seed(7 + i as u32),
                        v(x, 3.0, z),
                        0.0,
                    );
                }
            }
            // Roofs in five coverings, gabled and hipped, a spire, chimneys, a dormer, a porch.
            let covers = [
                Cover::Clay,
                Cover::Slate,
                Cover::Shingle,
                Cover::Thatch,
                Cover::Copper,
            ];
            for (i, c) in covers.into_iter().enumerate() {
                let x = -18.0 + i as f64 * 10.0;
                let style = if c == Cover::Copper {
                    Style::Lacquer
                } else if c == Cover::Slate {
                    Style::Stone
                } else {
                    Style::Timber
                };
                kit(
                    world,
                    KitPiece::new("roof", style)
                        .cover(c)
                        .sized([8.0, 0.0, 6.0])
                        .seed(i as u32),
                    v(x, 0.0, 30.0),
                    0.0,
                );
                kit(
                    world,
                    KitPiece::new("roof", style)
                        .cover(c)
                        .sized([8.0, 0.0, 6.0])
                        .flags(engine_kit::pieces::roofs::HIP)
                        .seed(i as u32),
                    v(x, 0.0, 40.0),
                    0.0,
                );
            }
            kit(
                world,
                KitPiece::new("cone", Style::Castle).cover(Cover::Slate),
                v(34.0, 0.0, 30.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("chimney", Style::Timber),
                v(34.0, 0.0, 38.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("chimney", Style::Stone),
                v(37.0, 0.0, 38.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("dormer", Style::Timber).cover(Cover::Clay),
                v(34.0, 0.0, 44.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("porch", Style::Timber).cover(Cover::Shingle),
                v(38.0, 0.0, 44.0),
                0.0,
            );
            // Castle pieces.
            kit(
                world,
                KitPiece::new("curtain", Style::Castle).sized([14.0, 8.0, 2.6]),
                v(-6.0, 0.0, 70.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("tower", Style::Castle),
                v(-16.0, 0.0, 70.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("tower", Style::Castle)
                    .cover(Cover::Slate)
                    .flags(1),
                v(4.0, 0.0, 70.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("gatehouse", Style::Castle).cover(Cover::Slate),
                v(20.0, 0.0, 70.0),
                0.0,
            );
            // Village props.
            kit(
                world,
                KitPiece::new("well", Style::Stone).cover(Cover::Shingle),
                v(-12.0, 0.0, 55.0),
                0.0,
            );
            for (i, style) in Style::ALL.into_iter().enumerate() {
                kit(
                    world,
                    KitPiece::new("fence", style),
                    v(-4.0 + i as f64 * 4.5, 0.0, 53.0),
                    0.0,
                );
            }
            kit(
                world,
                KitPiece::new("cart", Style::Timber),
                v(-6.0, 0.0, 59.0),
                0.4,
            );
            kit(
                world,
                KitPiece::new("hay", Style::Timber),
                v(0.0, 0.0, 59.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("woodpile", Style::Timber).cover(Cover::Shingle),
                v(5.0, 0.0, 59.0),
                0.0,
            );
            // Vantress pieces on water.
            lake(world, v(0.0, -0.25, 0.0), 0.0);
            kit(
                world,
                KitPiece::new("raft", Style::Lacquer),
                v(-8.0, 0.35, 150.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("raft", Style::Lacquer).seed(3),
                v(9.5, 0.35, 150.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("rope_bridge", Style::Lacquer).sized([5.5, 0.5, 1.2]),
                v(0.75, 0.35, 150.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("water_tower", Style::Lacquer),
                v(-11.0, 0.35, 147.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("awning", Style::Lacquer).seed(0),
                v(-6.0, 0.35, 153.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("awning", Style::Lacquer).seed(1),
                v(10.0, 0.35, 153.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("lantern", Style::Lacquer),
                v(-2.6, 0.35, 155.4),
                0.0,
            );
            kit(
                world,
                KitPiece::new("lantern", Style::Lacquer),
                v(4.1, 0.35, 155.4),
                std::f64::consts::PI,
            );
            kit(
                world,
                KitPiece::new("anchor", Style::Lacquer),
                v(-17.0, -0.25, 156.0),
                0.0,
            );
            kit(
                world,
                KitPiece::new("skiff", Style::Lacquer),
                v(2.0, -0.25, 160.0),
                0.3,
            );
            kit(
                world,
                KitPiece::new("gangway", Style::Lacquer),
                v(9.5, 0.35, 158.0),
                std::f64::consts::FRAC_PI_2,
            );
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 10.5))),
        Step::Camera(v(-2.0, 17.0, 15.0), v(-2.0, 0.0, -12.0)),
        Step::Wait(60),
        Step::Shot("300_walls_in_four_styles"),
        Step::Camera(v(-10.0, 3.2, 6.0), v(-10.0, 2.0, -1.0)),
        Step::Wait(30),
        Step::Shot("301_timber_walls_close"),
        Step::Camera(v(-10.0, 3.2, -1.0), v(-10.0, 2.0, -8.0)),
        Step::Wait(30),
        Step::Shot("302_stone_walls_close"),
        Step::Camera(v(-10.0, 3.2, -8.0), v(-10.0, 2.0, -15.0)),
        Step::Wait(30),
        Step::Shot("303_castle_walls_close"),
        Step::Camera(v(-10.0, 3.2, -15.0), v(-10.0, 2.0, -22.0)),
        Step::Wait(30),
        Step::Shot("304_vantress_walls_close"),
        Step::Camera(v(10.0, 12.0, 14.0), v(10.0, 1.5, 35.0)),
        Step::Wait(45),
        Step::Shot("305_roofs_clay_slate_shingle_thatch_copper"),
        Step::Camera(v(-16.0, 5.0, 22.0), v(-18.0, 2.0, 30.0)),
        Step::Wait(30),
        Step::Shot("306_clay_tiles_close"),
        Step::Camera(v(2.0, 20.0, 46.0), v(2.0, 4.0, 70.0)),
        Step::Wait(45),
        Step::Shot("307_castle_wall_towers_gatehouse"),
        Step::Camera(v(20.0, 5.0, 82.0), v(20.0, 5.0, 70.0)),
        Step::Wait(30),
        Step::Shot("308_gatehouse_close"),
        Step::Camera(v(-4.0, 6.0, 45.5), v(-4.0, 1.0, 56.0)),
        Step::Wait(45),
        Step::Shot("309_well_fences_cart_hay_woodpile"),
        Step::Camera(v(0.0, 9.0, 136.0), v(0.0, 1.0, 152.0)),
        Step::Wait(60),
        Step::Shot("310_vantress_rafts_bridge_cistern_awnings"),
    ];
    ShotScript::new(dir, steps)
}

/// The generated props and their size (height, width in metres) as prepared for the engine.
const PROPS: &[(&str, f64, f64)] = &[
    ("laurel_statue", 2.6, 1.3),
    ("pylon_bell", 2.2, 2.4),
    ("rain_jar", 1.5, 1.0),
    ("fish_baskets", 0.6, 1.3),
    ("lotus_crate", 0.72, 0.9),
    ("rice_sacks", 1.22, 1.3),
    ("casks", 1.0, 1.94),
    ("chain_winch", 1.6, 1.73),
    ("shop_sign", 1.1, 1.1),
    ("garden_planter", 1.36, 1.6),
];

/// Generated props (`assets/fetched/city/vantress/*.glb`, made with Tripo) in a row on the
/// meadow, facing +Z: the Concourse of Laurels statue on its plinth, then one picture of each
/// prop this machine has, from three-quarters front.
pub fn kit_props(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let have = |name: &str| {
        std::path::Path::new("assets/fetched/city/vantress")
            .join(format!("{name}.glb"))
            .exists()
    };
    // Where each prop stands along x, and whether it is on the plinth.
    let mut row = Vec::new();
    let mut x = 0.0;
    for &(name, h, w) in PROPS {
        if !have(name) {
            continue;
        }
        let statue = name == "laurel_statue";
        x += w * 0.5 + if statue { 1.0 } else { 0.0 };
        row.push((name, x, h, w, statue));
        x += w * 0.5 + 2.4 + if statue { 1.0 } else { 0.0 };
    }
    let placed = row.clone();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::shots::meadow(world, editor);
            editor.grid = false;
            editor.icons = false;
            for &(name, x, _, _, statue) in &placed {
                let mut y = 0.0;
                if statue {
                    let plinth = KitPiece::new("plinth", Style::Lacquer);
                    y = plinth.size().y as f64;
                    kit(world, plinth, v(x, 0.0, 0.0), 0.0);
                }
                prop(world, name, v(x, y, 0.0), 0.0);
            }
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 10.5))),
        Step::Camera(
            v(x * 0.5, 3.4 + x * 0.12, 6.0 + x * 0.55),
            v(x * 0.5, 0.9, 0.0),
        ),
        Step::Wait(60),
        Step::Shot("320_generated_props_row"),
    ];
    for (k, &(name, x, h, w, statue)) in row.iter().enumerate() {
        let base = if statue {
            KitPiece::new("plinth", Style::Lacquer).size().y as f64
        } else {
            0.0
        };
        let size = h.max(w * 0.8) + base * 0.6;
        let d = size * 1.5 + 0.9;
        let mid = base + h * 0.5;
        steps.push(Step::Camera(
            v(x + d * 0.55, mid + d * 0.22, d * 0.85),
            v(x, mid * 0.92, 0.0),
        ));
        steps.push(Step::Wait(12));
        steps.push(Step::Shot(Box::leak(
            format!("{}_{name}", 321 + k).into_boxed_str(),
        )));
    }
    ShotScript::new(dir, steps)
}

/// Before-and-after pictures of generated props: every `assets/fetched/city/compare/*.glb`
/// (sorted by name) on stone paving in morning sun. Files named `<group>__<label>.glb` stand
/// side by side; a `<stem>.txt` beside each holds its width and height in metres. One picture
/// per group, then a close one per file.
pub fn kit_compare(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let folder = std::path::Path::new("assets/fetched/city/compare");
    let mut files: Vec<(String, f64, f64)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "glb" {
                return None;
            }
            let stem = path.file_stem()?.to_str()?.to_string();
            let dims = std::fs::read_to_string(path.with_extension("txt")).unwrap_or_default();
            let mut n = dims
                .split_whitespace()
                .filter_map(|t| t.parse::<f64>().ok());
            Some((stem, n.next().unwrap_or(1.0), n.next().unwrap_or(1.0)))
        })
        .collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    // Groups along z (4 m apart), members along x.
    let mut placed: Vec<(String, DVec3, f64, f64)> = Vec::new();
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (stem, w, h) in files {
        let group = stem.split("__").next().unwrap_or(&stem).to_string();
        if groups.last().map(|g| g.0 != group).unwrap_or(true) {
            groups.push((group, Vec::new()));
        }
        let row = groups.len() - 1;
        let x = groups[row]
            .1
            .last()
            .map(|&k| placed[k].1.x + placed[k].2 * 0.5 + 0.45 + w * 0.5)
            .unwrap_or(0.0);
        groups[row].1.push(placed.len());
        placed.push((stem, v(x, 0.0, row as f64 * 8.0), w, h));
    }
    let scene = placed.clone();
    let rows = groups.len();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::shots::meadow(world, editor);
            editor.grid = false;
            editor.icons = false;
            let paving = KitPiece::new("paving", Style::Stone);
            let top = paving.size().y as f64;
            for row in 0..rows {
                for i in 0..3 {
                    kit(
                        world,
                        paving.clone(),
                        v(-2.0 + 4.0 * i as f64, 0.0, row as f64 * 8.0),
                        0.0,
                    );
                }
            }
            for (stem, at, _, _) in &scene {
                let key = format!("fetched/city/compare/{stem}.glb");
                let t = Transform::from_translation(*at + v(0.0, top, 0.0));
                if let Err(e) = crate::models::spawn_copy(world, &key, t, None) {
                    engine::core::log::warn!("compare: {key}: {e}");
                }
            }
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 10.5))),
    ];
    let mut first = true;
    for (g, (group, members)) in groups.iter().enumerate() {
        let x0 = placed[members[0]].1.x - placed[members[0]].2 * 0.5;
        let last = members[members.len() - 1];
        let x1 = placed[last].1.x + placed[last].2 * 0.5;
        let h = members.iter().map(|&k| placed[k].3).fold(0.0, f64::max);
        let (mid, z) = ((x0 + x1) * 0.5, g as f64 * 8.0);
        let d = ((x1 - x0) * 0.62).max(h * 1.3) + 0.5;
        steps.push(Step::Camera(
            v(mid + d * 0.12, h * 0.75 + d * 0.3, z + d),
            v(mid, h * 0.45, z),
        ));
        steps.push(Step::Wait(if first { 60 } else { 14 }));
        first = false;
        steps.push(Step::Shot(Box::leak(
            format!("36{g}_{group}_side_by_side").into_boxed_str(),
        )));
        for &k in members {
            let (stem, at, w, h) = &placed[k];
            let d = h.max(w * 0.8) * 1.15 + 0.35;
            steps.push(Step::Camera(
                v(at.x + d * 0.5, h * 0.62 + d * 0.3, at.z + d * 0.85),
                v(at.x, h * 0.48, at.z),
            ));
            steps.push(Step::Wait(14));
            steps.push(Step::Shot(Box::leak(
                format!("36{g}_{stem}").into_boxed_str(),
            )));
        }
    }
    ShotScript::new(dir, steps)
}

/// A village round a market and a walled castle beside it, every building stamped from a
/// blueprint and the castle's curtain drawn with the wall tool, as a player would.
pub fn kit_village(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::shots::meadow(world, editor);
            editor.grid = false;
            editor.icons = false;
            // The village, round a market square at x -36.
            let (vx, t, s, c) = (-36.0, Style::Timber, Style::Stone, Style::Castle);
            stamp(
                world,
                editor,
                "market",
                [3, 3, 1],
                s,
                None,
                v(vx, 0.0, 0.0),
                0,
            );
            stamp(
                world,
                editor,
                "inn",
                [4, 3, 2],
                t,
                None,
                v(vx - 18.0, 0.0, -2.0),
                1,
            );
            stamp(
                world,
                editor,
                "shop",
                [2, 2, 2],
                t,
                Some(Cover::Shingle),
                v(vx + 14.0, 0.0, -4.0),
                3,
            );
            stamp(
                world,
                editor,
                "shop",
                [2, 2, 2],
                s,
                None,
                v(vx + 14.0, 0.0, 5.0),
                3,
            );
            for (i, (style, cover)) in [(t, Cover::Clay), (s, Cover::Slate), (t, Cover::Clay)]
                .into_iter()
                .enumerate()
            {
                stamp(
                    world,
                    editor,
                    "townhouse",
                    [2, 3, 3],
                    style,
                    Some(cover),
                    v(vx - 9.0 + i as f64 * 9.0, 0.0, -16.0),
                    0,
                );
            }
            stamp(
                world,
                editor,
                "house",
                [3, 2, 2],
                t,
                None,
                v(vx - 9.0, 0.0, 16.0),
                2,
            );
            stamp(
                world,
                editor,
                "cottage",
                [2, 2, 1],
                t,
                None,
                v(vx + 6.0, 0.0, 16.0),
                2,
            );
            stamp(
                world,
                editor,
                "well",
                [1, 1, 1],
                s,
                None,
                v(vx + 15.0, 0.0, 17.0),
                2,
            );
            stamp(
                world,
                editor,
                "chapel",
                [2, 4, 2],
                c,
                None,
                v(vx, 0.0, -38.0),
                0,
            );
            stamp(
                world,
                editor,
                "farm",
                [3, 2, 1],
                t,
                None,
                v(vx - 26.0, 0.0, 28.0),
                0,
            );
            // The castle at x 42: a keep, a curtain drawn corner to corner, a gatehouse.
            let cx = 42.0;
            stamp(
                world,
                editor,
                "keep",
                [3, 3, 3],
                c,
                None,
                v(cx, 0.0, -6.0),
                0,
            );
            let corner = |x: f64, z: f64| v(cx + x, 0.0, z);
            crate::town::draw_wall(world, editor, None, corner(-22.0, 22.0));
            crate::town::draw_wall(
                world,
                editor,
                Some(corner(-22.0, 22.0)),
                corner(-22.0, -22.0),
            );
            crate::town::draw_wall(
                world,
                editor,
                Some(corner(-22.0, -22.0)),
                corner(22.0, -22.0),
            );
            crate::town::draw_wall(world, editor, Some(corner(22.0, -22.0)), corner(22.0, 22.0));
            // The south wall runs from the corner towers to the gatehouse.
            let r = KitPiece::new("tower", c).size().x as f64 * 0.5;
            let run = 22.0 - 6.0 - r * 0.7;
            for side in [-1.0, 1.0] {
                let mid = corner(side * (6.0 + run * 0.5), 22.0);
                kit(
                    world,
                    KitPiece::new("curtain", c)
                        .sized([run as f32, 0.0, 0.0])
                        .seed(5),
                    mid,
                    0.0,
                );
            }
            stamp(
                world,
                editor,
                "gate",
                [3, 2, 3],
                c,
                None,
                corner(0.0, 22.0),
                0,
            );
            stamp(
                world,
                editor,
                "house",
                [2, 2, 2],
                s,
                Some(Cover::Slate),
                corner(-13.0, 9.0),
                1,
            );
            stamp(
                world,
                editor,
                "well",
                [1, 1, 1],
                s,
                None,
                corner(12.0, 11.0),
                0,
            );
            stamp(
                world,
                editor,
                "watchtower",
                [2, 2, 3],
                c,
                None,
                corner(34.0, -14.0),
                0,
            );
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 10.5))),
        Step::Camera(v(-6.0, 34.0, 52.0), v(-6.0, 2.0, -4.0)),
        Step::Wait(90),
        Step::Shot("330_village_and_castle_overview"),
        Step::Camera(v(-36.0, 18.0, 30.0), v(-36.0, 2.0, -8.0)),
        Step::Wait(30),
        Step::Shot("331_village_market_square"),
        Step::Camera(v(-36.0, 1.7, 6.0), v(-36.0, 4.5, -16.0)),
        Step::Wait(30),
        Step::Shot("332_village_street_level"),
        Step::Camera(v(-36.0, 6.0, -20.0), v(-36.0, 6.0, -40.0)),
        Step::Wait(30),
        Step::Shot("333_village_chapel"),
        Step::Camera(v(80.0, 30.0, 58.0), v(42.0, 4.0, 0.0)),
        Step::Wait(45),
        Step::Shot("334_castle_overview"),
        Step::Camera(v(42.0, 3.0, 46.0), v(42.0, 7.0, 22.0)),
        Step::Wait(30),
        Step::Shot("335_castle_gate_approach"),
        Step::Camera(v(28.0, 14.0, 16.0), v(42.0, 6.0, -6.0)),
        Step::Wait(30),
        Step::Shot("336_castle_bailey_and_keep"),
    ];
    ShotScript::new(dir, steps)
}

/// A model from the generated props folder at `at`, turned `yaw`, if this machine has it (the
/// files stay out of git and the mirror; they live in the project folder).
pub(crate) fn prop(world: &mut World, name: &str, at: DVec3, yaw: f64) {
    let key = format!("fetched/city/vantress/{name}.glb");
    let root = world
        .get_resource::<engine::assets::AssetServer>()
        .map(|s| s.root())
        .unwrap_or_default();
    if !root.join(&key).exists() {
        return;
    }
    let t = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw as f32));
    if let Err(e) = crate::models::spawn_copy(world, &key, t, None) {
        engine::core::log::warn!("vantress: {key}: {e}");
    }
}

/// One of the split, tuned parts (`fetched/city/vantress/parts/<name>.glb`) at `at`, turned
/// `yaw` and scaled, if this machine has it. Parts are combined where they are placed: an
/// empty crate and a heap of lotus roots, a basket and its fish.
pub(crate) fn part(world: &mut World, name: &str, at: DVec3, yaw: f64, scale: f32) {
    let root = world
        .get_resource::<engine::assets::AssetServer>()
        .map(|s| s.root())
        .unwrap_or_default();
    // `VANTRESS_PARTS` names another folder beside `parts` to look in first (a set with
    // smaller textures, for a machine short of memory).
    let mut key = format!("fetched/city/vantress/parts/{name}.glb");
    if let Ok(folder) = std::env::var("VANTRESS_PARTS") {
        let other = format!("fetched/city/vantress/{folder}/{name}.glb");
        if root.join(&other).exists() {
            key = other;
        }
    }
    if !root.join(&key).exists() {
        return;
    }
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y(yaw as f32))
        .with_scale(Vec3::splat(scale));
    if let Err(e) = crate::models::spawn_copy(world, &key, t, None) {
        engine::core::log::warn!("vantress: {key}: {e}");
    }
}
