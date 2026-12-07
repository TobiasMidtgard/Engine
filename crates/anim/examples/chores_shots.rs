//! Renders villagers at their spots, offscreen: sitting on a chair, asleep in bed, at an
//! anvil, hoeing a field, leaning on a wall and climbing a ladder, each driven by the spot
//! parameters NPC schedules set (`sit`, `sleep`, `hammer`, `hoe`, `lean`, `climb`).
//!
//! ```text
//! cargo run -p engine_anim --example chores_shots --release -- <yard|close|film|loaded|sizes> [out_dir] [width] [height] [off]
//! ```
//!
//! * `yard`: the yard in two halves (`yard_a`, `yard_b`), the people at work (`off`: the parameters left down, as before
//!   the clips existed).
//! * `close`: each spot close up through its clip (`sit_0..`, `bed_0..`, ...).
//! * `loaded`: the people made with their spot parameters already up (a villager loaded or
//!   time-skipped into bed), a fifth of a second later (`loaded_a`, `loaded_b`).
//! * `sizes`: a short build (the stock person's joints at 0.8, `BUILD=0.8`, the default) or a
//!   tall one (`BUILD=1.18`) seated, asleep and kneeling, as character creator bodies fit the
//!   skeleton (`sizes_short`, `sizes_tall`; `off` names them `_before`).
//! * `film`: frames at 30 fps (`film_000.png`..) panning along the yard while the people
//!   take their spots, work, and leave them.
//!
//! Needs a GPU or a software Vulkan driver (lavapipe). Time runs in fixed 1/60 s steps.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{
    ANVIL_FACE, LADDER_RISE, MATTRESS_HEIGHT, RUNG_AHEAD, RUNG_SPACING, SEAT_BACK, SEAT_HEIGHT,
    WALL_BEHIND,
};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::renderer::Renderer;
use engine_render::{RenderDisabled, capture_now};
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::locomotion::MoveIntent;

const STEP: f64 = 1.0 / 60.0;
/// The stations along x: chair, bed, anvil, field, wall, ladder.
const STATIONS: [(&str, &str, f64); 6] = [
    ("sit", "sit", -6.5),
    ("bed", "sleep", -3.9),
    ("anvil", "hammer", -1.3),
    ("field", "hoe", 1.3),
    ("wall", "lean", 3.9),
    ("ladder", "climb", 6.5),
];
const LADDER_TOP: f64 = 2.7;

struct Stage {
    app: App,
    camera: Entity,
    parked: Option<Renderer>,
    once: bool,
}

fn part(w: &mut World, at: DVec3, shape: Shape, material: StandardMaterial, r: Quat) {
    let t = Transform::from_translation(at).with_rotation(r);
    w.spawn((
        t,
        GlobalTransform::from(t),
        MeshRenderer::new(shape, material),
    ));
}

