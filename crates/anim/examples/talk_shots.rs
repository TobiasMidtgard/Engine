//! Renders the RPG's people, offscreen: talking (lip sync, moods, gestures, the conversation
//! camera), first person with a body, casting, the badly hurt (slumped by a fire, an arm
//! in a sling, a lame leg), people in lamplight, NPC acts (giving up, a bucket carried
//! and thrown at a fire, a war cry, a leap from hiding), and villagers at work (a cook at the
//! hearth, chopping at a bench, a tankard polished behind a counter, a stall-keeper calling,
//! prayer at an altar, a watchman at his post), a greeting wave, kneeling by the dead with a
//! hand on the body, and Kit Fenn's death (in with a bolt in his
//! side, holding it, then dying slumped by the fire), and the tavern burning (out through
//! the smoke coughing, watching aghast, hauling water up the well), and the Burnt Mill's gang breaking
//! (a lookout keeping watch, bandits running scared, one cowering), and a wolf bite bound
//! with a bandage.
//!
//! ```text
//! cargo run -p engine_anim --example talk_shots --release -- <talk|fp|cast|hurt|lamp|limp_film|wave|mourn|acts|trades|kit|fire|mill|moods|hands|bandage> [out_dir] [width] [height] [off]
//! ```
//!
//! `off` takes the same shots with the new behaviour left out (no line said, no first
//! person view, no cast trigger, the hurt parameters down), as before it existed. Needs a
//! GPU or a software Vulkan driver (lavapipe). Time runs in fixed 1/60 s steps.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{
    AFRAID, AGHAST, AGHAST_WATCHING, BANDAGE, BANDAGE_TIED, BENCH_AHEAD, BENCH_HEIGHT, CARRY,
    CAST_ONE_HAND, CAST_RELEASE, CAST_TWO_HAND, CHANNELING_PARAM, CHOP, CLUTCH, COOK, COUGH,
    COUGHS, COUNTER_HEIGHT, COWER, DRAW_WATER, DRAWING_WATER, DYING, DYING_SLUMPED, LAME,
    LAST_BREATH, LOOKOUT, MOURN, POT, PRAY, SELL, SERVE, SHOUT, SLING, SLUMP_BACK, SLUMPED, SMOKE,
    SPRING, STALL_EDGE, SURRENDER, TALK_GESTURE, TALK_GESTURE_KIND, THROW, THROW_RELEASE, WATCH,
    WAVE, WEAPON_DROP,
};
use engine_anim::first_person::FirstPersonView;
use engine_anim::talk::ConversationCamera;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::renderer::Renderer;
use engine_render::{RenderDisabled, capture_now};
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, AnimationTrigger, BodyRequest, SkeletonPose};
use engine_world::locomotion::MoveIntent;
use engine_world::speech::SpokenLine;

const STEP: f64 = 1.0 / 60.0;

struct Stage {
    app: App,
    camera: Entity,
    parked: Option<Renderer>,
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
            illuminance: 80_000.0,
            ..Default::default()
        },
        Transform::default().looking_at(DVec3::new(-0.45, -0.55, -0.7), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [600.0, 600.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x5f6a3e).with_roughness(0.95),
        ),
    ));
    let camera = w
        .spawn((
            Camera::perspective(32.0),
            Transform::from_xyz(0.0, 1.6, 4.0).looking_at(DVec3::new(0.0, 1.4, 0.0), Vec3::Y),
        ))
        .id();
    Stage {
        app,
        camera,
        parked: None,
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
        self.run(0.5);
    }

    fn person(&mut self, at: DVec3, yaw: f32, seed: u64) -> Entity {
        let t = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw));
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

    fn say(&mut self, who: Entity, text: &str, to: Entity, mood: &str) {
        self.app.world.write_message(SpokenLine {
            to: Some(to),
            mood: mood.into(),
            ..SpokenLine::new(who, "", text)
        });
    }

    fn trigger(&mut self, e: Entity, name: &str) {
        self.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    }

    fn run(&mut self, secs: f64) {
        for _ in 0..(secs / STEP).round() as usize {
            self.app.update();
        }
    }

    /// Run `secs` with each walker going along −Z (its own facing) at its own speed.
    fn go(&mut self, walkers: &[(Entity, f64)], secs: f64) {
        for _ in 0..(secs / STEP).round() as usize {
            for &(e, speed) in walkers {
                let mut t = self.app.world.get_mut::<Transform>(e).unwrap();
                let fwd = (t.rotation * Vec3::NEG_Z).as_dvec3();
                t.translation += fwd * speed * STEP;
            }
            self.app.update();
        }
    }

    /// Run `secs` with `walkers` going along −Z at `speed` (their own facing).
    fn walk(&mut self, walkers: &[Entity], speed: f64, secs: f64) {
        for _ in 0..(secs / STEP).round() as usize {
            for &e in walkers {
                let mut t = self.app.world.get_mut::<Transform>(e).unwrap();
                let fwd = (t.rotation * Vec3::NEG_Z).as_dvec3();
                t.translation += fwd * speed * STEP;
            }
            self.app.update();
        }
    }

    fn head(&self, e: Entity) -> DVec3 {
        let p = self.app.world.get::<SkeletonPose>(e).expect("a pose");
        let g = self.app.world.get::<GlobalTransform>(e).unwrap();
        p.bone_world(g, p.index_of("head").unwrap()).unwrap().0
    }

    fn capture(&mut self, path: &std::path::Path) {
        let w = &mut self.app.world;
        w.remove_resource::<RenderDisabled>();
        if let Some(r) = self.parked.take() {
            w.insert_resource(r);
        }
        for take in 0..2 {
            match capture_now(w, path) {
                Ok(_) if take == 1 => println!("{}", path.display()),
                Ok(_) => {}
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        }
        self.parked = w.remove_resource::<Renderer>();
        w.insert_resource(RenderDisabled("parked between shots".into()));
    }

    fn shoot(&mut self, path: &std::path::Path, eye: DVec3, target: DVec3) {
        let t = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        self.app
            .world
            .entity_mut(self.camera)
            .insert((t, GlobalTransform::from(t)));
        self.capture(path);
    }

    /// Where the camera is now (as a system put it), shot as it is.
    fn shoot_as_is(&mut self, path: &std::path::Path) {
        let t = *self.app.world.get::<Transform>(self.camera).unwrap();
        self.app
            .world
            .entity_mut(self.camera)
            .insert(GlobalTransform::from(t));
        self.capture(path);
    }

    fn fov(&mut self, deg: f32) {
        if let Some(mut c) = self.app.world.get_mut::<Camera>(self.camera)
            && let Projection::Perspective { fov_y_deg, .. } = &mut c.projection
        {
            *fov_y_deg = deg;
        }
    }
}

/// A campfire: stones round glowing embers, and a log to sit against.
fn campfire(w: &mut World, at: DVec3) {
    let stone = || StandardMaterial::hex(0x6d6a64).with_roughness(0.9);
    for i in 0..9 {
        let a = i as f64 / 9.0 * std::f64::consts::TAU;
        part(
            w,
            at + DVec3::new(0.32 * a.cos(), 0.05, 0.32 * a.sin()),
            Shape::Sphere {
                radius: 0.08,
                segments: 10,
            },
            stone(),
            Quat::IDENTITY,
        );
    }
    let ember = StandardMaterial::hex(0xff6a10).with_emissive([1.0, 0.32, 0.05], 12.0);
    cuboid(w, at + DVec3::Y * 0.04, [0.34, 0.06, 0.3], ember);
    let flame = StandardMaterial::hex(0xffb040).with_emissive([1.0, 0.6, 0.15], 20.0);
    part(
        w,
        at + DVec3::Y * 0.2,
        Shape::Cylinder {
            radius: 0.08,
            height: 0.28,
            segments: 10,
        },
        flame,
        Quat::IDENTITY,
    );
    w.spawn((
        PointLight {
            intensity_lm: 2500.0,
            color: [1.0, 0.6, 0.3],
            range: 8.0,
            ..Default::default()
        },
        Transform::from_translation(at + DVec3::Y * 0.4),
    ));
}

