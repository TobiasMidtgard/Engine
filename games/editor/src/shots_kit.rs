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
    // (The sky's own clock runs by fixed steps, which do not run while a scene is edited; what
    // goes by the hour, a window's candle or a lighthouse, reads it here.)
    if let Some(mut state) = world.get_resource_mut::<engine::world::WeatherState>() {
        state.time_of_day_h = sky.hour;
        state.day_of_year = sky.day_of_year;
        state.sun_direction = lights.sun_dir;
    }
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

/// The street-life pieces (`--script kit_street`): six old rafts with one new deck among
/// them, and along the back row a doorstep bench, a wash tub, eel pots, a net rack, a timber
/// stack with its sawhorse, a cook stand and the six shop signs. The row in two halves, each
/// piece close, the old deck beside the new, then the cook stand and a sign's lantern at dusk.
pub fn kit_street(dir: impl Into<PathBuf>) -> ShotScript {
    use engine_kit::pieces::{street, water};
    let v = DVec3::new;
    let wait = std::env::var("VANTRESS_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let (east, south, deck) = (12.12, 9.72, 0.6);
    // Each piece, where it stands along the back row and how near the camera goes.
    let row: [(&'static str, f64, u32, u32, f64); 12] = [
        ("stoop", -15.6, 0, 0, 2.6),
        ("stoop", -13.2, 75, 0, 2.6),
        ("wash_tub", -10.4, 0, 0, 2.8),
        ("eel_pots", -7.3, 0, 0, 3.0),
        ("net_rack", -3.4, 0, 0, 4.2),
        ("timber_stack", 1.6, 0, street::SAWHORSE, 4.6),
        ("cook_stand", 6.6, 0, 0, 3.6),
        ("shop_sign", 9.6, 0, street::SIGN_LANTERN, 3.8),
        ("shop_sign", 11.0, 1, 0, 3.8),
        ("shop_sign", 12.4, 2, street::SIGN_LANTERN, 3.8),
        ("shop_sign", 13.8, 3, 0, 3.8),
        ("shop_sign", 15.2, 4, street::SIGN_LANTERN, 3.8),
    ];
    let z = -1.6;
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "vantress".into();
            editor.grid = false;
            editor.icons = false;
            lake(world, v(0.0, 0.0, 0.0), 0.0);
            for i in -1..=1 {
                for j in 0..2 {
                    // The front row's east raft is the new one.
                    let fresh = if i == 1 && j == 1 { water::FRESH } else { 0 };
                    let raft = KitPiece::new("raft", Style::Lacquer)
                        .sized([12.0, deck as f32, 9.6])
                        .seed(((i + 1) * 2 + j) as u32 * 175 + 25)
                        .flags(1 | fresh);
                    kit(world, raft, v(i as f64 * east, deck, j as f64 * south), 0.0);
                }
            }
            for (key, x, seed, flags, _) in row {
                let piece = KitPiece::new(key, Style::Lacquer).seed(seed).flags(flags);
                kit(world, piece, v(x, deck, z), 0.0);
            }
            kit(
                world,
                KitPiece::new("shop_sign", Style::Lacquer).seed(5),
                v(16.6, deck, z),
                0.0,
            );
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 15.2))),
        // The row in two halves: what stands at doors and on quays, then timber, a cook
        // and the signs.
        Step::Camera(v(-8.7, deck + 2.3, 6.0), v(-8.7, deck + 0.5, z)),
        Step::Wait(wait),
        Step::Shot("600_a_bench_a_wash_tub_eel_pots_and_a_net"),
        Step::Camera(v(8.9, deck + 2.6, 6.4), v(8.9, deck + 1.0, z)),
        Step::Wait(wait),
        Step::Shot("601_timber_a_cook_and_six_trades"),
    ];
    for (k, (key, x, _, _, d)) in row.into_iter().enumerate() {
        steps.push(if key == "shop_sign" {
            // A sign is read from the lane, looking up at its board.
            Step::Camera(
                v(x + 2.6, deck + 1.8, z + 2.4),
                v(x - 1.2, deck + 2.5, z + 0.5),
            )
        } else {
            Step::Camera(
                v(x + d * 0.45, deck + 0.9 + d * 0.28, z + d),
                v(x, deck + 0.3 + d * 0.12, z),
            )
        });
        steps.push(Step::Wait(wait));
        steps.push(Step::Shot(Box::leak(
            format!("{}_{key}", 602 + k).into_boxed_str(),
        )));
    }
    let mut last = vec![
        // The seam between the old deck and the new one, from above and then at eye height.
        Step::Camera(
            v(east * 0.5, deck + 5.0, south + 6.5),
            v(east * 0.5, deck, south),
        ),
        Step::Wait(wait),
        Step::Shot("620_an_old_deck_and_a_new_one"),
        Step::Camera(
            v(east * 0.5 - 5.0, deck + 1.7, south + 3.0),
            v(east * 0.5 + 4.0, deck, south - 1.0),
        ),
        Step::Wait(wait),
        Step::Shot("621_the_same_decks_walked_along"),
        Step::Camera(v(-8.0, deck + 1.7, south + 4.2), v(-1.0, deck, south - 3.0)),
        Step::Wait(wait),
        Step::Shot("622_puddles_moss_and_sedge"),
        Step::Do(Box::new(|world, _| hold_hour(world, 19.5))),
        Step::Camera(v(9.4, deck + 1.9, z + 5.2), v(8.4, deck + 1.2, z)),
        Step::Wait(wait),
        Step::Shot("630_the_cook_stand_and_a_sign_at_dusk"),
    ];
    steps.append(&mut last);
    // `VANTRESS_ONLY` ("600,620") picks shots: a view not asked for is not waited for.
    let only = std::env::var("VANTRESS_ONLY").unwrap_or_default();
    if !only.is_empty() {
        let wanted = |name: &str| only.split(',').any(|n| name.starts_with(n));
        let mut kept = Vec::new();
        let mut view = Vec::new();
        for step in steps {
            match step {
                Step::Camera(..) | Step::Wait(_) if !kept.is_empty() => view.push(step),
                Step::Shot(name) => {
                    if wanted(name) {
                        kept.append(&mut view);
                        kept.push(Step::Shot(name));
                    }
                    view.clear();
                }
                // (The scene's own steps, and the hour: always.)
                other => {
                    kept.append(&mut view);
                    kept.push(other);
                }
            }
        }
        steps = kept;
    }
    ShotScript::new(dir, steps)
}