fn cuboid(w: &mut World, at: DVec3, size: [f32; 3], material: StandardMaterial) {
    part(w, at, Shape::Cuboid { size }, material, Quat::IDENTITY);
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
        Transform::default().looking_at(DVec3::new(-0.35, -0.6, 0.7), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [600.0, 600.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x6f6a52).with_roughness(0.95),
        ),
    ));
    let wood = || StandardMaterial::hex(0x7a5a3a).with_roughness(0.75);
    let dark = || StandardMaterial::hex(0x4e3a28).with_roughness(0.8);
    // Chair: the seat's middle SEAT_BACK behind the spot.
    let x = STATIONS[0].2;
    let seat = DVec3::new(x, SEAT_HEIGHT as f64, SEAT_BACK as f64);
    cuboid(w, seat - DVec3::Y * 0.02, [0.46, 0.04, 0.42], wood());
    for (dx, dz) in [(-0.2, -0.18), (0.2, -0.18), (-0.2, 0.18), (0.2, 0.18)] {
        let h = SEAT_HEIGHT as f64 - 0.04;
        cuboid(
            w,
            DVec3::new(x + dx, h * 0.5, seat.z + dz),
            [0.04, h as f32, 0.04],
            dark(),
        );
    }
    cuboid(
        w,
        DVec3::new(x, 0.7, seat.z + 0.2),
        [0.46, 0.5, 0.03],
        wood(),
    );
    // Bed along z, the hips over the spot, the head toward +Z.
    let x = STATIONS[1].2;
    let m = MATTRESS_HEIGHT as f64;
    cuboid(
        w,
        DVec3::new(x, m * 0.5 - 0.06, 0.0),
        [0.95, (m - 0.12) as f32, 2.05],
        dark(),
    );
    cuboid(
        w,
        DVec3::new(x, m - 0.08, 0.0),
        [0.9, 0.16, 2.0],
        StandardMaterial::hex(0xd8d2c2).with_roughness(0.9),
    );
    cuboid(
        w,
        DVec3::new(x, m + 0.05, 0.78),
        [0.6, 0.1, 0.34],
        StandardMaterial::hex(0xeeeae0).with_roughness(0.9),
    );
    cuboid(w, DVec3::new(x, 0.55, 1.04), [0.95, 1.1, 0.06], wood());
    // Anvil on a stump.
    let x = STATIONS[2].2;
    let face = DVec3::new(x, 0.0, 0.0) + ANVIL_FACE.as_dvec3();
    let iron = || {
        StandardMaterial::hex(0x2f3033)
            .with_metallic(1.0)
            .with_roughness(0.45)
    };
    cuboid(w, face - DVec3::Y * 0.06, [0.5, 0.12, 0.16], iron());
    cuboid(w, face - DVec3::Y * 0.2, [0.22, 0.18, 0.12], iron());
    part(
        w,
        DVec3::new(face.x, (face.y - 0.29) * 0.5, face.z),
        Shape::Cylinder {
            radius: 0.22,
            height: (face.y - 0.29) as f32,
            segments: 20,
        },
        dark(),
        Quat::IDENTITY,
    );
    // Glowing work on the face.
    cuboid(
        w,
        face + DVec3::new(-0.05, 0.012, 0.0),
        [0.2, 0.025, 0.035],
        StandardMaterial::hex(0xff7a1a).with_emissive([1.0, 0.35, 0.05], 6.0),
    );
    // Field: tilled earth with furrows across.
    let x = STATIONS[3].2;
    let earth = || StandardMaterial::hex(0x4a3524).with_roughness(1.0);
    cuboid(w, DVec3::new(x, 0.01, -1.2), [1.8, 0.02, 3.0], earth());
    for i in 0..8 {
        cuboid(
            w,
            DVec3::new(x, 0.03, -0.1 - 0.35 * i as f64),
            [1.8, 0.05, 0.12],
            earth(),
        );
    }
    // Wall behind the leaner.
    let x = STATIONS[4].2;
    cuboid(
        w,
        DVec3::new(x, 1.1, WALL_BEHIND as f64 + 0.15),
        [2.2, 2.2, 0.3],
        StandardMaterial::hex(0x9c958a).with_roughness(0.9),
    );
    // Ladder up to a loft.
    let x = STATIONS[5].2;
    let z = -(RUNG_AHEAD as f64);
    for side in [-1.0, 1.0] {
        cuboid(
            w,
            DVec3::new(x + 0.22 * side, 1.7, z),
            [0.05, 3.4, 0.06],
            wood(),
        );
    }
    let mut y = RUNG_SPACING as f64;
    while y < 3.3 {
        part(
            w,
            DVec3::new(x, y, z),
            Shape::Cylinder {
                radius: 0.018,
                height: 0.44,
                segments: 8,
            },
            wood(),
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        );
        y += RUNG_SPACING as f64;
    }
    cuboid(
        w,
        DVec3::new(x, LADDER_TOP - 0.05, z - 1.2),
        [2.0, 0.1, 2.0],
        dark(),
    );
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

    fn person(&mut self, at: DVec3, seed: u64) -> Entity {
        let t = Transform::from_translation(at);
        self.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                BodyRequest::human(seed),
                AnimationParams::default(),
                MoveIntent::default(),
            ))
            .id()
    }

    fn set(&mut self, e: Entity, param: &str, value: f32) {
        self.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(param, value);
    }

    fn rise(&mut self, e: Entity, dy: f64) {
        let mut t = self.app.world.get_mut::<Transform>(e).unwrap();
        t.translation.y = (t.translation.y + dy).clamp(0.0, LADDER_TOP);
    }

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

