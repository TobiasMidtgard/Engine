//! Headless picture sheets: every preset (or `--only` some, `--design` a saved one) from a
//! three-quarter view, the side and from above, at the window size (`--size 2560x1440`).
//! `--select <part id>` selects the first part of that kind, for shots of the panel.
//! `--cutaway` slices the habitats open; views `cut`, `cutcore`, `cutpod` and `cutring` look
//! into the whole craft, its first rigid module, its first inflatable and its spin ring.

use std::path::PathBuf;

use engine::prelude::*;
use engine_vehicles::craft::catalog::PartKind;
use engine_vehicles::craft::{self, CraftDesign, CraftKind, engine as power, presets};

use crate::editor::Editor;
use crate::hangar::Orbit;

/// Frames rendered after a change before a shot (temporal anti-aliasing and screen-space
/// lighting settle).
const SETTLE_FRAMES: u32 = 24;

#[derive(Debug, Clone)]
struct Shot {
    file: String,
    design: CraftDesign,
    orbit: Orbit,
    /// Seconds of test flight before the shot (the `fly` view).
    fly_s: Option<f32>,
    /// `--trip`: the Moon trip's stop pictured (the flight carries on to the next one).
    trip: Option<String>,
}

/// Where a `fly` shot's test flight is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum FlyPhase {
    #[default]
    Idle,
    WantStart,
    /// Frames of flight left.
    Flying(u32),
    /// `--trip <stop>`: the test pilot flies the Moon trip without drawing until it reaches
    /// the stop (frames flown so far), then the picture loads for a while (frames left).
    Trip(u32, Option<u32>),
    /// The clock all but stopped, the picture settling.
    Settling,
    WantStop,
}

/// Game seconds per frame while a test flight runs in a shot.
const FLY_STEP: f64 = 0.1;
/// Long flights take longer steps, up to the frame clamp, so that no flight renders more than
/// about this many frames (each frame is drawn, which is slow on a software renderer).
const FLY_FRAMES: f64 = 160.0;
const FLY_STEP_MAX: f64 = 0.25;

#[derive(Resource, Debug)]
pub struct ShotPlan {
    dir: PathBuf,
    shots: Vec<Shot>,
    next: usize,
    settled: u32,
    /// Frames spent waiting for the woods to stream in after the picture settled, and frames
    /// since the run began (the woods' species are painted first, and until then nothing
    /// says it is still loading).
    tree_wait: u32,
    frames: u32,
    requested: bool,
    completed_before: u64,
    fly: FlyPhase,
    clock: Option<engine::core::time::TimeSource>,
    /// The shot (index + 1) whose `--do` actions have run.
    scripted: usize,
    /// Frames the Moon trip has flown (`--trip`).
    trip_frames: u32,
}