fn log(w: &mut World, at: DVec3, along_x: bool) {
    let r = if along_x {
        Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
    } else {
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
    };
    part(
        w,
        at,
        Shape::Cylinder {
            radius: 0.2,
            height: 1.8,
            segments: 16,
        },
        StandardMaterial::hex(0x5a4330).with_roughness(0.85),
        r,
    );
}

/// A burning house front: charred timbers, the door and windows glowing, flames along the
/// roof and smoke over it, lit orange.
fn burning(w: &mut World, at: DVec3) {
    let timber = StandardMaterial::hex(0x2c2119).with_roughness(0.9);
    cuboid(w, at + DVec3::new(0.0, 2.0, 0.0), [10.0, 4.0, 0.4], timber);
    for x in [-4.6, -1.6, 1.6, 4.6] {
        cuboid(w, at + DVec3::new(x, 2.0, 0.25), [0.3, 4.0, 0.2], timber);
    }
    let glow = StandardMaterial::hex(0xff7a20).with_emissive([1.0, 0.42, 0.08], 0.18);
    cuboid(w, at + DVec3::new(0.0, 1.1, 0.22), [1.2, 2.2, 0.05], glow);
    for x in [-3.0, 3.0] {
        cuboid(w, at + DVec3::new(x, 2.2, 0.22), [1.0, 0.8, 0.05], glow);
    }
    // Flames: tall glowing tongues, hotter low down.
    let tongue = |w: &mut World, at: DVec3, r: f32, h: f32, hot: bool| {
        let m = if hot {
            StandardMaterial::hex(0xffc060).with_emissive([1.0, 0.62, 0.22], 0.35)
        } else {
            StandardMaterial::hex(0xff7a18).with_emissive([1.0, 0.34, 0.05], 0.22)
        };
        let t = Transform::from_translation(at).with_scale(Vec3::new(1.0, h / r, 0.7));
        w.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: r,
                    segments: 14,
                },
                m,
            ),
        ));
    };
    for i in 0..17 {
        let x = -4.6 + i as f64 * 0.575;
        let f = ((i * 7 + 3) % 5) as f32 / 4.0;
        let h = 0.7 + 0.9 * f;
        tongue(
            w,
            at + DVec3::new(x, 4.0 + h as f64 * 0.6, 0.1),
            0.3,
            h,
            false,
        );
        tongue(
            w,
            at + DVec3::new(x + 0.2, 4.0 + h as f64 * 0.3, 0.25),
            0.2,
            h * 0.5,
            true,
        );
    }
    for x in [-3.0, 0.0, 3.0] {
        let y = if x == 0.0 { 2.3 } else { 2.75 };
        tongue(w, at + DVec3::new(x, y, 0.32), 0.28, 0.7, false);
        tongue(w, at + DVec3::new(x, y - 0.2, 0.36), 0.18, 0.4, true);
    }
    let smoke = StandardMaterial::hex(0x2a2826).with_roughness(1.0);
    for (x, y, r) in [
        (-3.0, 6.6, 1.6),
        (0.2, 7.2, 2.0),
        (3.2, 6.8, 1.7),
        (1.4, 8.6, 2.2),
    ] {
        part(
            w,
            at + DVec3::new(x, y, -0.8),
            Shape::Sphere {
                radius: r,
                segments: 16,
            },
            smoke,
            Quat::IDENTITY,
        );
    }
    for (x, y) in [(-3.0, 3.0), (0.0, 1.8), (3.0, 3.0), (0.0, 4.6)] {
        w.spawn((
            PointLight {
                intensity_lm: 14_000.0,
                color: [1.0, 0.5, 0.18],
                range: 22.0,
                ..Default::default()
            },
            Transform::from_translation(at + DVec3::new(x, y, 1.2)),
        ));
    }
}

/// A well before `drawer` (who faces −Z): a stone ring, two posts, a crossbar and the rope.
fn well(w: &mut World, drawer: DVec3) {
    let c = drawer + DVec3::new(0.0, 0.0, -0.8);
    let stone = StandardMaterial::hex(0x77736a).with_roughness(0.95);
    part(
        w,
        c + DVec3::Y * 0.37,
        Shape::Cylinder {
            radius: 0.46,
            height: 0.74,
            segments: 20,
        },
        stone,
        Quat::IDENTITY,
    );
    part(
        w,
        c + DVec3::Y * 0.38,
        Shape::Cylinder {
            radius: 0.36,
            height: 0.75,
            segments: 20,
        },
        StandardMaterial::hex(0x0c0b0a).with_roughness(1.0),
        Quat::IDENTITY,
    );
    let wood = StandardMaterial::hex(0x5a4330).with_roughness(0.85);
    let bar = drawer.z - 0.42;
    for x in [-0.6, 0.6] {
        cuboid(
            w,
            DVec3::new(drawer.x + x, 1.05, bar),
            [0.1, 2.1, 0.1],
            wood,
        );
    }
    cuboid(w, DVec3::new(drawer.x, 2.07, bar), [1.32, 0.1, 0.1], wood);
    part(
        w,
        DVec3::new(drawer.x, 1.35, bar),
        Shape::Cylinder {
            radius: 0.012,
            height: 1.4,
            segments: 6,
        },
        StandardMaterial::hex(0x9c8459).with_roughness(0.9),
        Quat::IDENTITY,
    );
}

