//! Renders people made by 3D generators walking and crouching on the engine's rigs,
//! offscreen, beside a person on its own hand-made rig.
//!
//! ```text
//! cargo run -p engine_anim --example generated_shots --release -- <lineup|film|probe> <models_dir> [out_dir] [width] [height]
//! ```
//!
//! `models_dir` holds generator-style files (any of them may be missing):
//! * `wizard.glb`: a Tripo model rigged with Mixamo bones;
//! * `athlete_unrigged.glb`: a body with no bones (as Hunyuan3D exports, or Tripo without
//!   rigging), turned to face +X;
//! * `walker_mixamo.glb`: a body rigged with Mixamo bone names (as Tripo's rigging exports
//!   with the Mixamo spec), turned to face +X;
//! * `walker_unrigged.glb`: the same body with no bones.
//!
//! * `lineup`: the people standing, walking (three frames) and crouched, from ahead and
//!   behind, the hand-rigged athlete first.
//! * `film`: frames at 30 fps (`film_000.png`..) of the first person (the wizard) standing,
//!   walking, stopping, crouching, standing up and running, the camera alongside.
//! * `probe`: load each file and print what the importer made of it.
//!
//! Needs a GPU or a software Vulkan driver (lavapipe). Time runs in fixed 1/60 s steps.

use engine_anim::AnimationPlugin;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::renderer::Renderer;
use engine_render::{RenderDisabled, capture_now};
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::locomotion::MoveIntent;

const STEP: f64 = 1.0 / 60.0;

struct Stage {
    app: App,
    camera: Entity,
    parked: Option<Renderer>,
    /// Render each view once (a film, where a mesh a frame behind doesn't show).
    once: bool,
}

fn stage(width: u32, height: u32) -> Stage {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = width;
        w.height = height;
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins((WorldPlugin, RenderPlugin, AnimationPlugin));
    let w = &mut app.world;
    w.spawn((
        DirectionalLight {
            illuminance: 90_000.0,
            ..Default::default()
        },
        Transform::default().looking_at(DVec3::new(-0.45, -0.6, -0.65), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [600.0, 600.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x6b6250).with_roughness(0.95),
        ),
    ));
    let camera = w
        .spawn((
            Camera::perspective(32.0),
            Transform::from_xyz(0.0, 1.2, 5.0).looking_at(DVec3::new(0.0, 0.8, 0.0), Vec3::Y),
        ))
        .id();
    Stage {
        app,
        camera,
        parked: None,
        once: false,
    }
}

impl Stage {
    /// After everything is spawned: load the people's models, then park the renderer.
    fn ready(&mut self) {
        self.app.update();
        engine_anim::character::finish_loading(&mut self.app.world);
        for _ in 0..3 {
            self.app.update();
        }
        if let Some(d) = self.app.world.get_resource::<RenderDisabled>() {
            eprintln!("no GPU: {}", d.0);
            std::process::exit(1);
        }
        self.parked = self.app.world.remove_resource::<Renderer>();
        self.app
            .world
            .insert_resource(RenderDisabled("parked between shots".into()));
    }

    fn person(&mut self, at: DVec3, request: BodyRequest) -> Entity {
        let t = Transform::from_translation(at);
        self.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                request,
                AnimationParams::default(),
                MoveIntent::default(),
            ))
            .id()
    }

    fn run(&mut self, secs: f64) {
        for _ in 0..(secs / STEP).round() as usize {
            self.app.update();
        }
    }

    fn at(&self, e: Entity) -> DVec3 {
        self.app.world.get::<Transform>(e).unwrap().translation
    }

    /// Render from `eye` at `target` (world). The first view of a frame can show a mesh
    /// where it was last drawn, so each is taken twice.
    fn shoot(&mut self, path: &std::path::Path, eye: DVec3, target: DVec3) {
        let t = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        let w = &mut self.app.world;
        w.entity_mut(self.camera)
            .insert((t, GlobalTransform::from(t)));
        w.remove_resource::<RenderDisabled>();
        if let Some(r) = self.parked.take() {
            w.insert_resource(r);
        }
        let takes = if self.once { 1 } else { 2 };
        for take in 0..takes {
            match capture_now(w, path) {
                Ok(_) if take + 1 == takes => println!("{}", path.display()),
                Ok(_) => {}
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        }
        self.parked = w.remove_resource::<Renderer>();
        w.insert_resource(RenderDisabled("parked between shots".into()));
    }
}

/// The people: (label, model file or a fetched person's name, height m).
fn people(models: &std::path::Path) -> Vec<(&'static str, String, f32)> {
    let file = |f: &str| models.join(f).to_string_lossy().into_owned();
    vec![
        ("wizard (Tripo, Mixamo bones)", file("wizard.glb"), 1.80),
        (
            "athlete, own rig",
            "anim/characters/athlete.glb".into(),
            1.73,
        ),
        ("athlete, no bones", file("athlete_unrigged.glb"), 1.73),
        ("walker, Mixamo bones", file("walker_mixamo.glb"), 1.80),
        ("walker, no bones", file("walker_unrigged.glb"), 1.80),
    ]
}