fn view(name: &str, vertical: bool) -> Option<Orbit> {
    let o = Orbit::default();
    Some(match name {
        "34" => Orbit {
            yaw: if vertical { 0.6 } else { 2.35 },
            pitch: if vertical { 0.12 } else { 0.28 },
            zoom: 0.92,
            ..o
        },
        "rear34" => Orbit {
            yaw: -0.75,
            pitch: 0.2,
            zoom: 0.92,
            ..o
        },
        // Head on, low: a wing's bending shows best from here.
        "front" => Orbit {
            yaw: std::f32::consts::PI,
            pitch: 0.06,
            zoom: 0.8,
            ..o
        },
        "side" => Orbit {
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 0.05,
            zoom: 0.85,
            ..o
        },
        // A test flight from a little way off and low, so a rocket's plume shows.
        "fly" => Orbit {
            yaw: if vertical { 0.7 } else { 2.0 },
            pitch: if vertical { 0.08 } else { 0.18 },
            zoom: if vertical { 1.35 } else { 1.5 },
            ..o
        },
        // Close on a front wheel during a test drive (with `--hot-brakes`, a glowing disc).
        "brakes" => Orbit {
            yaw: 1.75,
            pitch: 0.04,
            zoom: 0.42,
            // At the front wheel (the car leaves heading −Z).
            pan: Vec3::new(0.0, -0.3, -0.95),
            ..o
        },
        // A crash test (`--crash`) from abeam and a little above, the barrier ahead of the nose.
        "crash" => Orbit {
            yaw: 1.35,
            pitch: 0.3,
            zoom: 1.25,
            ..o
        },
        // A jump test (`--jump`) from abeam and low, the kicker behind the car.
        "jump" => Orbit {
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 0.06,
            zoom: 2.5,
            // A little behind the car, so the kicker it left stays at the edge of the picture.
            pan: Vec3::new(0.0, 0.4, 1.2),
            ..o
        },
        // The whole test ground from the air, south-east of the hangar.
        "ground" => Orbit {
            yaw: 0.55,
            pitch: 0.5,
            reach: 1750.0,
            pan: Vec3::new(0.0, 0.0, -260.0),
            fov_deg: 34.0,
            ..o
        },
        // Looking up at the entry body (`--entry`) against the sky, its plasma trailing.
        "entry" => Orbit {
            yaw: 0.35,
            pitch: -0.18,
            zoom: 1.05,
            ..o
        },
        // The cutaway (`--cutaway`) from above: spin ring and modules open toward the camera.
        "cut" => Orbit {
            yaw: 0.6,
            pitch: 0.55,
            zoom: 0.8,
            ..o
        },
        // Close into the first rigid or inflatable habitat, sliced open (`--cutaway`).
        "cutcore" => Orbit {
            yaw: 2.3,
            pitch: 0.3,
            reach: 14.0,
            ..o
        },
        // Close into the first inflatable habitat, sliced open (`--cutaway`).
        "cutpod" => Orbit {
            yaw: 1.4,
            pitch: 0.25,
            reach: 14.0,
            ..o
        },
        // Close into the spin ring's near side from above, sliced open (`--cutaway`).
        "cutring" => Orbit {
            yaw: 0.6,
            pitch: 0.75,
            reach: 11.0,
            ..o
        },
        "top" => Orbit {
            yaw: 0.6,
            pitch: 1.2,
            zoom: 0.9,
            ..o
        },
        // Close on an airship's gondola, from a little below its front quarter.
        "gondola" => Orbit {
            yaw: 2.25,
            pitch: -0.04,
            reach: 20.0,
            ..o
        },
        // Close on the bottom of a rocket (its engines) or the front of anything else.
        "detail" => Orbit {
            yaw: if vertical { 0.5 } else { -0.6 },
            pitch: if vertical { -0.05 } else { 0.15 },
            zoom: if vertical { 0.3 } else { 0.55 },
            pan: Vec3::ZERO,
            ..o
        },
        _ => return None,
    })
}

