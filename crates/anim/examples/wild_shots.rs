//! Renders the wild animals (deer, wolf, boar, rabbit, sheep, bear, rat, fox, goats) offscreen,
//! asked for as NPC AI asks.
//!
//! ```text
//! cargo run -p engine_anim --example wild_shots --release -- <lineup|close|actions|gaits|new|asked|fight|rat|fox|horses|goats> [out_dir] [width] [height] [only]
//! ```
//!
//! * `lineup`: a stag, a hind, a fawn, a wolf, a boar, a piglet and a rabbit side by side.
//! * `close`: each one close up, three-quarter on (`only`: a comma-separated list, as `stag,hind`).
//! * `actions`: the held poses and the one-shots (graze, lie, alert, rear, howl, fallen).
//! * `gaits`: frames of each one walking, trotting and running past (`only`: kinds, as `bear`).
//! * `new`: the sheep and the bear beside the boars NPC AI stood in for them, close up.
//! * `asked`: the sheep grazing and lying, the bear standing, huffing and slapping the
//!   ground, the wolf snarling, dragging and barking.
//! * `fight`: a wolf low before its lunge, and its bite gathered, open, snapped shut and shaking.
//! * `rat`: the cellar rat beside the rabbit that stood in for it, close up; then eating,
//!   rearing, washing its face and dead, and frames of it walking and galloping.
//! * `fox`: the red fox beside a wolf and close up; mousing, pointing, curled up and dead;
//!   its pounce frame by frame; frames of it walking, trotting and galloping.
//! * `horses`: the coats side by side (chestnut, bay, black, grey, dun), a pony and a
//!   Przewalski's wild horse, each close up too (waits for the imported horse when fetched).
//! * `goats`: the goat family (chamois, ibex, domestic goats and a kid) beside a red deer hind,
//!   each close up and its head; grazing, lying, alert, rearing; walking and galloping.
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
use engine_world::animation::{AnimationParams, AnimationTrigger, BodyRequest, SkeletonPose};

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

    fn trigger(&mut self, e: Entity, name: &str) {
        self.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    }

    fn at(&self, e: Entity) -> DVec3 {
        self.app.world.get::<Transform>(e).unwrap().translation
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

/// (name, kind, height, seed, how far the camera stands back, the height it looks at).
type Cast = (&'static str, &'static str, Option<f32>, u64, f64, f64);

const CAST: [Cast; 7] = [
    ("stag", "deer", Some(1.32), 7, 4.6, 0.95),
    ("hind", "deer", None, 3, 4.2, 0.85),
    ("fawn", "deer", Some(0.6), 5, 2.4, 0.45),
    ("wolf", "wolf", None, 4, 3.0, 0.55),
    ("boar", "boar", None, 6, 3.0, 0.5),
    ("piglet", "boar", Some(0.425), 8, 1.8, 0.28),
    ("rabbit", "rabbit", None, 2, 0.9, 0.13),
];

/// (shot, kind, height, param or trigger, is a trigger, when (s), back, look).
type Action = (
    &'static str,
    &'static str,
    Option<f32>,
    &'static str,
    bool,
    f64,
    f64,
    f64,
);

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "lineup".into());
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "wild_shots".into()));
    let width = args.next().and_then(|a| a.parse().ok()).unwrap_or(1280);
    let height = args.next().and_then(|a| a.parse().ok()).unwrap_or(720);
    let only = args.next();
    std::fs::create_dir_all(&out).expect("output directory");
    let mut s = stage(width, height);
    match mode.as_str() {
        "lineup" => {
            let xs = [-4.4, -2.5, -1.1, 0.3, 1.7, 3.1, 3.95];
            for (i, (_, kind, h, seed, ..)) in CAST.iter().enumerate() {
                s.animal(kind, *h, *seed, DVec3::new(xs[i], 0.0, 0.0), -90.0);
            }
            s.run(1.5);
            s.shoot(
                &out.join("lineup.png"),
                DVec3::new(-0.3, 1.3, 9.5),
                DVec3::new(-0.3, 0.6, 0.0),
            );
        }
        "close" => {
            for (i, (name, kind, h, seed, back, look)) in CAST.iter().enumerate() {
                if only
                    .as_ref()
                    .is_some_and(|o| !o.split(',').any(|n| n == *name))
                {
                    continue;
                }
                let at = DVec3::new(30.0 * i as f64, 0.0, 0.0);
                s.animal(kind, *h, *seed, at, -60.0);
                s.run(1.2);
                let eye = at + DVec3::new(back * 0.55, look * 1.25, back * 0.85);
                s.shoot(
                    &out.join(format!("close_{name}.png")),
                    eye,
                    at + DVec3::new(0.0, *look, 0.0),
                );
                let eye = at + DVec3::new(-back * 0.7, look * 1.1, -back * 0.55);
                s.shoot(
                    &out.join(format!("close_{name}_front.png")),
                    eye,
                    at + DVec3::new(0.0, look * 1.1, -0.2 * back / 4.0),
                );
            }
        }
        "actions" => {
            // (shot, kind, height, param or trigger, is a trigger, when (s), back, look)
            let shots: [Action; 11] = [
                ("deer_graze", "deer", None, "graze", false, 3.0, 4.2, 0.6),
                ("deer_lie", "deer", None, "lie", false, 3.0, 4.2, 0.5),
                ("deer_alert", "deer", None, "alert", false, 1.5, 4.2, 0.9),
                ("stag_rear", "deer", Some(1.32), "rear", true, 0.6, 5.0, 1.1),
                ("deer_downed", "deer", None, "downed", false, 2.5, 4.2, 0.3),
                ("wolf_howl", "wolf", None, "howl", true, 2.6, 3.0, 0.6),
                ("wolf_lie", "wolf", None, "lie", false, 3.0, 3.0, 0.35),
                ("boar_root", "boar", None, "graze", false, 2.2, 3.0, 0.4),
                ("boar_alert", "boar", None, "alert", false, 1.5, 3.0, 0.55),
                (
                    "rabbit_alert",
                    "rabbit",
                    None,
                    "alert",
                    false,
                    1.5,
                    0.9,
                    0.17,
                ),
                (
                    "rabbit_graze",
                    "rabbit",
                    None,
                    "graze",
                    false,
                    2.2,
                    0.9,
                    0.1,
                ),
            ];
            for (i, (name, kind, h, what, trigger, when, back, look)) in shots.iter().enumerate() {
                let at = DVec3::new(30.0 * i as f64, 0.0, 0.0);
                let e = s.animal(kind, *h, i as u64 + 1, at, -90.0);
                s.run(0.6);
                if *trigger {
                    s.trigger(e, what);
                } else {
                    s.set(e, what, 1.0);
                }
                s.run(*when);
                let eye = at + DVec3::new(back * 0.25, look + back * 0.12, *back);
                s.shoot(
                    &out.join(format!("{name}.png")),
                    eye,
                    at + DVec3::new(0.0, *look, 0.0),
                );
            }
        }
        "gaits" => {
            // (name, kind, speed m/s, back, look)
            let runs = [
                ("deer_walk", "deer", 1.0, 5.0, 0.8),
                ("deer_trot", "deer", 2.6, 5.0, 0.8),
                ("deer_gallop", "deer", 9.0, 6.0, 0.8),
                ("wolf_trot", "wolf", 2.8, 3.6, 0.5),
                ("wolf_gallop", "wolf", 10.0, 4.2, 0.5),
                ("boar_trot", "boar", 2.0, 3.6, 0.45),
                ("boar_gallop", "boar", 6.0, 4.0, 0.45),
                ("rabbit_hop", "rabbit", 0.6, 1.1, 0.12),
                ("rabbit_bound", "rabbit", 4.0, 1.6, 0.12),
                ("sheep_walk", "sheep", 0.9, 3.0, 0.4),
                ("sheep_trot", "sheep", 2.2, 3.2, 0.4),
                ("bear_walk", "bear", 1.2, 5.0, 0.6),
                ("bear_amble", "bear", 2.8, 5.2, 0.6),
                ("bear_gallop", "bear", 8.0, 6.0, 0.6),
            ];
            for (i, (name, kind, speed, back, look)) in runs.iter().enumerate() {
                if only
                    .as_deref()
                    .is_some_and(|o| !o.split(',').any(|k| k == *kind))
                {
                    continue;
                }
                let start = DVec3::new(40.0 * i as f64, 0.0, 0.0);
                // Running along −X, its right side to the camera... its left: facing −X.
                let e = s.animal(kind, None, i as u64 + 1, start, 90.0);
                let mut frames = 0;
                for f in 0..150 {
                    s.app.world.get_mut::<Transform>(e).unwrap().translation.x -= speed * STEP;
                    s.app.update();
                    if f >= 90 && f % 4 == 0 && frames < 8 {
                        let p = s.at(e);
                        let eye = p + DVec3::new(-0.15 * back, look + 0.1 * back, *back);
                        s.shoot(
                            &out.join(format!("{name}_{frames}.png")),
                            eye,
                            p + DVec3::new(0.0, *look, 0.0),
                        );
                        frames += 1;
                    }
                }
            }
        }
        "new" => {
            // The sheep and the bear NPC AI asked for, beside the stand-ins it had (a boar at
            // 0.95 and at 1.7), then each up close.
            let pairs: [(&str, &str, Option<f32>); 4] = [
                ("sheep_before", "boar", Some(0.85 * 0.95)),
                ("sheep", "sheep", None),
                ("bear_before", "boar", Some(0.85 * 1.7)),
                ("bear", "bear", None),
            ];
            for (i, (name, kind, h)) in pairs.iter().enumerate() {
                let at = DVec3::new(30.0 * i as f64, 0.0, 0.0);
                s.animal(kind, *h, 11 + i as u64, at, -60.0);
                s.run(1.2);
                let big = kind == &"bear" || name.starts_with("bear");
                let (back, look) = if big { (5.2, 0.8) } else { (3.2, 0.5) };
                s.shoot(
                    &out.join(format!("new_{name}.png")),
                    at + DVec3::new(back * 0.55, look * 1.25, back * 0.85),
                    at + DVec3::new(0.0, look, 0.0),
                );
                s.shoot(
                    &out.join(format!("new_{name}_front.png")),
                    at + DVec3::new(-back * 0.7, look * 1.1, -back * 0.55),
                    at + DVec3::new(0.0, look * 1.1, -0.05 * back),
                );
            }
        }
        "asked" => {
            // The poses and one-shots NPC AI asked for.
            let shots: [Action; 9] = [
                ("sheep_graze", "sheep", None, "graze", false, 3.0, 3.0, 0.4),
                ("sheep_lie", "sheep", None, "lie", false, 3.0, 3.0, 0.35),
                ("bear_stand", "bear", None, "stand", false, 2.2, 5.6, 1.1),
                ("bear_huff", "bear", None, "huff", true, 0.3, 5.0, 0.7),
                (
                    "bear_ground_slap",
                    "bear",
                    None,
                    "ground_slap",
                    true,
                    0.36,
                    5.0,
                    0.7,
                ),
                (
                    "bear_slap_down",
                    "bear",
                    None,
                    "ground_slap",
                    true,
                    0.55,
                    5.0,
                    0.7,
                ),
                ("wolf_snarl", "wolf", None, "snarl", false, 1.0, 2.6, 0.55),
                ("wolf_drag", "wolf", None, "drag", false, 1.2, 2.6, 0.45),
                ("wolf_bark", "wolf", None, "bark", true, 0.1, 2.6, 0.6),
            ];
            for (i, (name, kind, h, what, trigger, when, back, look)) in shots.iter().enumerate() {
                if only
                    .as_ref()
                    .is_some_and(|o| !o.split(',').any(|n| n == *name))
                {
                    continue;
                }
                let at = DVec3::new(30.0 * i as f64, 0.0, 0.0);
                let e = s.animal(kind, *h, i as u64 + 1, at, -90.0);
                s.run(0.6);
                if *trigger {
                    s.trigger(e, what);
                } else {
                    s.set(e, what, 1.0);
                }
                s.run(*when);
                let eye = at + DVec3::new(back * 0.35, look + back * 0.12, *back);
                s.shoot(
                    &out.join(format!("{name}.png")),
                    eye,
                    at + DVec3::new(0.0, *look, 0.0),
                );
            }
        }
        "fight" => {
            // The opening's wolf fight: the low tell before the lunge, and the bite in four
            // moments (gathered, the jaws wide in the air, snapped shut, the shake).
            let shots: [Action; 5] = [
                ("wolf_crouch", "wolf", None, "crouch", false, 1.0, 2.6, 0.4),
                (
                    "wolf_bite_gather",
                    "wolf",
                    None,
                    "attack_light",
                    true,
                    0.17,
                    2.6,
                    0.5,
                ),
                (
                    "wolf_bite_open",
                    "wolf",
                    None,
                    "attack_light",
                    true,
                    0.33,
                    2.6,
                    0.5,
                ),
                (
                    "wolf_bite_snap",
                    "wolf",
                    None,
                    "attack_light",
                    true,
                    0.42,
                    2.6,
                    0.5,
                ),
                (
                    "wolf_bite_shake",
                    "wolf",
                    None,
                    "attack_light",
                    true,
                    0.54,
                    2.6,
                    0.5,
                ),
            ];
            for (i, (name, kind, h, what, trigger, when, back, look)) in shots.iter().enumerate() {
                let at = DVec3::new(30.0 * i as f64, 0.0, 0.0);
                let e = s.animal(kind, *h, i as u64 + 1, at, -90.0);
                s.run(0.6);
                if *trigger {
                    s.trigger(e, what);
                } else {
                    s.set(e, what, 1.0);
                }
                s.run(*when);
                let eye = at + DVec3::new(back * 0.35, look + back * 0.12, *back);
                s.shoot(
                    &out.join(format!("{name}.png")),
                    eye,
                    at + DVec3::new(0.0, *look, 0.0),
                );
            }
        }
        "rat" => {
            // Close up, three-quarter on and from the front: the rabbit the quest stood in,
            // then the rat.
            for (i, (name, kind)) in [("rat_before", "rabbit"), ("rat", "rat")]
                .iter()
                .enumerate()
            {
                let at = DVec3::new(30.0 * i as f64, 0.0, 0.0);
                s.animal(kind, None, 21 + i as u64, at, -60.0);
                s.run(1.2);
                let (back, look) = if *kind == "rabbit" {
                    (1.15, 0.13)
                } else {
                    (0.62, 0.075)
                };
                s.shoot(
                    &out.join(format!("{name}.png")),
                    at + DVec3::new(back * 0.55, look * 2.0, back * 0.85),
                    at + DVec3::new(0.0, look, 0.0),
                );
                s.shoot(
                    &out.join(format!("{name}_front.png")),
                    at + DVec3::new(-back * 0.7, look * 1.6, -back * 0.55),
                    at + DVec3::new(0.0, look * 1.1, -0.02),
                );
            }
            let shots: [Action; 6] = [
                ("rat_eat", "rat", None, "graze", false, 2.0, 0.5, 0.08),
                ("rat_rear", "rat", None, "alert", false, 1.5, 0.55, 0.1),
                ("rat_groom", "rat", None, "groom", true, 0.62, 0.5, 0.08),
                (
                    "rat_groom_down",
                    "rat",
                    None,
                    "groom",
                    true,
                    0.84,
                    0.5,
                    0.08,
                ),
                ("rat_dead", "rat", None, "downed", false, 2.5, 0.5, 0.04),
                ("rat_lie", "rat", None, "lie", false, 3.0, 0.5, 0.05),
            ];
            for (i, (name, kind, h, what, trigger, when, back, look)) in shots.iter().enumerate() {
                let at = DVec3::new(30.0 * (i + 2) as f64, 0.0, 0.0);
                let e = s.animal(kind, *h, i as u64 + 1, at, -90.0);
                s.run(0.6);
                if *trigger {
                    s.trigger(e, what);
                } else {
                    s.set(e, what, 1.0);
                }
                s.run(*when);
                let eye = at + DVec3::new(back * 0.35, look + back * 0.12, *back);
                s.shoot(
                    &out.join(format!("{name}.png")),
                    eye,
                    at + DVec3::new(0.0, *look, 0.0),
                );
            }
            for (i, (name, speed)) in [("rat_walk", 0.2), ("rat_gallop", 1.6)].iter().enumerate() {
                let start = DVec3::new(300.0 + 40.0 * i as f64, 0.0, 0.0);
                let e = s.animal("rat", None, 31 + i as u64, start, 90.0);
                let mut frames = 0;
                for f in 0..150 {
                    s.app.world.get_mut::<Transform>(e).unwrap().translation.x -= speed * STEP;
                    s.app.update();
                    if f >= 90 && f % 3 == 0 && frames < 6 {
                        let p = s.at(e);
                        s.shoot(
                            &out.join(format!("{name}_{frames}.png")),
                            p + DVec3::new(-0.05, 0.12, 0.6),
                            p + DVec3::new(0.0, 0.05, 0.0),
                        );
                        frames += 1;
                    }
                }
            }
        }
        "horses" => {
            let asked: [(&str, &str, u64); 7] = [
                ("chestnut", "horse", 0),
                ("bay", "horse", 1),
                ("black", "horse", 2),
                ("grey", "horse", 4),
                ("dun", "konik", 0),
                ("pony", "pony", 1),
                ("wild", "wild_horse", 0),
            ];
            let mut horses = Vec::new();
            for (i, (_, kind, seed)) in asked.iter().enumerate() {
                let at = DVec3::new(i as f64 * 3.0, 0.0, 0.0);
                horses.push((s.animal(kind, None, *seed, at, -90.0), at));
            }
            // The imported horse loads off-frame, one coat at a time.
            for _ in 0..240 {
                s.run(0.5);
                let w = &s.app.world;
                if horses.iter().all(|(e, _)| {
                    w.get::<engine_anim::horse_model::AppliedHorseModel>(*e)
                        .is_some()
                }) {
                    break;
                }
            }
            s.run(1.0);
            let mid = DVec3::new(3.0 * 3.0, 0.9, 0.0);
            s.shoot(
                &out.join("horses_lineup.png"),
                mid + DVec3::new(0.0, 1.6, 19.5),
                mid,
            );
            for ((tag, _, _), (_, at)) in asked.iter().zip(&horses) {
                s.shoot(
                    &out.join(format!("horse_{tag}.png")),
                    *at + DVec3::new(-1.6, 1.4, 3.4),
                    *at + DVec3::new(0.0, 1.0, 0.0),
                );
            }
        }
        "fox" => {
            // Close up, three-quarter on and from the front, beside a wolf for scale.
            let at = DVec3::new(0.0, 0.0, 0.0);
            s.animal("fox", None, 41, at, -60.0);
            s.animal("wolf", None, 42, at + DVec3::new(-1.3, 0.0, -0.9), -60.0);
            s.run(1.2);
            s.shoot(
                &out.join("fox_wolf.png"),
                at + DVec3::new(1.5, 0.75, 2.6),
                at + DVec3::new(-0.6, 0.35, -0.4),
            );
            s.shoot(
                &out.join("fox.png"),
                at + DVec3::new(0.62, 0.42, 0.95),
                at + DVec3::new(0.0, 0.27, 0.0),
            );
            s.shoot(
                &out.join("fox_front.png"),
                at + DVec3::new(1.2, 0.45, -0.2),
                at + DVec3::new(0.1, 0.3, -0.05),
            );
            s.shoot(
                &out.join("fox_head.png"),
                at + DVec3::new(0.66, 0.47, -0.2),
                at + DVec3::new(0.3, 0.42, -0.15),
            );
            let shots: [Action; 4] = [
                ("fox_mousing", "fox", None, "graze", false, 2.0, 1.1, 0.2),
                ("fox_alert", "fox", None, "alert", false, 1.5, 1.1, 0.28),
                ("fox_curled", "fox", None, "lie", false, 3.0, 0.9, 0.08),
                ("fox_dead", "fox", None, "downed", false, 2.5, 1.0, 0.08),
            ];
            for (i, (name, kind, h, what, trigger, when, back, look)) in shots.iter().enumerate() {
                let at = DVec3::new(30.0 * (i + 2) as f64, 0.0, 0.0);
                let e = s.animal(kind, *h, i as u64 + 1, at, -90.0);
                s.run(0.6);
                if *trigger {
                    s.trigger(e, what);
                } else {
                    s.set(e, what, 1.0);
                }
                s.run(*when);
                let eye = at + DVec3::new(back * 0.35, look + back * 0.3, *back);
                s.shoot(
                    &out.join(format!("{name}.png")),
                    eye,
                    at + DVec3::new(0.0, *look, 0.0),
                );
                if *what == "lie" {
                    s.shoot(
                        &out.join(format!("{name}_above.png")),
                        at + DVec3::new(0.25, 1.1, 0.35),
                        at + DVec3::new(0.0, 0.05, 0.0),
                    );
                }
            }
            // The pounce, side on, frame by frame (in place: the mover carries it ahead).
            for (k, when) in [0.45, 1.15, 1.36, 1.56, 1.74, 1.9, 2.35, 2.75]
                .iter()
                .enumerate()
            {
                let at = DVec3::new(-40.0 - 18.0 * k as f64, 0.0, 0.0);
                let e = s.animal("fox", None, 51, at, -90.0);
                s.run(0.6);
                s.trigger(e, "pounce");
                s.run(*when);
                s.shoot(
                    &out.join(format!("fox_pounce_{k}.png")),
                    at + DVec3::new(0.0, 0.45, 2.3),
                    at + DVec3::new(0.0, 0.42, 0.0),
                );
            }
            for (i, (name, speed)) in [("fox_walk", 0.6), ("fox_trot", 1.8), ("fox_gallop", 8.0)]
                .iter()
                .enumerate()
            {
                let start = DVec3::new(60.0 + 40.0 * i as f64, 0.0, 40.0);
                let e = s.animal("fox", None, 61 + i as u64, start, 90.0);
                let mut frames = 0;
                for f in 0..150 {
                    s.app.world.get_mut::<Transform>(e).unwrap().translation.x -= speed * STEP;
                    s.app.update();
                    if f >= 90 && f % 3 == 0 && frames < 6 {
                        let p = s.at(e);
                        s.shoot(
                            &out.join(format!("{name}_{frames}.png")),
                            p + DVec3::new(-0.1, 0.4, 2.0),
                            p + DVec3::new(0.0, 0.25, 0.0),
                        );
                        frames += 1;
                    }
                }
            }
        }
        "goats" => {
            // The goat family side by side (head to +X), a red deer hind for scale; each
            // close up; their held poses and the rear; a goat walking and galloping.
            let cast: [(&str, &str, u64); 9] = [
                ("chamois", "chamois", 1),
                ("chamois_nanny", "chamois", 3),
                ("ibex_billy", "ibex", 1),
                ("ibex_nanny", "ibex", 3),
                ("goat_white_billy", "goat", 4),
                ("goat_brown", "goat", 5),
                ("goat_black", "goat", 13),
                ("goat_alpine", "goat", 8),
                ("kid", "kid", 6),
            ];
            let mut goats = Vec::new();
            for (i, (_, kind, seed)) in cast.iter().enumerate() {
                let at = DVec3::new(i as f64 * 1.5, 0.0, 0.0);
                goats.push((s.animal(kind, None, *seed, at, -90.0), at));
            }
            s.animal("deer", None, 3, DVec3::new(-2.2, 0.0, 0.0), -90.0);
            s.run(1.2);
            let mid = DVec3::new(5.2, 0.6, 0.0);
            s.shoot(
                &out.join("goats_lineup.png"),
                mid + DVec3::new(0.0, 1.0, 16.5),
                mid,
            );
            for ((tag, _, _), (e, at)) in cast.iter().zip(&goats) {
                // Framed on the head where it is now (model space, the head to +X).
                let head = {
                    let p = s.app.world.get::<SkeletonPose>(*e).expect("a pose");
                    let h = p.bones[p.index_of("head").expect("a head")].translation;
                    DVec3::new(-h.z as f64, h.y as f64, h.x as f64)
                };
                let size = head.y;
                s.shoot(
                    &out.join(format!("{tag}.png")),
                    *at + DVec3::new(1.6, 1.0, 2.3) * size,
                    *at + DVec3::new(0.15, 0.62, 0.0) * size,
                );
                s.shoot(
                    &out.join(format!("{tag}_head.png")),
                    *at + head + DVec3::new(0.75, 0.12, 0.75) * size,
                    *at + head + DVec3::new(0.05, -0.06, 0.0) * size,
                );
            }
            let shots: [Action; 6] = [
                ("goat_grazing", "goat", None, "graze", false, 2.6, 2.2, 0.35),
                ("goat_lying", "goat", None, "lie", false, 3.0, 2.0, 0.3),
                ("goat_alert", "goat", None, "alert", false, 1.5, 2.2, 0.6),
                ("goat_rear", "goat", None, "rear", true, 0.6, 2.6, 0.75),
                ("ibex_rear", "ibex", None, "rear", true, 0.6, 3.0, 0.85),
                (
                    "chamois_alert",
                    "chamois",
                    None,
                    "alert",
                    false,
                    1.5,
                    2.2,
                    0.6,
                ),
            ];
            for (i, (name, kind, h, what, trigger, when, back, look)) in shots.iter().enumerate() {
                let at = DVec3::new(25.0 * (i + 1) as f64, 0.0, -40.0);
                let e = s.animal(kind, *h, 1, at, -90.0);
                s.run(0.6);
                if *trigger {
                    s.trigger(e, what);
                } else {
                    s.set(e, what, 1.0);
                }
                s.run(*when);
                let eye = at + DVec3::new(back * 0.35, look + back * 0.2, *back);
                s.shoot(
                    &out.join(format!("{name}.png")),
                    eye,
                    at + DVec3::new(0.0, *look, 0.0),
                );
            }
            for (i, (name, speed)) in [("goat_walk", 0.8), ("goat_gallop", 6.0)]
                .iter()
                .enumerate()
            {
                let start = DVec3::new(60.0 + 40.0 * i as f64, 0.0, 40.0);
                let e = s.animal("goat", None, 4, start, 90.0);
                let mut frames = 0;
                for f in 0..150 {
                    s.app.world.get_mut::<Transform>(e).unwrap().translation.x -= speed * STEP;
                    s.app.update();
                    if f >= 90 && f % 3 == 0 && frames < 6 {
                        let p = s.at(e);
                        s.shoot(
                            &out.join(format!("{name}_{frames}.png")),
                            p + DVec3::new(-0.1, 0.7, 3.2),
                            p + DVec3::new(0.0, 0.5, 0.0),
                        );
                        frames += 1;
                    }
                }
            }
        }
        other => eprintln!("unknown mode {other}"),
    }
}
