//! The meshes' lean depth step (`trial_cut_more::MESHES_LEAN_DEPTH`): a batch whose material
//! has no holes lays down its depth with a vertex program that places its vertices and nothing
//! else (mesh.wgsl `vs_once_depth`), where it ran the material pass's whole program. The depth
//! must be the same to the bit, or the material pass, drawn where the depth is equal, leaves
//! holes: so the picture with the bit is the picture without it (but for the level of noise two
//! runs differ by), for a tree on wind bones, a mesh swaying in the wind and an alpha-tested
//! card (whose depth step, `vs_once_depth_holes`, keeps what its holes need but not last
//! frame's place) side by side. Needs a GPU or lavapipe; passes with a note when neither is available.

use std::sync::Arc;

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::settings::trial_cut_more::MESHES_LEAN_DEPTH;
use engine_render::{
    PlantBone, PlantSkeleton, PlantSpeciesWind, PlantWindMesh, PlantWindMeshes, PlantWindSpecies,
    RenderDisabled, capture_now, pack_plant_vertex,
};
use image::RgbaImage;

const W: u32 = 240;
const H: u32 = 160;

/// A 6 m post on two wind bones: its lower half rides the trunk, its upper half a limb whose
/// pivot is halfway up.
fn post() -> Mesh {
    let mut out = Mesh::default();
    for (bone, y0) in [(0u16, 0.0f32), (1, 3.0)] {
        let mut half = Shape::Cuboid {
            size: [0.4, 3.0, 0.4],
        }
        .mesh();
        half.transform(&Mat4::from_translation(Vec3::new(0.0, y0 + 1.5, 0.0)));
        for v in &mut half.vertices {
            let tip = (v.position[1] - y0) / 3.0;
            v.color = [1.0, 1.0, 1.0, pack_plant_vertex(bone, tip, 0.0, false)];
        }
        out.merge(&half);
    }
    out
}

fn skeleton() -> PlantSkeleton {
    let bone = |pivot: Vec3, length: f32, face: Vec3, parent: Option<u16>, level: u8| PlantBone {
        pivot,
        length,
        axis: Vec3::Y,
        face,
        parent,
        level,
        phase: 0.3,
        stiffness: 1.0,
    };
    PlantSkeleton {
        bones: vec![
            bone(Vec3::ZERO, 6.0, Vec3::X, None, 0),
            bone(Vec3::Y * 3.0, 3.0, Vec3::Z, Some(0), 1),
        ],
    }
}

/// The scene in a strong steady wind, `lean` or not, after the same number of frames.
fn render(lean: bool) -> Option<RgbaImage> {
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
        if lean {
            s.trial_cuts_more |= MESHES_LEAN_DEPTH;
        } else {
            s.trial_cuts_more &= !MESHES_LEAN_DEPTH;
        }
    }
    app.world.insert_resource(engine_world::WindField {
        prevailing: Vec3::new(14.0, 0.0, 3.0),
        gustiness: 0.0,
        ..Default::default()
    });
    let post = app
        .world
        .resource_mut::<engine_assets::Assets<Mesh>>()
        .add(post());
    let ball = app
        .world
        .resource_mut::<engine_assets::Assets<Mesh>>()
        .add(engine_render::mesh::uv_sphere(0.9, 24));
    let card = app
        .world
        .resource_mut::<engine_assets::Assets<Mesh>>()
        .add(engine_render::mesh::plane(Vec2::new(1.6, 1.6), 4));
    let mut meshes = PlantWindMeshes::default();
    meshes.insert(
        post,
        PlantWindMesh {
            skeleton: Arc::new(skeleton()),
            species: 0,
            detail: 3,
        },
    );
    app.world.insert_resource(meshes);
    app.world.insert_resource(PlantWindSpecies {
        slots: vec![PlantSpeciesWind::default()],
    });
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: 14.0 },
            ..Camera::perspective(50.0)
        },
        Transform::from_xyz(0.0, 3.0, 10.0).looking_at(DVec3::new(0.0, 2.5, 0.0), Vec3::Y),
    ));
    w.spawn((
        DirectionalLight::default(),
        Transform::default().looking_at(DVec3::new(-0.3, -0.8, -0.5), Vec3::Y),
    ));
    // The tree on wind bones.
    let mut bark = StandardMaterial::color(0.8, 0.2, 0.1);
    bark.wind_sway = 1.0;
    w.spawn((
        Transform::from_xyz(-2.5, 0.0, 0.0),
        MeshRenderer::new(post, bark),
    ));
    // A ball swaying in the wind (the meshes' own wind, no bones).
    let mut sway = StandardMaterial::color(0.1, 0.7, 0.2);
    sway.wind_sway = 1.0;
    w.spawn((
        Transform::from_xyz(0.5, 3.0, 0.0),
        MeshRenderer::new(ball, sway),
    ));
    // An alpha-tested card, swaying too: its depth step keeps what the holes need.
    let mut leaf = StandardMaterial::color(0.2, 0.3, 0.9);
    leaf.alpha_mode = AlphaMode::Mask(0.5);
    leaf.double_sided = true;
    leaf.wind_sway = 1.0;
    w.spawn((
        Transform::from_xyz(3.0, 2.5, 0.0)
            .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        MeshRenderer::new(card, leaf),
    ));
    app.update_n(6);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "lean_depth_{}.png",
        if lean { "lean" } else { "whole" }
    ));
    capture_now(&mut app.world, &path).expect("screenshot");
    Some(image::open(&path).expect("png").to_rgba8())
}

/// Pixels where the colour's channel `c` leads the other two by 60 levels.
fn count(img: &RgbaImage, c: usize) -> usize {
    img.pixels()
        .filter(|p| (0..3).all(|o| o == c || p.0[c] as i32 > p.0[o] as i32 + 60))
        .count()
}

#[test]
fn the_lean_depth_step_draws_the_same_picture() {
    let Some(whole) = render(false) else {
        return;
    };
    let Some(lean) = render(true) else {
        return;
    };
    // Something of each is in view.
    for (name, c) in [("post", 0), ("ball", 1), ("card", 2)] {
        let n = count(&whole, c);
        assert!(n > 200, "the {name} should be in view: {n} pixels");
    }
    // Two runs of the same scene differ by a level here and there (on lavapipe 23,061 of the
    // 38,400 pixels by one or two levels, one pixel by more, between two runs of the whole
    // program). A depth that differs leaves the material pass, drawn where the depth is equal,
    // without the pixel: it shows as a hole, tens of levels off.
    let off = |a: &image::Rgba<u8>, b: &image::Rgba<u8>| {
        (0..3)
            .map(|c| (a.0[c] as i32 - b.0[c] as i32).abs())
            .sum::<i32>()
    };
    let holes = whole
        .pixels()
        .zip(lean.pixels())
        .filter(|(a, b)| off(a, b) > 24)
        .count();
    assert!(
        holes <= 4,
        "{holes} pixels differ by more than 24 levels with the lean depth step (pictures in \
         CARGO_TARGET_TMPDIR)"
    );
}