fn arg(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

impl ShotPlan {
    pub fn from_args() -> Option<Self> {
        let dir = PathBuf::from(arg("--shots")?);
        let only: Option<Vec<String>> =
            arg("--only").map(|s| s.split(',').map(String::from).collect());
        let views: Vec<String> = arg("--views")
            .unwrap_or_else(|| "34,rear34,side,detail".into())
            .split(',')
            .map(String::from)
            .collect();
        let mut designs: Vec<(String, CraftDesign)> = presets::all()
            .into_iter()
            .filter(|(n, _)| only.as_ref().is_none_or(|o| o.iter().any(|x| x == n)))
            .map(|(n, d)| (n.to_string(), d))
            .collect();
        if let Some(path) = arg("--design") {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| CraftDesign::from_json(&t))
            {
                Ok(d) => designs.push(("design".into(), d)),
                Err(e) => tracing::warn!("--design {path}: {e}"),
            }
        }
        // `--engines "5.0 V8;2.0 diesel"` with `--select motor`: one design per standard engine,
        // fitted to the first part of that kind.
        if let (Some(list), Some(kind)) = (arg("--engines"), arg("--select")) {
            let mut out = Vec::new();
            for (name, d) in &designs {
                for eng in list.split(';') {
                    let mut d = d.clone();
                    if let Some(p) = d.parts.iter_mut().find(|p| p.part.def().id == kind) {
                        for (k, v) in power::standard_params(p.part, eng) {
                            p.set(k, v);
                        }
                    }
                    let slug: String = eng
                        .chars()
                        .map(|c| {
                            if c.is_alphanumeric() {
                                c.to_ascii_lowercase()
                            } else {
                                '_'
                            }
                        })
                        .collect();
                    out.push((format!("{name}-{slug}"), d));
                }
            }
            designs = out;
        }
        // `--set "cowl=1,reduction=2"` with `--select jet`: change params on that part.
        if let (Some(list), Some(kind)) = (arg("--set"), arg("--select")) {
            for (_, d) in designs.iter_mut() {
                if let Some(p) = d.parts.iter_mut().find(|p| p.part.def().id == kind) {
                    for kv in list.split(',') {
                        if let Some((k, v)) = kv.split_once('=')
                            && let Ok(v) = v.trim().parse::<f32>()
                        {
                            p.set(k.trim(), v);
                        }
                    }
                }
            }
        }
        // `--material "tank=nullsteel,nose=cfrp"`: build every part of a kind from a material.
        if let Some(list) = arg("--material") {
            for (_, d) in designs.iter_mut() {
                for kv in list.split(',') {
                    if let Some((kind, id)) = kv.split_once('=') {
                        for p in d
                            .parts
                            .iter_mut()
                            .filter(|p| p.part.def().id == kind.trim())
                        {
                            p.material = id.trim().into();
                        }
                    }
                }
            }
        }
        // `--build <material>`: the whole structure rebuilt in one material (as the
        // Structure tab's material buttons do).
        if let Some(id) = arg("--build") {
            for (_, d) in designs.iter_mut() {
                *d = engine_vehicles::craft::structure::built_in(d, id.trim());
            }
        }
        // `--steps 1,4,9`: the design built up part by part, the first N parts of it (parents
        // come before their children, so every step is a whole craft).
        if let Some(list) = arg("--steps") {
            let mut out = Vec::new();
            for (name, d) in &designs {
                for n in list
                    .split(',')
                    .filter_map(|n| n.trim().parse::<usize>().ok())
                {
                    let mut d = d.clone();
                    d.parts.truncate(n.max(1));
                    out.push((format!("{name}-step{n:02}"), d));
                }
            }
            designs = out;
        }
        let mut shots = Vec::new();
        for (name, d) in designs {
            for v in &views {
                if let Some(mut orbit) = view(v, d.kind.vertical()) {
                    // A missile is long and quick off the rail: stand further back.
                    if v == "fly" && d.kind == CraftKind::Missile {
                        orbit.zoom *= 1.7;
                    }
                    let fly_s =
                        matches!(v.as_str(), "fly" | "crash" | "brakes" | "jump").then(|| {
                            arg("--fly-s")
                                .and_then(|a| a.parse().ok())
                                .unwrap_or(match d.kind {
                                    CraftKind::Car => 20.0,
                                    CraftKind::Boat => 16.0,
                                    // Long enough to be well clear of the ground: heavier
                                    // planes rotate later.
                                    CraftKind::Plane => {
                                        let stall = craft_stall(&d).unwrap_or(25.0);
                                        (stall * 0.55).clamp(24.0, 40.0)
                                    }
                                    CraftKind::Airship => 10.0,
                                    CraftKind::Missile => 1.2,
                                    _ => 7.0,
                                })
                        });
                    if v == "fly"
                        && let Some(stops) = arg("--trip")
                    {
                        for stop in stops.split(',').map(str::trim) {
                            shots.push(Shot {
                                file: format!("{name}_trip_{}.png", stop.replace('+', "_")),
                                design: d.clone(),
                                orbit,
                                fly_s: Some(1.0),
                                trip: Some(stop.to_string()),
                            });
                        }
                        continue;
                    }
                    shots.push(Shot {
                        file: format!("{name}_{v}.png"),
                        design: d.clone(),
                        orbit,
                        fly_s,
                        trip: None,
                    });
                }
            }
        }
        Some(Self {
            dir,
            shots,
            next: 0,
            settled: 0,
            tree_wait: 0,
            frames: 0,
            requested: false,
            completed_before: 0,
            fly: FlyPhase::Idle,
            clock: None,
            scripted: 0,
            trip_frames: 0,
        })
    }
}