/// The rain pieces (`--script kit_rain`): a workshop with a cane gutter under its eave, the
/// chain of cups at the gutter's end and the barrel under it, a chain into a bowl at its
/// other corner; and paper umbrellas, five open to dry, one up and two in a jar. Each dry in
/// the afternoon, then the water running in the rain.
pub fn kit_rain(dir: impl Into<PathBuf>) -> ShotScript {
    use engine_kit::pieces::rain;
    let v = DVec3::new;
    let wait = std::env::var("VANTRESS_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let deck = 0.6;
    let piece = |key: &str, size: [f32; 3], seed: u32, flags: u32| {
        KitPiece::new(key, Style::Lacquer)
            .sized(size)
            .seed(seed)
            .flags(flags)
    };
    // The end of the workshop's long eave (`vantress_eaves`), and the length of its gutter.
    let (eave, long) = (v(2.78, deck + 4.04, 2.94), 5.6);
    let drop = rain::gutter_drop(long) as f64;
    let views: [(&'static str, DVec3, DVec3); 7] = [
        ("eave", v(7.6, deck + 2.3, 5.4), v(2.7, deck + 2.3, 0.6)),
        ("cups", v(3.9, deck + 3.6, 4.3), v(2.78, deck + 3.2, 2.9)),
        ("barrel", v(4.3, deck + 1.7, 4.2), v(2.85, deck + 0.5, 2.9)),
        ("bowl", v(-1.2, deck + 1.1, 4.7), v(-2.45, deck + 0.3, 3.2)),
        (
            "umbrellas",
            v(-6.4, deck + 2.4, 11.4),
            v(-6.0, deck + 0.4, 6.6),
        ),
        (
            "drying",
            v(-4.6, deck + 1.2, 9.0),
            v(-5.4, deck + 0.35, 7.0),
        ),
        (
            "up_and_shut",
            v(4.6, deck + 1.5, 11.2),
            v(3.6, deck + 1.2, 7.0),
        ),
    ];
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "vantress".into();
            editor.grid = false;
            editor.icons = false;
            lake(world, v(0.0, 0.0, 0.0), 0.0);
            for i in -1..=1 {
                for j in 0..2 {
                    let raft = piece(
                        "raft",
                        [12.0, deck as f32, 9.6],
                        ((i + 1) * 2 + j) as u32 * 175 + 25,
                        1,
                    );
                    kit(world, raft, v(i as f64 * 12.12, deck, j as f64 * 9.72), 0.0);
                }
            }
            part(world, "workshop", v(0.0, deck, 0.0), 0.0, 1.0);
            let quarter = std::f64::consts::FRAC_PI_2;
            kit(
                world,
                piece("rain_gutter", [long, 0.0, 0.0], 0, 0),
                eave,
                -quarter,
            );
            let foot = eave.with_y(deck + rain::BARREL_BRIM as f64);
            let chain = (eave.y - drop - foot.y) as f32;
            kit(
                world,
                piece("rain_chain", [0.0, chain, 0.0], 0, 0),
                foot,
                0.0,
            );
            kit(
                world,
                piece("rain_barrel", [0.0; 3], 0, 0),
                foot.with_y(deck) + v(0.09, 0.0, 0.0),
                quarter,
            );
            kit(
                world,
                piece("rain_barrel", [0.0; 3], 25, rain::BARREL_LID),
                v(3.4, deck, 1.6),
                quarter,
            );
            let bowl = v(-2.32, deck, 3.18);
            kit(
                world,
                piece("rain_chain", [0.0, 4.0, 0.0], 25, rain::CHAIN_BOWL),
                bowl,
                0.0,
            );
            for k in 0..5 {
                let at = v(-8.4 + 1.5 * k as f64, deck, 6.4 + 0.5 * (k % 2) as f64);
                kit(
                    world,
                    piece("umbrella", [0.0; 3], k, 0),
                    at,
                    0.5 + 1.3 * k as f64,
                );
            }
            kit(
                world,
                piece("umbrella", [2.3, 2.45, 2.3], 0, rain::UMBRELLA_UP),
                v(4.2, deck, 7.0),
                0.0,
            );
            kit(
                world,
                piece("umbrella", [0.0; 3], 1, rain::UMBRELLA_SHUT),
                v(2.4, deck, 7.4),
                0.0,
            );
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 15.2))),
    ];
    for (n, wet) in [false, true].into_iter().enumerate() {
        if wet {
            steps.push(Step::Do(Box::new(|world, _| {
                crate::town_mood::Air::Rain.set(world);
            })));
        }
        for (k, (name, eye, to)) in views.into_iter().enumerate() {
            steps.push(Step::Camera(eye, to));
            steps.push(Step::Wait(wait));
            let sky = if wet { "in_the_rain" } else { "dry" };
            steps.push(Step::Shot(Box::leak(
                format!("{}_{name}_{sky}", 640 + 10 * n + k).into_boxed_str(),
            )));
        }
    }
    ShotScript::new(dir, steps)
}