/// Run `secs`, the climber going up at the ladder's pace while it climbs.
fn run(s: &mut Stage, people: &[Entity], climbing: &mut f64, secs: f64) {
    for _ in 0..(secs / STEP).round() as usize {
        if *climbing != 0.0 {
            let dy = *climbing * STEP;
            s.rise(people[5], dy);
        }
        s.app.update();
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "yard".into());
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "chores_shots".into()));
    let width = args.next().and_then(|a| a.parse().ok()).unwrap_or(2560);
    let height = args.next().and_then(|a| a.parse().ok()).unwrap_or(1440);
    let off = args.next().is_some_and(|a| a == "off");
    std::fs::create_dir_all(&out).expect("output directory");
    let mut s = stage(width, height);
    let people: Vec<Entity> = STATIONS
        .iter()
        .enumerate()
        .map(|(i, &(_, _, x))| s.person(DVec3::new(x, 0.0, 0.0), 31 + i as u64))
        .collect();
    if mode == "loaded" {
        // Loaded mid-evening: everyone's spot parameter is already up when the body is made.
        for (i, &(_, param, _)) in STATIONS.iter().enumerate().take(5) {
            s.set(people[i], param, 1.0);
        }
        s.ready();
        let mut climbing = 0.0;
        run(&mut s, &people, &mut climbing, 0.2);
        let when = if off { "before" } else { "after" };
        for (half, x) in [("a", -3.9), ("b", 3.9)] {
            s.shoot(
                &out.join(format!("loaded_{half}_{when}.png")),
                DVec3::new(x + 0.3, 1.9, -7.4),
                DVec3::new(x, 0.95, 0.0),
            );
        }
        return;
    }
    if mode == "sizes" {
        // Generated people on the stock skeleton, fitted to the build as a character creator
        // body fits it: one on the chair, one in bed, one kneeling in prayer.
        for &e in &people[..3] {
            s.app
                .world
                .entity_mut(e)
                .insert(BodyRequest::human(31).with_model("anim/characters/unfetched.glb"));
        }
        s.ready();
        let stock = engine_anim::build::humanoid::skeleton();
        let k: f32 = std::env::var("BUILD")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.8);
        let fit = engine_world::character::BodyFit {
            names: stock.names.to_vec(),
            parents: stock.parents.to_vec(),
            rest: stock
                .rest_model
                .iter()
                .map(|x| engine_world::animation::BonePose {
                    translation: x.t * k,
                    rotation: x.r,
                    scale: Vec3::ONE,
                })
                .collect(),
            height: 1.75 * k,
        };
        for &e in &people[..3] {
            s.app.world.entity_mut(e).insert(fit.clone());
        }
        s.run_idle();
        s.set(people[0], "sit", 1.0);
        s.set(people[1], "sleep", 1.0);
        s.set(people[2], "pray", 1.0);
        let mut climbing = 0.0;
        run(&mut s, &people, &mut climbing, 5.0);
        let size = if k < 1.0 { "short" } else { "tall" };
        let when = if off { "_before" } else { "" };
        s.shoot(
            &out.join(format!("sizes_{size}{when}.png")),
            DVec3::new(-3.7, 1.7, -6.6),
            DVec3::new(-3.9, 0.55, 0.1),
        );
        return;
    }
    s.ready();
    s.run_idle();
    let mut climbing = 0.0;
    let up = LADDER_RISE as f64 * 1.3;
    let start = |s: &mut Stage, climbing: &mut f64| {
        for (i, &(_, param, _)) in STATIONS.iter().enumerate() {
            s.set(people[i], param, 1.0);
        }
        *climbing = up;
    };
    match mode.as_str() {
        "yard" => {
            if !off {
                start(&mut s, &mut climbing);
            }
            // The climber sets off later, to be a step or three up the ladder.
            climbing = 0.0;
            run(&mut s, &people, &mut climbing, 2.0);
            if off {
                s.set(people[5], "climb", 0.0);
            }
            climbing = up;
            run(&mut s, &people, &mut climbing, 2.6);
            let when = if off { "before" } else { "after" };
            // Two halves: chair, bed and anvil; field, wall and ladder.
            for (half, x) in [("a", -3.9), ("b", 3.9)] {
                s.shoot(
                    &out.join(format!("yard_{half}_{when}.png")),
                    DVec3::new(x + 0.3, 1.9, -7.4),
                    DVec3::new(x, 0.95, 0.0),
                );
            }
        }
        "close" => {
            start(&mut s, &mut climbing);
            // Each station from its own side, at several moments.
            let views: [(DVec3, DVec3); 6] = [
                (DVec3::new(-2.4, 1.3, -2.2), DVec3::new(0.0, 0.7, 0.1)),
                (DVec3::new(-2.2, 2.0, -1.6), DVec3::new(0.0, 0.6, 0.1)),
                (DVec3::new(-2.5, 1.3, -1.0), DVec3::new(0.0, 1.0, -0.25)),
                (DVec3::new(2.4, 1.4, -2.4), DVec3::new(0.0, 0.8, -0.5)),
                (DVec3::new(1.6, 1.4, -2.6), DVec3::new(0.0, 1.0, 0.0)),
                (DVec3::new(2.6, 1.2, 1.8), DVec3::new(0.0, 1.0, -0.1)),
            ];
            let mut t = 0.0;
            for (k, at) in [0.5, 1.2, 2.6, 3.3, 3.6, 4.0].into_iter().enumerate() {
                run(&mut s, &people, &mut climbing, at - t);
                t = at;
                for (i, &(name, _, x)) in STATIONS.iter().enumerate() {
                    let p = DVec3::new(x, 0.0, 0.0);
                    let lift = if i == 5 {
                        s.app
                            .world
                            .get::<Transform>(people[5])
                            .unwrap()
                            .translation
                            .y
                    } else {
                        0.0
                    };
                    let (eye, target) = views[i];
                    let lift = DVec3::Y * lift;
                    s.shoot(
                        &out.join(format!("{name}_{k}.png")),
                        p + eye + lift,
                        p + target + lift,
                    );
                }
            }
        }
        "film" => {
            s.once = true;
            run(&mut s, &people, &mut climbing, 0.5);
            let frames = (14.0 / STEP) as usize;
            for f in 0..frames {
                let t = f as f64 * STEP;
                if f == (0.5 / STEP) as usize {
                    start(&mut s, &mut climbing);
                }
                if f == (11.0 / STEP) as usize {
                    for (i, &(_, param, _)) in STATIONS.iter().enumerate() {
                        s.set(people[i], param, 0.0);
                    }
                    climbing = 0.0;
                }
                run(&mut s, &people, &mut climbing, STEP);
                if f % 2 == 0 {
                    let x = -6.5 + 13.0 * (t / 14.0);
                    s.shoot(
                        &out.join(format!("film_{:03}.png", f / 2)),
                        DVec3::new(x - 0.8, 2.0, -5.2),
                        DVec3::new(x, 0.9, 0.0),
                    );
                }
            }
        }
        other => panic!("unknown mode {other}"),
    }
}

impl Stage {
    fn run_idle(&mut self) {
        for _ in 0..(0.5 / STEP) as usize {
            self.app.update();
        }
    }
}