pub fn run_shots(
    mut plan: ResMut<ShotPlan>,
    mut editor: ResMut<Editor>,
    mut shots: ResMut<Screenshots>,
    mut cams: Query<&mut Orbit>,
    mut exit: MessageWriter<AppExit>,
    trees: Option<Res<engine_foliage::FoliageLoading>>,
) {
    let Some(shot) = plan.shots.get(plan.next).cloned() else {
        if !shots.has_pending() {
            exit.write(AppExit::Success);
        }
        return;
    };
    if plan.requested {
        if shots.completed > plan.completed_before {
            tracing::info!("shot {}", shot.file);
            plan.next += 1;
            plan.requested = false;
            plan.settled = 0;
            // The Moon trip flies on to its next stop.
            let more =
                shot.trip.is_some() && plan.shots.get(plan.next).is_some_and(|s| s.trip.is_some());
            if more {
                plan.fly = FlyPhase::WantStart;
            } else if shot.fly_s.is_some() {
                plan.fly = FlyPhase::WantStop;
            }
        }
        return;
    }
    if plan.fly != FlyPhase::Idle && plan.fly != FlyPhase::Settling {
        // The test flight is starting, flying or ending (`fly_shots`).
        return;
    }
    if !same_shape(&editor.design, &shot.design) {
        editor.replace(shot.design.clone());
        plan.settled = 0;
        return;
    }
    // `--select rocket_engine` selects the first part of that kind (for panel shots).
    if plan.scripted != plan.next + 1
        && let Some(k) = arg("--select")
        && let Some(id) = shot
            .design
            .parts
            .iter()
            .find(|p| p.part.def().id == k)
            .map(|p| p.id)
        && editor.selected != Some(id)
    {
        editor.selected = Some(id);
        plan.settled = 0;
        return;
    }
    // `--thermal noon|dawn`: the thermal camera.
    if let Some(t) = arg("--thermal")
        && editor.thermal.is_none()
    {
        editor.set_thermal(Some(t != "dawn"));
        plan.settled = 0;
        return;
    }
    // `--entry`: the entry body by itself in its plasma.
    if std::env::args().any(|a| a == "--entry") && !editor.entry_view {
        editor.set_entry_view(true);
        plan.settled = 0;
        return;
    }
    // `--bench`: the selected engine on its stand.
    if std::env::args().any(|a| a == "--bench")
        && editor.bench.is_none()
        && editor.selected.is_some()
    {
        editor.toggle_bench();
        plan.settled = 0;
        return;
    }
    for mut o in &mut cams {
        // The detail view aims low on rockets (the engines) and at the nose of others.
        let mut want = shot.orbit;
        if std::env::args().any(|a| a == "--ui") && shot.fly_s.is_none() {
            // Room for the panels round it.
            want.zoom *= 1.28;
        }
        if shot.file.ends_with("_detail.png") {
            let (lo, hi) = editor.world_bounds();
            let c = (lo + hi) * 0.5;
            want.pan = if shot.design.kind.vertical() {
                Vec3::new(0.0, lo.y + (hi.y - lo.y) * 0.1 - c.y, 0.0)
            } else {
                Vec3::new(0.0, 0.0, lo.z + (hi.z - lo.z) * 0.22 - c.z)
            };
        }
        // The close cutaway views aim at a habitat: a rigid module, an inflatable or a ring.
        let aim_kind = [("_cutcore.png", 0), ("_cutpod.png", 1), ("_cutring.png", 3)]
            .into_iter()
            .find(|(end, _)| shot.file.ends_with(end))
            .map(|(_, k)| k);
        if shot.file.ends_with("_gondola.png") {
            let (lo, hi) = editor.world_bounds();
            let c = (lo + hi) * 0.5;
            if let Some(p) = editor.placed.iter().find(|p| p.kind == PartKind::Gondola) {
                let (plo, phi) = craft::resolve::bounds(std::slice::from_ref(p));
                want.pan = (plo + phi) * 0.5 + Vec3::Y * editor.lift - c;
                want.reach = (phi - plo).max_element() * 1.6;
            }
        }
        if let Some(kind) = aim_kind {
            let (lo, hi) = editor.world_bounds();
            let c = (lo + hi) * 0.5;
            let hab = editor
                .placed
                .iter()
                .find(|p| p.kind == PartKind::Habitat && p.params.choice("kind") == kind);
            if let Some(p) = hab {
                let (plo, phi) = craft::resolve::bounds(std::slice::from_ref(p));
                let mut aim = (plo + phi) * 0.5 + Vec3::Y * editor.lift;
                if kind == 3 {
                    // The near side of the ring, toward the camera, in the ring's plane.
                    let axis = p.rotation * Vec3::Y;
                    let d = crate::hangar::orbit_dir(&want);
                    let flat = (d - axis * axis.dot(d)).normalize_or(Vec3::X);
                    aim = p.position
                        + Vec3::Y * editor.lift
                        + flat * craft::systems::ring_radius(&p.params);
                }
                want.pan = aim - c;
            }
        }
        if *o != want {
            *o = want;
            plan.settled = 0;
        }
    }
    plan.settled += 1;
    if shot.fly_s.is_some() && plan.fly == FlyPhase::Idle {
        if plan.settled >= 4 {
            plan.fly = FlyPhase::WantStart;
        }
        return;
    }
    // The woods stream in around the camera; wait for them (a minute's frames at most).
    plan.frames += 1;
    let trees_ready = trees
        .as_ref()
        .is_none_or(|t| t.is_ready() && plan.frames > 150);
    if plan.settled >= SETTLE_FRAMES && !trees_ready && plan.tree_wait < 600 {
        plan.tree_wait += 1;
        return;
    }
    let settle = if std::env::args().any(|a| a == "--quick") {
        9
    } else {
        SETTLE_FRAMES
    };
    if plan.settled >= settle {
        plan.tree_wait = 0;
        let _ = std::fs::create_dir_all(&plan.dir);
        let path = plan.dir.join(&shot.file);
        plan.completed_before = shots.completed;
        shots.request(path);
        plan.requested = true;
    }
}