/// `--script kit_landmarks`: what a city is known by, close up on rafts of their own (690 to
/// 698): the market's tents, the great hides, a slipway with its hull, the halls' gold names,
/// and a garden bed and a tree in a tub with what grows in them. `VANTRESS_WAIT` is the frames
/// before each.
pub fn kit_landmarks(dir: impl Into<PathBuf>) -> ShotScript {
    use engine_kit::pieces::{garden, landmarks};
    let v = DVec3::new;
    let wait = std::env::var("VANTRESS_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let deck = 0.6;
    let piece = |key: &str, size: [f32; 3], seed: u32, flags: u32| {
        KitPiece::new(key, Style::Lacquer)
            .sized(size)
            .seed(seed)
            .flags(flags)
    };
    let raft = |i: i32| i as f64 * 26.0;
    let views: [(&'static str, DVec3, DVec3); 9] = [
        ("tents", v(6.6, 3.4, 9.6), v(0.0, 2.0, 0.0)),
        ("under_a_tent", v(0.6, 2.3, 5.4), v(-2.4, 1.7, 0.0)),
        ("hides", v(raft(1) + 7.0, 3.6, 13.5), v(raft(1), 4.6, 0.0)),
        ("beast", v(raft(1) + 0.5, 4.4, 8.6), v(raft(1), 5.0, 0.0)),
        (
            "slipway",
            v(raft(2) + 11.0, 4.6, 16.0),
            v(raft(2), 0.8, 8.6),
        ),
        ("hull", v(raft(2) - 5.2, 3.0, 13.6), v(raft(2), 0.9, 8.4)),
        ("names", v(raft(3), 4.4, 11.0), v(raft(3), 4.0, 0.0)),
        ("garden", v(raft(4) + 6.4, 3.0, 9.6), v(raft(4), 1.8, 0.0)),
        (
            "bed",
            v(raft(4) - 1.0, 2.3, 7.0),
            v(raft(4) - 2.6, 1.3, 3.2),
        ),
    ];
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "vantress".into();
            editor.grid = false;
            editor.icons = false;
            lake(world, v(raft(2), 0.0, 0.0), 0.0);
            for i in 0..5 {
                let deck_of = piece("raft", [12.0, deck as f32, 9.6], i * 175 + 25, 1);
                kit(world, deck_of, v(raft(i as i32), deck, 0.0), 0.0);
            }
            for (k, (x, z, yaw)) in [(-3.6, 0.4, 0.2), (0.3, -1.6, -0.1), (3.9, 0.9, -0.3)]
                .into_iter()
                .enumerate()
            {
                let tent = piece("market_tent", [3.1, 3.2, 2.9], k as u32 * 26, 0);
                kit(world, tent, v(x, deck, z), yaw);
            }
            kit(
                world,
                piece("hide_frame", [10.8, 7.8, 0.0], 3, landmarks::HIDE_BEAST),
                v(raft(1), deck, -0.6),
                0.0,
            );
            kit(
                world,
                piece("slipway", [5.0, 1.9, 10.4], 25, landmarks::SLIP_HULL),
                v(raft(2), deck, 4.8),
                0.0,
            );
            for k in 0..landmarks::NAMES.len() as u32 {
                let (col, row) = (k % 2, k / 2);
                let at = v(
                    raft(3) + col as f64 * 5.8 - 2.9,
                    deck + 1.2 + row as f64 * 1.5,
                    0.0,
                );
                kit(world, piece("hall_sign", [5.4, 0.8, 0.0], k, 0), at, 0.0);
            }
            let bed = piece("garden_bed", [6.0, 0.5, 1.5], 0, garden::BED_SEAT);
            kit(world, bed, v(raft(4) - 2.4, deck, 3.0), 0.0);
            let earth = deck + 0.5 - garden::EARTH as f64 + 0.03;
            for k in 0..3 {
                let at = v(raft(4) - 4.4 + 2.0 * k as f64, earth, 3.0);
                let tall = [7.4, 5.8, 8.2][k as usize];
                crate::shots_vantress_city::grow(world, "italian cypress", at, tall);
            }
            for (k, name) in ["wildflowers", "fern", "bluebell", "fern", "wildflowers"]
                .into_iter()
                .enumerate()
            {
                let at = v(raft(4) - 4.9 + 1.2 * k as f64, earth, 3.35);
                crate::shots_vantress_city::grow(world, name, at, 0.42);
            }
            crate::shots_vantress_city::tub(
                world,
                "rowan",
                v(raft(4) + 1.4, deck, -1.2),
                2.1,
                7.6,
                3,
            );
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 10.4))),
    ];
    for (k, (name, eye, to)) in views.into_iter().enumerate() {
        steps.push(Step::Camera(eye, to));
        steps.push(Step::Wait(if k == 0 { wait * 2 } else { wait }));
        steps.push(Step::Shot(Box::leak(
            format!("{}_{name}", 690 + k).into_boxed_str(),
        )));
    }
    ShotScript::new(dir, steps)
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

