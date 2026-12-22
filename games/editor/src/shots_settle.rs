//! Pictures of whole places put down in one click (`--script kit_settle`): a hamlet, a
//! village, a walled town and a castle on the hills about a landscape's middle, first as the
//! ghost under the cursor, then built, from the air, from the road and from among the houses.

use std::path::PathBuf;

use engine::prelude::*;

use crate::editor::{Editor, Tool};
use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, viewport_only};
use crate::town_settle::{self, Kind};

/// The places: what kind, size and dice. Where each stands is looked for ([`seek`]).
const SITES: [(Kind, usize, u32); 4] = [
    (Kind::Village, 1, 1),
    (Kind::Castle, 1, 1),
    (Kind::Town, 1, 1),
    (Kind::Hamlet, 1, 1),
];

/// Where the places stand, and which way they face (quarter turns).
#[derive(Resource, Debug, Clone, Copy, Default)]
struct Found {
    at: [[f64; 2]; 4],
    turns: u8,
}

/// Looks the land over for a good spot for each place, as anybody would before building: the
/// town on the flattest ground, the castle on a rise, the village and the hamlet on a gentle
/// slope, all with the evening sun on their fronts and no mountain in its way.
fn seek(world: &mut World) {
    let sun = world
        .get_resource::<engine::world::WeatherState>()
        .map_or(Vec3::new(-1.0, 0.4, 0.0), |w| w.sun_direction);
    let toward = f64::from(sun.x).atan2(f64::from(sun.z));
    let rise = f64::from(sun.y) / f64::from(sun.x.hypot(sun.z)).max(0.05);
    let h = |x: f64, z: f64| ground(world, x, z).y;
    // The highest, the lowest and the mean height round a spot, out to `r`.
    let round = |x: f64, z: f64, r: f64| {
        let (mut low, mut high, mut sum) = (f64::MAX, f64::MIN, 0.0);
        for k in 0..24 {
            let a = k as f64 * std::f64::consts::TAU / 12.0;
            let r = if k < 12 { r } else { r * 0.5 };
            let y = h(x + a.sin() * r, z + a.cos() * r);
            (low, high, sum) = (low.min(y), high.max(y), sum + y);
        }
        (low, high, sum / 24.0)
    };
    let mut found = Found {
        at: [[0.0; 2]; 4],
        turns: ((toward / std::f64::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as u8,
    };
    let reach = [80.0, 60.0, 110.0, 55.0];
    let mut taken: Vec<usize> = Vec::new();
    for k in [2usize, 0, 1, 3] {
        let mut best = f64::MAX;
        for (i, j) in (-14..=14).flat_map(|i| (-14..=14).map(move |j| (i, j))) {
            let (x, z) = (i as f64 * 60.0, j as f64 * 60.0);
            let near = taken.iter().any(|&t| {
                let [u, w] = found.at[t];
                (x - u).hypot(z - w) < reach[t] + reach[k] + 90.0
            });
            if near {
                continue;
            }
            let here = h(x, z);
            let shade = (1..=20)
                .map(|n| {
                    let r = n as f64 * 90.0;
                    (h(x + toward.sin() * r, z + toward.cos() * r) - here) / r
                })
                .fold(0.0f64, f64::max);
            let (low, high, _) = round(x, z, reach[k]);
            let fall = high - low;
            let score = match k {
                // A rise: the ground falls away on all sides, and is even on top.
                1 => {
                    let (a, b, _) = round(x, z, 32.0);
                    let (_, _, foot) = round(x, z, 110.0);
                    (b - a) * 1.2 + (9.0 - (here - foot)).abs()
                }
                2 => fall,
                _ => (fall - 5.0).abs(),
            } + 60.0 * (shade - rise * 0.45).max(0.0)
                + x.hypot(z) * 0.002;
            if score < best {
                best = score;
                found.at[k] = [x, z];
            }
        }
        let [x, z] = found.at[k];
        let (low, high, _) = round(x, z, reach[k]);
        engine::core::log::info!(
            "settle: {:?} at {x:.0} {z:.0}, {:.1} m of fall, score {best:.1}",
            SITES[k].0,
            high - low
        );
        taken.push(k);
    }
    world.insert_resource(found);
}

/// A view of a place, about its middle: the eye's bearing from the way it faces (degrees),
/// how far out and how high over the ground there; the same for what it looks at; the lens.
struct View {
    site: usize,
    eye: [f64; 3],
    to: [f64; 3],
    lens: f32,
    name: &'static str,
}

const fn view(site: usize, eye: [f64; 3], to: [f64; 3], lens: f32, name: &'static str) -> View {
    View {
        site,
        eye,
        to,
        lens,
        name,
    }
}

/// `n` in this place's script variables, or `default`.
fn number(name: &str, default: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

fn ground(world: &World, x: f64, z: f64) -> DVec3 {
    let y = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.height(DVec3::new(x, 200.0, z)))
        .unwrap_or_default();
    DVec3::new(x, y, z)
}

/// The point `at` (bearing, meters out, meters up) of site `k` stands for.
fn spot(world: &World, k: usize, at: [f64; 3]) -> DVec3 {
    let Found { at: sites, turns } = world.get_resource().copied().unwrap_or_default();
    let [x, z] = sites[k.min(sites.len() - 1)];
    let a = turns as f64 * std::f64::consts::FRAC_PI_2 + at[0].to_radians();
    let p = ground(world, x + a.sin() * at[1], z + a.cos() * at[1]);
    p + DVec3::Y * at[2]
}

/// Logs the lie of the land: heights out along sixteen bearings (`SETTLE_SURVEY` set).
fn survey(world: &World) {
    if std::env::var("SETTLE_SURVEY").is_err() {
        return;
    }
    for k in 0..16 {
        let a = k as f64 * std::f64::consts::TAU / 16.0;
        let heights: Vec<String> = [60, 120, 200, 300, 450, 600, 800, 1100, 1500, 1900]
            .iter()
            .map(|r| {
                let r = *r as f64;
                format!("{r:.0}:{:.0}", ground(world, a.sin() * r, a.cos() * r).y)
            })
            .collect();
        engine::core::log::info!(
            "settle: bearing {:.0}: {}",
            a.to_degrees(),
            heights.join(" ")
        );
    }
}

fn look(world: &mut World, editor: &mut Editor, v: &View) {
    let (eye, to) = (spot(world, v.site, v.eye), spot(world, v.site, v.to));
    if let Some(mut t) = world.get_mut::<Transform>(editor.camera) {
        *t = Transform::from_translation(eye).looking_at(to, Vec3::Y);
        let forward = t.forward();
        if let Some(mut c) = world.get_mut::<crate::camera::EditorCamera>(editor.camera) {
            *c = crate::camera::EditorCamera::looking(forward);
        }
    }
    if let Some(mut c) = world.get_mut::<Camera>(editor.camera) {
        c.projection = Projection::Perspective {
            fov_y_deg: v.lens,
            near: 0.1,
        };
    }
}

/// The roads by themselves, on the slope the hamlet would have: a street, a track that joins
/// it, a path that leaves it and a stream below them.
const ROADS: usize = SITES.len();

/// `x` to the right of the way a place faces and `z` out that way, `up` over the ground,
/// as [`spot`] takes them.
fn aside(x: f64, z: f64, up: f64) -> [f64; 3] {
    [x.atan2(z).to_degrees(), x.hypot(z), up]
}

fn draw_roads(world: &mut World) {
    let lines: [(&str, &[[f64; 2]]); 4] = [
        (
            "street",
            &[
                [-46.0, 16.0],
                [-20.0, 5.0],
                [2.0, 0.0],
                [24.0, -9.0],
                [46.0, -8.0],
            ],
        ),
        ("track", &[[2.0, 0.0], [7.0, 20.0], [-5.0, 42.0]]),
        ("path", &[[24.0, -9.0], [31.0, -24.0], [24.0, -44.0]]),
        (
            "stream",
            &[[-46.0, -16.0], [-22.0, -17.0], [-2.0, -25.0], [10.0, -46.0]],
        ),
    ];
    for (kind, way) in lines {
        let pts: Vec<DVec3> = way
            .iter()
            .map(|p| spot(world, ROADS, aside(p[0], p[1], 0.0)))
            .collect();
        if let Some(kind) = crate::town_lines::find(kind) {
            crate::town_lines::lay(world, kind, &pts);
        }
    }
}

/// Whole places on hills (700 on), and the roads by themselves (820 on). `SETTLE_ONLY` ("700,703") takes those pictures and builds
/// only their places; `SETTLE_WAIT` is the frames before each; `SETTLE_HOUR` the hour;
/// `SETTLE_ROLL` other dice for every place, `SETTLE_RUIN` lets them fall to ruin; `SETTLE_TRY` ("site bearing out up bearing out
/// up lens; ...") takes trial views from 730 on.
pub fn kit_settle(dir: impl Into<PathBuf>) -> ShotScript {
    let wait = number("SETTLE_WAIT", 24.0) as u32;
    let hour = number("SETTLE_HOUR", 16.6);
    let only = std::env::var("SETTLE_ONLY").unwrap_or_default();
    let wanted = |n: usize| only.is_empty() || only.split(',').any(|s| s.trim().parse() == Ok(n));
    let mut views = vec![
        (
            700,
            view(
                0,
                [28.0, 150.0, 62.0],
                [0.0, 4.0, 2.0],
                40.0,
                "a_village_from_the_air",
            ),
        ),
        (
            701,
            view(
                0,
                [4.0, 62.0, 2.0],
                [-6.0, 10.0, 5.0],
                55.0,
                "down_the_village_street",
            ),
        ),
        (
            702,
            view(
                0,
                [70.0, 16.0, 2.4],
                [250.0, 12.0, 4.0],
                60.0,
                "the_village_market",
            ),
        ),
        (
            703,
            view(
                1,
                [24.0, 118.0, 34.0],
                [0.0, 2.0, 7.0],
                40.0,
                "a_castle_from_the_air",
            ),
        ),
        (
            704,
            view(
                1,
                [8.0, 74.0, 2.2],
                [0.0, 10.0, 9.0],
                50.0,
                "up_to_the_castle_gate",
            ),
        ),
        (
            705,
            view(
                1,
                [10.0, 22.0, 5.0],
                [180.0, 14.0, 6.0],
                62.0,
                "the_castle_court",
            ),
        ),
        (
            706,
            view(
                2,
                [32.0, 176.0, 84.0],
                [0.0, 4.0, 2.0],
                40.0,
                "a_walled_town_from_the_air",
            ),
        ),
        (
            707,
            view(
                2,
                [1.0, 42.0, 2.2],
                [0.0, 0.0, 5.0],
                58.0,
                "the_towns_main_street",
            ),
        ),
        (
            708,
            view(
                3,
                [35.0, 92.0, 30.0],
                [0.0, 3.0, 2.0],
                42.0,
                "a_hamlet_from_the_air",
            ),
        ),
        (
            709,
            view(
                3,
                [12.0, 34.0, 2.2],
                [-10.0, 6.0, 3.0],
                55.0,
                "the_hamlets_lane",
            ),
        ),
    ];
    let roads = [
        (
            820,
            aside(-33.0, 10.4, 1.7),
            aside(4.0, -1.0, 0.4),
            55.0,
            "down_the_street",
        ),
        (
            821,
            aside(13.0, 13.0, 6.5),
            aside(0.0, 0.5, 0.0),
            52.0,
            "where_a_track_joins_the_street",
        ),
        (
            822,
            aside(5.0, 13.0, 1.7),
            aside(1.0, 34.0, 0.0),
            55.0,
            "along_the_cart_track",
        ),
        (
            823,
            aside(26.5, -12.5, 1.7),
            aside(29.5, -34.0, 0.0),
            55.0,
            "along_the_path",
        ),
        (
            824,
            aside(-30.0, -12.0, 2.2),
            aside(-6.0, -23.0, 0.0),
            55.0,
            "along_the_stream",
        ),
        (
            825,
            aside(6.0, 52.0, 40.0),
            aside(0.0, -4.0, 0.0),
            45.0,
            "the_roads_from_the_air",
        ),
    ];
    for (n, eye, to, lens, name) in roads {
        views.push((n, view(ROADS, eye, to, lens, name)));
    }
    for (n, text) in std::env::var("SETTLE_TRY")
        .unwrap_or_default()
        .split(';')
        .enumerate()
    {
        let f: Vec<f64> = text
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if let [site, a, b, c, d, e, g, lens] = f[..] {
            let name = Box::leak(format!("trial_{n}").into_boxed_str());
            let site = (site as usize).min(ROADS);
            views.push((730 + n, view(site, [a, b, c], [d, e, g], lens as f32, name)));
        }
    }
    let trial = 730..800;
    views.retain(|(n, _)| wanted(*n) && (!only.is_empty() || *n < 820) || trial.contains(n));
    let mut sites: Vec<usize> = views.iter().map(|(_, v)| v.site).collect();
    sites.sort_unstable();
    sites.dedup();
    let ghosts: Vec<usize> = sites.iter().copied().filter(|k| wanted(720 + k)).collect();

    let mut steps = vec![
        Step::Do(Box::new(|world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            crate::landscape::create(world, editor);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "hill".into();
            editor.tool = Tool::Select;
            editor.grid = false;
            editor.icons = false;
            if let Some(mut f) = world.get_resource_mut::<engine_foliage::FoliageLoading>() {
                f.background = false;
            }
            if let Some(mut woods) = world.get_resource_mut::<engine_foliage::NearWoods>() {
                woods.background = false;
            }
        })),
        Step::Wait(6),
        Step::Do(Box::new(move |world, _| {
            survey(world);
            hold_hour(world, hour);
            // A clear evening: from above, the weather's haze lies over a place like milk.
            world.resource_mut::<FogSettings>().density = 40e-6;
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
                weather.cloud_cover = 0.0;
            }
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| seek(world))),
    ];
    for k in sites {
        if k == ROADS {
            steps.push(Step::Do(Box::new(|world, _| draw_roads(world))));
            steps.push(Step::Wait(2));
            continue;
        }
        let (kind, size, roll) = SITES[k];
        let roll = roll + number("SETTLE_ROLL", 0.0) as u32;
        steps.push(Step::Do(Box::new(move |world, editor| {
            let turns = world.get_resource::<Found>().map_or(0, |f| f.turns);
            editor.tool = Tool::Build;
            editor.build.settle.kind = Some(kind);
            editor.build.settle.size = size;
            editor.build.settle.roll = roll;
            editor.build.turns = turns;
            let from = view(k, [30.0, 150.0, 70.0], [0.0, 0.0, 0.0], 42.0, "");
            look(world, editor, &from);
        })));
        if ghosts.contains(&k) {
            // The ghost, as it follows a cursor held over the middle of the place.
            steps.push(Step::Wait(6));
            steps.push(Step::Do(Box::new(move |world, editor| {
                let at = spot(world, k, [0.0, 0.0, 0.0]);
                if let Some(p) = editor.view.and_then(|v| v.project(at)) {
                    world
                        .resource_mut::<crate::egui_bridge::EguiInput>()
                        .injected
                        .push(egui::Event::PointerMoved(p));
                }
            })));
            steps.push(Step::Wait(wait));
            let name = format!("{}_the_ghost_of_a_{:?}", 720 + k, kind).to_lowercase();
            steps.push(Step::Shot(Box::leak(name.into_boxed_str())));
        }
        steps.push(Step::Do(Box::new(move |world, editor| {
            let at = spot(world, k, [0.0, 0.0, 0.0]);
            let turns = world.get_resource::<Found>().map_or(0, |f| f.turns);
            let started = std::time::Instant::now();
            crate::town::clear_ghost(world, &mut editor.build);
            editor.build.settle.kind = Some(kind);
            editor.build.settle.roll = roll;
            editor.build.settle.fallen = std::env::var("SETTLE_RUIN").is_ok();
            town_settle::plan_at(world, &mut editor.build.settle, turns, at);
            let planned = started.elapsed();
            let n = town_settle::build(world, editor);
            engine::core::log::info!(
                "settle: {kind:?} of {n} houses, laid out in {planned:.1?}, built in {:.1?}",
                started.elapsed() - planned
            );
            editor.build.settle.kind = None;
            editor.tool = Tool::Select;
            editor.selection.clear();
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::PointerGone);
        })));
        steps.push(Step::Wait(2));
    }
    for (n, v) in views {
        let name = Box::leak(format!("{n}_{}", v.name).into_boxed_str());
        steps.push(Step::Do(Box::new(move |world, editor| {
            hold_hour(world, hour);
            look(world, editor, &v);
        })));
        steps.push(Step::Wait(wait));
        steps.push(Step::Shot(name));
    }
    ShotScript::new(dir, steps)
}
