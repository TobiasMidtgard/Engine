//! Renders the water test area from several viewpoints into PNGs, without a window.
//!
//! ```text
//! cargo run -p engine_water --example water_gallery --release -- [out_dir] [seconds] [views]
//! ```
//!
//! `seconds` of simulation run before the first picture (default 12); `views` is a
//! comma-separated subset of: overview, falls, shore, under, pond, wake, aerial, swirl, ditch,
//! swash, beach, paddler, waterline, surfacing, cascade, crevice, ford, brook, pools, pools_near,
//! pools_dark, jetty, grazing, low_pass, cove, cove_surf, cove_rocks. `GALLERY_SIZE=2560x1440`
//! sets the pictures' size; `GALLERY_FRAMES=n` draws n frames at each view before its picture
//! (the surf only runs while frames are drawn); `GALLERY_SERIES=n,step` takes n more pictures of
//! each view, `step` frames apart; `GALLERY_WATER_QUALITY=ultra` sets how fine the shallows run;
//! `GALLERY_SUMP=sump|swamp|harbour|bare|w,s,o,l` turns every body into a town sump's water
//! (`WaterScum`; four covers in hundredths for the last).
//! `GALLERY_BEND=ball|clash` starts the water caster's scene at a view (`bend`, `clash`) and
//! `GALLERY_FILM=n` then saves the next n frames (30 a second), for a film
//! (`GALLERY_BEND_LEAD=s`: the scene waits that long first, as a tour stop's does, the sea
//! calming meanwhile). `GALLERY_EYE=x,y,z,
//! x,y,z` takes the views asked for from that eye, looking at that point; `GALLERY_FILM_SKIP=n`
//! runs n frames before a film starts.
//!
//! The dispersive ripples run on the CPU while the simulation runs without drawing, and the
//! GPU picks them up for the pictures (`ENGINE_WATER_CPU_RIPPLES=1` draws the ripple grid's
//! own waves instead, to compare). A crate stands in the stream above the ford, so the water
//! parts round it (the gallery has no physics engine: a stand-in answers the stream's
//! questions about what stands in it).

use std::sync::Arc;

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};
use engine_water::WaterPlugin;
use engine_water::demo::{self, LAKE_LEVEL};
use engine_water::state::SharedWater;
use engine_world::physics::{
    ColliderShape, Hit, PhysicsQueries, PhysicsQuery, QueryFilter, RigidBody,
};
use engine_world::{Ground, GroundQuery, GroundSample, SurfaceId, WorldPlugin};

/// The crate in the stream: its middle on the ground (world), half its size.
struct Crate {
    entity: Entity,
    base: DVec3,
    half: Vec3,
}

/// Answers the stream's physics questions about the crate (and nothing else).
struct CrateQueries(Vec<Crate>);

impl CrateQueries {
    fn bounds(c: &Crate) -> (DVec3, DVec3) {
        let lo = c.base - DVec3::new(c.half.x as f64, 0.0, c.half.z as f64);
        let hi = c.base + DVec3::new(c.half.x as f64, 2.0 * c.half.y as f64, c.half.z as f64);
        (lo, hi)
    }
}