/// "Dress it" (`--script kit_dress`): four houses in a row on a meadow and a raft house on
/// black water, bare as the blueprints stamp them (660 on), dressed with one press each
/// (670 on), and pressed again with "A lot" (680 on).
pub fn kit_dress(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::town_dress::{Much, dress};
    let v = DVec3::new;
    let wait = std::env::var("VANTRESS_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let street: [(&'static str, DVec3, DVec3); 4] = [
        ("a_street", v(-17.0, 3.4, 17.0), v(-1.0, 1.6, 1.0)),
        ("a_house", v(5.5, 2.0, 12.5), v(-0.5, 1.4, 3.0)),
        ("a_shop", v(9.0, 1.9, 11.5), v(15.0, 1.3, 3.5)),
        ("a_townhouse", v(-9.5, 1.9, 12.5), v(-14.5, 1.4, 5.0)),
    ];
    let raft: [(&'static str, DVec3, DVec3); 2] = [
        ("a_raft_house", v(-9.0, 3.2, 12.0), v(0.0, 1.8, 0.0)),
        ("its_corner", v(7.5, 2.2, 8.5), v(2.0, 1.2, 1.5)),
    ];
    let mut steps = Vec::new();
    for water in [false, true] {
        steps.push(Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            editor.grid = false;
            editor.icons = false;
            if water {
                crate::editor::new_scene(world, editor);
                crate::scene_ops::clear_scene(world);
                editor.history.clear();
                editor.selection.clear();
                lake(world, v(0.0, 0.0, 0.0), 0.0);
                let (key, at) = ("raft_house", v(0.0, 0.0, 0.0));
                stamp(world, editor, key, [2, 2, 3], Style::Lacquer, None, at, 0);
            } else {
                crate::shots::meadow(world, editor);
                let (t, s) = (Style::Timber, Style::Stone);
                for (key, size, style, cover, x) in [
                    ("townhouse", [2, 3, 3], t, Some(Cover::Clay), -14.5),
                    ("house", [3, 2, 2], t, None, 0.0),
                    ("shop", [2, 2, 2], s, None, 14.5),
                ] {
                    let at = v(x, 0.0, 0.0);
                    stamp(world, editor, key, size, style, cover, at, 0);
                }
                let (key, at) = ("cottage", v(-3.0, 0.0, 24.0));
                stamp(world, editor, key, [2, 2, 1], t, None, at, 2);
            }
        })));
        steps.push(Step::Wait(3));
        steps.push(Step::Do(Box::new(|world, _| hold_hour(world, 16.0))));
        let views: &[_] = if water { &raft } else { &street };
        for (take, much) in [None, Some(Much::LivedIn), Some(Much::Lot)]
            .into_iter()
            .enumerate()
        {
            if let Some(much) = much {
                steps.push(Step::Do(Box::new(move |world, editor| {
                    editor.build.dressed.much = much;
                    for (b, name) in crate::town::buildings(world) {
                        let n = dress(world, editor, &[b]);
                        engine::core::log::info!("dress: {name}, {n} things");
                    }
                    editor.selection.clear();
                })));
            }
            for (k, &(name, eye, to)) in views.iter().enumerate() {
                steps.push(Step::Camera(eye, to));
                steps.push(Step::Wait(wait));
                let how = ["bare", "dressed", "dressed_a_lot"][take];
                let n = 660 + 10 * take + k + if water { street.len() } else { 0 };
                steps.push(Step::Shot(Box::leak(
                    format!("{n}_{name}_{how}").into_boxed_str(),
                )));
            }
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
    part_at(world, name, at, yaw, scale);
}

/// [`part`], handing back the model's root where this machine has it.
pub(crate) fn part_at(
    world: &mut World,
    name: &str,
    at: DVec3,
    yaw: f64,
    scale: f32,
) -> Option<Entity> {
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
        return None;
    }
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y(yaw as f32))
        .with_scale(Vec3::splat(scale));
    match crate::models::spawn_copy(world, &key, t, None) {
        Ok(e) => Some(e),
        Err(e) => {
            engine::core::log::warn!("vantress: {key}: {e}");
            None
        }
    }
}

/// Where a world point is on the screen (the window's middle before a view has been drawn).
pub(crate) fn screen(editor: &Editor, at: DVec3) -> egui::Pos2 {
    editor
        .view
        .and_then(|v| v.project(at))
        .unwrap_or(egui::pos2(800.0, 450.0))
}

/// Queue input events for the next frame, as a user's hands would make them.
pub(crate) fn inject(world: &mut World, events: Vec<egui::Event>) {
    world
        .resource_mut::<crate::egui_bridge::EguiInput>()
        .injected
        .extend(events);
}

