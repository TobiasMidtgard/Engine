//! Pictures of a fishing village put down in one click (`--script kit_harbour`): on dry land
//! that slopes down to a valley, where the click lets the sea in. Its outline under the cursor
//! (989), from the air over the water (990), from a boat (991), from its pier (992), along the
//! strand (993) and from a boat at dusk (994); then two boats of each kind side by side on the
//! open water (995).
//!
//! `HARBOUR_ONLY` "990,992", `HARBOUR_SIZE` 0 to 2, `HARBOUR_ROLL`, `HARBOUR_PARTS`,
//! `HARBOUR_HOUR`, `HARBOUR_WAIT` frames a view, `HARBOUR_TRY` "a b c d e f lens hour; ..."
//! trial views from 1000 on (as [`View`]).

use std::f64::consts::TAU;
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::pieces::boats::MAST_DOWN;
use engine_kit::{KitPiece, Style};

use crate::editor::{Editor, Tool};
use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, viewport_only};
use crate::town_settle::{self, Kind};

/// The shore the village goes to: a point of it, how high the water comes and the bearing it
/// lies at.
#[derive(Resource, Debug, Clone, Copy, Default)]
struct Bay {
    at: DVec3,
    level: f64,
    out: f64,
}

/// A view about the bay: the eye's bearing from the way out to the water (degrees), how far
/// from the shore and how high over the ground or the water there; the same for what it looks
/// at; the lens and the hour.
type View = (usize, &'static str, [f64; 3], [f64; 3], f32, f32);

fn height(world: &World, p: DVec2) -> f64 {
    world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.height(DVec3::new(p.x, 200.0, p.y)))
        .unwrap_or_default()
}

/// Looks the land over for a shore as one would pick it: a valley wide enough for a bay, land
/// that rises gently behind it, a straight stretch along the water and the sun on the houses.
fn seek(world: &mut World) {
    let sun = world
        .get_resource::<engine::world::WeatherState>()
        .map_or(Vec3::NEG_X, |w| w.sun_direction);
    let sun = DVec2::new(sun.x as f64, sun.z as f64).normalize_or_zero();
    let mut best = (f64::MAX, Bay::default());
    for (i, j) in (-24..=24).flat_map(|i| (-24..=24).map(move |j| (i, j))) {
        let at = DVec2::new(i as f64, j as f64) * 40.0;
        let here = height(world, at);
        for k in 0..16 {
            let a = k as f64 * TAU / 16.0;
            let out = DVec2::new(a.sin(), a.cos());
            let side = DVec2::new(-out.y, out.x);
            // How much each height misses what a harbour wants there: between the two.
            let miss = |p: DVec2, low: f64, high: f64| {
                let d = height(world, p) - here;
                (low - d).max(d - high).max(0.0)
            };
            let mut score = 1.5 * (1.0 - out.dot(sun)) + at.length() * 0.001;
            for r in [30.0, 60.0, 110.0, 180.0, 260.0] {
                score += miss(at + out * r, -60.0, -1.2 - (r * 0.08).min(3.0));
            }
            for (r, low, high) in [(15.0, 0.2, 2.0), (35.0, 0.6, 4.5), (65.0, 1.0, 9.0)] {
                for u in [-45.0, 0.0, 45.0] {
                    score += miss(at - out * r + side * u, low, high);
                }
            }
            for u in [-60.0, -30.0, 30.0, 60.0] {
                score += miss(at + side * u, -0.7, 0.7);
            }
            if score < best.0 {
                let level = here - town_settle::STEP_BACK;
                let at = DVec3::new(at.x, here, at.y);
                best = (score, Bay { at, level, out: a });
            }
        }
    }
    engine::core::log::info!("harbour: {:?}, score {:.1}", best.1, best.0);
    world.insert_resource(best.1);
}