/// `--do "scope:craft;mounts:6"`: panel actions (`vc.` verbs) run on each shot's design
/// once it is up and selected, before its picture is taken (needs `--ui`). `|` between lists
/// gives each picture its own.
pub fn scripted(world: &mut World) {
    let Some(list) = arg("--do") else {
        return;
    };
    let Some((next, done, settled)) = world
        .get_resource::<ShotPlan>()
        .map(|p| (p.next, p.scripted, p.settled))
    else {
        return;
    };
    if done == next + 1 || settled < 2 || world.get_resource::<crate::panel::CreatorUi>().is_none()
    {
        return;
    }
    let lists: Vec<&str> = list.split('|').collect();
    let list = lists[next.min(lists.len() - 1)];
    for a in list.split(';').filter(|a| !a.trim().is_empty()) {
        crate::panel::act(world, &format!("vc.{}", a.trim()));
    }
    let d = world.resource::<Editor>().design.clone();
    let mut p = world.resource_mut::<ShotPlan>();
    if let Some(s) = p.shots.get_mut(next) {
        s.design = d;
    }
    p.scripted = next + 1;
    p.settled = 0;
}

/// Runs a `fly` shot's test flight: starts it, steps the clock [`FLY_STEP`] a frame for the
/// flight's seconds, all but stops it while the picture settles, then ends the flight.
pub fn fly_shots(world: &mut World) {
    use engine::core::time::TimeSource;
    let (phase, fly_s, trip) = {
        let Some(plan) = world.get_resource::<ShotPlan>() else {
            return;
        };
        let shot = plan.shots.get(plan.next);
        (
            plan.fly,
            shot.and_then(|s| s.fly_s),
            shot.and_then(|s| s.trip.clone()),
        )
    };
    let set_step = |world: &mut World, step: f64| {
        world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual { step_secs: step });
    };
    match phase {
        FlyPhase::WantStart => {
            let clock = world.resource::<Time>().source();
            // `--air <n>`: aircraft start in the air (an index into `AIR_STARTS`).
            if let Some(i) = arg("--air").and_then(|a| a.parse().ok()) {
                world.resource_mut::<crate::flight::Flight>().air_start = i;
            }
            // `--road <n>`: cars drive on that road (an index into `ROADS`); `--crash`: into
            // the barrier.
            if let Some(i) = arg("--road").and_then(|a| a.parse().ok()) {
                world.resource_mut::<crate::flight::Flight>().road = i;
            }
            if std::env::args().any(|a| a == "--crash") {
                world.resource_mut::<crate::flight::Flight>().crash = true;
            }
            if std::env::args().any(|a| a == "--jump") {
                world.resource_mut::<crate::flight::Flight>().jump = true;
            }
            // `--air-speed <n>`: an air start's speed (an index into `AIR_SPEEDS`); `--pull`:
            // the pull-up test (fast and high unless told otherwise).
            if let Some(i) = arg("--air-speed").and_then(|a| a.parse().ok()) {
                world.resource_mut::<crate::flight::Flight>().air_speed = i;
            }
            // `--humid <name>`: the air's humidity; `--smoke`: airshow smoke from the tips.
            if let Some(h) = arg("--humid").and_then(|n| {
                crate::vapour::HUMIDITY
                    .iter()
                    .position(|(name, _)| name.eq_ignore_ascii_case(&n))
            }) {
                world.resource_mut::<crate::flight::Flight>().humidity = h;
            }
            if std::env::args().any(|a| a == "--smoke") {
                world.resource_mut::<crate::flight::Flight>().smoke = true;
            }
            if std::env::args().any(|a| a == "--no-arrows") {
                world.resource_mut::<crate::flight::Flight>().hide_arrows = true;
            }
            if std::env::args().any(|a| a == "--pull") {
                let mut f = world.resource_mut::<crate::flight::Flight>();
                f.pull = true;
                if arg("--air").is_none() {
                    f.air_start = 2;
                }
                if arg("--air-speed").is_none() {
                    f.air_speed = 2;
                }
            }
            // `--trip a,b`: the Moon trip with the test pilot flying, pictured at each stop
            // (the flight goes on from one to the next).
            if trip.is_some() {
                let flying = world.resource::<crate::flight::Flight>().active();
                if !flying {
                    world.resource_mut::<crate::flight::Flight>().manual = false;
                    crate::flight::start(world);
                    let mut plan = world.resource_mut::<ShotPlan>();
                    plan.clock = Some(clock);
                    plan.trip_frames = 0;
                }
                world.insert_resource(engine::render::RenderPaused);
                set_step(world, 1.0 / 60.0);
                let mut plan = world.resource_mut::<ShotPlan>();
                plan.fly = FlyPhase::Trip(plan.trip_frames, None);
                return;
            }
            crate::flight::start(world);
            let secs = fly_s.unwrap_or(5.0) as f64;
            let step = (secs / FLY_FRAMES).clamp(FLY_STEP, FLY_STEP_MAX);
            set_step(world, step);
            // 60 Hz physics needs 15 steps for the longest frame step.
            world
                .resource_mut::<engine::core::time::FixedTime>()
                .set_max_steps(16);
            let frames = (secs / step).ceil() as u32;
            let mut plan = world.resource_mut::<ShotPlan>();
            plan.clock = Some(clock);
            plan.fly = FlyPhase::Flying(frames);
        }
        FlyPhase::Flying(n) => {
            if n % 20 == 0 {
                tracing::info!("test flight: {n} frames to go");
            }
            if n == 0 {
                set_step(world, 1e-4);
                let mut plan = world.resource_mut::<ShotPlan>();
                plan.fly = FlyPhase::Settling;
                plan.settled = 0;
            } else {
                world.resource_mut::<ShotPlan>().fly = FlyPhase::Flying(n - 1);
            }
        }
        FlyPhase::Trip(n, None) => {
            let stop = trip.unwrap_or_default();
            if n % 6000 == 0 {
                let doing = world.resource::<crate::moon_pilot::MoonPilot>().doing();
                tracing::info!("trip to the Moon: frame {n}, {doing}");
            }
            // Ten game days of frames at most.
            // `<stop>+map`: the same stop with the orbit map up.
            let (at, map) = match stop.strip_suffix("+map") {
                Some(s) => (s.to_string(), true),
                None => (stop.clone(), false),
            };
            if trip_reached(world, &at, n) || n > 60 * 60 * 24 * 10 {
                world.resource_mut::<crate::flight_hud::FlightHud>().map_on = map;
                world.remove_resource::<engine::render::RenderPaused>();
                world.resource_mut::<engine_space::SpaceClock>().warp = 1.0;
                let mut plan = world.resource_mut::<ShotPlan>();
                plan.fly = FlyPhase::Trip(n, Some(40));
                plan.trip_frames = n;
            } else {
                world.resource_mut::<ShotPlan>().fly = FlyPhase::Trip(n + 1, None);
            }
        }
        FlyPhase::Trip(n, Some(left)) => {
            // The ground and clouds around the camera load in near-still time.
            set_step(world, 1e-4);
            if left == 0 {
                let mut plan = world.resource_mut::<ShotPlan>();
                plan.fly = FlyPhase::Settling;
                plan.settled = 0;
            } else {
                world.resource_mut::<ShotPlan>().fly = FlyPhase::Trip(n, Some(left - 1));
            }
        }
        FlyPhase::WantStop => {
            crate::flight::stop(world);
            world
                .resource_mut::<engine::core::time::FixedTime>()
                .set_max_steps(8);
            let clock = world.resource_mut::<ShotPlan>().clock.take();
            if let Some(c) = clock {
                world.resource_mut::<Time>().set_source(c);
            }
            world.resource_mut::<ShotPlan>().fly = FlyPhase::Idle;
        }
        FlyPhase::Idle | FlyPhase::Settling => {}
    }
}