impl PhysicsQuery for CrateQueries {
    fn raycast(&self, origin: DVec3, dir: Vec3, max: f32, filter: &QueryFilter) -> Option<Hit> {
        self.0
            .iter()
            .filter(|c| !filter.exclude.contains(&c.entity))
            .filter_map(|c| {
                let (lo, hi) = Self::bounds(c);
                if origin.x < lo.x || origin.x > hi.x || origin.z < lo.z || origin.z > hi.z {
                    return None;
                }
                // Straight up or down only (all the stream asks).
                let inside = origin.y >= lo.y && origin.y <= hi.y;
                let d = if inside {
                    0.0
                } else if dir.y < 0.0 && origin.y > hi.y {
                    origin.y - hi.y
                } else if dir.y > 0.0 && origin.y < lo.y {
                    lo.y - origin.y
                } else {
                    return None;
                };
                (d as f32 <= max).then(|| Hit {
                    entity: c.entity,
                    point: origin + dir.as_dvec3() * d,
                    normal: -dir,
                    distance: d as f32,
                    surface: SurfaceId::default(),
                })
            })
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
    }
    fn shapecast(
        &self,
        _: &ColliderShape,
        _: DVec3,
        _: Quat,
        _: Vec3,
        _: f32,
        _: &QueryFilter,
    ) -> Option<Hit> {
        None
    }
    fn overlap(
        &self,
        shape: &ColliderShape,
        position: DVec3,
        _: Quat,
        _: &QueryFilter,
        out: &mut Vec<Entity>,
    ) {
        // The patch's turned box, taken as the sphere round it.
        let reach = match shape {
            ColliderShape::Cuboid { half_extents } => half_extents.length() as f64,
            _ => 0.0,
        };
        for c in &self.0 {
            let (lo, hi) = Self::bounds(c);
            let near = position.clamp(lo, hi);
            if near.distance(position) <= reach {
                out.push(c.entity);
            }
        }
    }
    fn closest_point(&self, _: DVec3, _: f32, _: &QueryFilter) -> Option<Hit> {
        None
    }
}

/// The test area's hill as the world's ground, as a world's terrain carries it in the
/// showcase (`demo::area_height`): what wets, shelters and beds on it sees the real shape.
struct AreaGround;

impl GroundQuery for AreaGround {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        let h = |x: f64, z: f64| demo::area_height(x as f32, z as f32);
        let (x, z) = (p.x, p.z);
        let normal = Vec3::new(
            h(x - 0.25, z) - h(x + 0.25, z),
            0.5,
            h(x, z - 0.25) - h(x, z + 0.25),
        )
        .normalize();
        Some(GroundSample {
            height: h(x, z) as f64,
            normal,
            surface: SurfaceId(3),
        })
    }

    fn height(&self, p: DVec3) -> Option<f64> {
        Some(demo::area_height(p.x as f32, p.z as f32) as f64)
    }
}