fn look(world: &mut World, editor: &mut Editor, eye: [f64; 3], to: [f64; 3], lens: f32) {
    let bay = world.get_resource::<Bay>().copied().unwrap_or_default();
    let [eye, to] = [eye, to].map(|[turn, far, up]| {
        let a = bay.out + turn.to_radians();
        let p = DVec2::new(bay.at.x + a.sin() * far, bay.at.z + a.cos() * far);
        DVec3::new(p.x, height(world, p).max(bay.level) + up, p.y)
    });
    if let Some(mut t) = world.get_mut::<Transform>(editor.camera) {
        *t = Transform::from_translation(eye).looking_at(to, Vec3::Y);
        let forward = t.forward();
        if let Some(mut c) = world.get_mut::<crate::camera::EditorCamera>(editor.camera) {
            *c = crate::camera::EditorCamera::looking(forward);
        }
    }
    if let Some(mut c) = world.get_mut::<Camera>(editor.camera) {
        c.projection = Projection::Perspective {
            fov_y_deg: lens,
            near: 0.1,
        };
    }
}

/// Two boats of each kind on the open water, broadside to a boat further out.
fn fleet(world: &mut World) {
    let bay = world.get_resource::<Bay>().copied().unwrap_or_default();
    let out = DVec2::new(bay.out.sin(), bay.out.cos());
    let side = DVec2::new(-out.y, out.x);
    let kinds = [
        ("fishing_boat", [8.6, 0.9, 2.6]),
        ("market_boat", [6.8, 0.9, 1.8]),
        ("houseboat", [9.8, 0.9, 3.5]),
        ("barge", [10.8, 0.9, 3.1]),
        ("rowing_boat", [4.7, 0.9, 1.55]),
    ];
    for (i, (kind, size)) in kinds.into_iter().cycle().take(10).enumerate() {
        let (column, row) = (i % 5, i / 5);
        let across = (column as f64 - 2.0) * 12.4 + row as f64 * 4.0;
        let p = DVec2::new(bay.at.x, bay.at.z) + out * (150.0 - 13.0 * row as f64) + side * across;
        let turn = (-side.y).atan2(side.x) + (i as f64 * 2.4).sin() * 0.3;
        let mast = if kind == "barge" { MAST_DOWN } else { 0 };
        let piece = KitPiece::new(kind, Style::Timber)
            .sized(size)
            .flags(mast)
            .seed(3 + i as u32);
        world.spawn((
            piece,
            Transform::from_translation(DVec3::new(p.x, bay.level, p.y))
                .with_rotation(Quat::from_rotation_y(turn as f32)),
        ));
    }
}