/// The cursor moved onto a world point, then the left button pressed or let go there.
pub(crate) fn mouse(at: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(at),
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

/// Place generated model `name` of Vantress's parts at `at`, turned `turns` quarters, the way
/// a click in the Build tool does (`None` on a machine without the models).
fn put(world: &mut World, editor: &mut Editor, name: &str, at: DVec3, turns: u8) -> Option<Entity> {
    let key = format!("fetched/city/vantress/parts/{name}.glb");
    let root = world
        .get_resource::<engine::assets::AssetServer>()
        .map(|s| s.root())
        .unwrap_or_default();
    if !root.join(&key).exists() {
        return None;
    }
    editor.build.model = Some(key.clone());
    editor.build.turns = turns;
    let t = crate::town::model_at(&editor.build, at, false);
    crate::town::place_model(world, editor, &key, t)
}

/// Sets how far from the meter the editor's camera takes its pictures, in stops.
fn meter(world: &mut World, editor: &Editor, compensation: f32) {
    if let Some(mut c) = world.get_mut::<Camera>(editor.camera) {
        c.exposure = Exposure::Auto {
            min_ev100: -3.0,
            max_ev100: 18.0,
            speed: 2.0,
            compensation,
        };
    }
}

/// The sump for a town on open water seen from above: Vantress's water without its froth.
/// (The froth lies in thin windrows, but where the rows' field runs flat one swells into a
/// pad tens of meters wide, tan and full of square holes: lit by the sun on dark water it
/// reads from the air as a sandbank. Between the city's islands there is no room for one.)
fn open_sump(world: &mut World) {
    crate::shots_vantress_city::sump_water(world);
    let mut bodies = world.query::<&mut engine_water::WaterBody>();
    for mut body in bodies.iter_mut(world) {
        body.scum.scum = 0.0;
    }
}

/// A town of Vantress stamped ward by ward in the Build tool (450 to 458): open sump water
/// with a ward's decks under the cursor, the Lantern Ward built by a real click, three more
/// wards by three more clicks, four bridges between them (two clicks each), a lane and a
/// channel of the town at eye height, a quay at dusk, and the town at dusk from the air.
/// `VANTRESS_ONLY` picks shots, `VANTRESS_WAIT` the frames before each.
pub fn kit_wards(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::editor::Tool;
    use crate::shots_vantress::DECK;
    use crate::shots_vantress_city::{WARD_PITCH, WARDS};
    let v = DVec3::new;
    let wait = std::env::var("VANTRESS_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let (east, south) = WARD_PITCH;
    let ward = |key: &str| WARDS.iter().position(|w| w.0 == key).unwrap_or(0);
    // The wards and where each one's first raft goes, in rafts east and south of the first
    // ward's: Argent Heights two rafts of water to its east, Reedwalk two to its south, the
    // Raftworks in the corner between those two.
    let town: [(usize, f64, f64); 4] = [
        (ward("lantern"), 0.0, 0.0),
        (ward("heights"), 7.0, 0.0),
        (ward("reedwalk"), 0.0, 6.0),
        (ward("raftworks"), 6.0, 5.0),
    ];
    // The cursor for the first click: over the middle of where the Lantern Ward will lie.
    let cursor = v(2.0 * east, 0.0, 1.5 * south);
    // (From the south and high, as the city's own picture is taken; the palette covers the
    // left of the view, so the town sits right of the middle.)
    let overview = (v(50.0, 60.0, 122.0), v(50.0, 0.0, 44.0));
    let only = std::env::var("VANTRESS_ONLY").unwrap_or_default();
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "vantress".into();
            editor.grid = false;
            editor.icons = false;
            lake(world, v(0.0, 0.0, 0.0), 0.0);
            open_sump(world);
            editor.build.building = None;
            // A clear afternoon: from above, the weather's haze would lie over the town
            // like milk.
            world.resource_mut::<FogSettings>().density = 40e-6;
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
            }
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| {
            hold_hour(world, 16.4);
            // No clouds: on open water seen from above, their shadows cut the sunlit silt
            // into tan and dark fields.
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
                weather.cloud_cover = 0.0;
            }
        })),
        Step::Tool(Tool::Build),
        Step::Do(Box::new(move |world, editor| {
            editor.build.blueprint = None;
            editor.build.model = None;
            editor.build.ward = Some(town[0].0);
            // (From this high the meter reads mostly water and would wash the houses out.)
            meter(world, editor, -1.4);
        })),
        Step::Camera(overview.0, overview.1),
        Step::Wait(8),
        Step::Do(Box::new(move |world, editor| {
            let at = screen(editor, cursor);
            inject(world, vec![egui::Event::PointerMoved(at)]);
        })),
        Step::Wait(wait),
        Step::Shot("450_open_water_and_a_wards_decks_under_the_cursor"),
        Step::Do(Box::new(move |world, editor| {
            inject(world, mouse(screen(editor, cursor), true));
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            inject(world, mouse(screen(editor, cursor), false));
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            inject(world, vec![egui::Event::PointerGone]);
            // If the script's click missed (a window too small for the view), build it the
            // way the click does.
            let placed = {
                let mut models = world.query_filtered::<(), (
                    With<crate::models::Model>,
                    With<crate::scene_ops::InScene>,
                )>();
                models.iter(world).count()
            };
            if placed == 0 {
                engine::core::log::warn!("kit_wards: the click built no ward");
                crate::town::place_ward(world, editor, town[0].0, v(0.0, 0.0, 0.0));
            }
        })),
        Step::Wait(wait),
        Step::Shot("451_one_click_the_lantern_ward"),
        // Three more clicks: three more wards, two rafts of water from the first.
        Step::Do(Box::new(move |world, editor| {
            for &(k, i, j) in &town[1..] {
                editor.build.ward = Some(k);
                crate::town::place_ward(world, editor, k, v(i * east, 0.0, j * south));
            }
        })),
        Step::Wait(wait),
        Step::Shot("452_three_more_clicks_argent_heights_reedwalk_and_the_raftworks"),
        // Four bridges in a ring, two clicks each: pile bridges with lanterns from the
        // Lantern Ward to Argent Heights and from Reedwalk to the Raftworks, rope bridges
        // from the Lantern Ward to Reedwalk and from Argent Heights to the Raftworks.
        Step::Do(Box::new(move |world, editor| {
            editor.build.ward = None;
            editor.build.style = Style::Lacquer;
            editor.build.cover = None;
            editor.build.span_from = None;
            editor.build.piece = "pile_bridge";
            editor.build.kind = 1;
            crate::town::span(
                world,
                editor,
                v(4.0 * east + 5.75, DECK, south),
                v(7.0 * east - 5.75, DECK, south),
            );
            crate::town::span(
                world,
                editor,
                v(3.0 * east + 5.75, DECK, 6.0 * south),
                v(6.0 * east - 5.75, DECK, 6.0 * south),
            );
            editor.build.piece = "rope_bridge";
            editor.build.kind = 0;
            crate::town::span(
                world,
                editor,
                v(2.0 * east, DECK, 3.0 * south + 4.55),
                v(2.0 * east, DECK, 6.0 * south - 4.55),
            );
            crate::town::span(
                world,
                editor,
                v(8.0 * east, DECK, 2.0 * south + 4.55),
                v(8.0 * east, DECK, 5.0 * south - 4.55),
            );
        })),
        Step::Wait(wait),
        Step::Shot("453_four_bridges_two_clicks_each_a_town"),
        Step::Tool(Tool::Select),
        Step::Do(Box::new(|world, editor| {
            meter(world, editor, 0.0);
            // (At eye height the froth belongs: it rims the weed against quays and hulls.)
            crate::shots_vantress_city::sump_water(world);
        })),
        // A lane of the Lantern Ward at eye height, from its east end toward the low sun. (The
        // houses stand along the back of each raft, their doors 2.4 m short of its south
        // edge: the lane's middle is 3.6 m south of the rafts' middles.)
        Step::Camera(
            v(42.0, DECK + 1.65, south + 3.6),
            v(0.0, DECK + 2.8, south + 3.4),
        ),
        Step::Wait(wait),
        Step::Shot("454_a_lane_of_the_stamped_ward"),
        // From a boat in the channel to Argent Heights, the sun behind: the bridge and the
        // Lantern Ward's east quay.
        Step::Camera(v(72.0, 1.4, -8.0), v(56.0, 4.0, 14.0)),
        Step::Wait(wait),
        Step::Shot("455_the_channel_and_the_bridge_from_a_boat"),
        // The same lane from its west end, the sun behind.
        Step::Camera(
            v(6.5, DECK + 1.7, south + 3.85),
            v(44.0, DECK + 2.8, south + 3.6),
        ),
        Step::Wait(wait),
        Step::Shot("458_the_same_lane_looking_east"),
        // Dusk: the Lantern Ward's south quay and the rope bridge from the water.
        Step::Do(Box::new(|world, _| hold_hour(world, 18.6))),
        Step::Camera(v(34.0, 1.5, 44.0), v(18.0, 5.0, 30.0)),
        Step::Wait(wait),
        Step::Shot("456_the_south_quay_at_dusk"),
        // The town at dusk from the air, lit as the city is from there: an overcast sky, and
        // the lanterns six times as bright over six tenths of their reach.
        Step::Do(Box::new(|world, editor| {
            hold_hour(world, 18.48);
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.cloud_cover = 1.0;
            }
            let mut lamps = world.query::<&mut PointLight>();
            for mut lamp in lamps.iter_mut(world) {
                lamp.intensity_lm *= 6.0;
                lamp.range *= 0.6;
            }
            meter(world, editor, -0.4);
            open_sump(world);
        })),
        Step::Camera(overview.0, overview.1),
        Step::Wait(wait * 2),
        Step::Shot("457_the_town_at_dusk_from_the_air"),
    ];
    // `VANTRESS_ONLY` ("451,455") takes only those pictures: the others' waits go too.
    let wanted =
        |name: &str| only.is_empty() || only.split(',').any(|n| name.starts_with(n.trim()));
    let mut kept: Vec<Step> = Vec::new();
    for step in steps {
        if let Step::Shot(name) = &step
            && !wanted(name)
        {
            if matches!(kept.last(), Some(Step::Wait(n)) if *n == wait) {
                kept.pop();
            }
            continue;
        }
        kept.push(step);
    }
    ShotScript::new(dir, kept)
}

