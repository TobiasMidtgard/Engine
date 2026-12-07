//! Renders the birds (gull, heron, raven, mallard, eagle, vulture, grouse) offscreen, as NPC
//! AI asks for them.
//!
//! ```text
//! cargo run -p engine_anim --example bird_shots --release -- <lineup|close|views|flight|glide|hover|acts|take_off|land> [out_dir] [width] [height] [only]
//! ```
//!
//! * `lineup`: all seven standing side by side.
//! * `close`: each one close up, three-quarter on (`only`: a comma-separated list of kinds).
//! * `views`: each one standing, square on from the right, above, behind and in front.
//! * `flight`: each one flapping, a wingbeat in six frames, seen from the side and below.
//! * `glide`: each one gliding, from below and from above; `hover`: hanging on beating wings.
//! * `acts`: pecking, alert, settled, swimming (the mallard and the gull), hovering and dead.
//! * `take_off`, `land`: frames of the take-off and the landing.
//!
//! Needs a GPU or a software Vulkan driver (lavapipe). Time runs in fixed 1/60 s steps, so the
//! pictures are the same on every run.

use engine_anim::AnimationPlugin;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::renderer::Renderer;
use engine_render::{RenderDisabled, capture_now};
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, BodyRequest};

const STEP: f64 = 1.0 / 60.0;

struct Stage {
    app: App,
    camera: Entity,
    parked: Option<Renderer>,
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
        Transform::default().looking_at(DVec3::new(-0.45, -0.55, -0.7), Vec3::Y),
    ));
    // A meadow-coloured ground.
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [400.0, 400.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x4f5a2e).with_roughness(0.97),
        ),
    ));
    let camera = w
        .spawn((
            Camera::perspective(30.0),
            Transform::from_xyz(0.0, 1.2, 6.0).looking_at(DVec3::new(0.0, 0.6, 0.0), Vec3::Y),
        ))
        .id();
    for _ in 0..3 {
        app.update();
    }
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("no GPU: {}", d.0);
        std::process::exit(1);
    }
    let parked = app.world.remove_resource::<Renderer>();
    app.world
        .insert_resource(RenderDisabled("parked between shots".into()));
    Stage {
        app,
        camera,
        parked,
    }
}

impl Stage {
    fn animal(
        &mut self,
        kind: &str,
        height: Option<f32>,
        seed: u64,
        at: DVec3,
        yaw: f32,
    ) -> Entity {
        let t =
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw.to_radians()));
        let mut r = BodyRequest::new(kind).with_seed(seed);
        r.height = height;
        self.app
            .world
            .spawn((t, GlobalTransform::from(t), r, AnimationParams::default()))
            .id()
    }

    fn run(&mut self, secs: f64) {
        for _ in 0..(secs / STEP).round() as usize {
            self.app.update();
        }
    }

    fn set(&mut self, e: Entity, name: &str, value: f32) {
        self.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, value);
    }

    /// Render from `eye` at `target` (world).
    fn shoot(&mut self, path: &std::path::Path, eye: DVec3, target: DVec3) {
        let t = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        let w = &mut self.app.world;
        w.entity_mut(self.camera)
            .insert((t, GlobalTransform::from(t)));
        w.remove_resource::<RenderDisabled>();
        if let Some(r) = self.parked.take() {
            w.insert_resource(r);
        }
        match capture_now(w, path) {
            Ok(_) => println!("{}", path.display()),
            Err(e) => eprintln!("{}: {e}", path.display()),
        }
        self.parked = w.remove_resource::<Renderer>();
        w.insert_resource(RenderDisabled("parked between shots".into()));
    }
}

const KINDS: [&str; 7] = [
    "gull", "heron", "raven", "mallard", "eagle", "vulture", "grouse",
];

