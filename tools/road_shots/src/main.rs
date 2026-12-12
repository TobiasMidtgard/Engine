//! Headless pictures along the continent's connecting roads (`engine_continent`), with the
//! terrain and foliage drawn together, to check that each road reads as its own country: its
//! woods, grass, flowers and season.
//!
//! ```text
//! cargo run --release -p road_shots -- [out_dir] [WxH] [names…]
//! cargo run --release -p road_shots -- --list      # the regions each road runs through
//! cargo run --release -p road_shots -- --where     # each view's camera, in the world
//! cargo run --release -p road_shots -- out --off   # without the biome map: as before biomes
//! cargo run --release -p road_shots -- out --no-flora   # without the wild flora
//! cargo run --release -p road_shots -- out --low        # from knee height, at the verge
//! cargo run --release -p road_shots -- out --alien=M --dusk   # another world's flora
//! cargo run --release -p road_shots -- out --far-rows   # far trees as meshes, no impostors
//! ```
//!
//! The planet is the showcase's Earth with the continent as its hand-made ground, as in
//! approach_shots' mill_shots, plus foliage (near and far woods, wild grass). One app shoots
//! every view in turn.

use std::path::Path;
use std::sync::Arc;

use engine_continent::{Continent, Line};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::RenderDisabled;
use engine_render::capture_now;
use engine_render::prelude::*;
use engine_terrain::{FlatPad, OverlayPaint, OverlayWater, PlanetTerrain, TerrainPlugin};
use engine_world::{SimulationFocus, WeatherState};

const RADIUS: f64 = 6_371_000.0;

/// A view on a road: `along` meters from its start, the eye `side` meters to its right and
/// `up` over the ground, looking `ahead` meters on along it, turned `turn` degrees right.
#[derive(Clone, Copy)]
struct View {
    name: &'static str,
    road: &'static str,
    along: f64,
    side: f64,
    up: f64,
    ahead: f64,
    turn: f64,
    /// Meters on along the road from where `along` puts it (back, if negative).
    shift: f64,
}

const fn view(name: &'static str, road: &'static str, along: f64) -> View {
    View {
        name,
        road,
        along,
        side: 2.5,
        up: 1.7,
        ahead: 120.0,
        turn: 14.0,
        shift: 0.0,
    }
}

const VIEWS: &[View] = &[
    view("bell_wolfsgate", "bell_road", 26_000.0),
    view("crown_pass", "crown_road", 0.0),
    view("tree_marches", "tree_road", 0.0),
    view("coast_moor", "coast_road", 0.0),
    view("mire_fen", "mire_road", 0.0),
    view("downs_turf", "downs_road", 0.0),
    view("salt_reeds", "salt_spur", 0.0),
    view("sun_coast", "sun_road", 0.0),
    view("glass_tollands", "glass_road", 0.0),
    view("glass_pilgrim", "glass_road", 0.0),
    view("basin_desert", "basin_road", 0.0),
    view("quarry_hush", "quarry_road", 0.0),
    // Off the road and in among the trees of the Canopy Marches' old wood.
    View {
        side: 24.0,
        ahead: 60.0,
        turn: 30.0,
        ..view("marches_wood", "tree_road", 0.0)
    },
    // The same wood's deadwood: a fallen trunk from a few steps off.
    View {
        side: 30.0,
        up: 1.5,
        ahead: 10.0,
        turn: 20.0,
        shift: -26.0,
        ..view("marches_deadwood", "tree_road", 0.0)
    },
    // No road runs to the delta's river: from a boat on it, looking downstream at a bank.
    View {
        side: 5.0,
        up: 1.5,
        ahead: 45.0,
        turn: 20.0,
        ..view("delta_river", "salt_delta", 0.0)
    },
];

/// Where on its road each view stands when `along` is 0: this share of the way.
fn default_share(name: &str) -> f64 {
    match name {
        "crown_pass" => 0.85,
        "tree_marches" | "marches_wood" | "marches_deadwood" => 0.95,
        "coast_moor" => 0.75,
        "mire_fen" => 0.85,
        "downs_turf" => 0.7,
        "salt_reeds" => 0.8,
        "black_steppe" => 0.97,
        "sun_coast" => 0.8,
        "glass_tollands" => 0.25,
        "glass_pilgrim" => 0.8,
        "basin_desert" => 0.9,
        "quarry_hush" => 0.6,
        // Where it comes down into the salt marsh, still above the sea.
        "delta_river" => 0.13,
        _ => 0.5,
    }
}