/// The mill yard: a horse trough, flour sacks, a tent and a cold fire.
fn yard(w: &mut World) {
    let wood = StandardMaterial::hex(0x4f3a28).with_roughness(0.9);
    // The trough the lookout watches, ahead of her.
    cuboid(w, DVec3::new(4.0, 0.3, -4.2), [2.2, 0.6, 0.7], wood);
    cuboid(
        w,
        DVec3::new(4.0, 0.58, -4.2),
        [2.0, 0.04, 0.5],
        StandardMaterial::hex(0x2d4a52).with_roughness(0.1),
    );
    // Sorrel's barricade of sacks behind her.
    let sack = StandardMaterial::hex(0xbdaa84).with_roughness(0.95);
    for i in 0..7 {
        let (x, y) = (
            -1.5 + (i % 4) as f64 * 0.9 + 0.45 * (i / 4) as f64,
            0.25 + 0.42 * (i / 4) as f64,
        );
        part(
            w,
            DVec3::new(x, y, -5.3),
            Shape::RoundedCuboid {
                size: [0.85, 0.45, 0.55],
                radius: 0.16,
                segments: 4,
            },
            sack,
            Quat::from_rotation_y(0.1 * (i as f32 - 3.0)),
        );
    }
    // A tent by the cowering bandit.
    part(
        w,
        DVec3::new(-5.6, 1.1, -3.0),
        Shape::Cone {
            radius: 1.6,
            height: 2.2,
            segments: 6,
        },
        StandardMaterial::hex(0x8a7d64).with_roughness(0.95),
        Quat::IDENTITY,
    );
    log(w, DVec3::new(1.8, 0.2, 0.8), true);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "talk".into());
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "talk_shots".into()));
    let width = args.next().and_then(|a| a.parse().ok()).unwrap_or(2560);
    let height = args.next().and_then(|a| a.parse().ok()).unwrap_or(1440);
    let off = args.next().is_some_and(|a| a == "off");
    let when = if off { "before" } else { "after" };
    std::fs::create_dir_all(&out).expect("output directory");
    let mut s = stage(width, height);
    match mode.as_str() {
        "talk" => {
            // Two by a fire, 1.5 m apart, the speaker turned a little off the other.
            let a = s.person(DVec3::new(0.0, 0.0, 0.0), 0.35, 41);
            let b = s.person(DVec3::new(0.0, 0.0, -1.5), std::f32::consts::PI, 44);
            campfire(&mut s.app.world, DVec3::new(1.3, 0.0, -0.75));
            s.ready();
            let line = "Mind the bridge, my friend. The planks are rotten, and the water \
                        is deep. Go round by the mill.";
            if !off {
                s.say(a, line, b, "afraid");
            }
            // Close on the speaker's face at moments through the line, and the two from the
            // side with the hands.
            let mut t = 0.0;
            for (k, at) in [0.45, 0.9, 1.6, 2.4, 3.3].into_iter().enumerate() {
                s.run(at - t);
                t = at;
                let head = s.head(a);
                let fwd = (s.app.world.get::<GlobalTransform>(a).unwrap().rotation() * Vec3::NEG_Z)
                    .as_dvec3();
                s.fov(22.0);
                s.shoot(
                    &out.join(format!("face_{k}_{when}.png")),
                    head + fwd * 0.8 + DVec3::new(0.18, 0.1, 0.0),
                    head + DVec3::new(0.0, 0.06, 0.0),
                );
                s.fov(32.0);
                s.shoot(
                    &out.join(format!("pair_{k}_{when}.png")),
                    DVec3::new(3.2, 1.45, -0.6),
                    DVec3::new(0.0, 1.25, -0.75),
                );
            }
            // The conversation camera: on a, then b answers and it cuts.
            if !off {
                s.app
                    .world
                    .entity_mut(s.camera)
                    .insert(ConversationCamera::between(a, Some(b)));
                s.run(0.1);
                s.shoot_as_is(&out.join("ots_a_after.png"));
                s.run(5.2);
                s.say(
                    b,
                    "Nobody goes round by the mill any more. Not since the fire.",
                    a,
                    "sad",
                );
                s.run(1.3);
                s.shoot_as_is(&out.join("ots_b_after.png"));
            }
        }
        "moods" => {
            // One woman says the same line in each mood, a close shot of her face partway
            // through each. `off`: said with no mood.
            let a = s.person(DVec3::new(0.0, 0.0, 0.0), 0.0, 41);
            let b = s.person(DVec3::new(0.0, 0.0, -1.5), std::f32::consts::PI, 44);
            s.ready();
            for mood in ["neutral", "happy", "angry", "afraid", "sad", "pained"] {
                let said = if off { "" } else { mood };
                s.say(a, "Go round by the mill, not over the bridge.", b, said);
                s.run(1.25);
                let head = s.head(a);
                s.fov(20.0);
                s.shoot(
                    &out.join(format!("mood_{mood}_{when}.png")),
                    head + DVec3::new(0.12, 0.08, -0.75),
                    head + DVec3::new(0.0, 0.06, 0.0),
                );
                // Let the line end and the face settle before the next.
                s.run(2.85);
            }
        }
        "hands" => {
            // Hands shaped to what people do, close up: the lookout's hand flat over her
            // brow, hands up in surrender, a hand flat over the mouth, open palms and a
            // pointing finger as people talk. `off`: the same people, nothing asked of them.
            let people: Vec<Entity> = (0..5)
                .map(|i| s.person(DVec3::new(-4.0 + 2.0 * i as f64, 0.0, 0.0), 0.0, 121 + i))
                .collect();
            s.ready();
            if !off {
                s.set(people[0], LOOKOUT, 1.0);
                s.set(people[1], SURRENDER, 1.0);
                s.set(people[2], AGHAST, 1.0);
                for (k, e) in [(0.0, people[3]), (5.0, people[4])] {
                    s.set(e, TALK_GESTURE_KIND, k);
                    s.set(e, TALK_GESTURE, 1.0);
                }
            }
            s.run(3.2);
            s.fov(24.0);
            let hand = |s: &Stage, e: Entity, side: usize| {
                let p = s.app.world.get::<SkeletonPose>(e).expect("a pose");
                let g = s.app.world.get::<GlobalTransform>(e).unwrap();
                let name = ["hand_l", "hand_r"][side];
                p.bone_world(g, p.index_of(name).unwrap()).unwrap().0
            };
            // The hand over the mouth comes a little later in the aghast loop.
            for (i, name) in [
                (0, "lookout"),
                (1, "surrender"),
                (3, "open"),
                (4, "point"),
                (2, "aghast"),
            ] {
                if name == "aghast" {
                    s.run(1.4);
                }
                let e = people[i];
                let (l, r) = (hand(&s, e, 0), hand(&s, e, 1));
                let at = match name {
                    "lookout" | "point" | "aghast" => r,
                    _ => (l + r) * 0.5,
                };
                // From ahead and a little to the right, near enough to see the fingers.
                let back = if matches!(name, "surrender" | "open") {
                    1.3
                } else {
                    0.95
                };
                s.shoot(
                    &out.join(format!("hands_{name}_{when}.png")),
                    at + DVec3::new(0.35, 0.12, -back),
                    at,
                );
            }
        }
        "fp" => {
            // Looking down at your own body, walking down a lane, then holding a channel
            // open as you walk, all from the eyes.
            let body = s.person(DVec3::new(0.0, 0.0, 0.0), 0.0, 52);
            let stone = || StandardMaterial::hex(0x8d877c).with_roughness(0.9);
            for i in 0..10 {
                let z = -2.0 - 2.5 * i as f64;
                cuboid(
                    &mut s.app.world,
                    DVec3::new(-2.2, 0.5, z),
                    [0.5, 1.0, 1.8],
                    stone(),
                );
                cuboid(
                    &mut s.app.world,
                    DVec3::new(2.2, 0.5, z),
                    [0.5, 1.0, 1.8],
                    stone(),
                );
            }
            s.ready();
            s.fov(70.0);
            let shots: [(f32, f64, bool); 3] =
                [(1.15, 0.0, false), (0.22, 1.2, false), (0.3, 1.2, true)];
            if !off {
                s.app
                    .world
                    .entity_mut(s.camera)
                    .insert(FirstPersonView::new(body));
            }
            for (k, (pitch, walk, channel)) in shots.into_iter().enumerate() {
                let look = Quat::from_rotation_x(-pitch);
                if channel {
                    s.set(body, CHANNELING_PARAM, 1.0);
                }
                let at = s.app.world.get::<Transform>(s.camera).unwrap().translation;
                s.app
                    .world
                    .entity_mut(s.camera)
                    .insert(Transform::from_translation(at).with_rotation(look));
                s.run(0.3);
                if walk > 0.0 {
                    s.walk(&[body], 1.3, walk);
                }
                if off {
                    // As before: a camera at the head, the head and body as they are.
                    let head = s.head(body);
                    let t = Transform::from_translation(head + DVec3::new(0.0, 0.07, -0.1))
                        .with_rotation(look);
                    s.app.world.entity_mut(s.camera).insert(t);
                }
                s.shoot_as_is(&out.join(format!("fp_{k}_{when}.png")));
            }
        }
        "cast" => {
            let one = s.person(DVec3::new(-1.6, 0.0, 0.0), 0.0, 61);
            let two = s.person(DVec3::new(0.0, 0.0, 0.0), 0.0, 62);
            let chan = s.person(DVec3::new(1.6, 0.0, 0.0), 0.0, 63);
            s.ready();
            // The throw and the heave at their release, the channel held.
            if !off {
                s.set(chan, CHANNELING_PARAM, 1.0);
                s.trigger(two, CAST_TWO_HAND);
            }
            let wait = CAST_RELEASE[1] - CAST_RELEASE[0];
            s.run(wait as f64);
            if !off {
                s.trigger(one, CAST_ONE_HAND);
            }
            s.run(CAST_RELEASE[0] as f64 + 0.04);
            for (name, eye, target) in [
                (
                    "front",
                    DVec3::new(-0.6, 1.5, -5.0),
                    DVec3::new(0.0, 1.15, 0.0),
                ),
                (
                    "side",
                    DVec3::new(5.0, 1.4, -1.6),
                    DVec3::new(0.0, 1.15, 0.0),
                ),
                (
                    "hands",
                    DVec3::new(0.5, 1.5, -1.6),
                    DVec3::new(0.0, 1.38, -0.3),
                ),
            ] {
                s.shoot(&out.join(format!("cast_{name}_{when}.png")), eye, target);
            }
        }
        "hurt" => {
            // Kit slumped against a log by the fire; a man with his arm in a sling; Sorrel
            // limping by on her lame leg.
            let kit = s.person(DVec3::new(0.0, 0.0, 0.0), 0.0, 71);
            let slung = s.person(DVec3::new(1.4, 0.0, -1.2), -0.5, 72);
            let sorrel = s.person(
                DVec3::new(-2.2, 0.0, -0.4),
                -std::f32::consts::FRAC_PI_2,
                73,
            );
            log(
                &mut s.app.world,
                DVec3::new(0.0, 0.2, SLUMP_BACK as f64 + 0.2),
                true,
            );
            campfire(&mut s.app.world, DVec3::new(0.2, 0.0, -1.4));
            if !off {
                s.set(kit, SLUMPED, 1.0);
                s.set(slung, SLING[0], 1.0);
                s.set(sorrel, LAME[0], 1.0);
            }
            s.ready();
            s.run(2.5);
            // Sorrel walks across (to +X) at a slow pace.
            // Six moments through one stride, from the side and from ahead.
            for (k, secs) in [0.9, 0.18, 0.18, 0.18, 0.18, 0.18].into_iter().enumerate() {
                s.walk(&[sorrel], 0.9, secs);
                let at = s.app.world.get::<Transform>(sorrel).unwrap().translation;
                if k == 0 {
                    for (name, eye, target) in [
                        (
                            "fire",
                            DVec3::new(1.6, 1.25, -3.6),
                            DVec3::new(0.0, 0.7, -0.4),
                        ),
                        (
                            "kit",
                            DVec3::new(0.9, 0.85, -1.6),
                            DVec3::new(0.0, 0.5, 0.05),
                        ),
                        (
                            "sling",
                            DVec3::new(2.4, 1.5, -2.7),
                            DVec3::new(1.4, 1.2, -1.2),
                        ),
                    ] {
                        s.shoot(&out.join(format!("{name}_{when}.png")), eye, target);
                    }
                }
                s.shoot(
                    &out.join(format!("limp_{k}_{when}.png")),
                    at + DVec3::new(0.3, 1.0, -3.4),
                    at + DVec3::new(0.0, 0.85, 0.0),
                );
                s.shoot(
                    &out.join(format!("limp_ahead_{k}_{when}.png")),
                    at + DVec3::new(3.4, 1.0, -0.6),
                    at + DVec3::new(0.0, 0.85, 0.0),
                );
            }
        }
        "lamp" => {
            // Night by a campfire and a lantern on a post before a wall: two people by the
            // fire, one walking past between it and the wall. `off` draws people into no
            // lamp's shadow map (as before people cast lamp shadows).
            let suns: Vec<Entity> = s
                .app
                .world
                .query_filtered::<Entity, With<DirectionalLight>>()
                .iter(&s.app.world)
                .collect();
            for e in suns {
                s.app.world.despawn(e);
            }
            {
                let mut a = s.app.world.resource_mut::<AmbientLight>();
                a.color = [0.55, 0.65, 1.0];
                a.brightness = 0.04;
            }
            let cam = s.camera;
            s.app.world.get_mut::<Camera>(cam).unwrap().exposure = Exposure::Manual { ev100: 3.2 };
            let w = &mut s.app.world;
            let plaster = StandardMaterial::hex(0xb9ab92).with_roughness(0.92);
            cuboid(w, DVec3::new(0.0, 1.6, -2.6), [9.0, 3.2, 0.3], plaster);
            let wood = StandardMaterial::hex(0x4a3524).with_roughness(0.85);
            cuboid(w, DVec3::new(2.2, 1.1, -1.4), [0.12, 2.2, 0.12], wood);
            cuboid(w, DVec3::new(2.05, 2.12, -1.4), [0.42, 0.06, 0.06], wood);
            w.spawn((
                PointLight {
                    intensity_lm: 1600.0,
                    color: [1.0, 0.75, 0.45],
                    range: 9.0,
                    radius: 0.04,
                },
                Transform::from_translation(DVec3::new(1.88, 1.92, -1.4)),
            ));
            campfire(w, DVec3::new(-0.3, 0.0, 1.9));
            let a = s.person(DVec3::new(-1.2, 0.0, 0.7), std::f32::consts::PI - 0.5, 81);
            let b = s.person(DVec3::new(0.7, 0.0, 0.6), std::f32::consts::PI + 0.6, 82);
            let walker = s.person(
                DVec3::new(-2.6, 0.0, -1.2),
                -std::f32::consts::FRAC_PI_2,
                83,
            );
            s.ready();
            if off {
                let mut q = s.app.world.query::<&mut engine_anim::SkinnedMeshRenderer>();
                for mut r in q.iter_mut(&mut s.app.world) {
                    r.cast_shadows = false;
                }
            }
            let _ = (a, b);
            s.run(1.5);
            for (k, secs) in [0.8, 1.4, 1.4].into_iter().enumerate() {
                s.walk(&[walker], 1.1, secs);
                s.shoot(
                    &out.join(format!("lamp_{k}_{when}.png")),
                    DVec3::new(0.5, 1.9, 6.8),
                    DVec3::new(-0.1, 1.15, -0.8),
                );
            }
            s.shoot(
                &out.join(format!("lamp_close_{when}.png")),
                DVec3::new(-3.4, 1.5, 3.2),
                DVec3::new(-0.4, 1.1, -0.9),
            );
        }
        "wave" => {
            // A greeting: one villager standing and one walking up toward the camera, each
            // raising a hand and waving (`off`: not asked to). Frames for a film.
            let stands = s.person(DVec3::new(-0.8, 0.0, -1.2), 0.25, 61);
            let walks = s.person(DVec3::new(0.7, 0.0, 1.6), 0.0, 62);
            s.ready();
            s.run(0.6);
            for frame in 0..120 {
                // The hand comes up over a third of a second (as a game would raise it), and
                // the one standing lowers it again near the end.
                if !off {
                    let up = (frame as f32 / 10.0).min(1.0);
                    let down = ((110 - frame) as f32 / 10.0).clamp(0.0, 1.0);
                    s.set(stands, WAVE, up.min(down));
                    s.set(walks, WAVE, up);
                }
                s.go(&[(walks, 1.1)], 2.0 * STEP);
                s.shoot(
                    &out.join(format!("wave_{frame:03}_{when}.png")),
                    DVec3::new(0.3, 1.45, -5.2),
                    DVec3::new(0.0, 1.05, 0.0),
                );
            }
        }
        "mourn" => {
            // Kneeling by the dead: someone lies on their back across the ground ahead; a
            // villager walks up, kneels on one knee, lays a hand on them and bows, then rises.
            // `off`: the prayer kneel the game used for it before.
            let dead = s.person(
                DVec3::new(1.15, 0.0, -0.66),
                -std::f32::consts::FRAC_PI_2,
                63,
            );
            // MOURN_SHOTS=a,b,..: only those frames.
            let only: Vec<usize> = std::env::var("MOURN_SHOTS")
                .map(|v| v.split(',').filter_map(|f| f.parse().ok()).collect())
                .unwrap_or_default();
            let mourner = s.person(DVec3::new(0.0, 0.0, 1.1), 0.0, 64);
            s.ready();
            s.set(dead, "downed", 1.0);
            s.run(2.5);
            for frame in 0..300 {
                if frame < 33 {
                    s.go(&[(mourner, 1.0)], 2.0 * STEP);
                } else {
                    s.run(2.0 * STEP);
                }
                let kneel = if (36..240).contains(&frame) { 1.0 } else { 0.0 };
                s.set(mourner, if off { PRAY } else { MOURN }, kneel);
                if !only.is_empty() && !only.contains(&frame) {
                    continue;
                }
                s.shoot(
                    &out.join(format!("mourn_{frame:03}_{when}.png")),
                    DVec3::new(2.4, 1.6, 1.0),
                    DVec3::new(-0.1, 0.4, -0.5),
                );
            }
        }
        "limp_film" => {
            // Old Sorrel, lame in the left leg, beside someone sound, walking toward the camera
            // as it backs away with them: frames for a film.
            let sorrel = s.person(DVec3::new(-0.6, 0.0, 0.0), 0.0, 73);
            let sound = s.person(DVec3::new(0.6, 0.0, 0.0), 0.0, 74);
            s.set(sorrel, LAME[0], 1.0);
            s.ready();
            s.run(1.0);
            s.walk(&[sorrel, sound], 0.9, 1.5);
            for frame in 0..120 {
                s.walk(&[sorrel, sound], 0.9, 2.0 * STEP);
                let at = s.app.world.get::<Transform>(sorrel).unwrap().translation;
                let mid = at + DVec3::new(0.6, 0.0, 0.0);
                s.shoot(
                    &out.join(format!("limp_film_{frame:03}.png")),
                    mid + DVec3::new(0.9, 1.15, -3.6),
                    mid + DVec3::new(0.0, 0.8, 0.0),
                );
            }
        }
        "acts" => {
            // Bandits and villagers on NPC AI's word: a bandit lays down his sword and kneels
            // with his hands up, another throws his hands up where he stands, a villager
            // throws a bucket of water at a fire while another carries one past, a bandit
            // shouts a war cry and another springs at the camera. `off`: the same people,
            // nothing asked of them.
            let kneel = s.person(DVec3::new(-2.6, 0.0, 0.0), 0.15, 91);
            let hands = s.person(DVec3::new(-1.3, 0.0, 0.2), -0.1, 92);
            let thrower = s.person(DVec3::new(5.4, 0.0, 0.0), 0.0, 93);
            let carrier = s.person(DVec3::new(1.4, 0.0, 2.6), 0.0, 94);
            let crier = s.person(DVec3::new(2.6, 0.0, 0.1), 0.2, 95);
            let springer = s.person(DVec3::new(3.9, 0.0, 0.0), -0.1, 96);
            campfire(&mut s.app.world, DVec3::new(5.45, 0.0, -2.1));
            let sword = engine_anim::props::spawn_sword(&mut s.app.world, kneel);
            for e in [crier, springer] {
                engine_anim::props::spawn_sword(&mut s.app.world, e);
            }
            // With `carry` up the bucket is drawn by the tools; without it, hand it over here.
            if off {
                for e in [thrower, carrier] {
                    engine_anim::props::spawn_bucket(&mut s.app.world, e);
                }
            }
            s.ready();
            for e in [kneel, crier, springer] {
                s.set(e, "sword_stance", 1.0);
            }
            if !off {
                s.set(thrower, CARRY, 1.0);
                s.set(carrier, CARRY, 1.0);
            }
            s.run(1.0);
            let near = |s: &Stage, e: Entity| s.app.world.get::<Transform>(e).unwrap().translation;
            let close = |at: DVec3| {
                (
                    at + DVec3::new(-1.0, 1.35, -3.0),
                    at + DVec3::new(0.0, 0.9, 0.0),
                )
            };
            // Giving up: the sword laid down, then kneeling.
            if !off {
                s.set(kneel, SURRENDER, 1.0);
            }
            s.run(WEAPON_DROP as f64);
            let (eye, at) = close(near(&s, kneel));
            s.shoot(&out.join(format!("acts_drop_{when}.png")), eye, at);
            if !off {
                // The game lets go of it where the hand put it.
                for e in sword {
                    s.app
                        .world
                        .entity_mut(e)
                        .remove::<engine_anim::BoneAttachment>();
                }
                s.app
                    .world
                    .entity_mut(kneel)
                    .remove::<engine_anim::grip::HeldItems>();
                s.trigger(hands, SURRENDER);
            }
            s.run(0.9);
            let (eye, at) = close(near(&s, hands));
            s.shoot(&out.join(format!("acts_hands_up_{when}.png")), eye, at);
            // The throw, at the release, from the side.
            if !off {
                s.trigger(thrower, THROW);
            }
            // Back, coming up, the release, the follow-through.
            s.run(THROW_RELEASE as f64 - 0.26);
            let at = near(&s, thrower);
            for (k, dt) in [0.0, 0.16, 0.1, 0.24].into_iter().enumerate() {
                s.run(dt);
                s.shoot(
                    &out.join(format!("acts_throw_{k}_{when}.png")),
                    at + DVec3::new(3.0, 1.3, -1.0),
                    at + DVec3::new(0.0, 1.0, -0.4),
                );
            }
            let (eye, at) = close(near(&s, kneel));
            s.shoot(&out.join(format!("acts_kneel_{when}.png")), eye, at);
            // The war cry and the spring.
            if !off {
                s.trigger(crier, SHOUT);
            }
            s.run(0.62);
            let (eye, at) = close(near(&s, crier));
            s.shoot(&out.join(format!("acts_shout_{when}.png")), eye, at);
            s.shoot(
                &out.join(format!("acts_shout_face_{when}.png")),
                near(&s, crier) + DVec3::new(-0.25, 1.6, -0.9),
                s.head(crier),
            );
            if !off {
                s.trigger(springer, SPRING);
            }
            for (k, dt) in [0.6, 0.12, 0.25].into_iter().enumerate() {
                s.run(dt);
                let (eye, at) = close(near(&s, springer));
                s.shoot(&out.join(format!("acts_spring_{k}_{when}.png")), eye, at);
            }
            // The carrier walks past toward the camera.
            s.walk(&[carrier], 1.0, 1.6);
            let at = near(&s, carrier);
            s.shoot(
                &out.join(format!("acts_carry_{when}.png")),
                at + DVec3::new(-1.6, 1.3, -3.2),
                at + DVec3::new(0.0, 0.85, 0.0),
            );
            s.shoot(
                &out.join(format!("acts_all_{when}.png")),
                DVec3::new(1.4, 2.2, -11.0),
                DVec3::new(1.4, 0.8, 0.0),
            );
            s.shoot(
                &out.join(format!("acts_kneel_face_{when}.png")),
                near(&s, kneel) + DVec3::new(-0.3, 1.25, -1.0),
                s.head(kneel),
            );
        }
        "trades" => {
            // Villagers at the spots NPC AI sends them to, 2 m apart, all facing -Z: a cook
            // stirring a pot over the hearth, chopping at a kitchen bench, polishing a tankard
            // behind a counter, a stall-keeper leaning on her stall, prayer at an altar, a
            // watchman at his post. `off`: the same people standing at the same spots.
            let xs = [-5.0, -3.0, -1.0, 1.0, 3.0, 5.0];
            let params = [COOK, CHOP, SERVE, SELL, PRAY, WATCH];
            let names = ["cook", "chop", "serve", "sell", "pray", "watch"];
            let people: Vec<Entity> = xs
                .iter()
                .enumerate()
                .map(|(i, &x)| s.person(DVec3::new(x, 0.0, 0.0), 0.0, 101 + i as u64))
                .collect();
            let w = &mut s.app.world;
            let wood = || StandardMaterial::hex(0x7a5a3a).with_roughness(0.8);
            let dark_wood = || StandardMaterial::hex(0x4e3826).with_roughness(0.85);
            let iron = || {
                StandardMaterial::hex(0x2c2b2a)
                    .with_metallic(0.7)
                    .with_roughness(0.55)
            };
            let cloth = |c| StandardMaterial::hex(c).with_roughness(0.9);
            let ball = |w: &mut World, at: DVec3, r: f32, m: StandardMaterial| {
                part(
                    w,
                    at,
                    Shape::Sphere {
                        radius: r,
                        segments: 12,
                    },
                    m,
                    Quat::IDENTITY,
                )
            };
            let rod = |w: &mut World, at: DVec3, r: f32, h: f32, m: StandardMaterial| {
                part(
                    w,
                    at,
                    Shape::Cylinder {
                        radius: r,
                        height: h,
                        segments: 14,
                    },
                    m,
                    Quat::IDENTITY,
                )
            };
            // The hearth: a pot over the fire on a tripod, its middle under where the ladle
            // stirs.
            let o = DVec3::new(xs[0], 0.0, 0.0);
            let pot = o + DVec3::new(POT.x as f64, 0.0, POT.z as f64 - 0.12);
            campfire(w, pot);
            rod(w, pot + DVec3::Y * 0.58, 0.25, 0.34, iron());
            part(
                w,
                pot + DVec3::Y * 0.75,
                Shape::Cylinder {
                    radius: 0.22,
                    height: 0.01,
                    segments: 20,
                },
                StandardMaterial::hex(0x8a5a2a).with_roughness(0.4),
                Quat::IDENTITY,
            );
            for k in 0..3 {
                let a = k as f64 / 3.0 * std::f64::consts::TAU + 0.5;
                let foot = pot + DVec3::new(0.45 * a.cos(), 0.0, 0.45 * a.sin());
                let top = pot + DVec3::Y * 1.25;
                let mid = (foot + top) * 0.5;
                let dir = (top - foot).normalize().as_vec3();
                part(
                    w,
                    mid,
                    Shape::Cylinder {
                        radius: 0.02,
                        height: (top - foot).length() as f32,
                        segments: 8,
                    },
                    dark_wood(),
                    Quat::from_rotation_arc(Vec3::Y, dir),
                );
            }
            // The kitchen bench, a board and a carrot on it, a bowl.
            let o = DVec3::new(xs[1], 0.0, 0.0);
            let bench = BENCH_HEIGHT as f64;
            let near = -(BENCH_AHEAD as f64);
            cuboid(
                w,
                o + DVec3::new(0.0, bench * 0.5, near - 0.3),
                [1.3, bench as f32, 0.6],
                wood(),
            );
            cuboid(
                w,
                o + DVec3::new(0.0, bench + 0.015, near - 0.13),
                [0.42, 0.03, 0.26],
                StandardMaterial::hex(0xb08a5a).with_roughness(0.7),
            );
            for k in 0..5 {
                rod(
                    w,
                    o + DVec3::new(-0.02 - 0.03 * k as f64, bench + 0.045, near - 0.12),
                    0.018,
                    0.025,
                    cloth(0xe07020),
                );
            }
            ball(
                w,
                o + DVec3::new(-0.42, bench + 0.06, near - 0.25),
                0.11,
                StandardMaterial::hex(0x9a7a5a).with_roughness(0.6),
            );
            // The counter, a keg and tankards on it.
            let o = DVec3::new(xs[2], 0.0, 0.0);
            let top = COUNTER_HEIGHT as f64;
            cuboid(
                w,
                o + DVec3::new(0.0, top * 0.5, near - 0.28),
                [1.6, top as f32, 0.56],
                dark_wood(),
            );
            part(
                w,
                o + DVec3::new(0.55, top + 0.2, near - 0.35),
                Shape::Cylinder {
                    radius: 0.17,
                    height: 0.4,
                    segments: 16,
                },
                wood(),
                Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            );
            for k in 0..3 {
                rod(
                    w,
                    o + DVec3::new(-0.6 + 0.13 * k as f64, top + 0.07, near - 0.3),
                    0.04,
                    0.14,
                    StandardMaterial::hex(0x8f8f8a)
                        .with_metallic(0.8)
                        .with_roughness(0.4),
                );
            }
            // The stall: a table of goods under an awning.
            let o = DVec3::new(xs[3], 0.0, 0.0);
            let (edge_y, edge_z) = (STALL_EDGE.x as f64, -(STALL_EDGE.y as f64));
            cuboid(
                w,
                o + DVec3::new(0.0, edge_y * 0.5, edge_z - 0.35),
                [1.6, edge_y as f32, 0.7],
                wood(),
            );
            for (k, c) in [0xb02a20, 0xd8b030, 0x6a9a30].into_iter().enumerate() {
                let x = -0.5 + 0.5 * k as f64;
                cuboid(
                    w,
                    o + DVec3::new(x, edge_y + 0.04, edge_z - 0.4),
                    [0.38, 0.08, 0.32],
                    StandardMaterial::hex(0x9a7a50).with_roughness(0.85),
                );
                for j in 0..6 {
                    let (dx, dz) = ((j % 3) as f64 * 0.1 - 0.1, (j / 3) as f64 * 0.1 - 0.05);
                    ball(
                        w,
                        o + DVec3::new(x + dx, edge_y + 0.12, edge_z - 0.4 + dz),
                        0.045,
                        StandardMaterial::hex(c).with_roughness(0.5),
                    );
                }
            }
            for x in [-0.8, 0.8] {
                for z in [edge_z - 0.05, edge_z - 0.7] {
                    rod(w, o + DVec3::new(x, 1.1, z), 0.03, 2.2, dark_wood());
                }
            }
            part(
                w,
                o + DVec3::new(0.0, 2.15, edge_z - 0.3),
                Shape::Cuboid {
                    size: [1.75, 0.02, 1.1],
                },
                cloth(0xc0402a),
                Quat::from_rotation_x(-0.18),
            );
            // The altar, candles on it.
            let o = DVec3::new(xs[4], 0.0, 0.0);
            cuboid(
                w,
                o + DVec3::new(0.0, 0.5, -1.15),
                [1.1, 1.0, 0.5],
                StandardMaterial::hex(0xb8b0a0).with_roughness(0.8),
            );
            cuboid(
                w,
                o + DVec3::new(0.0, 1.015, -1.15),
                [1.2, 0.03, 0.55],
                cloth(0xe8e2d0),
            );
            for x in [-0.4, 0.4] {
                rod(
                    w,
                    o + DVec3::new(x, 1.13, -1.15),
                    0.025,
                    0.2,
                    cloth(0xf0ead8),
                );
                ball(
                    w,
                    o + DVec3::new(x, 1.26, -1.15),
                    0.018,
                    StandardMaterial::hex(0xffc060).with_emissive([1.0, 0.7, 0.3], 30.0),
                );
                w.spawn((
                    PointLight {
                        intensity_lm: 120.0,
                        color: [1.0, 0.7, 0.4],
                        range: 4.0,
                        ..Default::default()
                    },
                    Transform::from_translation(o + DVec3::new(x, 1.3, -1.15)),
                ));
            }
            // The watch post: a post with a lantern, beside the watchman.
            let o = DVec3::new(xs[5], 0.0, 0.0);
            rod(w, o + DVec3::new(0.75, 1.2, -0.35), 0.07, 2.4, dark_wood());
            cuboid(
                w,
                o + DVec3::new(0.62, 2.1, -0.35),
                [0.22, 0.05, 0.08],
                dark_wood(),
            );
            cuboid(
                w,
                o + DVec3::new(0.54, 1.95, -0.35),
                [0.12, 0.18, 0.12],
                StandardMaterial::hex(0xffd080).with_emissive([1.0, 0.75, 0.4], 6.0),
            );
            s.ready();
            if !off {
                for (&e, p) in people.iter().zip(params) {
                    s.set(e, p, 1.0);
                }
            }
            let near = |s: &Stage, e: Entity| s.app.world.get::<Transform>(e).unwrap().translation;
            // From ahead and up a little to the left, over whatever they work at.
            let close = |at: DVec3, low: bool| {
                if low {
                    (
                        at + DVec3::new(-1.3, 1.25, -2.4),
                        at + DVec3::new(0.0, 0.75, -0.2),
                    )
                } else {
                    (
                        at + DVec3::new(-1.3, 1.85, -2.4),
                        at + DVec3::new(0.0, 1.05, -0.2),
                    )
                }
            };
            // Two moments each: a little into the work, and the second beat of it (a taste,
            // the tankard held up, the offer, kneeling in prayer, a look the other way); the
            // stall-keeper's beckon and the watchman's other look come later.
            let mut t = 0.0;
            for (beat, until) in [(0, 2.2), (1, 4.75), (2, 6.9)] {
                s.run(until - t);
                t = until;
                for (i, &e) in people.iter().enumerate() {
                    let wanted = match beat {
                        2 => matches!(i, 1 | 3 | 5),
                        _ => true,
                    };
                    if !wanted {
                        continue;
                    }
                    let (eye, at) = close(near(&s, e), i == 4);
                    s.shoot(
                        &out.join(format!("trades_{}_{beat}_{when}.png", names[i])),
                        eye,
                        at,
                    );
                }
                if beat == 1 {
                    s.shoot(
                        &out.join(format!("trades_all_{when}.png")),
                        DVec3::new(0.0, 2.6, -13.0),
                        DVec3::new(0.0, 0.9, -0.5),
                    );
                    s.shoot(
                        &out.join(format!("trades_pray_face_{when}.png")),
                        near(&s, people[4]) + DVec3::new(-0.35, 0.95, -0.9),
                        s.head(people[4]),
                    );
                }
            }
        }
        "bandage" => {
            // Binding the wolf's bite on the left forearm: the arm up, two moments of the
            // winding, the knot pulled tight (the bandage on from there), and after. `off`:
            // as before, using a bandage did nothing to the body.
            let e = s.person(DVec3::ZERO, 0.0, 72);
            s.ready();
            if !off {
                s.trigger(e, BANDAGE);
            }
            let (eye, look) = (DVec3::new(-0.85, 1.62, -1.45), DVec3::new(0.0, 1.22, -0.2));
            let mut elapsed = 0.0;
            let mut tied = false;
            for (name, at) in [
                ("up", 0.65),
                ("wind", 1.45),
                ("wind2", 2.3),
                ("tie", BANDAGE_TIED as f64 + 0.02),
                ("done", 5.4),
            ] {
                if !off && !tied && at > BANDAGE_TIED as f64 {
                    s.run(BANDAGE_TIED as f64 - elapsed);
                    elapsed = BANDAGE_TIED as f64;
                    engine_anim::props::spawn_bandage(&mut s.app.world, e, 0);
                    tied = true;
                }
                s.run(at - elapsed);
                elapsed = at;
                s.shoot(&out.join(format!("bandage_{name}_{when}.png")), eye, look);
                if name == "tie" {
                    // The forearm close up as the knot is pulled.
                    s.shoot(
                        &out.join(format!("bandage_arm_{when}.png")),
                        DVec3::new(-0.5, 1.38, -0.95),
                        DVec3::new(-0.04, 1.14, -0.3),
                    );
                }
            }
        }
        "kit" => {
            // Kit Fenn staggers in holding the bolt in his side, and dies by the fire against
            // a log. `off`: as before, walking in like anyone, and sitting slumped.
            let walker = s.person(
                DVec3::new(-4.0, 0.0, -2.6),
                -std::f32::consts::FRAC_PI_2,
                71,
            );
            let kit = s.person(DVec3::new(0.0, 0.0, 0.0), 0.0, 71);
            log(
                &mut s.app.world,
                DVec3::new(0.0, 0.2, SLUMP_BACK as f64 + 0.2),
                true,
            );
            campfire(&mut s.app.world, DVec3::new(0.2, 0.0, -1.4));
            if !off {
                for e in [walker, kit] {
                    engine_anim::props::spawn_bolt(&mut s.app.world, e);
                }
            }
            s.ready();
            if off {
                s.set(kit, SLUMPED, 1.0);
            } else {
                s.set(walker, CLUTCH, 1.0);
                s.set(walker, LAME[0], 1.0);
                s.set(kit, DYING, 1.0);
            }
            // In through the door: two moments of the stagger, from ahead on his left.
            for k in 0..2 {
                s.walk(&[walker], 0.8, if k == 0 { 1.4 } else { 0.35 });
                let at = s.app.world.get::<Transform>(walker).unwrap().translation;
                s.shoot(
                    &out.join(format!("kit_walk_{k}_{when}.png")),
                    at + DVec3::new(2.4, 1.3, -2.0),
                    at + DVec3::new(0.0, 1.0, 0.0),
                );
            }
            let side = (DVec3::new(-1.0, 0.95, -1.5), DVec3::new(0.0, 0.5, 0.05));
            // From `dying` up: 1.8 s sitting down, then the dying.
            let (t0, mut elapsed) = (1.85, 1.75);
            // Breathing hard, the last breath, dead.
            for (name, at) in [
                ("breathing", t0 + 2.0),
                ("last_breath", t0 + LAST_BREATH as f64 - 0.05),
                ("dead", t0 + 9.0),
            ] {
                s.run(at - elapsed);
                elapsed = at;
                s.shoot(&out.join(format!("kit_{name}_{when}.png")), side.0, side.1);
                if name != "breathing" {
                    let head = s.head(kit);
                    s.shoot(
                        &out.join(format!("kit_{name}_face_{when}.png")),
                        head + DVec3::new(-0.25, -0.2, -0.55),
                        head + DVec3::new(0.0, -0.06, 0.0),
                    );
                }
            }
            let state = s
                .app
                .world
                .get::<engine_anim::animator::Animator>(kit)
                .and_then(|a| a.graph().map(|g| g.active_states()))
                .unwrap_or_default();
            println!("kit's state at the end: {state:?} (dying is {DYING_SLUMPED})");
        }
        "fire" => {
            // The tavern burning at dusk: one runs out through the smoke with an arm over
            // the face and coughs, one stops to cough, two watch aghast, one hauls water up
            // the well and one carries a bucket to the fire. `off`: the same people, nothing
            // asked of them.
            // Night: no sun, a little cold sky light, the fire lighting everyone.
            let suns: Vec<Entity> = s
                .app
                .world
                .query_filtered::<Entity, With<DirectionalLight>>()
                .iter(&s.app.world)
                .collect();
            for e in suns {
                s.app.world.despawn(e);
            }
            {
                let mut a = s.app.world.resource_mut::<AmbientLight>();
                a.color = [0.55, 0.65, 1.0];
                a.brightness = 0.05;
            }
            let cam = s.camera;
            s.app.world.get_mut::<Camera>(cam).unwrap().exposure = Exposure::Manual { ev100: 3.2 };
            burning(&mut s.app.world, DVec3::new(0.0, 0.0, -8.0));
            let runner = s.person(DVec3::new(-1.0, 0.0, -5.0), std::f32::consts::PI, 101);
            let cougher = s.person(DVec3::new(0.7, 0.0, -1.6), std::f32::consts::PI + 0.4, 102);
            let aghast = s.person(DVec3::new(2.4, 0.0, 0.5), 0.15, 103);
            let second = s.person(DVec3::new(3.5, 0.0, 1.0), -0.12, 104);
            let drawer = DVec3::new(-3.8, 0.0, 0.8);
            let well_hand = s.person(drawer, 0.0, 105);
            well(&mut s.app.world, drawer);
            let carrier = s.person(DVec3::new(-2.2, 0.0, 2.2), 0.1, 106);
            if off {
                engine_anim::props::spawn_bucket(&mut s.app.world, carrier);
            }
            s.ready();
            let (run_speed, carry_speed) = (2.4, 1.2);
            s.set(runner, "speed", run_speed as f32);
            s.set(carrier, "speed", carry_speed as f32);
            if !off {
                s.set(runner, SMOKE, 1.0);
                s.set(aghast, AGHAST, 1.0);
                s.set(well_hand, DRAW_WATER, 1.0);
                s.set(carrier, CARRY, 1.0);
            }
            let near = |s: &Stage, e: Entity| s.app.world.get::<Transform>(e).unwrap().translation;
            let mut walkers = vec![(runner, run_speed), (carrier, carry_speed)];
            let now = std::cell::Cell::new(0.0);
            let until = |s: &mut Stage, walkers: &[(Entity, f64)], t: f64| {
                s.go(walkers, t - now.get());
                now.set(t);
            };
            until(&mut s, &walkers, 0.9);
            let p = near(&s, runner);
            s.shoot(
                &out.join(format!("fire_run_0_{when}.png")),
                p + DVec3::new(1.5, 1.3, 3.2),
                p + DVec3::new(0.0, 1.0, 0.0),
            );
            if !off {
                s.trigger(runner, COUGH);
                s.set(second, AGHAST, 1.0);
            }
            until(&mut s, &walkers, 0.9 + COUGHS[0] as f64 + 0.15);
            let p = near(&s, runner);
            s.shoot(
                &out.join(format!("fire_run_cough_{when}.png")),
                p + DVec3::new(1.5, 1.3, 3.2),
                p + DVec3::new(0.0, 1.0, 0.0),
            );
            walkers.retain(|w| w.0 != runner);
            s.set(runner, "speed", 0.0);
            if !off {
                s.trigger(cougher, COUGH);
            }
            let t = now.get();
            until(&mut s, &walkers, t + COUGHS[1] as f64 + 0.15);
            let p = near(&s, cougher);
            s.shoot(
                &out.join(format!("fire_cough_{when}.png")),
                p + DVec3::new(1.4, 1.2, 2.4),
                p + DVec3::new(0.0, 0.95, 0.0),
            );
            // The carrier on the way to the fire, from ahead.
            until(&mut s, &walkers, 2.6);
            let p = near(&s, carrier);
            s.shoot(
                &out.join(format!("fire_carry_{when}.png")),
                p + DVec3::new(-1.5, 1.3, -3.0),
                p + DVec3::new(0.0, 0.85, 0.0),
            );
            walkers.clear();
            s.set(carrier, "speed", 0.0);
            // Watching it burn: the hands to the head, over the mouth, the arms round.
            let p = near(&s, aghast);
            for (name, t) in [("head", 2.6), ("mouth", 5.6), ("clasped", 8.6)] {
                until(&mut s, &walkers, t);
                s.shoot(
                    &out.join(format!("fire_aghast_{name}_{when}.png")),
                    p + DVec3::new(1.0, 1.45, -2.6),
                    p + DVec3::new(0.3, 1.2, 0.0),
                );
                if name == "mouth" {
                    let head = s.head(aghast);
                    s.shoot(
                        &out.join(format!("fire_aghast_face_{when}.png")),
                        head + DVec3::new(0.25, -0.05, -0.75),
                        head + DVec3::new(0.0, -0.05, 0.0),
                    );
                    s.shoot(
                        &out.join(format!("fire_all_{when}.png")),
                        DVec3::new(-0.2, 2.2, -5.8),
                        DVec3::new(-0.2, 1.0, 1.0),
                    );
                    s.shoot(
                        &out.join(format!("fire_all_back_{when}.png")),
                        DVec3::new(4.5, 2.6, 7.5),
                        DVec3::new(-0.5, 1.4, -3.5),
                    );
                }
            }
            // A haul and the next hand, from the side.
            for (k, t) in [8.9, 9.3, 9.7].into_iter().enumerate() {
                until(&mut s, &walkers, t);
                s.shoot(
                    &out.join(format!("fire_well_{k}_{when}.png")),
                    drawer + DVec3::new(2.2, 1.35, 0.9),
                    drawer + DVec3::new(0.0, 1.1, -0.3),
                );
            }
            let state = |s: &Stage, e: Entity| {
                s.app
                    .world
                    .get::<engine_anim::animator::Animator>(e)
                    .and_then(|a| a.graph().map(|g| g.active_states()))
                    .unwrap_or_default()
            };
            println!(
                "states: watcher {:?}, well {:?} (want {AGHAST_WATCHING}, {DRAWING_WATER})",
                state(&s, aghast),
                state(&s, well_hand)
            );
        }
        "mill" => {
            // The Burnt Mill's yard when the gang breaks: the lookout at the trough shading
            // her eyes, then hands on hips; two bandits running scared, looking back; one
            // cowering by a tent with his arms over his head; Old Sorrel down on her knees,
            // her sword laid down. `off`: the same people, nothing asked of them.
            yard(&mut s.app.world);
            let lookout = s.person(DVec3::new(3.2, 0.0, -1.4), 0.25, 111);
            let sorrel = s.person(DVec3::new(0.0, 0.0, -4.0), std::f32::consts::PI, 112);
            let runners = [
                s.person(DVec3::new(-1.6, 0.0, -7.0), std::f32::consts::PI, 113),
                s.person(
                    DVec3::new(-3.0, 0.0, -8.2),
                    std::f32::consts::PI + 0.08,
                    114,
                ),
            ];
            let cowerer = s.person(DVec3::new(-4.8, 0.0, -0.6), std::f32::consts::PI + 0.5, 115);
            let sword = engine_anim::props::spawn_sword(&mut s.app.world, sorrel);
            for &e in &runners {
                engine_anim::props::spawn_sword(&mut s.app.world, e);
            }
            s.ready();
            s.set(sorrel, "sword_stance", 1.0);
            s.run(1.0);
            let speed = 4.2;
            for &e in &runners {
                s.set(e, "speed", speed as f32);
            }
            if !off {
                s.set(lookout, LOOKOUT, 1.0);
                s.set(cowerer, COWER, 1.0);
                s.set(sorrel, SURRENDER, 1.0);
                for &e in &runners {
                    s.set(e, AFRAID, 1.0);
                }
            }
            let near = |s: &Stage, e: Entity| s.app.world.get::<Transform>(e).unwrap().translation;
            let mut walkers: Vec<(Entity, f64)> = runners.iter().map(|&e| (e, speed)).collect();
            let now = std::cell::Cell::new(0.0);
            let until = |s: &mut Stage, walkers: &[(Entity, f64)], t: f64| {
                s.go(walkers, t - now.get());
                now.set(t);
            };
            let mut dropped = false;
            for (name, t) in [
                ("run_0", 0.9),
                ("cower", 1.3),
                ("run_1", 1.6),
                ("cower_peek", 2.2),
                ("run_2", 2.4),
                ("lookout_shade", 3.0),
                ("sorrel", 3.6),
                ("lookout_hips", 9.0),
            ] {
                until(&mut s, &walkers, t);
                if !dropped && t > WEAPON_DROP as f64 + 0.2 && !off {
                    // The game lets go of the sword where her hand put it.
                    for &e in &sword {
                        s.app
                            .world
                            .entity_mut(e)
                            .remove::<engine_anim::BoneAttachment>();
                    }
                    s.app
                        .world
                        .entity_mut(sorrel)
                        .remove::<engine_anim::grip::HeldItems>();
                    dropped = true;
                }
                let path = out.join(format!("mill_{name}_{when}.png"));
                match name {
                    "run_0" | "run_1" | "run_2" => {
                        let p = near(&s, runners[0]);
                        s.shoot(
                            &path,
                            p + DVec3::new(2.2, 1.5, 4.6),
                            p + DVec3::new(-0.6, 1.1, 0.0),
                        );
                    }
                    "cower" | "cower_peek" => {
                        let p = near(&s, cowerer);
                        s.shoot(
                            &path,
                            p + DVec3::new(1.9, 1.1, 2.1),
                            p + DVec3::new(0.0, 0.55, 0.0),
                        );
                    }
                    "lookout_shade" | "lookout_hips" => {
                        let p = near(&s, lookout);
                        s.shoot(
                            &path,
                            p + DVec3::new(-0.6, 1.55, -2.6),
                            p + DVec3::new(0.0, 1.2, 0.0),
                        );
                        if name == "lookout_shade" {
                            s.shoot(
                                &out.join(format!("mill_all_{when}.png")),
                                DVec3::new(1.0, 2.4, 8.5),
                                DVec3::new(-0.8, 0.9, -2.5),
                            );
                            walkers.clear();
                            for &e in &runners {
                                s.set(e, "speed", 0.0);
                            }
                        }
                    }
                    _ => {
                        let p = near(&s, sorrel);
                        s.shoot(
                            &path,
                            p + DVec3::new(1.2, 1.2, 2.6),
                            p + DVec3::new(0.0, 0.7, 0.0),
                        );
                    }
                }
            }
        }
        other => panic!("unknown mode {other}"),
    }
}