fn length(kind: &str) -> f64 {
    engine_anim::build::bird::Bird::of_kind(kind).map_or(0.5, |b| b.length() as f64)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "lineup".into());
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "bird_shots".into()));
    let width = args.next().and_then(|a| a.parse().ok()).unwrap_or(2560);
    let height = args.next().and_then(|a| a.parse().ok()).unwrap_or(1440);
    let only: Option<Vec<String>> = args
        .next()
        .map(|a| a.split(',').map(str::to_string).collect());
    std::fs::create_dir_all(&out).expect("output directory");
    let kinds: Vec<&str> = KINDS
        .iter()
        .copied()
        .filter(|k| only.as_ref().is_none_or(|o| o.iter().any(|x| x == k)))
        .collect();
    let mut s = stage(width, height);
    match mode.as_str() {
        "lineup" => {
            let mut x = 0.0;
            let mut placed = Vec::new();
            for (i, k) in kinds.iter().enumerate() {
                let l = length(k);
                x += 0.5 * l + 0.15;
                placed.push(s.animal(k, None, 3 + i as u64, DVec3::new(x, 0.0, 0.0), -70.0));
                x += 0.5 * l + 0.15;
            }
            s.run(2.0);
            let mid = 0.5 * x;
            s.shoot(
                &out.join("lineup.png"),
                DVec3::new(mid - 0.3, 1.5, 1.35 * x + 1.0),
                DVec3::new(mid, 0.3, 0.0),
            );
        }
        "close" => {
            for (i, k) in kinds.iter().enumerate() {
                let at = DVec3::new(i as f64 * 6.0, 0.0, 0.0);
                s.animal(k, None, 3, at, -60.0);
            }
            s.run(2.0);
            for (i, k) in kinds.iter().enumerate() {
                let at = DVec3::new(i as f64 * 6.0, 0.0, 0.0);
                let l = length(k);
                let h = if *k == "heron" { 0.5 } else { 0.25 } * l;
                s.shoot(
                    &out.join(format!("{k}_close.png")),
                    at + DVec3::new(0.9 * l, 0.6 * l, -1.6 * l),
                    at + DVec3::new(0.0, h, 0.0),
                );
            }
        }
        "views" => {
            // Square-on views of the standing bird, for checking its shape.
            for (i, k) in kinds.iter().enumerate() {
                s.animal(k, None, 3, DVec3::new(i as f64 * 6.0, 0.0, 0.0), 0.0);
            }
            s.run(2.0);
            for (i, k) in kinds.iter().enumerate() {
                let at = DVec3::new(i as f64 * 6.0, 0.0, 0.0);
                let l = length(k);
                let mid = at + DVec3::new(0.0, 0.3 * l, 0.0);
                for (tag, eye) in [
                    ("right", DVec3::new(2.2 * l, 0.0, 0.0)),
                    ("top", DVec3::new(0.0, 2.2 * l, 0.01)),
                    ("back", DVec3::new(0.0, 0.2 * l, 2.2 * l)),
                    ("front", DVec3::new(0.0, 0.2 * l, -2.2 * l)),
                ] {
                    s.shoot(&out.join(format!("{k}_view_{tag}.png")), mid + eye, mid);
                }
            }
        }
        "flight" | "glide" | "hover" => {
            let glide = mode == "glide";
            let mut birds = Vec::new();
            for (i, k) in kinds.iter().enumerate() {
                let at = DVec3::new(i as f64 * 8.0, 3.0, 0.0);
                let e = s.animal(k, None, 3, at, -90.0);
                birds.push(e);
            }
            s.run(0.5);
            for &e in &birds {
                s.set(e, "fly", 1.0);
                if glide {
                    s.set(e, "glide", 1.0);
                }
                if mode == "hover" {
                    s.set(e, "hover", 1.0);
                }
            }
            s.run(3.0);
            let frames = if glide { 1 } else { 6 };
            for f in 0..frames {
                for (i, k) in kinds.iter().enumerate() {
                    let b = engine_anim::build::bird::Bird::of_kind(k).unwrap();
                    let at = DVec3::new(i as f64 * 8.0, 3.0, 0.0);
                    let span = b.span() as f64;
                    let tag = if glide {
                        mode.clone()
                    } else {
                        format!("{mode}_{f}")
                    };
                    s.shoot(
                        &out.join(format!("{k}_{tag}_side.png")),
                        at + DVec3::new(0.35 * span, 0.25 * span, 1.6 * span),
                        at + DVec3::new(0.0, 0.0, 0.0),
                    );
                    s.shoot(
                        &out.join(format!("{k}_{tag}_below.png")),
                        at + DVec3::new(0.4 * span, -1.3 * span, 0.5 * span),
                        at + DVec3::new(0.0, 0.0, 0.0),
                    );
                    if glide {
                        s.shoot(
                            &out.join(format!("{k}_{tag}_above.png")),
                            at + DVec3::new(-0.3 * span, 1.4 * span, 0.6 * span),
                            at,
                        );
                    }
                }
                let hz = engine_anim::build::bird::Bird::of_kind(kinds[0])
                    .unwrap()
                    .wingbeat_hz(1.0) as f64;
                s.run(1.0 / hz / 6.0);
            }
        }
        "acts" => {
            let acts: [(&str, f64); 6] = [
                ("peck", 2.0),
                ("alert", 1.5),
                ("lie", 2.5),
                ("swim", 2.0),
                ("hover", 2.5),
                ("downed", 2.0),
            ];
            for (ai, (act, secs)) in acts.iter().enumerate() {
                let mut birds = Vec::new();
                for (i, k) in kinds.iter().enumerate() {
                    let y = if *act == "hover" { 2.0 } else { 0.0 };
                    let at = DVec3::new(i as f64 * 6.0, y, ai as f64 * 10.0);
                    birds.push(s.animal(k, None, 3, at, -60.0));
                }
                s.run(0.3);
                for &e in &birds {
                    if *act == "hover" {
                        s.set(e, "fly", 1.0);
                    }
                    s.set(e, act, 1.0);
                }
                s.run(*secs);
                for (i, k) in kinds.iter().enumerate() {
                    let y = if *act == "hover" { 2.0 } else { 0.0 };
                    let at = DVec3::new(i as f64 * 6.0, y, ai as f64 * 10.0);
                    let l = length(k);
                    s.shoot(
                        &out.join(format!("{k}_{act}.png")),
                        at + DVec3::new(l, 0.5 * l, -1.7 * l),
                        at + DVec3::new(0.0, 0.25 * l, 0.0),
                    );
                }
            }
        }
        "take_off" | "land" => {
            let mut birds = Vec::new();
            for (i, k) in kinds.iter().enumerate() {
                let at = DVec3::new(i as f64 * 8.0, 0.0, 0.0);
                birds.push(s.animal(k, None, 3, at, -90.0));
            }
            s.run(0.5);
            if mode == "land" {
                for &e in &birds {
                    s.set(e, "fly", 1.0);
                    s.set(e, "glide", 1.0);
                }
                s.run(3.0);
                for &e in &birds {
                    s.set(e, "fly", 0.0);
                }
            } else {
                for &e in &birds {
                    s.set(e, "fly", 1.0);
                }
            }
            for f in 0..8 {
                s.run(0.13);
                for (i, k) in kinds.iter().enumerate() {
                    let at = DVec3::new(i as f64 * 8.0, 0.0, 0.0);
                    let b = engine_anim::build::bird::Bird::of_kind(k).unwrap();
                    let span = b.span() as f64;
                    s.shoot(
                        &out.join(format!("{k}_{mode}_{f}.png")),
                        at + DVec3::new(0.2 * span, 0.35 * span, 1.5 * span),
                        at + DVec3::new(0.0, 0.25 * span, 0.0),
                    );
                }
            }
        }
        other => panic!("unknown mode {other}"),
    }
}
