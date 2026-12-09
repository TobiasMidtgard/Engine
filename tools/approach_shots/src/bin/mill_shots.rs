//! Headless pictures of the Burnt Mill and the Bell Road on the traced continent
//! (`engine_continent`): the Bell River in its valley, the weir, the mill race with its fords and
//! the wheel pit, and the road from Halfbell at eye height, at 1440p.
//!
//! ```text
//! cargo run --release -p approach_shots --bin mill_shots -- [out_dir] [WxH] [names…]
//! ```
//!
//! The planet is the showcase's Earth with the continent as its hand-made ground (no Valley
//! landscape: the mill is 18 km out). A waterwheel, a weir and the mill's burnt shell stand in
//! for the game's own (they show the scale). `NO_WATER=1` leaves the water out. The `any_…`
//! views look along any road: `ROAD=<id>` and `ROAD_S=<m along it>`.

use std::path::Path;
use std::sync::Arc;

use engine_continent::Continent;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::capture_now;
use engine_render::prelude::*;
use engine_render::{MaterialPreset, MeshRenderer, RenderDisabled, Shape, StandardMaterial};
use engine_terrain::{
    FlatPad, OverlayLandmarks, OverlayPaint, OverlayTrack, OverlayWater, PlanetTerrain,
    TerrainPlugin,
};
use engine_world::{SimulationFocus, WeatherState};

const RADIUS: f64 = 6_371_000.0;

/// A view: where the eye is and what it looks at, both as (meters east, meters north, meters
/// above the ground) of the mill, and the field of view. Views named `road_…` are on the Bell
/// Road instead: (meters along it from the Valley, meters to the right of it, meters above the
/// ground).
struct View {
    name: &'static str,
    eye: [f64; 3],
    target: [f64; 3],
    fov: f32,
}

const VIEWS: &[View] = &[
    // Straight down over the mill (a map of the layout).
    View {
        name: "mill_top",
        eye: [20.0, -50.0, 260.0],
        target: [20.0, -48.0, 0.0],
        fov: 60.0,
    },
    // From over the river below the weir: the race coming along the valley floor, fording
    // the road, the wheel and the mill, and the tailrace back to the river.
    View {
        name: "mill_race",
        eye: [45.0, -110.0, 22.0],
        target: [-8.0, -10.0, 0.0],
        fov: 55.0,
    },
    // The wheel in its pit with the mill behind it, from the valley's side north-west of it.
    View {
        name: "mill_wheel",
        eye: [-21.0, 15.0, 1.5],
        target: [-13.0, -1.0, 0.5],
        fov: 60.0,
    },
    // The weir and the river held up behind it, from the bank below.
    View {
        name: "mill_weir",
        eye: [62.0, -105.0, 7.0],
        target: [100.0, -160.0, -2.0],
        fov: 55.0,
    },
    // The Bell River's valley over the mill, from high on its west side.
    View {
        name: "mill_valley",
        eye: [-420.0, -520.0, 150.0],
        target: [40.0, 0.0, 0.0],
        fov: 55.0,
    },
    // The Bell River's valley south from 1.8 km over Halfbell (these two from the mill).
    View {
        name: "river_above",
        eye: [-3_100.0, 11_000.0, 1_800.0],
        target: [-1_900.0, 4_500.0, 0.0],
        fov: 55.0,
    },
    // Its plain and meanders from a low hill beside it.
    View {
        name: "river_low",
        eye: [-900.0, 6_700.0, 40.0],
        target: [-1_500.0, 7_400.0, 0.0],
        fov: 60.0,
    },
    // Halfbell from the road coming down to it, the Bell River on the right.
    View {
        name: "road_waystation",
        eye: [6_850.0, -50.0, 25.0],
        target: [7_250.0, 20.0, 0.0],
        fov: 60.0,
    },
    // The Bell Road from Halfbell (7.2 km) to the mill (18.7 km), at eye height.
    View {
        name: "road_halfbell",
        eye: [7_600.0, 0.0, 1.7],
        target: [7_750.0, 0.0, 1.0],
        fov: 60.0,
    },
    View {
        name: "road_ridge",
        eye: [9_700.0, 1.0, 1.7],
        target: [9_850.0, 0.0, 1.0],
        fov: 60.0,
    },
    View {
        name: "road_coldford",
        eye: [13_250.0, 1.0, 1.7],
        target: [13_400.0, 0.0, 1.0],
        fov: 60.0,
    },
    View {
        name: "road_foothills",
        eye: [16_000.0, 1.0, 1.7],
        target: [16_150.0, 0.0, 1.0],
        fov: 60.0,
    },
    View {
        name: "road_down",
        eye: [18_250.0, 1.0, 1.7],
        target: [18_400.0, 0.0, 1.0],
        fov: 60.0,
    },
    // On past the mill to Wolfsgate (26.9 km) and the Gilded Ascent.
    View {
        name: "road_ford",
        eye: [18_650.0, -60.0, 60.0],
        target: [18_830.0, 0.0, 0.0],
        fov: 60.0,
    },
    View {
        name: "road_wolfsgate",
        eye: [26_400.0, 1.0, 1.7],
        target: [26_600.0, 0.0, 1.0],
        fov: 60.0,
    },
    View {
        name: "road_beyond",
        eye: [31_000.0, 1.0, 1.7],
        target: [31_200.0, 0.0, 1.0],
        fov: 60.0,
    },
    View {
        name: "road_ascent",
        eye: [37_000.0, 1.0, 1.7],
        target: [37_200.0, 0.0, 1.0],
        fov: 60.0,
    },
    // Any road (`ROAD=<id>`, from `ROAD_S` m along it, half its length if unset): at
    // horseback height looking on along it, and from 90 m up behind.
    View {
        name: "any_eye",
        eye: [0.0, 1.0, 2.5],
        target: [220.0, 0.0, 1.5],
        fov: 65.0,
    },
    View {
        name: "any_high",
        eye: [-260.0, -70.0, 90.0],
        target: [260.0, 0.0, 0.0],
        fov: 60.0,
    },
    View {
        name: "road_above",
        eye: [11_900.0, -40.0, 45.0],
        target: [12_300.0, 0.0, 0.0],
        fov: 55.0,
    },
];