fn world_y(c: &Continent, h: f64, x: f64, z: f64) -> f64 {
    h - c.spec.home_height_m - (x * x + z * z) / (2.0 * RADIUS)
}

/// The point `along` meters down `road` and its heading there.
fn on_road(road: &Line, along: f64) -> (DVec2, DVec2) {
    let mut s = 0.0;
    for w in road.points.windows(2) {
        let len = w[0].distance(w[1]);
        if s + len >= along {
            let way = (w[1] - w[0]) / len.max(1e-9);
            return (w[0] + way * (along - s), way);
        }
        s += len;
    }
    let n = road.points.len();
    let way = (road.points[n - 1] - road.points[n - 2]).normalize_or_zero();
    (road.points[n - 1], way)
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let c = Arc::new(Continent::load(Path::new("assets/world/continent")).expect("continent"));
    if raw.iter().any(|a| a == "--list") {
        for road in &c.roads {
            let mut line = format!("{:<15} {:>6.1} km:", road.id, road.length_m / 1000.0);
            let mut last = String::new();
            for k in 0..=20 {
                let (p, _) = on_road(road, road.length_m * k as f64 / 20.0);
                let r = c.region_at(p.x, p.y).id.clone();
                if r != last {
                    line += &format!(" {}%:{}", k * 5, r);
                    last = r;
                }
            }
            println!("{line}");
        }
        return;
    }
    if raw.iter().any(|a| a == "--water") {
        // Where each road runs within sight of a river: meters along, the country, how far
        // off the water is and on which side.
        for road in &c.roads {
            let mut along = 0.0;
            let mut last = -1.0e9;
            while along < road.length_m {
                let (p, way) = on_road(road, along);
                let right = DVec2::new(-way.y, way.x);
                let mut near: Option<(f64, f64)> = None;
                for side in [-1.0, 1.0] {
                    let mut d = 6.0;
                    while d <= 60.0 {
                        let q = p + right * (side * d);
                        if c.water(q.x, q.y).is_some() && near.is_none_or(|n| d < n.0) {
                            near = Some((d, side));
                            break;
                        }
                        d += 3.0;
                    }
                }
                if let Some((d, side)) = near
                    && along - last >= 200.0
                {
                    last = along;
                    let biome = c.biome(p.x, p.y).map(|b| format!("{:?}", b.biome));
                    println!(
                        "{:<15} {:>8.0} m ({:>4.1}%) {:<14} {:<12} water {:>3.0} m to the {}",
                        road.id,
                        along,
                        100.0 * along / road.length_m,
                        c.region_at(p.x, p.y).id,
                        biome.unwrap_or_default(),
                        d,
                        if side > 0.0 { "right" } else { "left" },
                    );
                }
                along += 25.0;
            }
        }
        return;
    }
    if raw.iter().any(|a| a == "--rivers") {
        for river in &c.rivers {
            let mut line = format!("{:<15} {:>6.1} km:", river.id, river.length_m / 1000.0);
            let mut last = String::new();
            for k in 0..=40 {
                let (p, _) = on_road(river, river.length_m * k as f64 / 40.0);
                let b = c
                    .biome(p.x, p.y)
                    .map(|b| format!("{:?}", b.biome))
                    .unwrap_or_default();
                let r = format!(
                    "{}/{} road {:.0} m",
                    c.region_at(p.x, p.y).id,
                    b,
                    c.road_edge_m(p.x, p.y)
                );
                if r.split(" road").next() != last.split(" road").next() {
                    line += &format!(" | {}%:{}", k as f64 * 2.5, r);
                    last = r;
                }
            }
            println!("{line}");
        }
        return;
    }
    if raw.iter().any(|a| a == "--where") {
        for v in VIEWS {
            let (eye, target, region) = camera_of(&c, v);
            println!(
                "{:<15} {:<15} eye {:.1} {:.1} {:.1}  target {:.1} {:.1} {:.1}",
                v.name, region, eye.x, eye.y, eye.z, target.x, target.y, target.z
            );
        }
        return;
    }
    let args: Vec<&String> = raw.iter().filter(|a| !a.starts_with("--")).collect();
    let out = std::path::PathBuf::from(args.first().map_or("screenshots/roads", |s| s.as_str()));
    let size = args
        .get(1)
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or((2560u32, 1440u32));
    let only: Vec<&str> = args.iter().skip(2).map(|s| s.as_str()).collect();
    std::fs::create_dir_all(&out).expect("output folder");
    let off = raw.iter().any(|a| a == "--off");
    let mut app = setup(&c, size, off);
    {
        let mut flora = app.world.resource_mut::<engine_foliage::flora::WildFlora>();
        flora.enabled = !raw.iter().any(|a| a == "--no-flora");
        // `--far-rows`: far trees as rows of meshes, never impostors (to compare costs).
        flora.far_impostors = !raw.iter().any(|a| a == "--far-rows");
        // `--without=kind,kind`: a world without these kinds (a "before" picture).
        if let Some(kinds) = raw.iter().find_map(|a| a.strip_prefix("--without=")) {
            flora.without = kinds.split(',').map(str::to_string).collect();
        }
        // Laid out and grown in the frame, so the shot waits for all of it.
        flora.background = false;
        flora.cells_per_frame = 64;
        if let Some(star) = raw.iter().find_map(|a| a.strip_prefix("--alien")) {
            use engine_foliage::flora::{AlienWorld, Star};
            flora.alien = Some(AlienWorld {
                star: match star.trim_start_matches('=') {
                    "F" => Star::F,
                    "G" => Star::G,
                    "M" => Star::M,
                    _ => Star::K,
                },
                dusk: if raw.iter().any(|a| a == "--dusk") {
                    1.0
                } else {
                    0.5
                },
                ..AlienWorld::default()
            });
        }
    }
    let low = raw.iter().any(|a| a == "--low");
    let dusk = raw.iter().any(|a| a == "--dusk");
    if app.world.get_resource::<RenderDisabled>().is_some() {
        eprintln!("rendering disabled");
        return;
    }
    for v in VIEWS {
        if !only.is_empty() && !only.contains(&v.name) {
            continue;
        }
        if low {
            // From knee height on the verge, looking along it: the plants at your feet.
            let near = View {
                side: 5.0,
                up: 0.75,
                ahead: 14.0,
                turn: 24.0,
                ..*v
            };
            shoot(&mut app, &c, &near, &out, dusk);
        } else {
            shoot(&mut app, &c, v, &out, dusk);
        }
    }
}

