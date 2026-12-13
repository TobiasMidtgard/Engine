//! Flora look-development: plant kinds from the generator ([`engine_foliage::flora`]) grown
//! to their prime and rendered headless into PNGs, a family to a picture.
//!
//! ```sh
//! cargo run -p engine_foliage --example lookdev_flora --release -- /tmp/lookdev_flora [shot..]
//! ```
//!
//! Shots: `ferns`, `fungi_a`, `fungi_b`, `herbs_a`, `herbs_b`, `herbs_c`, `climbers`, `dry`,
//! `trunks` (the terrestrial library); `alien_big`, `alien_mid`, `alien_small` (the alien
//! library under an orange dwarf), each also as `*_dusk` (low light, so what glows shows);
//! `stars` (the same six kinds under four stars, a row to a star); `random` and
//! `random_alien` (kinds no one wrote: [`Genome::random`], a row to a form); and close-ups
//! `crozier`, `agaric`, `foxglove`, `ivy`, `lanterns`. 1280x720 unless `LOOKDEV_SIZE=WxH`.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_foliage::flora::{AlienWorld, Form, Genome, Habit, Star, alienize, library};
use engine_foliage::growth::GrowingPlant;
use engine_render::prelude::*;
use engine_render::{Exposure, Screenshots};
use engine_world::WeatherState;

const STEP: f64 = 1.0 / 30.0;

fn aim(world: &mut World, eye: DVec3, target: DVec3) {
    let mut q = world.query_filtered::<&mut Transform, With<Camera>>();
    for mut t in q.iter_mut(world) {
        *t = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    }
}

fn set_sun(world: &mut World, to_sun: Vec3, illuminance: f32) {
    let dir = to_sun.normalize();
    world.resource_mut::<WeatherState>().sun_direction = dir;
    let mut q = world.query::<(&mut Transform, &mut DirectionalLight)>();
    for (mut t, mut light) in q.iter_mut(world) {
        let mut sun = Transform::default();
        sun.look_to(-dir, Vec3::Y);
        *t = sun;
        light.illuminance = illuminance;
    }
}

/// How much room a plant of this kind takes in a row, and how tall it stands, meters.
fn room(g: &Genome) -> (f32, f32) {
    match g.form {
        Form::Fern => (
            g.height_m * 1.5 + g.trunk_m * 0.2,
            g.trunk_m + g.height_m * 0.75,
        ),
        Form::Fungus => {
            let cap = g.height_m * g.spread * 2.0;
            let clump = if g.count > 1 { g.height_m * 1.2 } else { 0.0 };
            ((cap + clump).max(0.08), g.height_m * 1.4)
        }
        Form::Climber => (1.3, g.height_m * 1.05),
        Form::Herb => ((g.leaf_m * 2.4).max(g.height_m * 0.35), g.height_m * 1.2),
        Form::Succulent => (g.leaf_m * 2.1, g.height_m.max(g.leaf_m)),
        Form::Cactus => (
            g.height_m * g.spread * (2.0 + g.count as f32),
            g.height_m * 1.1,
        ),
        Form::Rooted => (g.leaf_m * 1.7, g.trunk_m + g.leaf_m * 0.6),
        Form::Tree => {
            // Stilt roots can stride out further than the crown spreads.
            let stride = if g.stilt_roots > 0 {
                3.3 * g.stilt_m * (0.35 + 0.55 * g.stilt_arch)
            } else {
                0.0
            };
            (
                (g.height_m * (0.7 + 0.5 * g.spread.min(1.3))).max(stride),
                g.height_m,
            )
        }
    }
}

/// How many of a kind stand together in its patch: small flowers and lone mushrooms in a
/// drift, as they grow; big plants alone.
fn drift(g: &Genome) -> u32 {
    match g.form {
        Form::Herb if g.height_m < 1.5 => 5,
        Form::Fungus if g.count <= 1 => 3,
        _ => 1,
    }
}