fn world_y(c: &Continent, h: f64, x: f64, z: f64) -> f64 {
    h - c.spec.home_height_m - (x * x + z * z) / (2.0 * RADIUS)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = std::path::PathBuf::from(args.first().map_or("screenshots/mill", String::as_str));
    let size = args
        .get(1)
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or((2560u32, 1440u32));
    let only: Vec<&str> = args.iter().skip(2).map(String::as_str).collect();
    std::fs::create_dir_all(&out).expect("output folder");
    let c = Arc::new(Continent::load(Path::new("assets/world/continent")).expect("continent"));
    for view in VIEWS {
        if !only.is_empty() && !only.contains(&view.name) {
            continue;
        }
        shoot(&c, view, size, &out);
    }
}

fn shoot(c: &Arc<Continent>, view: &View, size: (u32, u32), out: &Path) {
    let started = std::time::Instant::now();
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
        .add_plugins(TerrainPlugin);
    // `FOLIAGE=1`: the woods, grass and plants on the continent's ground (its regions as the
    // world's biomes), as the game grows them.
    let foliage = std::env::var_os("FOLIAGE").is_some();
    if foliage {
        app.add_plugins(engine_foliage::FoliagePlugin);
        app.world
            .insert_resource(engine_world::BiomeMap::new(Arc::new(
                engine_continent::Biomes(c.clone()),
            )));
    }

    // The showcase's Earth: the home pad turned so the continent's north is +Z.
    let pad = FlatPad {
        heading_deg: 180.0,
        ..FlatPad::default()
    };
    let (c1, c2, c3, c4, c5) = (c.clone(), c.clone(), c.clone(), c.clone(), c.clone());
    let planet = PlanetTerrain::earthlike(7)
        .with_radius(RADIUS)
        .with_pad(pad)
        .with_overlay(c.reach_m(), 25_000.0, move |x, z| c1.world_y(x, z, RADIUS))
        .with_overlay_paint(move |x, z| {
            c2.paint(x, z)
                .map(|p| OverlayPaint::layer(p.layer, p.weight).tinted(p.tint, p.tint_amount))
        })
        .with_overlay_landmarks(move |x, z| {
            c4.formations(x, z)
                .map(|(weights, density)| OverlayLandmarks { weights, density })
        })
        .with_overlay_water(move |x, z| {
            if std::env::var_os("NO_WATER").is_some() {
                return None;
            }
            let w = c3.water(x, z)?;
            Some(OverlayWater {
                level: world_y(&c3, w.level_m, x, z),
                reach: w.reach,
                flow: w.flow,
            })
        })
        .with_overlay_tracks(move |x, z| {
            let (across, half) = c5.track(x, z, 3.0)?;
            Some(OverlayTrack {
                across_m: across as f32,
                half_width_m: half as f32,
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
    let (az, el) = (225f64.to_radians(), 30f64.to_radians());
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
    app.update_n(2);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("{}: rendering disabled ({})", view.name, d.0);
        return;
    }

    // The mill's frame: meters east and north of it, heights over the continent's ground.
    // `MILL_AT=x,z` frames the views on another spot (the mill's place before it moved).
    let mill = std::env::var("MILL_AT")
        .ok()
        .and_then(|s| {
            let (x, z) = s.split_once(',')?;
            Some(DVec2::new(x.parse().ok()?, z.parse().ok()?))
        })
        .unwrap_or_else(|| c.place("burnt_mill").expect("the mill").at);
    let any = view.name.starts_with("any_");
    let road_id = if any {
        std::env::var("ROAD").unwrap_or_else(|_| "bell_road".into())
    } else {
        "bell_road".into()
    };
    // `CAMERA_CONTINENT=<dir>`: frame the road as another continent lays it (a before shot of
    // a road that is new, from where it will run).
    let framing = std::env::var("CAMERA_CONTINENT")
        .ok()
        .map(|d| Continent::load(Path::new(&d)).expect("the framing continent"));
    let road = framing
        .as_ref()
        .unwrap_or(c)
        .road_by_id(&road_id)
        .expect("the road");
    let from = if any {
        std::env::var("ROAD_S")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(road.length_m * 0.5)
    } else {
        0.0
    };
    let on_road = any || view.name.starts_with("road_");
    let at = |[a, b, up]: [f64; 3]| {
        let a = a + from;
        let p = if on_road {
            // Along the road from its start, then to the right of the way it runs.
            let mut s = 0.0;
            let mut out = *road.points.last().unwrap();
            for w in road.points.windows(2) {
                let len = w[0].distance(w[1]);
                if s + len >= a {
                    let way = (w[1] - w[0]) / len.max(1e-9);
                    out = w[0] + way * (a - s) + DVec2::new(way.y, -way.x) * b;
                    break;
                }
                s += len;
            }
            out
        } else {
            mill + DVec2::new(-a, b)
        };
        let h = c.height(p.x, p.y);
        DVec3::new(p.x, world_y(c, h, p.x, p.y) + up, p.y)
    };
    let (eye, target) = (at(view.eye), at(view.target));
    if std::env::var_os("FORMATIONS").is_some() {
        // The rock formations the camera may see (within 2 km of the eye).
        let mut q = app.world.query::<(&Transform, &PlanetTerrain)>();
        for (tf, planet) in q.iter(&app.world) {
            let local = tf.rotation.as_dquat().inverse() * (eye - tf.translation);
            let near = engine_terrain::landmarks_near(planet, local, 2_000.0);
            let mut kinds = std::collections::BTreeMap::<String, usize>::new();
            for l in &near {
                *kinds.entry(format!("{:?}", l.kind)).or_default() += 1;
            }
            for l in near.iter().take(3) {
                let world = tf.translation + tf.rotation.as_dquat() * l.position;
                println!(
                    "  {:?} {:.0} m tall at {:.0?} ({:.0} m from the eye)",
                    l.kind,
                    l.height_m,
                    world,
                    world.distance(eye)
                );
            }
            println!("formations within 2 km: {kinds:?}");
        }
    }
    props(&mut app, c);

    let mut focus = app
        .world
        .query_filtered::<&mut Transform, With<SimulationFocus>>();
    if let Ok(mut f) = focus.single_mut(&mut app.world) {
        f.translation = eye;
    }
    app.world.spawn((
        Camera {
            exposure: Exposure::Auto {
                min_ev100: -3.0,
                max_ev100: 18.0,
                speed: 2.0,
                compensation: 0.0,
            },
            ..Camera::perspective(view.fov)
        },
        Transform::from_translation(eye).looking_at(target, Vec3::Y),
    ));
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
    for _ in 0..300 {
        let d = app
            .world
            .resource::<engine_core::diagnostics::Diagnostics>();
        let built = d.get("terrain.patches_built").unwrap_or(0.0);
        let pending = d.get("terrain.patches_building").unwrap_or(0.0)
            + d.get("terrain.paint_map_baking").unwrap_or(0.0)
            + d.get("terrain.patches_missing").unwrap_or(0.0)
            + d.get("terrain.rock_builds").unwrap_or(0.0);
        if built == 0.0 && pending == 0.0 {
            break;
        }
        if d.get("terrain.patches_building").unwrap_or(0.0) > 0.0 {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        app.update();
    }
    // Formations stream in a few at a time (where there are none, nothing is placed).
    for i in 0..3_000 {
        let cells = app
            .world
            .resource::<engine_terrain::landmarks::LandmarkCells>();
        if cells.is_settled() && (cells.placed > 0 || i > 200) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        app.update();
    }
    if std::env::var_os("FORMATIONS").is_some() {
        let cells = app
            .world
            .resource::<engine_terrain::landmarks::LandmarkCells>();
        println!(
            "formation cells drawn {}, far groups shown {}, placed {}",
            cells.drawn(),
            cells.far_shown(),
            cells.placed
        );
    }
    if foliage {
        // Every plant near the eye grown and every far wood built.
        let t0 = std::time::Instant::now();
        app.update_n(4);
        while !app
            .world
            .resource::<engine_foliage::FoliageLoading>()
            .is_ready()
            && t0.elapsed().as_secs() < 1_200
        {
            std::thread::sleep(std::time::Duration::from_millis(50));
            app.update();
        }
        app.update_n(10);
    }
    // Let the exposure settle.
    app.update_n(30);
    let path = if any {
        out.join(format!("{road_id}_{}.png", view.name))
    } else {
        out.join(format!("{}.png", view.name))
    };
    match capture_now(&mut app.world, &path) {
        Ok(_) => println!(
            "{:<12} {:>6.1}s -> {}",
            view.name,
            started.elapsed().as_secs_f32(),
            path.display()
        ),
        Err(e) => eprintln!("{}: {e}", view.name),
    }
}

/// Stand-ins for the game's own: the waterwheel in its pit with the pit's stone walls, the
/// weir across the river, and the mill's burnt stone shell beside the wheel.
fn props(app: &mut App, c: &Continent) {
    let Some(race) = c.races.iter().find(|r| r.id == "burnt_mill_race") else {
        return;
    };
    let stone = StandardMaterial {
        base_color: [0.62, 0.59, 0.54, 1.0],
        perceptual_roughness: 0.9,
        ..StandardMaterial::preset(MaterialPreset::Cobblestone).with_triplanar()
    };
    let sooty = StandardMaterial {
        base_color: [0.36, 0.34, 0.32, 1.0],
        perceptual_roughness: 0.95,
        ..StandardMaterial::preset(MaterialPreset::Cobblestone).with_triplanar()
    };
    let timber = StandardMaterial {
        base_color: [0.40, 0.31, 0.22, 1.0],
        ..StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar()
    };
    let charred = StandardMaterial {
        base_color: [0.07, 0.06, 0.055, 1.0],
        perceptual_roughness: 0.9,
        ..StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar()
    };
    let y = |h: f64, p: DVec2| world_y(c, h, p.x, p.y);
    let mut put = |p: DVec3, rot: Quat, shape: Shape, m: StandardMaterial| {
        app.world.spawn((
            Transform::from_translation(p).with_rotation(rot),
            MeshRenderer::new(shape, m),
        ));
    };
    let frame = |way: DVec2| {
        let f = DVec3::new(way.x, 0.0, way.y);
        let r = DVec3::Y.cross(f);
        (
            f,
            r,
            Quat::from_mat3(&Mat3::from_cols(r.as_vec3(), Vec3::Y, f.as_vec3())),
        )
    };
    let cuboid = |x: f64, y: f64, z: f64| Shape::Cuboid {
        size: [x as f32, y as f32, z as f32],
    };

    // The pit's walls, from under its floor to over the banks.
    let (f, r, rot) = frame(race.wheel_dir);
    let w = race.wheel;
    let base = DVec3::new(w.x, 0.0, w.y);
    let (floor, top) = (y(race.pit_floor_m, w), y(race.pit_top_m, w) + 0.3);
    for side in [-1.0, 1.0] {
        put(
            base + r * side * (race.half_width_m + 0.3) + DVec3::Y * ((floor - 0.5 + top) * 0.5),
            rot,
            cuboid(0.6, top - floor + 0.5, race.pit_m + 1.5),
            stone,
        );
    }
    // The wheel: 4 m across, a meter wide, sixteen paddles, its foot just off the pit's floor.
    let radius = 1.9;
    let hub = base + DVec3::Y * (floor + 0.3 + radius);
    let axis = rot * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    for side in [-0.48, 0.48] {
        put(
            hub + r * side,
            axis,
            Shape::Torus {
                radius: radius as f32,
                tube: 0.07,
                segments: 48,
            },
            timber,
        );
    }
    put(
        hub,
        axis,
        Shape::Cylinder {
            radius: 0.16,
            height: (race.half_width_m * 2.0 + 1.2) as f32,
            segments: 16,
        },
        timber,
    );
    for i in 0..16 {
        let a = i as f32 / 16.0 * std::f32::consts::TAU + 0.1;
        let spin = rot * Quat::from_rotation_x(a);
        put(
            hub + (spin * Vec3::new(0.0, 0.0, radius as f32 - 0.25)).as_dvec3(),
            spin,
            cuboid(1.0, 0.06, 0.5),
            timber,
        );
        if i % 2 == 0 {
            for side in [-0.45, 0.45] {
                put(
                    hub + r * side + (spin * Vec3::new(0.0, 0.0, radius as f32 * 0.5)).as_dvec3(),
                    spin,
                    cuboid(0.08, 0.08, radius),
                    timber,
                );
            }
        }
    }

    // The mill's shell on the wheel's east side, between the race and the road: 12 by 8 m of
    // stone walls with burnt gable tops, a fallen roof beam or two.
    let west = if r.x > 0.0 { r } else { -r };
    let (hx, hz, wall_h) = (4.0, 6.0, 6.5);
    let center = base - west * (race.half_width_m + 0.6 + hx) - f * 3.0;
    // Footed on the lowest ground under it, its walls standing as high over the highest.
    let (mut ground, mut top) = (f64::MAX, f64::MIN);
    for (a, b) in [
        (-1.0, -1.0),
        (-1.0, 1.0),
        (1.0, -1.0),
        (1.0, 1.0),
        (0.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (1.0, 0.0),
        (-1.0, 0.0),
    ] {
        let q = center + west * (a * hx) + f * (b * hz);
        let p = DVec2::new(q.x, q.z);
        let g = y(c.height(p.x, p.y), p);
        ground = ground.min(g);
        top = top.max(g);
    }
    let lift = (top - ground).min(1.5);
    let wall = |put: &mut dyn FnMut(DVec3, Quat, Shape, StandardMaterial),
                off: DVec3,
                len: f64,
                along_f: bool,
                h: f64,
                m: StandardMaterial| {
        let h = h + lift;
        let size = if along_f {
            cuboid(0.6, h, len)
        } else {
            cuboid(len, h, 0.6)
        };
        put(
            center + off + DVec3::Y * (ground - 0.6 + h * 0.5),
            Quat::from_mat3(&Mat3::from_cols(west.as_vec3(), Vec3::Y, f.as_vec3())),
            size,
            m,
        );
    };
    wall(&mut put, -west * hx, hz * 2.0, true, wall_h, stone);
    wall(&mut put, west * hx, hz * 2.0, true, wall_h - 1.5, sooty);
    wall(&mut put, f * hz, hx * 2.0 + 0.6, false, wall_h + 1.0, sooty);
    wall(
        &mut put,
        -f * hz,
        hx * 2.0 + 0.6,
        false,
        wall_h - 2.0,
        stone,
    );
    for (k, tilt) in [(-2.0, 0.35f32), (1.5, -0.2)] {
        put(
            center + f * k + DVec3::Y * (ground + lift + 1.6),
            Quat::from_mat3(&Mat3::from_cols(west.as_vec3(), Vec3::Y, f.as_vec3()))
                * Quat::from_rotation_z(tilt),
            cuboid(0.3, 0.3, hx * 2.2),
            charred,
        );
    }

    // The weir: a stone sill across the river, its crest just under the held-up water.
    if let Some((at, way, crest)) = race.weir {
        let (_, r, rot) = frame(way);
        let span = 30.0;
        let p = DVec3::new(at.x, y(crest, at) - 0.9, at.y);
        put(p, rot, cuboid(span, 1.8, 1.6), stone);
        let _ = r;
    }
}