/// A corner of Vantress built by hand from the generated models (440 to 446): bare rafts, a
/// tenement that follows the cursor and is placed with a real click, a row of houses, then
/// stalls, lamps, goods and boats the same way, a tavern over the channel with a bridge and
/// lantern strings to it, the quay walked along, and the corner at dusk.
/// `VANTRESS_ONLY` picks shots, `VANTRESS_WAIT` the frames before each.
pub fn kit_models(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::editor::Tool;
    use crate::shots_vantress::DECK;
    let v = DVec3::new;
    let wait = std::env::var("VANTRESS_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let l = Style::Lacquer;
    // Where the first house goes: on the quay's west raft, its back to the south edge.
    let first = v(-6.75, DECK, 2.25);
    // (The afternoon sun stands in the north-east: the houses look north and the views are
    // taken from the north-east and the east, with the light.)
    let overview = (v(33.0, 16.5, -27.5), v(-1.5, 2.5, -7.5));
    let only = std::env::var("VANTRESS_ONLY").unwrap_or_default();
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "vantress".into();
            editor.grid = false;
            editor.icons = false;
            lake(world, v(0.0, 0.0, 0.0), 0.0);
            // A quay of three rafts, and a fourth over a 12 m channel to the north.
            for at in [
                v(-12.0, DECK, 0.0),
                v(0.0, DECK, 0.0),
                v(12.0, DECK, 0.0),
                v(0.0, DECK, -24.0),
            ] {
                stamp_varied(world, editor, "raft", [3, 3, 0], l, None, at, 0, 0);
            }
            open_sump(world);
            editor.build.building = None;
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 15.5))),
        Step::Tool(Tool::Build),
        // "Vary" on, the tenement picked, turned to look north over the channel.
        Step::Do(Box::new(move |_, editor| {
            editor.build.variant = 1;
            editor.build.turns = 2;
            editor.build.blueprint = None;
            editor.build.model = Some("fetched/city/vantress/parts/tenement.glb".into());
        })),
        Step::Camera(overview.0, overview.1),
        Step::Wait(8),
        Step::Do(Box::new(move |world, editor| {
            let at = screen(editor, first);
            inject(world, vec![egui::Event::PointerMoved(at)]);
        })),
        Step::Wait(wait),
        Step::Shot("440_bare_rafts_and_a_tenement_under_the_cursor"),
        Step::Do(Box::new(move |world, editor| {
            inject(world, mouse(screen(editor, first), true));
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            inject(world, mouse(screen(editor, first), false));
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            inject(world, vec![egui::Event::PointerGone]);
            // If the script's click missed (a window too small for the view), place it the
            // way the click does.
            let placed = {
                let mut models = world.query_filtered::<(), (
                    With<crate::models::Model>,
                    With<crate::scene_ops::InScene>,
                )>();
                models.iter(world).count()
            };
            if placed == 0 {
                engine::core::log::warn!("kit_models: the click placed no model");
                put(world, editor, "tenement", first, 2);
            }
        })),
        Step::Wait(wait),
        Step::Shot("441_one_click_a_tenement"),
        // Four more clicks: a row of houses along the quay, no two alike.
        Step::Do(Box::new(move |world, editor| {
            for (name, x) in [
                ("house_crooked", -14.0),
                ("shop_house", 1.5),
                ("town_house", 9.0),
                ("house_narrow", 15.0),
            ] {
                put(world, editor, name, v(x, DECK, 2.25), 2);
            }
        })),
        Step::Wait(wait),
        Step::Shot("442_four_more_clicks_a_row_of_houses"),
        // The small things the same way: stalls and lamps on the quay, goods at the doors,
        // boats on the water (they float where they are clicked).
        Step::Do(Box::new(move |world, editor| {
            editor.build.variant = 0;
            let quay: [(&str, f64, f64, u8); 17] = [
                ("market_stall", 1.25, -2.75, 2),
                ("market_stall_blue", 5.0, -3.0, 2),
                ("lantern_post", -16.5, -5.25, 2),
                ("lantern_post", -3.5, -5.25, 2),
                ("lantern_post", 8.25, -5.25, 2),
                ("lantern_post", 17.0, -5.25, 2),
                ("cask", -11.0, -1.75, 0),
                ("cask", -10.25, -2.25, 1),
                ("rice_sack", -9.75, -1.5, 0),
                ("crate_empty", -2.75, -1.75, 1),
                ("basket", -1.75, -4.75, 0),
                ("fish", -1.75, -4.75, 0),
                ("rain_jar", -17.0, -1.5, 0),
                ("planter_box", 11.75, -1.5, 0),
                ("handcart", 12.5, -3.75, 1),
                ("greens", 12.5, -3.75, 1),
                ("chain_winch", 16.75, -2.0, 3),
            ];
            for (name, x, z, turns) in quay {
                let up = match name {
                    "fish" => 0.25,
                    "greens" => 0.69,
                    _ => 0.0,
                };
                put(world, editor, name, v(x, DECK + up, z), turns);
            }
            put(world, editor, "skiff", v(-9.0, -0.22, -7.25), 0);
            put(world, editor, "cargo_boat", v(11.0, -0.4, -7.75), 1);
            put(world, editor, "skiff", v(-3.0, -0.22, -16.75), 0);
        })),
        Step::Wait(wait),
        Step::Shot("443_stalls_lamps_goods_and_boats_the_same_way"),
        // Over the channel: a tavern on its own raft, a pile bridge with lanterns to it (two
        // clicks), a string of lanterns from the tenement to its gable and washing along
        // the quay (two clicks each).
        Step::Do(Box::new(move |world, editor| {
            editor.build.variant = 1_013_904_223;
            put(world, editor, "tavern", v(-1.25, DECK, -24.75), 0);
            editor.build.variant = 0;
            put(world, editor, "lantern_post", v(4.75, DECK, -18.75), 0);
            put(world, editor, "cask", v(3.5, DECK, -20.5), 0);
            put(world, editor, "cask", v(4.25, DECK, -21.25), 1);
            put(world, editor, "rain_jar", v(5.0, DECK, -28.5), 0);
            editor.build.model = None;
            editor.build.style = Style::Lacquer;
            editor.build.cover = None;
            editor.build.span_from = None;
            editor.build.piece = "pile_bridge";
            editor.build.kind = 1;
            crate::town::span(world, editor, v(4.5, DECK, -5.5), v(4.5, DECK, -18.5));
            editor.build.piece = "line";
            editor.build.kind = 2;
            crate::town::span(
                world,
                editor,
                v(-6.75, DECK + 8.2, -1.2),
                v(-1.25, DECK + 7.4, -19.6),
            );
            editor.build.kind = 1;
            crate::town::span(
                world,
                editor,
                v(-10.6, DECK + 5.2, -1.3),
                v(-2.9, DECK + 5.4, -1.9),
            );
            editor.build.kind = 2;
            crate::town::span(
                world,
                editor,
                v(5.6, DECK + 5.6, -1.9),
                v(12.9, DECK + 6.2, -1.2),
            );
        })),
        Step::Wait(wait),
        Step::Shot("444_a_tavern_over_the_channel_a_bridge_and_lantern_strings"),
        Step::Tool(Tool::Select),
        // (At eye height the froth belongs on the water again.)
        Step::Do(Box::new(|world, _| {
            crate::shots_vantress_city::sump_water(world);
        })),
        // Along the quay at eye height, toward the west.
        Step::Camera(v(17.2, DECK + 1.7, -4.4), v(-8.0, DECK + 3.6, -1.6)),
        Step::Wait(wait),
        Step::Shot("445_the_quay_walked_along"),
        Step::Do(Box::new(|world, _| hold_hour(world, 18.6))),
        Step::Camera(v(12.5, 2.0, -13.5), v(-4.5, 4.6, -1.0)),
        Step::Wait(wait),
        Step::Shot("446_the_corner_at_dusk_from_a_boat"),
    ];
    // `VANTRESS_ONLY` ("441,445") takes only those pictures: the others' waits go too.
    let wanted =
        |name: &str| only.is_empty() || only.split(',').any(|n| name.starts_with(n.trim()));
    let mut kept: Vec<Step> = Vec::new();
    for step in steps {
        if let Step::Shot(name) = &step
            && !wanted(name)
        {
            if matches!(kept.last(), Some(Step::Wait(n)) if *n == wait) {
                kept.pop();
            }
            continue;
        }
        kept.push(step);
    }
    ShotScript::new(dir, kept)
}