/// Has the Moon trip reached `stop` (`pad`, `ascent`, `orbit`, `tli`, `coast`, `moon`,
/// `descent`, `landed`) after `frames` frames? (`--trip` also takes `<stop>+map`, the same
/// stop pictured with the orbit map up.)
fn trip_reached(world: &mut World, stop: &str, frames: u32) -> bool {
    use crate::moon_pilot::{MoonPilot, Step};
    let pilot = world.resource::<MoonPilot>();
    let step = pilot.step.clone();
    let body = pilot.body;
    let alt = body
        .and_then(|b| world.get::<engine_vehicles::rocket::Rocket>(b))
        .map_or(0.0, |r| r.telemetry.altitude_m);
    let anchor = {
        let space = world.resource::<engine_space::SpaceState>();
        space
            .anchor
            .map(|i| space.bodies[i].name.clone())
            .unwrap_or_default()
    };
    match stop {
        "pad" => frames > 60 * 8,
        "ascent" => matches!(step, Step::Ascent) && alt > 25_000.0,
        "orbit" => matches!(&step, Step::Burn(b) if b.done.is_none()),
        "tli" => matches!(&step, Step::Burn(b) if b.done.is_some_and(|d| d.length() > 600.0)),
        "coast" => matches!(step, Step::Coast { .. }) && alt > 60_000_000.0,
        "moon" => anchor == "Moon" && matches!(step, Step::Orbiting { .. }),
        "descent" => matches!(step, Step::Descent) && alt < 6_000.0,
        "landed" => matches!(step, Step::Landed | Step::Stopped(_)),
        _ => true,
    }
}