fn setup(c: &Arc<Continent>, size: (u32, u32), off: bool) -> App {
    let mut app = App::new();
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: 0.25 });
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = size.0;
        w.height = size.1;
    }
    app.add_plugins(engine_world::WorldPlugin)
        .add_plugins(RenderPlugin)
        .add_plugins(TerrainPlugin)
        .add_plugins(engine_foliage::FoliagePlugin);
    // The continent's countries (`--off`: none, the woods and ground as before biomes).
    if !off {
        app.world
            .insert_resource(engine_world::BiomeMap::new(Arc::new(
                engine_continent::Biomes(c.clone()),
            )));
    }
    // Every wood in the shot before it's taken, built in the frame rather than on workers
    // that the software renderer leaves little room for.
    {
        let mut far = app.world.resource_mut::<engine_foliage::FarWoods>();
        far.hold_loading = true;
        far.background_builds = 0;
        far.cells_per_frame = 400;
    }

    // The showcase's Earth: the home pad turned so the continent's north is +Z.
    let pad = FlatPad {
        heading_deg: 180.0,
        ..FlatPad::default()
    };
    let (c1, c2, c3) = (c.clone(), c.clone(), c.clone());
    let planet = PlanetTerrain::earthlike(7)
        .with_radius(RADIUS)
        .with_pad(pad)
        .with_overlay(c.reach_m(), 25_000.0, move |x, z| c1.world_y(x, z, RADIUS))
        .with_overlay_paint(move |x, z| {
            c2.paint(x, z)
                .map(|p| OverlayPaint::layer(p.layer, p.weight).tinted(p.tint, p.tint_amount))
        })
        .with_overlay_water(move |x, z| {
            let w = c3.water(x, z)?;
            Some(OverlayWater {
                level: world_y(&c3, w.level_m, x, z),
                reach: w.reach,
                flow: w.flow,
            })
        });
    let tf = planet.home_transform(pad);
    {
        let mut atmo = app.world.resource_mut::<Atmosphere>();
        atmo.planet_center = tf.translation;
        atmo.planet_radius = RADIUS;
    }
    app.world.spawn((tf, planet));
    app.world
        .spawn((Transform::default(), SimulationFocus::default()));
    // Late afternoon, the sun in the south-west (north is +Z here, east −X).
    let (az, el) = (225f64.to_radians(), 32f64.to_radians());
    let sun = DVec3::new(-el.cos() * az.sin(), el.sin(), el.cos() * az.cos());
    app.world.spawn((
        DirectionalLight::default(),
        Transform::default().looking_at(-sun, Vec3::Y),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.fog = 0.0;
        w.cloud_cover = 0.2;
    }
    app.world.resource_mut::<FogSettings>().density = 0.00002;
    app.world.spawn((
        Camera {
            exposure: Exposure::Auto {
                min_ev100: -3.0,
                max_ev100: 18.0,
                speed: 2.0,
                compensation: 0.0,
            },
            ..Camera::perspective(60.0)
        },
        Transform::default(),
    ));
    app.update_n(2);
    app
}

