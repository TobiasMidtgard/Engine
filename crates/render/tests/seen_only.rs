//! The meshes' material step works out the vertices only of the instances in view
//! (`trial_cut_more::MESHES_SEEN_ONLY`): the depth step writes each instance's number into the
//! motion target, a pass over the picture marks those found there, and the material step,
//! drawn where the depth is equal, places the rest off screen. Those had no pixel of equal
//! depth, so the picture is the same; their triangles no longer reach the rasterizer. Behind a
//! wall stand twelve balls, beside it a ball half hidden by its edge, and in front a ball
//! swaying in a light wind and an alpha-tested card; the balls are one batch, so instances of one
//! draw are kept and dropped. Needs a GPU or lavapipe; passes with a note when neither is
//! available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::settings::shade_skip::COUNT_MESH_RUNS;
use engine_render::settings::trial_cut_more::MESHES_SEEN_ONLY;
use engine_render::{RenderDisabled, Renderer, capture_now};
use image::RgbaImage;

const W: u32 = 240;
const H: u32 = 160;

/// The picture after the same frames, and the triangles of the meshes' material step that
/// reached the rasterizer (`mesh_runs`).
fn render(seen: bool, culling: bool) -> Option<(RgbaImage, u64)> {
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
        s.bloom_intensity = 0.0;
        // Without the occlusion culling every ball behind the wall reaches the depth step.
        s.mesh_occlusion_culling = culling;
        s.debug_skip |= COUNT_MESH_RUNS;
        if seen {
            s.trial_cuts_more |= MESHES_SEEN_ONLY;
        } else {
            s.trial_cuts_more &= !MESHES_SEEN_ONLY;
        }
    }
    // A breath of wind: a strong one bends the ball differently from run to run (the wind's
    // clock), which is not what this is about.
    app.world.insert_resource(engine_world::WindField {
        prevailing: Vec3::new(1.0, 0.0, 0.3),
        gustiness: 0.0,
        ..Default::default()
    });
    let (wall, ball, card) = {
        let mut meshes = app.world.resource_mut::<engine_assets::Assets<Mesh>>();
        (
            meshes.add(
                Shape::Cuboid {
                    size: [6.0, 4.0, 0.4],
                }
                .mesh(),
            ),
            meshes.add(engine_render::mesh::uv_sphere(0.6, 24)),
            meshes.add(engine_render::mesh::plane(Vec2::new(1.4, 1.4), 4)),
        )
    };
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: 14.0 },
            ..Camera::perspective(50.0)
        },
        Transform::from_xyz(0.0, 2.0, 10.0).looking_at(DVec3::new(0.0, 2.0, 0.0), Vec3::Y),
    ));
    w.spawn((
        DirectionalLight::default(),
        Transform::default().looking_at(DVec3::new(-0.3, -0.8, -0.5), Vec3::Y),
    ));
    w.spawn((
        Transform::from_xyz(-0.5, 2.0, 0.0),
        MeshRenderer::new(wall, StandardMaterial::color(0.7, 0.7, 0.7)),
    ));
    // Twelve balls behind the wall, and one half behind its right edge: one batch.
    let red = StandardMaterial::color(0.8, 0.15, 0.1);
    for i in 0..12 {
        let (x, y) = ((i % 4) as f64 * 1.3 - 2.4, (i / 4) as f64 * 1.2 + 0.8);
        w.spawn((
            Transform::from_xyz(x, y, -2.0),
            MeshRenderer::new(ball, red),
        ));
    }
    w.spawn((
        Transform::from_xyz(2.9, 2.0, -1.0),
        MeshRenderer::new(ball, red),
    ));
    // In front: a ball in the wind and an alpha-tested card.
    let mut sway = StandardMaterial::color(0.1, 0.7, 0.2);
    sway.wind_sway = 1.0;
    w.spawn((
        Transform::from_xyz(-2.0, 1.5, 2.0),
        MeshRenderer::new(ball, sway),
    ));
    let mut leaf = StandardMaterial::color(0.2, 0.3, 0.9);
    leaf.alpha_mode = AlphaMode::Mask(0.5);
    leaf.double_sided = true;
    w.spawn((
        Transform::from_xyz(1.0, 2.5, 2.0)
            .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        MeshRenderer::new(card, leaf),
    ));
    app.update_n(10);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let triangles = {
        let describe = app.world.resource::<Renderer>().describe();
        let meshes = describe["features"]
            .as_array()
            .and_then(|f| f.iter().find(|f| f["name"] == "meshes"))
            .cloned()
            .unwrap_or_default();
        assert_eq!(meshes["state"]["depth_first"], true, "the depth goes first");
        meshes["state"]["mesh_runs"]["prepass"]["triangles"]
            .as_u64()
            .unwrap_or(0)
    };
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "seen_only_{}_{}.png",
        if seen { "seen" } else { "all" },
        if culling { "culled" } else { "unculled" },
    ));
    capture_now(&mut app.world, &path).expect("screenshot");
    Some((image::open(&path).expect("png").to_rgba8(), triangles))
}

/// Pixels where the colour's channel `c` leads the other two by 60 levels.
fn count(img: &RgbaImage, c: usize) -> usize {
    img.pixels()
        .filter(|p| (0..3).all(|o| o == c || p.0[c] as i32 > p.0[o] as i32 + 60))
        .count()
}

/// Pixels more than 24 levels apart (two runs of one scene differ by a level or two here and
/// there; a pixel the material step missed is a hole, tens of levels off).
fn holes(a: &RgbaImage, b: &RgbaImage) -> usize {
    a.pixels()
        .zip(b.pixels())
        .filter(|(a, b)| {
            (0..3)
                .map(|c| (a.0[c] as i32 - b.0[c] as i32).abs())
                .sum::<i32>()
                > 24
        })
        .count()
}

#[test]
fn the_material_step_draws_only_what_is_in_view_and_the_same_picture() {
    let Some((all, all_tris)) = render(false, false) else {
        return;
    };
    let Some((seen, seen_tris)) = render(true, false) else {
        return;
    };
    // The half-hidden ball, the swaying ball and the card are in view.
    for (name, c) in [("red ball", 0), ("green ball", 1), ("card", 2)] {
        let n = count(&all, c);
        assert!(n > 100, "the {name} should be in view: {n} pixels");
    }
    let n = holes(&all, &seen);
    assert!(
        n <= 4,
        "{n} pixels differ by more than 24 levels with the material step drawing only the \
         instances in view (pictures in CARGO_TARGET_TMPDIR)"
    );
    // Fifteen balls reach the material step without the marks, three with them.
    eprintln!("material step triangles: {all_tris} without the marks, {seen_tris} with them");
    assert!(all_tris > 0, "the material step's triangles are counted");
    assert!(
        seen_tris * 2 < all_tris,
        "the balls behind the wall still reach the rasterizer: {seen_tris} triangles of \
         {all_tris}"
    );
}

#[test]
fn with_the_occlusion_culling_the_picture_is_the_same() {
    let Some((all, _)) = render(false, true) else {
        return;
    };
    let Some((seen, _)) = render(true, true) else {
        return;
    };
    let n = holes(&all, &seen);
    assert!(
        n <= 4,
        "{n} pixels differ by more than 24 levels with the occlusion culling on (pictures in \
         CARGO_TARGET_TMPDIR)"
    );
}