/// The room a kind's patch takes: [`room`] for one, wider for a drift.
fn patch(g: &Genome) -> (f32, f32) {
    let (w, h) = room(g);
    let many = drift(g) as f32;
    (w * if many > 1.0 { 0.75 * many.sqrt() } else { 1.0 }, h)
}

/// A picture: rows of kinds (the first row nearest the camera).
struct Group {
    name: &'static str,
    rows: Vec<Vec<Genome>>,
    dusk: bool,
    /// Camera pulled in to this share of the framing distance, and aimed at this plant.
    close: Option<(f32, usize)>,
    /// A close picture looks at this share of the plant's height, from this far above level
    /// (as a share of its distance).
    look: (f32, f32),
}

fn group(name: &'static str, rows: Vec<Vec<Genome>>) -> Group {
    Group {
        name,
        rows,
        dusk: false,
        close: None,
        look: (0.45, 0.16),
    }
}

fn main() {
    engine_core::log::init("info,wgpu=warn,naga=warn");
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "/tmp/lookdev_flora".into());
    let only: Vec<String> = args.collect();
    let wanted = |name: &str| only.is_empty() || only.iter().any(|o| o == name);
    std::fs::create_dir_all(&out).expect("output directory");

    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    let aspect = {
        let size = std::env::var("LOOKDEV_SIZE").ok();
        let (width, height) = size
            .as_deref()
            .and_then(|s| s.split_once('x'))
            .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
            .unwrap_or((1280, 720));
        let mut w = app.world.resource_mut::<Window>();
        w.width = width;
        w.height = height;
        width as f32 / height as f32
    };
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins(engine_world::WorldPlugin)
        .add_plugins(RenderPlugin)
        .add_plugins(engine_foliage::FoliagePlugin);
    app.world
        .insert_resource(engine_foliage::FoliageLoading::in_frame());
    app.world.resource_mut::<WeatherState>().wind = Vec3::new(0.6, 0.0, 0.3);
    app.world.resource_mut::<Atmosphere>().ground_color = [0.1, 0.08, 0.06];
    // Forest soil.
    app.world.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [4000.0, 12000.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.11, 0.085, 0.06)
                .with_roughness(0.97)
                .with_detail(0.8, 0.02),
        ),
    ));
    app.world.spawn((
        DirectionalLight {
            illuminance: 100_000.0,
            ..Default::default()
        },
        Transform::default(),
    ));
    const FOV_Y: f32 = 36.0;
    app.world.spawn((
        Camera {
            projection: Projection::Perspective {
                fov_y_deg: FOV_Y,
                near: 0.02,
            },
            ..Default::default()
        },
        Transform::default(),
    ));
    let mut cams = app.world.query::<&mut Camera>();
    for mut cam in cams.iter_mut(&mut app.world) {
        if let Exposure::Auto {
            speed,
            compensation,
            ..
        } = &mut cam.exposure
        {
            *speed = 40.0;
            // The soil is most of the picture: keep it dark, as soil is.
            *compensation = -0.3;
        }
    }

    let earth = library::terrestrial();
    let of = |names: &[&str]| -> Vec<Genome> {
        names
            .iter()
            .map(|n| {
                earth
                    .iter()
                    .find(|s| s.genome.name == *n)
                    .unwrap_or_else(|| panic!("no kind named {n}"))
                    .genome
                    .clone()
            })
            .collect()
    };
    let world = AlienWorld::default();
    let aliens = library::alien(&world);
    let alien_of = |names: &[&str]| -> Vec<Genome> {
        names
            .iter()
            .map(|n| {
                aliens
                    .iter()
                    .find(|s| s.genome.name == *n)
                    .unwrap_or_else(|| panic!("no alien kind named {n}"))
                    .genome
                    .clone()
            })
            .collect()
    };
    let dusk = |mut g: Group, name: &'static str| {
        g.name = name;
        g.dusk = true;
        g
    };
    let alien_big = || {
        group(
            "alien_big",
            vec![alien_of(&[
                "bottle lantern",
                "umbrella tower",
                "crozier tree",
                "spiral column",
                "star creeper",
            ])],
        )
    };
    let alien_mid = || {
        group(
            "alien_mid",
            vec![alien_of(&[
                "sail fern",
                "bell choir",
                "lantern reed",
                "weeping glowfern",
                "rain trumpet",
                "star anemone",
            ])],
        )
    };
    let alien_small = || {
        group(
            "alien_small",
            vec![alien_of(&[
                "moon pearls",
                "cap bloom",
                "frill trumpet",
                "pillow rosette",
            ])],
        )
    };
    let six = [
        "lady fern",
        "fly agaric",
        "foxglove",
        "oxeye daisy",
        "aloe",
        "tiger lily",
    ];
    let stars = [Star::G, Star::F, Star::K, Star::M]
        .iter()
        .map(|&star| {
            let w = AlienWorld {
                star,
                ..Default::default()
            };
            of(&six)
                .iter()
                .enumerate()
                .map(|(i, g)| w.color(g, i as u64))
                .collect()
        })
        .collect();
    let forms = [
        Form::Fungus,
        Form::Herb,
        Form::Fern,
        Form::Succulent,
        Form::Cactus,
    ];
    let random: Vec<Vec<Genome>> = forms
        .iter()
        .map(|&f| (0..7).map(|s| Genome::random(f, 100 + s)).collect())
        .collect();
    let random_alien: Vec<Vec<Genome>> = random
        .iter()
        .map(|row| {
            row.iter()
                .enumerate()
                .map(|(i, g)| alienize(g, &world, i as u64))
                .collect()
        })
        .collect();
    let habit = |habit: Habit| Genome {
        habit,
        count: if habit == Habit::Forked { 8 } else { 24 },
        leaf_m: if habit == Habit::Forked { 0.5 } else { 0.14 },
        leaf_width: if habit == Habit::Forked { 0.08 } else { 0.55 },
        pinnae: 44,
        height_m: 12.0,
        ..Genome::of(Form::Tree, "tree")
    };
    let close = |name: &'static str, kinds: Vec<Genome>, pull: f32| Group {
        close: Some((pull, 0)),
        ..group(name, vec![kinds])
    };
    // A close picture of a tree's foot, from head height.
    let foot = |name: &'static str, kinds: Vec<Genome>, pull: f32| Group {
        close: Some((pull, 0)),
        look: (0.2, 0.06),
        ..group(name, vec![kinds])
    };
    let groups = vec![
        group(
            "ferns",
            vec![of(&[
                "polypody",
                "hart's tongue",
                "lady fern",
                "male fern",
                "bracken",
            ])],
        ),
        group(
            "fungi_a",
            vec![of(&["bonnet", "chanterelle", "fly agaric", "parasol"])],
        ),
        group(
            "fungi_b",
            vec![of(&[
                "puffball",
                "sulphur tuft",
                "penny bun",
                "shaggy ink cap",
            ])],
        ),
        group(
            "herbs_a",
            vec![of(&[
                "bluebell",
                "marsh orchid",
                "oxeye daisy",
                "poppy",
                "allium",
            ])],
        ),
        group(
            "herbs_b",
            vec![of(&[
                "lupin",
                "foxglove",
                "thistle",
                "yellow flag",
                "tiger lily",
            ])],
        ),
        group(
            "herbs_c",
            vec![of(&["meadowsweet", "cow parsley", "sunflower"])],
        ),
        group(
            "climbers",
            vec![of(&["bindweed", "honeysuckle", "ivy", "liana"])],
        ),
        group("dry", vec![of(&["barrel cactus", "aloe", "agave"])]),
        group(
            "trunks",
            vec![of(&[
                "cycad",
                "tree fern",
                "saguaro",
                "screw pine",
                "feather palm",
            ])],
        ),
        alien_big(),
        alien_mid(),
        alien_small(),
        dusk(alien_big(), "alien_big_dusk"),
        dusk(alien_mid(), "alien_mid_dusk"),
        dusk(alien_small(), "alien_small_dusk"),
        group(
            "trees_dry",
            vec![of(&["joshua tree", "quiver tree", "dragon tree", "baobab"])],
        ),
        group(
            "trees_wet",
            vec![of(&[
                "weeping willow",
                "rain tree",
                "lombardy poplar",
                "kapok",
            ])],
        ),
        group(
            "trees_blossom",
            vec![of(&["cherry", "laburnum", "jacaranda", "flame tree"])],
        ),
        group(
            "trees_fruit",
            vec![of(&["apple tree", "orange tree", "dragon tree", "baobab"])],
        ),
        group(
            "trees_roots",
            vec![of(&[
                "grey mangrove",
                "red mangrove",
                "swamp cypress",
                "banyan",
            ])],
        ),
        foot("stilts", of(&["red mangrove"]), 0.55),
        foot("banyan", of(&["banyan"]), 0.6),
        foot("pegs", of(&["grey mangrove"]), 0.5),
        foot("knees", of(&["swamp cypress"]), 0.45),
        foot("ground_roots", of(&["rain tree"]), 0.4),
        group(
            "trees_roots_alien",
            vec![alien_of(&["strider tree", "harp tree"])],
        ),
        dusk(
            group(
                "trees_roots_alien",
                vec![alien_of(&["strider tree", "harp tree"])],
            ),
            "trees_roots_alien_dusk",
        ),
        close("blossom", of(&["cherry"]), 0.5),
        close("oranges", of(&["orange tree"]), 0.5),
        close("pods", of(&["baobab"]), 0.5),
        group(
            "trees_alien",
            vec![alien_of(&[
                "coral fork",
                "tank tree",
                "lantern willow",
                "parasol tree",
                "pagoda tree",
            ])],
        ),
        dusk(
            group(
                "trees_alien",
                vec![alien_of(&[
                    "coral fork",
                    "tank tree",
                    "lantern willow",
                    "parasol tree",
                    "pagoda tree",
                ])],
            ),
            "trees_alien_dusk",
        ),
        group(
            "habits",
            vec![Habit::ALL.iter().map(|&h| habit(h)).collect()],
        ),
        group("stars", stars),
        group("random", random),
        group("random_alien", random_alien.clone()),
        dusk(group("random_alien", random_alien), "random_alien_dusk"),
        close("crozier", of(&["male fern"]), 0.5),
        close("agaric", of(&["fly agaric", "bonnet"]), 0.75),
        close("foxglove", of(&["foxglove"]), 0.6),
        close("ivy", of(&["ivy"]), 0.3),
        Group {
            dusk: true,
            ..close("lanterns", alien_of(&["lantern reed"]), 0.6)
        },
    ];

    let half_v = (FOV_Y.to_radians() * 0.5).tan();
    let half_h = half_v * aspect;
    for (index, g) in groups.iter().enumerate() {
        if !wanted(g.name) {
            continue;
        }
        // Each picture has its own patch of ground, far from the others.
        let origin = DVec3::new(0.0, 0.0, (index as f64 - 0.5 * groups.len() as f64) * 250.0);
        let mut spawned = Vec::new();
        let mut z = 0.0f32;
        let (mut width, mut tallest) = (0.0f32, 0.0f32);
        let mut focus = DVec3::ZERO;
        for (r, row) in g.rows.iter().enumerate() {
            let rooms: Vec<(f32, f32)> = row.iter().map(patch).collect();
            let row_tall = rooms.iter().map(|x| x.1).fold(0.0, f32::max);
            let gap = 0.05;
            let total: f32 = rooms.iter().map(|x| x.0 * (1.0 + gap)).sum();
            let mut x = -0.5 * total;
            for (i, (genome, &(w, _))) in row.iter().zip(&rooms).enumerate() {
                x += 0.5 * w * (1.0 + gap);
                let at = origin + DVec3::new(x as f64, 0.0, z as f64);
                x += 0.5 * w * (1.0 + gap);
                if g.close.is_some_and(|(_, k)| k == i) && r == 0 {
                    focus = at;
                }
                let seed = 3 + i as u64 * 7 + r as u64 * 31;
                let many = drift(genome);
                for k in 0..many {
                    // A drift: round the patch on a sunflower spiral, each from its own seed.
                    let spot = if many > 1 {
                        let a = k as f32 * 2.4 + i as f32;
                        let d = 0.4 * w * ((k as f32 + 0.3) / many as f32).sqrt();
                        DVec3::new((a.cos() * d) as f64, 0.0, (a.sin() * d * 0.7) as f64)
                    } else {
                        DVec3::ZERO
                    };
                    let plant = app
                        .world
                        .spawn((
                            Transform::from_translation(at + spot),
                            GrowingPlant {
                                graph: Some(genome.graph()),
                                seed: seed + k as u64 * 101,
                                // The later ones a little younger.
                                age_days: genome.mature_days() - k as f32 * 1.5,
                                // Full detail however far the camera has to stand back.
                                detail: 3.4,
                                ..Default::default()
                            },
                        ))
                        .id();
                    spawned.push(plant);
                }
                if let Some(s) = genome.support() {
                    // The trunk it climbs.
                    let trunk = app
                        .world
                        .spawn((
                            Transform::from_translation(
                                at + DVec3::new(0.0, 0.5 * s.height_m as f64, 0.0),
                            ),
                            MeshRenderer::new(
                                Shape::Cylinder {
                                    radius: s.radius_m,
                                    height: s.height_m,
                                    segments: 24,
                                },
                                StandardMaterial::color(0.2, 0.15, 0.11)
                                    .with_roughness(0.95)
                                    .with_detail(1.0, 0.05),
                            ),
                        ))
                        .id();
                    spawned.push(trunk);
                }
            }
            width = width.max(total);
            tallest = tallest.max(row_tall);
            // The next row stands behind, clear of this one.
            z -= rooms.iter().map(|x| x.0).fold(0.0, f32::max) * 0.9 + row_tall * 0.25;
        }
        let depth = -z;
        let rows = g.rows.len() as f32;
        // Stand back far enough to see the whole width and height.
        let mut distance = (0.5 * width / half_h).max(0.5 * tallest * 1.45 / half_v) * 1.02;
        let mut target = origin + DVec3::new(0.0, 0.42 * tallest as f64, -0.3 * depth as f64);
        if rows > 1.0 {
            distance += 0.2 * depth;
            target.y = 0.2 * tallest as f64;
        }
        if let Some((pull, _)) = g.close {
            distance *= pull;
            target = focus + DVec3::new(0.0, (g.look.0 * tallest) as f64, 0.0);
        }
        let lift = if rows > 1.0 { 0.34 } else { g.look.1 };
        let eye = target
            + DVec3::new(
                0.12 * distance as f64,
                (lift * distance) as f64,
                distance as f64,
            );
        aim(&mut app.world, eye, target);
        // Sun shadows no further than the picture needs: a mushroom a hand high wants shadow
        // texels of millimeters, not the centimeters a 350 m reach gives.
        {
            let mut settings = app.world.resource_mut::<RenderSettings>();
            settings.shadow_distance = (distance * 4.0 + depth).clamp(3.0, 350.0);
            // Nothing here is big enough for the far shadow map.
            settings.far_shadow_distance = 0.0;
        }
        if g.dusk {
            set_sun(&mut app.world, Vec3::new(-0.7, 0.12, 0.5), 60.0);
        } else {
            set_sun(&mut app.world, Vec3::new(0.55, 0.75, 0.5), 100_000.0);
        }
        // Grow them (in frame), then let the exposure settle.
        app.update_n(40);
        let path = format!("{out}/{}.png", g.name);
        app.world
            .resource_mut::<Screenshots>()
            .request(path.clone());
        app.update();
        app.update();
        println!(
            "saved {path}  ({} kinds, {width:.1} m wide, {tallest:.1} m tall)",
            spawned.len()
        );
        for e in spawned {
            app.world.despawn(e);
        }
        app.update_n(2);
    }
}