/// The same design apart from a measured aero map.
fn same_shape(a: &CraftDesign, b: &CraftDesign) -> bool {
    let strip = |d: &CraftDesign| CraftDesign {
        aero: None,
        ..d.clone()
    };
    a == b || strip(a) == strip(b)
}

/// `--tunnel smoke,pressure`: measure each design in the wind tunnel (`--tunnel-q quick`,
/// `standard` or `fine`) before its shots, and show the flow.
pub fn tunnel_shots(world: &mut World) {
    let Some(show) = arg("--tunnel") else {
        return;
    };
    let design = {
        let Some(plan) = world.get_resource::<ShotPlan>() else {
            return;
        };
        let Some(shot) = plan.shots.get(plan.next) else {
            return;
        };
        if plan.requested || plan.fly != FlyPhase::Idle {
            return;
        }
        shot.design.clone()
    };
    let ed = world.resource::<Editor>();
    if !same_shape(&ed.design, &design)
        || world
            .resource::<crate::tunnel::TunnelLab>()
            .matches(&ed.design)
    {
        return;
    }
    let design = ed.design.clone();
    let q = match arg("--tunnel-q").as_deref() {
        Some("standard") | Some("std") => 1,
        Some("fine") => 2,
        Some("flight") => 3,
        _ => 0,
    };
    let quality = crate::tunnel::QUALITIES[q].1;
    tracing::info!("wind tunnel: measuring {}", design.name);
    let mut last = 0.0;
    let out = crate::tunnel::run(&design, quality, |t, _| {
        let p = t.progress().fraction;
        if p - last >= 0.1 {
            last = p;
            tracing::info!("wind tunnel: {:.0}%", p * 100.0);
        }
        true
    });
    let Some(o) = out else {
        return;
    };
    tracing::info!("wind tunnel: done in {:.0} s", o.secs);
    let map = o.map.clone();
    {
        let mut lab = world.resource_mut::<crate::tunnel::TunnelLab>();
        lab.last = Some(o);
        lab.generation += 1;
        lab.smoke = show.contains("smoke");
        lab.pressure = show.contains("pressure");
        lab.quality = q;
    }
    world.resource_mut::<Editor>().edit(|d| d.aero = Some(map));
    world.resource_mut::<ShotPlan>().settled = 0;
}

/// The design's clean stall speed, m/s.
fn craft_stall(d: &CraftDesign) -> Option<f32> {
    engine_vehicles::craft::stats::stats(d).number("stall_mps")
}

/// `--hot-brakes <°C>`: holds every car brake disc at that temperature during a test drive,
/// to picture discs glowing as they do at the end of a long, hard stop on a race track.
pub fn hot_brakes(mut cars: Query<&mut engine_vehicles::wheels::Wheels>) {
    let Some(t) = arg("--hot-brakes").and_then(|a| a.parse::<f32>().ok()) else {
        return;
    };
    for mut w in &mut cars {
        for wheel in &mut w.wheels {
            wheel.state.brake.disc_c = t;
        }
    }
}
