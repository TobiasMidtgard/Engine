//! Clustered casters (virtual geometry) that stand still rest in the shadow maps' static images
//! like instanced ones: once settled, none is drawn into a map every frame; a rock rolling
//! through is; and a still rock taken away or moved leaves no shadow behind. The shadows are
//! the same as with every caster drawn into every map each frame. Needs a GPU or lavapipe;
//! passes with a note when neither is available.

use engine_assets::Assets;
use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::rock::rock;
use engine_render::{Mesh, RenderDisabled, RenderStats, Renderer, capture_now};

const W: u32 = 320;
const H: u32 = 180;

/// Tiles of every shadow map under clustered casters drawn every frame.
fn cluster_tiles(app: &App) -> u64 {
    let describe = app.world.resource::<Renderer>().describe();
    let meshes = describe["features"]
        .as_array()
        .and_then(|f| f.iter().find(|f| f["name"] == "meshes"))
        .expect("the mesh feature")
        .clone();
    let tiles = &meshes["state"]["shadow_moving_tiles"]["clusters"];
    tiles
        .as_array()
        .map_or(0, |maps| maps.iter().filter_map(|t| t.as_u64()).sum())
}

struct Run {
    /// Cluster tiles drawn every frame once settled (only still rocks), and with a rock
    /// rolling through.
    settled_tiles: u64,
    rolling_tiles: u64,
    pixels: Vec<u8>,
}

/// Rocks settle, one rolls through, one still rock is taken away and another moved. With
/// static images (`reuse` > 0) or every caster drawn each frame.
fn run(reuse: u32, shot: &str) -> Option<Run> {
    engine_core::log::init("error");
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = W;
        w.height = H;
    }
    app.add_plugins(RenderPlugin);
    {
        let mut s = app.world.resource_mut::<RenderSettings>();
        s.anti_aliasing = AntiAliasing::None;
        s.film_grain = 0.0;
        s.shadow_cascade_reuse = reuse;
        // Every map drawn again as soon as what is in it changes (the far ones wait a quarter
        // second by default).
        s.shadow_refresh_secs = 0.0;
    }
    let w = &mut app.world;
    // Above the rocks, looking down on their shadows.
    w.spawn((
        Camera::perspective(60.0),
        Transform::from_xyz(0.0, 30.0, -10.0).looking_at(DVec3::new(0.0, 0.0, -50.0), Vec3::Y),
    ));
    let e = 25f64.to_radians();
    w.spawn((
        DirectionalLight::default(),
        Transform::default()
            .looking_at(DVec3::new(0.7 * e.cos(), -e.sin(), -0.7 * e.cos()), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [800.0, 800.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.5, 0.5, 0.45),
        ),
    ));
    // Dense enough for the virtual geometry path.
    let boulder = w
        .resource_mut::<Assets<Mesh>>()
        .add(rock(Vec3::new(5.0, 4.0, 4.0), 3, 6));
    let stone = StandardMaterial::color(0.4, 0.38, 0.35);
    let rocks: Vec<Entity> = [(-8.0, -30.0), (8.0, -40.0), (-6.0, -55.0), (7.0, -68.0)]
        .iter()
        .map(|&(x, z)| {
            w.spawn((
                Transform::from_xyz(x, 2.0, z),
                MeshRenderer::new(boulder, stone),
            ))
            .id()
        })
        .collect();
    // Settle: the clusters are built in the background, and the still rocks join the static
    // images once they have been still for a while (well under 200 frames).
    let start = std::time::Instant::now();
    let mut frames = 0;
    while start.elapsed().as_secs() < 120 {
        app.update();
        frames += 1;
        if app.world.get_resource::<RenderDisabled>().is_some() {
            break;
        }
        if frames >= 200
            && app
                .world
                .get_resource::<RenderStats>()
                .is_some_and(|s| s.clusters > 0)
        {
            break;
        }
    }
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    app.update_n(4);
    let settled_tiles = cluster_tiles(&app);

    // A rock rolling through, moved every frame.
    let rolling = app
        .world
        .spawn((
            Transform::from_xyz(-14.0, 2.0, -48.0),
            MeshRenderer::new(boulder, stone),
        ))
        .id();
    let roll = |app: &mut App, frames: u32| {
        for _ in 0..frames {
            app.world
                .get_mut::<Transform>(rolling)
                .expect("rolling rock")
                .translation
                .x += 0.5;
            app.update();
        }
    };
    roll(&mut app, 8);
    let rolling_tiles = cluster_tiles(&app);
    // One still rock taken away, another moved once (still again after).
    app.world.despawn(rocks[0]);
    app.world
        .get_mut::<Transform>(rocks[2])
        .expect("rock")
        .translation
        .x += 7.0;
    roll(&mut app, 8);

    let dir = std::env::temp_dir().join("engine-cluster-shadow-rest");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(shot);
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(&path, std::path::Path::new(&out).join(shot));
    }
    let image = image::open(&path).expect("read the shot").to_rgb8();
    Some(Run {
        settled_tiles,
        rolling_tiles,
        pixels: image.into_raw(),
    })
}

#[test]
fn still_clustered_rocks_rest_in_the_static_images_and_leave_no_shadow_behind() {
    let Some(every) = run(0, "cluster_shadows_every_frame.png") else {
        return;
    };
    let Some(rest) = run(3, "cluster_shadows_static_images.png") else {
        return;
    };
    eprintln!(
        "cluster tiles drawn every frame: {} settled, {} with a rock rolling",
        rest.settled_tiles, rest.rolling_tiles
    );
    assert_eq!(rest.settled_tiles, 0, "still rocks are drawn every frame");
    assert!(
        rest.rolling_tiles > 0,
        "the rolling rock isn't drawn every frame"
    );
    let diff = every
        .pixels
        .iter()
        .zip(&rest.pixels)
        .map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs())
        .sum::<u32>() as f32
        / every.pixels.len() as f32;
    // A shadow left behind (or missing) flips whole patches of ground by tens of levels.
    let flipped = every
        .pixels
        .chunks(3)
        .zip(rest.pixels.chunks(3))
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 24))
        .count();
    eprintln!("mean difference {diff:.2} of 255, {flipped} pixels flipped");
    assert!(
        diff < 1.0,
        "the images differ by {diff:.2} of 255 on average"
    );
    assert!(
        flipped * 1000 < (W * H) as usize,
        "{flipped} pixels went in or out of shadow"
    );
}
