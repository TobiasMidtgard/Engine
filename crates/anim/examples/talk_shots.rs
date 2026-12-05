//! Renders the RPG's people, offscreen: talking (lip sync, moods, gestures, the conversation
//! camera), first person with a body, casting, the badly hurt (slumped by a fire, an arm
//! in a sling, a lame leg), people in lamplight, and NPC acts (giving up, a bucket carried
//! and thrown at a fire, a war cry, a leap from hiding).
//!
//! ```text
//! cargo run -p engine_anim --example talk_shots --release -- <talk|fp|cast|hurt|lamp|limp_film|acts> [out_dir] [width] [height] [off]
//! ```
//!
//! `off` takes the same shots with the new behaviour left out (no line said, no first
//! person view, no cast trigger, the hurt parameters down), as before it existed. Needs a
//! GPU or a software Vulkan driver (lavapipe). Time runs in fixed 1/60 s steps.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{
    CARRY, CAST_ONE_HAND, CAST_RELEASE, CAST_TWO_HAND, CHANNELING_PARAM, LAME, SHOUT, SLING,
    SLUMP_BACK, SLUMPED, SPRING, SURRENDER, THROW, THROW_RELEASE, WEAPON_DROP,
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
            for e in [thrower, carrier] {
                engine_anim::props::spawn_bucket(&mut s.app.world, e);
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
        other => panic!("unknown mode {other}"),
    }
}