/// The Build tool's two-click pieces (`--script kit_spans`, shots 430 on): five rafts with
/// open water between them, a rope bridge drawn with the mouse (first end, then the ghost
/// following the cursor, then the far end), a pile bridge, a walk on piles and a rope ferry
/// drawn the same way, and rope lines of every kind strung between roofs and from a mast.
pub fn kit_spans(dir: impl Into<PathBuf>) -> ShotScript {
    use crate::editor::Tool;
    use crate::shots_vantress::{DECK, NEST};
    let v = DVec3::new;
    let wait = std::env::var("VANTRESS_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let l = Style::Lacquer;
    // The rafts' middles: a house, a shopstack, a chain yard, a garden and a mast.
    let (house, shops, yard, garden, mast) = (
        v(-22.0, DECK, 0.0),
        v(0.0, DECK, 0.0),
        v(26.0, DECK, 0.0),
        v(0.0, DECK, 28.0),
        v(-26.0, DECK, 30.0),
    );
    // The rope bridge's ends, half a meter in on the two decks.
    let (first, far) = (v(-16.5, DECK, 2.0), v(-5.5, DECK, 2.0));
    let pick = |editor: &mut Editor, piece: &'static str, kind: u32| {
        editor.build.piece = piece;
        editor.build.kind = kind;
        editor.build.style = Style::Lacquer;
        editor.build.cover = None;
        editor.build.blueprint = None;
        editor.build.span_from = None;
    };
    let only = std::env::var("VANTRESS_ONLY").unwrap_or_default();
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "vantress".into();
            editor.grid = false;
            editor.icons = false;
            lake(world, v(0.0, 0.0, 0.0), 0.0);
            let rafts: [(&'static str, DVec3, [i32; 3], Cover, u32); 5] = [
                ("raft_house", house, [2, 2, 3], Cover::Shingle, 2),
                ("shopstack", shops, [3, 2, 4], Cover::Slate, 5),
                ("yard_raft", yard, [3, 3, 0], Cover::Copper, 0),
                ("garden_raft", garden, [3, 3, 0], Cover::Copper, 0),
                ("mast_raft", mast, [3, 3, 0], Cover::Copper, 0),
            ];
            for (key, at, size, cover, variant) in rafts {
                stamp_varied(world, editor, key, size, l, Some(cover), at, 0, variant);
            }
            crate::shots_vantress_city::sump_water(world);
            // No building's panel over the view.
            editor.build.building = None;
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 15.5))),
        Step::Tool(Tool::Build),
        Step::Do(Box::new(move |_, editor| pick(editor, "rope_bridge", 1))),
        Step::Camera(v(-14.0, 27.0, 62.0), v(-7.0, 1.0, 11.0)),
        Step::Wait(wait),
        Step::Shot("430_five_rafts_and_no_way_across"),
        // The rope bridge with the mouse: a click on the house's deck, and the bridge follows
        // the cursor over the water to the shopstack's.
        Step::Camera(v(-16.5, 7.5, 17.5), v(-12.5, 1.2, 1.0)),
        Step::Wait(8),
        Step::Do(Box::new(move |world, editor| {
            inject(world, mouse(screen(editor, first), true));
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            inject(world, mouse(screen(editor, first), false));
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            let at = screen(editor, far);
            inject(world, vec![egui::Event::PointerMoved(at)]);
        })),
        Step::Wait(wait),
        Step::Shot("431_first_end_clicked_the_bridge_follows_the_cursor"),
        Step::Do(Box::new(move |world, editor| {
            inject(world, mouse(screen(editor, far), true));
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            inject(world, mouse(screen(editor, far), false));
        })),
        Step::Wait(2),
        Step::Do(Box::new(move |world, editor| {
            inject(world, vec![egui::Event::PointerGone]);
            // If the script's clicks missed (a window too small for the view), draw it the
            // way the click does.
            let drawn = {
                let mut pieces = world.query::<&KitPiece>();
                pieces.iter(world).any(|p| p.piece == "rope_bridge")
            };
            if !drawn {
                engine::core::log::warn!("kit_spans: the clicks drew no bridge");
                editor.build.span_from = None;
                crate::town::span(world, editor, first, far);
            }
        })),
        Step::Wait(wait),
        Step::Shot("432_second_click_a_rope_bridge_as_long_as_the_gap"),
        // The rest, drawn the same way: a pile bridge to the chain yard, a walk on piles to
        // the garden, a rope ferry from the garden to the mast raft.
        Step::Do(Box::new(move |world, editor| {
            pick(editor, "pile_bridge", 1);
            crate::town::span(world, editor, v(5.5, DECK, -1.0), v(20.5, DECK, -1.0));
            pick(editor, "pile_walk", 0);
            crate::town::span(world, editor, v(1.5, DECK, 5.5), v(1.5, DECK, 22.5));
            pick(editor, "ferry", 0);
            crate::town::span(world, editor, v(-6.5, DECK, 30.0), v(-19.5, DECK, 30.0));
            pick(editor, "gangway", 0);
            crate::town::span(
                world,
                editor,
                v(-21.0, DECK, 5.5),
                v(-21.0, DECK - 0.45, 9.5),
            );
        })),
        Step::Camera(v(-14.0, 27.0, 62.0), v(-7.0, 1.0, 11.0)),
        Step::Wait(wait),
        Step::Shot("433_a_pile_bridge_a_walk_on_piles_and_a_ferry_drawn_the_same_way"),
        // Rope lines, each from one click to the next: washing between the house and the
        // shopstack, lanterns from the shopstack to the yard's crane, a zip line from the
        // mast's nest down to the shopstack's roof, a tightrope to the garden.
        Step::Do(Box::new(move |world, editor| {
            pick(editor, "line", 1);
            crate::town::span(
                world,
                editor,
                v(-17.5, DECK + 6.4, -2.0),
                v(-6.2, DECK + 6.6, -2.5),
            );
            pick(editor, "line", 2);
            crate::town::span(
                world,
                editor,
                v(6.2, DECK + 4.2, 3.0),
                v(21.0, DECK + 5.0, 3.0),
            );
            crate::town::span(
                world,
                editor,
                v(-5.0, DECK + 3.4, 6.1),
                v(-5.0, DECK + 3.0, 22.4),
            );
            pick(editor, "line", 3);
            crate::town::span(
                world,
                editor,
                mast + v(0.6, NEST + 1.0, -0.6),
                shops + v(-4.5, 13.3, 3.5),
            );
            pick(editor, "line", 0);
            crate::town::span(
                world,
                editor,
                shops + v(4.0, 12.6, 5.0),
                garden + v(4.0, 2.4, -5.5),
            );
            pick(editor, "line", 1);
        })),
        // (The afternoon sun stands in the north-east here: these two look with it.)
        Step::Camera(v(30.0, 17.0, -36.0), v(-7.0, 5.0, 10.0)),
        Step::Wait(wait),
        Step::Shot("434_rope_lines_washing_lanterns_a_zip_line_and_a_tightrope"),
        Step::Camera(v(15.0, 4.4, -19.0), v(12.5, 1.6, -1.0)),
        Step::Wait(wait),
        Step::Shot("435_the_pile_bridge_close"),
        Step::Do(Box::new(|world, _| hold_hour(world, 18.6))),
        Step::Tool(Tool::Select),
        Step::Camera(v(-30.0, 10.0, 44.0), v(-6.0, 4.0, 10.0)),
        Step::Wait(wait),
        Step::Shot("436_the_same_rafts_at_dusk"),
    ];
    // `VANTRESS_ONLY` ("431,434") takes only those pictures: the others' waits go too.
    let wanted =
        |name: &str| only.is_empty() || only.split(',').any(|n| name.starts_with(n.trim()));
    let mut kept: Vec<Step> = Vec::new();
    for step in steps {
        if let Step::Shot(name) = &step
            && !wanted(name)
        {
            // Drop the settling wait before a picture that is not taken.
            if matches!(kept.last(), Some(Step::Wait(n)) if *n == wait) {
                kept.pop();
            }
            continue;
        }
        kept.push(step);
    }
    ShotScript::new(dir, kept)
}