/// (key, eye, target), local to the test area's center.
const VIEWS: &[(&str, [f64; 3], [f64; 3])] = &[
    ("overview", [62.0, 18.0, 66.0], [0.0, 4.0, 0.0]),
    ("falls", [34.5, 3.6, 33.0], [27.0, 4.2, 27.4]),
    // Close by the falls' foot, where the curtain lands in the stream (playtest 2026-11-01
    // item 34).
    ("plunge", [31.5, 3.8, 30.8], [27.0, 3.6, 27.4]),
    ("shore", [-1.5, 7.3, 30.5], [-2.0, 5.0, 0.0]),
    // Down at the waterline of the near beach, where the waves run up the sand.
    ("swash", [-1.0, 7.0, 31.0], [-3.0, 5.2, 21.0]),
    // Along the beach toward the motorboat's laps: its wake running up the sand.
    ("beach", [-1.0, 6.9, 28.0], [-14.0, 5.3, 18.0]),
    // Close by the paddler wading along the beach, its legs parting the swash.
    ("paddler", [-1.5, 6.6, 25.5], [-6.0, 5.2, 20.5]),
    ("under", [-2.0, 3.6, 7.0], [5.0, 4.6, 17.5]),
    // The camera half in the tarn by the moored rowboat: the screen split at the waterline,
    // its meniscus, the hull above and below.
    ("waterline", [-2.35, 5.5, 14.84], [1.0, 5.6, 13.9]),
    // Just up out of it (from under the water a moment before): the sheet draining off the
    // lens and the drops it leaves.
    ("surfacing", [-3.0, 5.95, 9.0], [-20.0, 7.0, -14.0]),
    ("pond", [56.0, 2.0, 38.0], [46.7, 0.3, 46.7]),
    ("wake", [-3.0, 11.0, 26.0], [-5.0, 5.5, -3.0]),
    ("aerial", [0.0, 95.0, 70.0], [10.0, 0.0, 8.0]),
    // Placed over the motorboat when it is found.
    ("swirl", [-5.0, 24.0, 19.0], [-5.0, 5.5, -4.0]),
    // Low behind the motorboat, down its wake (placed when it is found).
    ("kelvin", [-3.0, 9.0, 26.0], [-5.0, 5.5, -3.0]),
    ("ditch", [52.0, 30.0, 52.0], [51.0, 0.0, 50.0]),
    // Across the cove at the foot of the crag, and up close under its crevice.
    ("cascade", [-8.2, 9.0, -15.3], [-25.2, 13.0, -25.2]),
    ("crevice", [-14.9, 8.0, -18.5], [-23.0, 10.5, -23.0]),
    // The wader fording the stream above the falls.
    ("ford", [19.5, 9.0, 27.0], [24.5, 5.3, 24.0]),
    // Close over the stream: its stony bed through the water.
    ("brook", [22.0, 7.4, 28.5], [25.0, 5.0, 24.5]),
    // The row of pools on the rim, one per water color, and its clearest and darkest ends.
    ("pools", [36.8, 20.0, -40.9], [21.0, 5.5, -24.0]),
    ("pools_near", [-5.6, 10.0, -39.6], [18.0, 5.0, -31.2]),
    ("pools_dark", [40.0, 10.0, 1.4], [29.1, 5.0, -21.2]),
    // The tarn as a mirror: from the end of the jetty across to the crag, low over the water
    // from the far shore, and the crag's foot from the cove.
    ("jetty", [4.6, 7.4, 18.0], [-14.0, 8.0, -20.0]),
    ("grazing", [-27.0, 6.4, 12.0], [18.0, 7.0, -6.0]),
    // Low over the tarn as a craft flies it, the ripple grid round the camera: its edge must
    // not show as a block of detailed water (playtest 2026-10-29 item 7).
    ("low_pass", [-10.0, 22.0, 34.0], [-4.0, 5.5, -6.0]),
    // The sea cove: over the surf from seaward, along the beach at head height, and close on
    // the boulders the bores break round.
    ("cove", [-79.0, 11.3, -9.0], [-56.0, 3.8, 5.0]),
    ("cove_surf", [-54.5, 5.8, -13.0], [-58.5, 3.9, 8.0]),
    ("cove_rocks", [-67.5, 6.2, 0.0], [-56.5, 3.8, 2.5]),
    ("cove_air", [-70.0, 46.0, 4.1], [-66.0, 3.8, 4.0]),
    // The water caster's scenes (`GALLERY_BEND`): over the caster's shoulder along the beach,
    // and from up the beach at one end, the two balls held out over the shallows.
    ("bend", [-46.2, 5.9, -3.3], [-51.5, 4.9, 2.0]),
    ("clash", [-42.0, 9.0, -6.0], [-55.5, 4.0, 8.5]),
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "screenshots/water".into());
    let seconds: f32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(12.0);
    let only: Option<Vec<String>> = args
        .get(3)
        .map(|s| s.split(',').map(str::to_string).collect());
    std::fs::create_dir_all(&out).expect("output directory");

    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    // `GALLERY_SIZE=2560x1440`: the pictures' size (1280x720 without it).
    let size: [u32; 2] = std::env::var("GALLERY_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some([w.parse().ok()?, h.parse().ok()?])
        })
        .unwrap_or([1280, 720]);
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = size[0];
        w.height = size[1];
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 30.0,
        });
    app.add_plugins((RenderPlugin, WorldPlugin, WaterPlugin));
    // `GALLERY_FLOOD=swell,mud`: the streams swollen and browned by rain (`freshet`).
    if let Some(flood) = engine_water::freshet::Freshet::from_env() {
        app.world.insert_resource(flood);
    }
    // `GALLERY_RAIN=mm_h`: rain falling (rings on the water, riding the streams' current).
    if let Some(rain) = std::env::var("GALLERY_RAIN")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
    {
        app.world
            .resource_mut::<engine_world::WeatherState>()
            .precipitation_mm_h = rain;
    }
    app.world.insert_resource(Ground(Arc::new(AreaGround)));
    app.world
        .resource_mut::<engine_water::WaterSettings>()
        .cpu_surface = true;
    // `GALLERY_WATER_QUALITY=low|medium|high|ultra`: how fine the shallows are simulated
    // (`WaterSettings::sim_quality`; unset: as the game's quality preset has it).
    if let Some(q) = std::env::var("GALLERY_WATER_QUALITY")
        .ok()
        .and_then(|v| engine_world::QualityPreset::parse(&v))
    {
        app.world
            .resource_mut::<engine_water::WaterSettings>()
            .sim_quality = Some(q);
    }

    let w = &mut app.world;
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [2000.0, 2000.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x55743a).with_roughness(0.95),
        ),
    ));
    // Late-afternoon sun, low over the far side of the lake from the main viewpoint.
    let to_sun = Vec3::new(-0.55, 0.36, -0.75).normalize();
    let sun = w
        .spawn((
            DirectionalLight {
                illuminance: 95_000.0,
                ..Default::default()
            },
            Transform::default().looking_at(-to_sun.as_dvec3(), Vec3::Y),
        ))
        .id();
    // Over the tarn while the simulation runs, so the ripple grid (which follows the camera)
    // covers all of it; at the one view asked for, so the water there is the live part (a
    // stream's wakes, say).
    let single = only
        .as_ref()
        .filter(|o| o.len() == 1)
        .and_then(|o| VIEWS.iter().find(|(k, ..)| *k == o[0].as_str()))
        .filter(|(k, ..)| !matches!(*k, "swirl" | "kelvin"));
    let sim_from = single.map_or(Transform::from_xyz(-3.0, 30.0, 0.0), |(_, eye, target)| {
        Transform::from_translation(DVec3::from_array(*eye))
            .looking_at(DVec3::from_array(*target), Vec3::Y)
    });
    let camera = w.spawn((Camera::default(), sim_from)).id();
    app.add_systems(Startup, |mut commands: Commands| {
        demo::spawn_demo(&mut commands, DVec3::ZERO);
    });

    // The crate, once the valley's ground is in: a meter-wide box standing in the stream a few
    // meters above the ford (`GALLERY_NO_CRATE=1` leaves it out, to compare).
    app.update_n(3);
    // `GALLERY_SUMP=sump|swamp|harbour`: every body a town sump's water, with what floats on
    // it (`WaterScum`): weed mats, scum, oil, leaves.
    if let Ok(kind) = std::env::var("GALLERY_SUMP") {
        let scum = match kind.as_str() {
            "swamp" => engine_water::WaterScum::swamp(),
            "harbour" => engine_water::WaterScum::harbour(),
            // (The sump's water with nothing on it, to compare.)
            "bare" => engine_water::WaterScum::CLEAN,
            // Four covers in hundredths: "weed,scum,oil,litter" (Vantress: "18,22,40,35").
            list if list.contains(',') => {
                let v: Vec<f32> = list
                    .split(',')
                    .filter_map(|s| s.trim().parse::<f32>().ok())
                    .map(|v| (v / 100.0).clamp(0.0, 1.0))
                    .collect();
                engine_water::WaterScum {
                    duckweed: v.first().copied().unwrap_or(0.0),
                    scum: v.get(1).copied().unwrap_or(0.0),
                    oil: v.get(2).copied().unwrap_or(0.0),
                    litter: v.get(3).copied().unwrap_or(0.0),
                }
            }
            _ => engine_water::WaterScum::sump(),
        };
        let mut bodies = app.world.query::<&mut engine_water::WaterBody>();
        for mut body in bodies.iter_mut(&mut app.world) {
            body.optics = engine_water::WaterOptics::sump();
            body.scum = scum;
        }
    }
    if std::env::var_os("GALLERY_NO_CRATE").is_none() {
        let at = demo::outlet_point(31.0);
        // On the stream's bed.
        let water = app.world.resource::<SharedWater>().clone();
        let base_y = water
            .0
            .read()
            .bed_height(at + DVec3::Y * 20.0)
            .unwrap_or(at.y);
        eprintln!("crate at {at:?}, bed {base_y:.2}");
        let half = Vec3::new(0.5, 0.45, 0.5);
        let base = DVec3::new(at.x, base_y, at.z);
        let entity = app
            .world
            .spawn((
                Name::new("Crate in the stream"),
                Transform::from_translation(base + DVec3::Y * half.y as f64),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: (half * 2.0).to_array(),
                    },
                    StandardMaterial::hex(0x8a6a44).with_roughness(0.8),
                ),
                // Moved by gameplay, not the valley's scenery: the stream goes round it.
                RigidBody::dynamic(),
            ))
            .id();
        app.world
            .insert_resource(PhysicsQueries(Arc::new(CrateQueries(vec![Crate {
                entity,
                base,
                half,
            }]))));
    }

    // Let the simulation run without drawing (much faster on a software GPU).
    let render = app
        .world
        .resource_mut::<Schedules>()
        .remove(Render)
        .expect("render schedule");
    app.world
        .resource_mut::<Schedules>()
        .insert(Schedule::new(Render));
    let frames = (seconds * 30.0) as usize;
    let started = std::time::Instant::now();
    app.update_n(frames.max(2) - 1);
    let boat_at = |app: &mut App| {
        let mut q = app.world.query::<(&Name, &GlobalTransform)>();
        q.iter(&app.world)
            .find(|(n, _)| n.as_str() == "Motorboat")
            .map(|(_, g)| g.translation())
    };
    let before = boat_at(&mut app);
    app.update_n(1);
    if let (Some(a), Some(b)) = (before, boat_at(&mut app)) {
        eprintln!("motorboat at {:.1} m/s", (b - a).length() * 30.0);
    }
    eprintln!(
        "simulated {seconds} s in {:.1} s",
        started.elapsed().as_secs_f32()
    );
    {
        let water = app.world.resource::<SharedWater>().clone();
        let state = water.0.read();
        let link = &state.ripples.surface;
        let peak = link
            .heights()
            .map_or(0.0, |h| h.h.iter().fold(0.0f32, |m, v| m.max(v.abs())));
        eprintln!(
            "surface: {:?}, highest ripple {peak:.4} m (grid's own {:.4} m)",
            link.runner(),
            state.ripples.h.iter().fold(0.0f32, |m, v| m.max(v.abs()))
        );
        // The surfaces side by side, seen from above (the grid's own, the dispersive fine
        // level over it, and its coarse level four times larger when it runs): what the water
        // itself feels, without the light. Red up, blue down, full colour at 5 cm; last, the
        // fine level's steepness.
        if let Some(h) = link.heights() {
            let n = state.ripples.n;
            let scale = 0.05;
            let coarse = link.coarse();
            // (And the fine level's slope, full colour at 0.2: what the light sees.)
            let slope: Vec<f32> = (0..n * n)
                .map(|k| {
                    let (i, j) = (k % n, k / n);
                    let at = |ii: usize, jj: usize| h.h[jj.min(n - 1) * n + ii.min(n - 1)];
                    let gx = at(i + 1, j) - at(i.saturating_sub(1), j);
                    let gz = at(i, j + 1) - at(i, j.saturating_sub(1));
                    (gx * gx + gz * gz).sqrt() / (2.0 * state.ripples.cell) * scale / 0.2
                })
                .collect();
            let mut panels = vec![&state.ripples.h, &h.h];
            if let Some(c) = &coarse {
                panels.push(&c.h);
            }
            panels.push(&slope);
            let mut img = image::RgbImage::new(((n + 8) * panels.len() - 8) as u32, n as u32);
            for (side, buf) in panels.into_iter().enumerate() {
                for j in 0..n {
                    for i in 0..n {
                        let v = (buf[j * n + i] / scale).clamp(-1.0, 1.0);
                        let c = if v > 0.0 {
                            [255, (255.0 * (1.0 - v)) as u8, (255.0 * (1.0 - v)) as u8]
                        } else {
                            [(255.0 * (1.0 + v)) as u8, (255.0 * (1.0 + v)) as u8, 255]
                        };
                        img.put_pixel((side * (n + 8) + i) as u32, j as u32, image::Rgb(c));
                    }
                }
            }
            let path = format!("{out}/heights.png");
            img.save(&path).expect("heights image");
            eprintln!("{path}");
        }
    }
    // The wind's reach over the tarn (black: sheltered, white: open), north up.
    {
        let mask = app.world.resource::<engine_water::shelter::ShelterMask>();
        if mask.exposure.len() == engine_water::shelter::MASK_N.pow(2) {
            let n = engine_water::shelter::MASK_N as u32;
            let img = image::GrayImage::from_fn(n, n, |i, j| {
                image::Luma([(mask.exposure[(j * n + i) as usize] * 255.0) as u8])
            });
            let path = format!("{out}/shelter.png");
            img.save(&path).expect("shelter image");
            eprintln!("{path} (wind toward {:?})", mask.wind_dir);
        }
    }
    app.world.resource_mut::<Schedules>().insert(render);

    for (key, eye, target) in VIEWS {
        if only.as_ref().is_some_and(|o| !o.iter().any(|k| k == key)) {
            continue;
        }
        let (mut eye, mut target) = (DVec3::from_array(*eye), DVec3::from_array(*target));
        // `GALLERY_EYE=x,y,z,x,y,z`: the views asked for are taken from this eye, looking at
        // this point, instead of from their own (a closer look at something).
        if let Some(v) = std::env::var("GALLERY_EYE").ok().and_then(|v| {
            let v: Vec<f64> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            (v.len() == 6).then_some(v)
        }) {
            eye = DVec3::new(v[0], v[1], v[2]);
            target = DVec3::new(v[3], v[4], v[5]);
        }
        // The swirl view looks down on the motorboat.
        if *key == "swirl" {
            let mut q = app.world.query::<(&Name, &GlobalTransform)>();
            if let Some((_, g)) = q.iter(&app.world).find(|(n, _)| n.as_str() == "Motorboat") {
                let boat = g.translation();
                eye = boat + DVec3::new(0.0, 22.0, 14.0);
                target = boat;
            }
        }
        if *key == "kelvin" {
            let mut q = app.world.query::<(&Name, &GlobalTransform)>();
            if let Some((_, g)) = q.iter(&app.world).find(|(n, _)| n.as_str() == "Motorboat") {
                let boat = g.translation();
                let fwd = (g.rotation() * Vec3::X)
                    .with_y(0.0)
                    .normalize_or_zero()
                    .as_dvec3();
                let side = DVec3::new(-fwd.z, 0.0, fwd.x);
                eye = boat - fwd * 13.0 + side * 6.0 + DVec3::Y * 4.5;
                target = boat - fwd * 2.0;
            }
        }
        *app.world.get_mut::<Transform>(camera).expect("camera") =
            Transform::from_translation(eye).looking_at(target, Vec3::Y);
        // The crag faces away from the afternoon sun: show it in the morning.
        let light = if matches!(*key, "cascade" | "crevice") {
            Vec3::new(0.55, 0.5, 0.35).normalize()
        } else {
            to_sun
        };
        *app.world.get_mut::<Transform>(sun).expect("sun") =
            Transform::default().looking_at(-light.as_dvec3(), Vec3::Y);
        // A few frames for exposure, the environment map and the ripples to follow the camera.
        let started = std::time::Instant::now();
        // (`GALLERY_FRAMES=n`: draw n frames here instead, for `ENGINE_PROFILE=1`.)
        let frames = std::env::var("GALLERY_FRAMES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(6);
        if *key == "surfacing" {
            let up = frames.min(12);
            let under = eye.with_y(LAKE_LEVEL as f64 - 0.6);
            *app.world.get_mut::<Transform>(camera).expect("camera") =
                Transform::from_translation(under).looking_at(target, Vec3::Y);
            app.update_n(frames - up);
            *app.world.get_mut::<Transform>(camera).expect("camera") =
                Transform::from_translation(eye).looking_at(target, Vec3::Y);
            app.update_n(up);
        } else if frames > 12 {
            // A long run at the view (the surf's bores take seconds to form, and only run
            // while frames are drawn): small frames until the last few.
            let set = |app: &mut App, w: u32, h: u32| {
                let mut win = app.world.resource_mut::<Window>();
                (win.width, win.height) = (w, h);
            };
            set(&mut app, size[0] / 8, size[1] / 8);
            app.update_n(frames - 6);
            set(&mut app, size[0], size[1]);
            app.update_n(6);
        } else {
            app.update_n(frames);
        }
        if let Some(d) = app.world.get_resource::<RenderDisabled>() {
            eprintln!("no GPU: {}", d.0);
            return;
        }
        let path = format!("{out}/{key}.png");
        match capture_now(&mut app.world, &path) {
            Ok(_) => eprintln!(
                "{path} ({:.1} s; water level {LAKE_LEVEL} m)",
                started.elapsed().as_secs_f32()
            ),
            Err(e) => eprintln!("{path}: {e}"),
        }
        // `GALLERY_BEND=ball|clash`: the water caster plays that scene from here on
        // (`water.bend`), and `GALLERY_FILM=n`: the next n frames, every one a picture
        // (`<view>_f0001.png` on; 30 a second).
        if let Ok(scene) = std::env::var("GALLERY_BEND") {
            // (`GALLERY_BEND_LEAD=s`: the scene's own lead, as a tour stop gives it.)
            let lead = std::env::var("GALLERY_BEND_LEAD")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(0.0);
            let args = serde_json::json!({ "scene": scene, "lead_s": lead });
            match engine_core::registry::call_api(&mut app.world, "water.bend", args) {
                Ok(_) => eprintln!("water.bend {scene}"),
                Err(e) => eprintln!("water.bend {scene}: {e}"),
            }
        }
        let film = std::env::var("GALLERY_FILM")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        // `GALLERY_FILM_SKIP=n`: n frames first, drawn small and not kept (to where the film
        // should start).
        if let Some(skip) = std::env::var("GALLERY_FILM_SKIP")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|n| *n > 6 && film > 0)
        {
            let mut win = app.world.resource_mut::<Window>();
            (win.width, win.height) = (size[0] / 8, size[1] / 8);
            app.update_n(skip - 6);
            let mut win = app.world.resource_mut::<Window>();
            (win.width, win.height) = (size[0], size[1]);
            app.update_n(6);
        }
        for k in 1..=film {
            // The frame's own picture (a capture of its own would draw, and step the
            // swash, a second time).
            app.world
                .get_resource_or_init::<engine_render::Screenshots>()
                .request(format!("{out}/{key}_f{k:04}.png"));
            app.update_n(1);
        }
        if film > 0 {
            eprintln!(
                "{out}/{key}_f0001.png .. {film} ({:.1} s)",
                started.elapsed().as_secs_f32()
            );
        }
        // `GALLERY_SERIES=n,step`: n more pictures of the view, `step` frames apart (a wave
        // coming in, breaking and running back).
        let series = std::env::var("GALLERY_SERIES").ok().and_then(|v| {
            let (n, step) = v.split_once(',')?;
            Some((n.parse::<usize>().ok()?, step.parse::<usize>().ok()?))
        });
        if let Some((n, step)) = series {
            for k in 1..=n {
                let mut win = app.world.resource_mut::<Window>();
                (win.width, win.height) = (size[0] / 8, size[1] / 8);
                app.update_n(step.max(7) - 6);
                let mut win = app.world.resource_mut::<Window>();
                (win.width, win.height) = (size[0], size[1]);
                app.update_n(6);
                let path = format!("{out}/{key}_{k}.png");
                match capture_now(&mut app.world, &path) {
                    Ok(_) => eprintln!("{path}"),
                    Err(e) => eprintln!("{path}: {e}"),
                }
            }
        }
    }
    {
        // What the renderer drew from (the GPU picks the surface up from the CPU).
        let water = app.world.resource::<SharedWater>().clone();
        let state = water.0.read();
        let link = &state.ripples.surface;
        let peak = link
            .heights()
            .map_or(0.0, |h| h.h.iter().fold(0.0f32, |m, v| m.max(v.abs())));
        eprintln!(
            "surface after the views: {:?}, highest ripple {peak:.4} m",
            link.runner()
        );
    }
    let stats = app.world.resource::<engine_render::RenderStats>();
    eprintln!("{stats:?}");
}