pub fn kit_harbour(dir: impl Into<PathBuf>) -> ShotScript {
    let number = |name: &str, default: f32| {
        let set = std::env::var(name).ok();
        set.and_then(|s| s.parse().ok()).unwrap_or(default)
    };
    let hour = number("HARBOUR_HOUR", 16.6);
    let wait = number("HARBOUR_WAIT", 24.0) as u32;
    let (size, roll) = (
        number("HARBOUR_SIZE", 1.0) as usize,
        number("HARBOUR_ROLL", 1.0) as u32,
    );
    let only = std::env::var("HARBOUR_ONLY").unwrap_or_default();
    let wanted = |n: usize| only.is_empty() || only.split(',').any(|s| s.trim().parse() == Ok(n));
    let air = ([24.0, 96.0, 38.0], [186.0, 12.0, 2.0], 46.0);
    let mut views: Vec<View> = vec![
        (990, "a_fishing_village", air.0, air.1, air.2, hour),
        (
            991,
            "from_a_boat",
            [30.0, 52.0, 2.6],
            [190.0, 8.0, 3.6],
            56.0,
            hour,
        ),
        (
            992,
            "from_the_pier",
            [2.0, 26.0, 3.0],
            [200.0, 24.0, 4.0],
            64.0,
            hour,
        ),
        (
            993,
            "along_the_strand",
            [76.0, 41.0, 2.2],
            [-60.0, 16.0, 1.5],
            60.0,
            hour,
        ),
        (
            994,
            "from_a_boat_at_dusk",
            [30.0, 52.0, 2.6],
            [190.0, 8.0, 3.6],
            56.0,
            18.7,
        ),
    ];
    let trials = std::env::var("HARBOUR_TRY").unwrap_or_default();
    for (n, text) in trials.split(';').enumerate() {
        let f: Vec<f64> = text
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if let [a, b, c, d, e, g, lens, hour] = f[..] {
            let (lens, hour) = (lens as f32, hour as f32);
            views.push((1000 + n, "trial", [a, b, c], [d, e, g], lens, hour));
        }
    }
    views.retain(|v| wanted(v.0) || v.0 >= 1000);

    let mut steps = vec![
        Step::Do(Box::new(|world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            crate::landscape::create(world, editor);
            crate::town_clear::lay_mild_country(world);
            editor.history.clear();
            editor.selection.clear();
            editor.tool = Tool::Select;
            editor.grid = false;
            editor.icons = false;
            if let Some(mut f) = world.get_resource_mut::<engine_foliage::FoliageLoading>() {
                f.background = false;
            }
            if let Some(mut woods) = world.get_resource_mut::<engine_foliage::NearWoods>() {
                // (All its cells in one frame: they are planted anew after the click, and at the
                // usual pace the wood was missing from the first picture.)
                (woods.background, woods.cells_per_frame) = (false, 256);
            }
        })),
        Step::Wait(6),
        Step::Do(Box::new(move |world, _| {
            hold_hour(world, hour);
            world.resource_mut::<FogSettings>().density = 40e-6;
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
                weather.cloud_cover = 0.0;
            }
        })),
        Step::Wait(3),
        Step::Do(Box::new(move |world, editor| {
            seek(world);
            look(world, editor, air.0, air.1, air.2);
            editor.tool = Tool::Build;
            let tool = &mut editor.build.settle;
            (tool.kind, tool.size, tool.roll) = (Some(Kind::Harbour), size, roll);
            if let Ok(look) = std::env::var("HARBOUR_PARTS") {
                tool.parts = look;
            }
        })),
    ];
    if wanted(989) {
        steps.push(Step::Wait(6));
        steps.push(Step::Do(Box::new(|world, editor| {
            let at = world.resource::<Bay>().at;
            if let Some(p) = editor.view.and_then(|v| v.project(at)) {
                world
                    .resource_mut::<crate::egui_bridge::EguiInput>()
                    .injected
                    .push(egui::Event::PointerMoved(p));
            }
        })));
        steps.push(Step::Wait(wait));
        steps.push(Step::Shot("989_the_ghost_of_a_fishing_village"));
    }
    steps.push(Step::Do(Box::new(move |world, editor| {
        let at = world.resource::<Bay>().at;
        crate::town::clear_ghost(world, &mut editor.build);
        editor.build.settle.kind = Some(Kind::Harbour);
        editor.build.settle.roll = roll;
        town_settle::plan_at(world, &mut editor.build.settle, 0, at);
        let n = town_settle::build(world, editor);
        engine::core::log::info!("harbour: a fishing village of {n} houses");
        editor.build.settle.kind = None;
        editor.tool = Tool::Select;
        editor.selection.clear();
        world
            .resource_mut::<crate::egui_bridge::EguiInput>()
            .injected
            .push(egui::Event::PointerGone);
    })));
    steps.push(Step::Wait(2));
    for (n, name, eye, to, lens, hour) in views {
        steps.push(Step::Do(Box::new(move |world, editor| {
            hold_hour(world, hour);
            look(world, editor, eye, to, lens);
        })));
        steps.push(Step::Wait(wait));
        let name = format!("{n}_{name}");
        steps.push(Step::Shot(Box::leak(name.into_boxed_str())));
    }
    if wanted(995) {
        steps.push(Step::Do(Box::new(move |world, editor| {
            hold_hour(world, hour);
            fleet(world);
            look(world, editor, [0.0, 188.0, 9.0], [0.0, 140.0, 1.0], 46.0);
        })));
        steps.push(Step::Wait(wait));
        steps.push(Step::Shot("995_two_boats_of_each_kind"));
    }
    ShotScript::new(dir, steps)
}