/// Where a view's camera stands and what it looks at, in the world, and the region it is in.
fn camera_of(c: &Continent, v: &View) -> (DVec3, DVec3, String) {
    // A road, or a river: then the eye is over its water, as from a boat.
    let river = c.rivers.iter().find(|r| r.id == v.road);
    let road = river.or_else(|| c.road_by_id(v.road)).expect("road");
    let along = if v.along > 0.0 {
        v.along
    } else {
        road.length_m * default_share(v.name)
    };
    let (p, way) = on_road(road, along + v.shift);
    let right = DVec2::new(way.y, -way.x);
    let foot = p + right * v.side;
    let turn = v.turn.to_radians();
    let look = way * turn.cos() + right * turn.sin();
    let aim = foot + look * v.ahead;
    let at = |q: DVec2, up: f64| {
        let water = c.water(q.x, q.y).map_or(f64::MIN, |w| w.level_m);
        let h = c.height(q.x, q.y).max(water);
        DVec3::new(q.x, world_y(c, h, q.x, q.y) + up, q.y)
    };
    (
        at(foot, v.up),
        at(aim, 1.0),
        c.region_at(p.x, p.y).id.clone(),
    )
}

fn shoot(app: &mut App, c: &Continent, v: &View, out: &Path, dusk: bool) {
    let started = std::time::Instant::now();
    // A loading screen's budgets while the view fills in: impostors bake one a frame, not
    // one in four, so the far trees have theirs when the picture is taken.
    app.world
        .insert_resource(engine_world::LoadingBudget::default());
    let (eye, target, region) = camera_of(c, v);

    let mut focus = app
        .world
        .query_filtered::<&mut Transform, With<SimulationFocus>>();
    if let Ok(mut f) = focus.single_mut(&mut app.world) {
        f.translation = eye;
    }
    let mut cam = app.world.query_filtered::<&mut Transform, With<Camera>>();
    if let Ok(mut t) = cam.single_mut(&mut app.world) {
        *t = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    }
    let settings = app
        .world
        .get_resource::<engine_terrain::TerrainSettings>()
        .cloned()
        .unwrap_or_default();
    let (resolution, scans) = (
        settings.material_resolution,
        settings.scan_folder(&app.world),
    );
    while resolution > 0
        && engine_terrain::materials::shared(resolution, scans.as_deref()).is_none()
    {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    app.update_n(12);
    for k in 0..600 {
        let d = app
            .world
            .resource::<engine_core::diagnostics::Diagnostics>();
        let pending = d.get("terrain.patches_building").unwrap_or(0.0)
            + d.get("terrain.patches_missing").unwrap_or(0.0)
            + d.get("terrain.rock_builds").unwrap_or(0.0);
        let loading = app.world.resource::<engine_foliage::FoliageLoading>();
        let foliage = loading.is_ready();
        if pending == 0.0 && foliage {
            break;
        }
        if k % 25 == 0 {
            eprintln!(
                "{}: waiting ({k}): terrain {pending}, foliage {:?}, {:.0}s",
                v.name,
                app.world.resource::<engine_foliage::FoliageLoading>(),
                started.elapsed().as_secs_f32()
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        app.update();
    }
    app.update_n(30);
    app.world.remove_resource::<engine_world::LoadingBudget>();
    if dusk {
        // The sun on the horizon: what glows, shows.
        let to_sun = Vec3::new(-0.7, 0.1, 0.5).normalize();
        app.world.resource_mut::<WeatherState>().sun_direction = to_sun;
        let mut suns = app.world.query::<(&mut Transform, &mut DirectionalLight)>();
        for (mut t, mut light) in suns.iter_mut(&mut app.world) {
            let mut sun = Transform::default();
            sun.look_to(-to_sun, Vec3::Y);
            *t = sun;
            light.illuminance = 60.0;
        }
    }
    // Let streamed trees fade in and the exposure settle.
    app.update_n(40);
    {
        let flora = app.world.resource::<engine_foliage::flora::FloraState>();
        eprintln!(
            "{}: wild flora {} plants ({} climbers on trunks), {} triangles, near/middle/far {:?}\n  {}",
            v.name,
            flora.plants,
            flora.climbers,
            flora.triangles,
            flora.by_lod,
            flora.cost_line()
        );
    }
    {
        // What the renderer drew in the last frame, impostors counted as the quads they are.
        let d = app
            .world
            .resource::<engine_core::diagnostics::Diagnostics>();
        let n = |name: &str| d.get(name).unwrap_or(0.0);
        eprintln!(
            "{}: drawn {:.0}k triangles in {:.0} draw calls, {:.0} instances; {} tall plants far off stand alone",
            v.name,
            n("render.triangles") / 1000.0,
            n("render.draw_calls"),
            n("render.instances"),
            app.world
                .resource::<engine_foliage::flora::FloraState>()
                .far_alone,
        );
    }
    let mut wild = app.world.query::<(
        &engine_foliage::WildChunk,
        &engine_render::grass::GrassField,
        &GlobalTransform,
    )>();
    let (mut fields, mut grown) = (0, 0);
    let mut lowest = f64::INFINITY;
    // What grows within 25 m of the eye, by kind (points growing).
    let mut near = std::collections::BTreeMap::<String, usize>::new();
    for (_, f, t) in wild.iter(&app.world) {
        fields += 1;
        grown += f.density.iter().filter(|&&d| d > 0.0).count();
        lowest = lowest.min((t.translation() - eye).length());
        let [nx, nz] = f.resolution.map(|n| n.max(2) as usize);
        let step = [f.size[0] / (nx - 1) as f32, f.size[1] / (nz - 1) as f32];
        for (k, &d) in f.density.iter().enumerate() {
            let local = Vec3::new(
                (k % nx) as f32 * step[0] - f.size[0] * 0.5,
                0.0,
                (k / nx) as f32 * step[1] - f.size[1] * 0.5,
            );
            let p = t.transform_point(local.as_dvec3());
            if d > 0.0 && DVec2::new(p.x - eye.x, p.z - eye.z).length() < 25.0 {
                let kind = f.kinds.get(k).copied().unwrap_or(0);
                let name = engine_foliage::meadow::GrassKind::from_u8(kind)
                    .map_or(format!("kind {kind}"), |g| format!("{g:?}"));
                *near.entry(name).or_default() += 1;
            }
        }
    }
    eprintln!(
        "{}: {fields} wild grass fields, {grown} points growing, nearest {lowest:.0} m; within 25 m: {near:?}",
        v.name
    );
    // An old wood's deadwood: the fallen logs round the eye and where the nearest lie.
    let mut logs = app
        .world
        .query::<(&engine_foliage::FelledLog, &GlobalTransform)>();
    let look = DVec2::new(target.x - eye.x, target.z - eye.z).normalize_or_zero();
    let mut lying: Vec<(f64, f64)> = logs
        .iter(&app.world)
        .map(|(_, t)| {
            let d = t.translation() - eye;
            (d.x * look.x + d.z * look.y, d.x * look.y - d.z * look.x)
        })
        .collect();
    lying.sort_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)));
    if !lying.is_empty() {
        let near: Vec<String> = lying
            .iter()
            .take(6)
            .map(|(a, s)| format!("{a:.0} ahead {s:.0} right"))
            .collect();
        eprintln!(
            "{}: {} fallen logs; nearest (m): {}",
            v.name,
            lying.len(),
            near.join(", ")
        );
    }
    let path = out.join(format!("{}.png", v.name));
    match capture_now(&mut app.world, &path) {
        Ok(_) => println!(
            "{:<15} {region:<15} {:>6.1}s -> {}",
            v.name,
            started.elapsed().as_secs_f32(),
            path.display()
        ),
        Err(e) => eprintln!("{}: {e}", v.name),
    }
}