fn probe(models: &std::path::Path) {
    for (label, path, height) in people(models) {
        let path = engine_anim::demo::fetched_path(&path).unwrap_or(path);
        let started = std::time::Instant::now();
        match engine_anim::character::load_human_file_sized(&path, Some(height)) {
            Ok(c) => {
                let p: Vec<Vec3> = c.mesh.vertices.iter().map(|v| v.position).collect();
                let lo = p.iter().fold(f32::MAX, |m, v| m.min(v.y));
                let hi = p.iter().fold(f32::MIN, |m, v| m.max(v.y));
                let at = |b: &str| c.target.rest_model[c.target.bone(b)].t;
                println!(
                    "{label}: {} vertices, {} bones, {:.2} m tall, own clips {}, left hand at {:.2?}, \
                     left toe {:.2?}, hands rigged {}, {:.1} s",
                    p.len(),
                    c.target.len(),
                    hi - lo,
                    c.rigged_like_clips,
                    at("Bip01 L Hand"),
                    at("Bip01 L Toe0"),
                    c.map.hands.len(),
                    started.elapsed().as_secs_f32()
                );
            }
            Err(e) => println!("{label}: {e}"),
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "lineup".into());
    let models = std::path::PathBuf::from(args.next().unwrap_or_else(|| "models".into()));
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "generated_shots".into()));
    let width = args.next().and_then(|a| a.parse().ok()).unwrap_or(2560);
    let height = args.next().and_then(|a| a.parse().ok()).unwrap_or(1440);
    if mode == "probe" {
        probe(&models);
        return;
    }
    if mode == "film" {
        film(&models, &out, width, height);
        return;
    }
    std::fs::create_dir_all(&out).expect("output directory");
    let mut s = stage(width, height);
    let gap = 1.25;
    let list = people(&models);
    let n = list.len() as f64;
    let ids: Vec<Entity> = list
        .iter()
        .enumerate()
        .map(|(i, (_, path, h))| {
            let x = (i as f64 - 0.5 * (n - 1.0)) * gap;
            let request = BodyRequest::human(31)
                .with_model(path.clone())
                .with_height(*h);
            s.person(DVec3::new(x, 0.0, 0.0), request)
        })
        .collect();
    s.ready();
    {
        let w = &s.app.world;
        let models = w.resource::<engine_anim::character::HumanModels>();
        for ((label, _, _), &e) in list.iter().zip(&ids) {
            match w.get::<engine_anim::character::HumanModel>(e) {
                Some(m) => match models.error(m) {
                    Some(err) => println!("{label}: not loaded: {err}"),
                    None if models.loaded(m).is_some() => println!("{label}: loaded"),
                    None => println!("{label}: still loading"),
                },
                None => println!("{label}: no model (a generated body stands in)"),
            }
        }
    }
    s.run(1.0);
    let mid = |s: &Stage| ids.iter().map(|&e| s.at(e)).sum::<DVec3>() / ids.len() as f64;
    // Ahead of them is -Z (they face it); behind, +Z.
    let ahead = |m: DVec3| {
        (
            m + DVec3::new(-1.6, 1.45, -6.4),
            m + DVec3::new(0.0, 0.85, 0.0),
        )
    };
    let behind = |m: DVec3| {
        (
            m + DVec3::new(1.6, 1.45, 6.4),
            m + DVec3::new(0.0, 0.85, 0.0),
        )
    };
    let shoot_both = |s: &mut Stage, name: &str| {
        let m = mid(s);
        for (view, (eye, target)) in [("ahead", ahead(m)), ("behind", behind(m))] {
            s.shoot(&out.join(format!("{name}_{view}.png")), eye, target);
        }
    };
    shoot_both(&mut s, "0_standing");
    // Walk ahead (-Z) at 1.4 m/s: settle into it, then three frames a third of a stride apart.
    let walk = |s: &mut Stage, secs: f64| {
        for _ in 0..(secs / STEP).round() as usize {
            for &e in &ids {
                s.app.world.get_mut::<Transform>(e).unwrap().translation.z -= 1.4 * STEP;
            }
            s.app.update();
        }
    };
    walk(&mut s, 2.5);
    for k in 0..3 {
        shoot_both(&mut s, &format!("1_walk_{k}"));
        walk(&mut s, 0.18);
    }
    walk(&mut s, 0.6);
    // Stop and crouch.
    s.run(1.2);
    for &e in &ids {
        s.app.world.get_mut::<MoveIntent>(e).unwrap().crouch = true;
    }
    s.run(1.5);
    shoot_both(&mut s, "2_crouched");
}

fn film(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    std::fs::create_dir_all(out).expect("output directory");
    let mut s = stage(width, height);
    let (_, path, h) = people(models).remove(0);
    let e = s.person(
        DVec3::ZERO,
        BodyRequest::human(31).with_model(path).with_height(h),
    );
    s.ready();
    s.once = true;
    s.run(0.5);
    // (from s, crouched, speed m/s) going ahead (-Z).
    let plan = [
        (0.0, false, 0.0),
        (1.0, false, 1.4),
        (5.0, false, 0.0),
        (6.0, true, 0.0),
        (7.6, false, 0.0),
        (8.6, false, 3.6),
        (11.0, false, 0.0),
    ];
    let frames = (12.2 / STEP) as usize;
    let mut cam = s.at(e);
    for f in 0..frames {
        let t = f as f64 * STEP;
        let &(_, crouched, speed) = plan.iter().rev().find(|p| p.0 <= t).unwrap();
        s.app.world.get_mut::<MoveIntent>(e).unwrap().crouch = crouched;
        s.app.world.get_mut::<Transform>(e).unwrap().translation.z -= speed * STEP;
        s.app.update();
        // The camera follows smoothly, ahead and to the side.
        cam += (s.at(e) - cam) * 0.06;
        if f % 2 == 0 {
            s.shoot(
                &out.join(format!("film_{:03}.png", f / 2)),
                cam + DVec3::new(3.0, 1.35, -4.4),
                cam + DVec3::new(0.0, 0.9, 0.0),
            );
        }
    }
}
