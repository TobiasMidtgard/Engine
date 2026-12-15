//! Fishing in the Valley's lake and river, on the rules' numbers ([`engine_rpg::fishing`]).
//!
//! With a rod in the pack and deep enough water a cast ahead, the water offers "Cast a line"
//! (a spot over it, [`FishingSpot`]). E casts: the rod comes up in the right hand, the line runs
//! out to a red float that bobs where it landed. Something bites after a while (sooner at
//! dawn and dusk, in rain, with a worm on the hook): the float goes under and the prompt says
//! "Strike!". Strike in time and the fight is on: hold E to reel, and let go while the fish
//! runs, or the line strains past breaking ("Line" and "Strain" show under the prompt). Bring
//! it to the bank and it is landed into the pack; the story hears `fish_caught` (item, its
//! weight) or `fish_lost`. Walking off reels in.

use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::animation::SkeletonPose;
use engine::world::interact::{Interact, Interactable, Readouts, Using};
use engine::world::{GameClock, Water};
use engine_rpg::fishing::{self, Dice, Fight, Outcome};
use engine_rpg::{Belongings, RpgRecords};

use crate::flow::hero;
use crate::stage::{mat, prop};

/// The water ahead that a cast would reach (one, moved with the player).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FishingSpot;

/// The rod, the line and the float, while a line is out.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gear {
    /// The rod's three lengths, butt to tip (bowed together as a fish pulls).
    Rod(u8),
    /// The line's two lengths, from the rod's tip to its low point and on to the float.
    Line(u8),
    Float,
}

/// A ring spreading on the water (a float landing, a bite, a fish brought in).
#[derive(Component, Debug, Clone, Copy)]
pub struct Ripple {
    pub age: f32,
}

/// Where a line out is at.
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// The float bobbing, something biting in this many seconds.
    Waiting(f32),
    /// The float under: strike within this many seconds.
    Biting(f32),
    /// A fish on.
    Fighting(Box<Fight>),
}

/// On the player while their line is out.
#[derive(Component, Debug, Clone)]
pub struct Angling {
    pub phase: Phase,
    /// Where the float landed (on the surface).
    pub cast: DVec3,
    /// Where the player stood to cast (feet).
    pub from: DVec3,
    /// "lake", "river", "cave".
    pub water: &'static str,
    /// The line out when the fish took it, m.
    pub line0: f32,
    /// A worm on the hook.
    pub bait: bool,
    /// Seconds since the cast.
    pub t: f32,
    pub dice: Dice,
}

/// Whether the player holds the reel in (E held), written from the keys each frame.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reel(pub bool);

/// The rod's length, m.
const ROD_M: f32 = 2.6;
/// How far the player may wander from where they cast before they reel in, m.
const WANDER_M: f64 = 3.0;

fn red() -> StandardMaterial {
    StandardMaterial::hex(0xc8321e).with_roughness(0.5)
}

fn line_mat() -> StandardMaterial {
    StandardMaterial::hex(0xd8d4c8).with_roughness(0.6)
}

fn rod_mat() -> StandardMaterial {
    mat(MaterialPreset::WoodPlanks, [0.55, 0.42, 0.28])
}

fn tell(world: &mut World, icon: &str, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        engine_ui::toast::notify(
            world,
            engine_ui::toast::ToastKind::Info,
            icon,
            title,
            text,
            2.6,
        );
    }
}

fn story(world: &mut World, kind: &str, who: Entity, item: &str, amount: f64) {
    world.write_message(engine::world::StoryEvent {
        kind: kind.into(),
        actor: Some(who),
        target: None,
        item: item.into(),
        place: String::new(),
        amount,
    });
}

/// Where the player looks, level: the camera's way, else the body's.
fn look(world: &mut World, h: Entity) -> Vec3 {
    let cam = {
        let mut q = world.query::<&engine_movement::camera::PilotCamera>();
        q.iter(world).next().map(|c| c.yaw)
    };
    match cam {
        Some(yaw) => Vec3::new(-yaw.sin(), 0.0, -yaw.cos()),
        None => world
            .get::<Transform>(h)
            .map_or(Vec3::NEG_Z, |t| t.rotation * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z),
    }
}

/// The water a cast from `feet` along `look` would reach: deep enough, and the player on the
/// bank above it, not in it.
fn water_ahead(
    water: &Water,
    feet: DVec3,
    look: Vec3,
) -> Option<(DVec3, engine::world::WaterSample)> {
    if water
        .sample(feet)
        .is_some_and(|s| s.surface_height > feet.y + 0.4)
    {
        return None;
    }
    for d in [7.0_f32, 8.5, 5.5, 10.0, 4.5, 11.0] {
        for turn in [0.0_f32, 0.25, -0.25, 0.5, -0.5] {
            let dir = Quat::from_rotation_y(turn) * look;
            let p = feet + (dir * d).as_dvec3();
            if let Some(s) = water.sample(p)
                && s.depth >= fishing::DEPTH_M
                && s.surface_height < feet.y + 0.6
            {
                return Some((DVec3::new(p.x, s.surface_height, p.z), s));
            }
        }
    }
    None
}

/// The spot over the water a cast would reach, offered while the player has a rod and no
/// line out (`Update`, every few frames).
pub fn offer_spot(world: &mut World, mut every: Local<u32>) {
    *every += 1;
    if *every % 6 != 1 {
        return;
    }
    let Some(h) = hero(world) else { return };
    let angling = world.get::<Angling>(h).is_some();
    let spot = {
        let mut q = world.query_filtered::<Entity, With<FishingSpot>>();
        q.iter(world).next()
    };
    if angling {
        return;
    }
    let rod = world
        .get::<Belongings>(h)
        .is_some_and(|b| b.count("fishing_rod") > 0);
    let feet = world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95);
    let dir = look(world, h);
    let found = match (rod, feet, world.get_resource::<Water>()) {
        (true, Some(feet), Some(w)) => water_ahead(w, feet, dir).map(|(p, _)| p),
        _ => None,
    };
    match (found, spot) {
        (Some(p), Some(e)) => {
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation = p;
            }
            if let Some(mut i) = world.get_mut::<Interactable>(e)
                && (!i.enabled || i.verb != "Cast a line")
            {
                i.enabled = true;
                i.verb = "Cast a line".into();
            }
        }
        (Some(p), None) => {
            world.spawn((
                Name::new("fishing spot"),
                Transform::from_translation(p),
                FishingSpot,
                Interactable::new("Cast a line").reach(fishing::CAST_M[1] + 2.5),
            ));
        }
        (None, Some(e)) => {
            if let Some(mut i) = world.get_mut::<Interactable>(e)
                && i.enabled
            {
                i.enabled = false;
            }
        }
        (None, None) => {}
    }
}

/// E on the spot: cast, strike, or reel in (`Update`).
pub fn use_spot(world: &mut World, mut seen: Local<bevy_ecs::message::MessageCursor<Interact>>) {
    let presses: Vec<Interact> = match world.get_resource::<bevy_ecs::message::Messages<Interact>>()
    {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for m in presses {
        if m.actor != h || world.get::<FishingSpot>(m.target).is_none() {
            continue;
        }
        match world.get::<Angling>(h).map(|a| a.phase.clone()) {
            None => cast(world, h, m.target),
            Some(Phase::Waiting(_)) => {
                tell(world, "fish", "Reeled in", "Nothing yet");
                end(world, h);
            }
            Some(Phase::Biting(_)) => strike(world, h, m.target),
            Some(Phase::Fighting(_)) => {}
        }
    }
}

/// The line out to the spot.
pub fn cast(world: &mut World, h: Entity, spot: Entity) {
    let Some(at) = world.get::<Transform>(spot).map(|t| t.translation) else {
        return;
    };
    let Some(feet) = world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
    else {
        return;
    };
    let s = world.get_resource::<Water>().and_then(|w| w.sample(at));
    let in_cave = world
        .get_resource::<engine::world::interior::Indoors>()
        .is_some_and(|i| i.focus_room.starts_with("cave."));
    let water = fishing::water_kind(s.map_or(0.0, |s| s.velocity.length()), in_cave);
    let hour = world.get_resource::<GameClock>().map_or(12.0, |c| c.hour()) as f32;
    let raining = world
        .get_resource::<engine::world::WeatherState>()
        .is_some_and(|w| w.precipitation_mm_h > 0.3);
    // A worm on the hook, if there is one.
    let bait = match world.get::<Belongings>(h).cloned() {
        Some(mut b) if b.count("worms") > 0 => {
            let ok = b.take_oldest("worms").is_some();
            world.entity_mut(h).insert(b);
            ok
        }
        _ => false,
    };
    let seed = (at.x * 131.0 + at.z * 977.0).to_bits()
        ^ (engine_rpg::reputation::game_hours(world) * 3600.0).to_bits();
    let mut dice = Dice::new(seed);
    let wait = fishing::bite_after(hour, raining, bait, &mut dice);
    world.entity_mut(h).insert((
        Angling {
            phase: Phase::Waiting(wait),
            cast: at,
            from: feet,
            water,
            line0: 0.0,
            bait,
            t: 0.0,
            dice,
        },
        Using { target: spot },
        Reel(false),
    ));
    if let Some(mut i) = world.get_mut::<Interactable>(spot) {
        i.verb = "Reel in".into();
        i.enabled = true;
    }
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut c = Commands::new(&mut queue, world);
        for (k, radius) in [0.014_f32, 0.0095, 0.0055].into_iter().enumerate() {
            let rod = prop(
                &mut c,
                "fishing rod",
                Transform::from_translation(feet),
                Shape::Cylinder {
                    radius,
                    height: 1.0,
                    segments: 8,
                },
                rod_mat(),
            );
            c.entity(rod).insert(Gear::Rod(k as u8));
        }
        for k in 0..2 {
            let l = prop(
                &mut c,
                "fishing line",
                Transform::from_translation(at),
                Shape::Cylinder {
                    radius: 0.005,
                    height: 1.0,
                    segments: 4,
                },
                line_mat(),
            );
            c.entity(l).insert(Gear::Line(k));
        }
        let float = prop(
            &mut c,
            "fishing float",
            Transform::from_translation(at),
            Shape::Sphere {
                radius: 0.032,
                segments: 12,
            },
            red(),
        );
        let quill = prop(
            &mut c,
            "fishing float quill",
            Transform::from_xyz(0.0, 0.07, 0.0),
            Shape::Cylinder {
                radius: 0.006,
                height: 0.1,
                segments: 6,
            },
            StandardMaterial::hex(0xf2efe6).with_roughness(0.5),
        );
        c.entity(quill).insert(ChildOf(float));
        c.entity(float).insert(Gear::Float);
    }
    queue.apply(world);
    ripple(world, at);
    trigger(world, h, "cast");
    splash(world, h, at);
}

/// The float went under and E came in time: a fish on.
fn strike(world: &mut World, h: Entity, spot: Entity) {
    let Some(mut a) = world.get::<Angling>(h).cloned() else {
        return;
    };
    let Some(records) = world.get_resource::<RpgRecords>().cloned() else {
        return;
    };
    let hour = world.get_resource::<GameClock>().map_or(12.0, |c| c.hour()) as f32;
    let Some(def) = fishing::choose(&records, a.water, hour, &mut a.dice).cloned() else {
        tell(world, "fish", "Nothing", "Nothing lives in this water");
        end(world, h);
        return;
    };
    let strength = world
        .get::<engine_rpg::stats::Attributes>(h)
        .map_or(4, |s| s.strength);
    let weight = fishing::weigh(&def, &mut a.dice);
    let line = a.cast.distance(a.from) as f32;
    let seed = (a.dice.f() * 1e6) as u64;
    a.line0 = line;
    a.phase = Phase::Fighting(Box::new(Fight::new(&def, weight, line, strength, seed)));
    world.entity_mut(h).insert(a);
    if let Some(mut i) = world.get_mut::<Interactable>(spot) {
        i.verb = "Reel (hold)".into();
    }
}

/// The line in, the gear put away.
pub fn end(world: &mut World, h: Entity) {
    world.entity_mut(h).remove::<(Angling, Using, Reel)>();
    reel_values(world, h, 0.0, 0.0, 0.0);
    let gear: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, With<Gear>>();
        q.iter(world).collect()
    };
    for e in gear {
        if world.get_entity(e).is_ok() {
            world.despawn(e);
        }
    }
    let spot = {
        let mut q = world.query_filtered::<Entity, With<FishingSpot>>();
        q.iter(world).next()
    };
    if let Some(s) = spot
        && let Some(mut i) = world.get_mut::<Interactable>(s)
    {
        i.verb = "Cast a line".into();
    }
}

/// A moment for the sound (and the body, should it have a clip for it): "cast", "bite".
fn trigger(world: &mut World, h: Entity, name: &str) {
    world.write_message(engine::world::animation::AnimationTrigger {
        entity: h,
        name: name.into(),
    });
}

/// The float (or what tugs it) going into the water at `at`.
fn splash(world: &mut World, h: Entity, at: DVec3) {
    world.write_message(engine::world::WaterSplash {
        position: at,
        velocity: Vec3::new(0.0, -3.0, 0.0),
        radius: 0.05,
        mass_kg: 0.02,
        source: Some(h),
    });
}

/// The reel, the line's strain and the fish's run on the player's animation values, for the
/// sound of the reel clicking, the line hissing and the rod creaking (all 0 with no fish on).
fn reel_values(world: &mut World, h: Entity, reel: f32, strain: f32, run: f32) {
    if let Some(mut p) = world.get_mut::<engine::world::animation::AnimationParams>(h) {
        p.set("reel", reel);
        p.set("line_strain", strain);
        p.set("fish_run", run);
    }
}

fn ripple(world: &mut World, at: DVec3) {
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut c = Commands::new(&mut queue, world);
        let e = prop(
            &mut c,
            "fishing ripple",
            Transform::from_translation(at + DVec3::Y * 0.005).with_scale(Vec3::splat(0.2)),
            Shape::Torus {
                radius: 1.0,
                tube: 0.02,
                segments: 24,
            },
            StandardMaterial::hex(0xdfe8ec).with_roughness(0.1),
        );
        c.entity(e).insert(Ripple { age: 0.0 });
    }
    queue.apply(world);
}

/// The keys: E held reels in (`Update`).
pub fn read_reel(world: &mut World) {
    let Some(held) = world
        .get_resource::<engine::input::ActionState>()
        .map(|a| a.pressed("interact"))
    else {
        return;
    };
    let Some(h) = hero(world) else { return };
    if let Some(mut r) = world.get_mut::<Reel>(h)
        && r.0 != held
    {
        r.0 = held;
    }
}

/// A line out, step by step: the wait, the bite, the fight (`Update`).
pub fn angle(world: &mut World) {
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.delta_secs().max(0.0));
    // Rings spread and fade.
    let rings: Vec<(Entity, f32)> = {
        let mut q = world.query::<(Entity, &mut Ripple, &mut Transform)>();
        q.iter_mut(world)
            .map(|(e, mut r, mut t)| {
                r.age += dt;
                t.scale = Vec3::new(0.2 + 1.1 * r.age, 1.0, 0.2 + 1.1 * r.age);
                (e, r.age)
            })
            .collect()
    };
    for (e, age) in rings {
        if age > 1.4 {
            world.despawn(e);
        }
    }
    let Some(h) = hero(world) else { return };
    let Some(mut a) = world.get::<Angling>(h).cloned() else {
        return;
    };
    let feet = world
        .get::<Transform>(h)
        .map_or(a.from, |t| t.translation - DVec3::Y * 0.95);
    if feet.distance(a.from) > WANDER_M {
        end(world, h);
        return;
    }
    a.t += dt;
    let surface = world
        .get_resource::<Water>()
        .and_then(|w| w.sample(a.cast))
        .map_or(a.cast.y, |s| s.surface_height);
    let spot = world.get::<Using>(h).map(|u| u.target);
    let mut float = DVec3::new(
        a.cast.x,
        surface + 0.012 * f64::from((a.t * 2.1).sin()),
        a.cast.z,
    );
    let mut bend = 0.0_f32;
    match a.phase.clone() {
        Phase::Waiting(left) => {
            let left = left - dt;
            if left <= 0.0 {
                let agility = world
                    .get::<engine_rpg::stats::Attributes>(h)
                    .map_or(4, |s| s.agility);
                a.phase = Phase::Biting(fishing::strike_window(agility));
                tell(world, "fish", "A bite!", "Strike now");
                ripple(world, a.cast);
                trigger(world, h, "bite");
                splash(world, h, a.cast);
                if let Some(s) = spot
                    && let Some(mut i) = world.get_mut::<Interactable>(s)
                {
                    i.verb = "Strike!".into();
                }
            } else {
                a.phase = Phase::Waiting(left);
            }
        }
        Phase::Biting(left) => {
            float.y = surface - 0.06 + 0.025 * f64::from((a.t * 17.0).sin());
            bend = 0.15;
            let left = left - dt;
            if left <= 0.0 {
                tell(world, "fish", "Gone", "It took the bait and was gone");
                let hour = world.get_resource::<GameClock>().map_or(12.0, |c| c.hour()) as f32;
                a.bait = false;
                a.phase = Phase::Waiting(fishing::bite_after(hour, false, false, &mut a.dice));
                if let Some(s) = spot
                    && let Some(mut i) = world.get_mut::<Interactable>(s)
                {
                    i.verb = "Reel in".into();
                }
            } else {
                a.phase = Phase::Biting(left);
            }
        }
        Phase::Fighting(mut f) => {
            let reel = world.get::<Reel>(h).is_some_and(|r| r.0);
            let end_of = f.step(reel, dt);
            reel_values(
                world,
                h,
                if reel { 1.0 } else { 0.0 },
                f.tension.min(1.0),
                if f.running { 1.0 } else { 0.0 },
            );
            // The float comes in along the cast as the line shortens, swinging aside on a run.
            let back = (1.0 - f.line_m / a.line0.max(0.1)).clamp(-0.5, 1.0);
            let towards = a.from.with_y(surface);
            let side = (a.cast - a.from)
                .with_y(0.0)
                .normalize_or(DVec3::X)
                .cross(DVec3::Y);
            let swing = f64::from(f.pull() * (a.t * 2.7).sin()) * 1.4;
            float = a
                .cast
                .with_y(surface - 0.04)
                .lerp(towards, f64::from(back) * 0.85)
                + side * swing;
            bend = 0.2 + 0.6 * f.tension;
            if let Some(mut r) = world.get_resource_mut::<Readouts>() {
                r.set("Line", format!("{:.0} m", f.line_m));
                let n = (f.tension * 10.0).round().clamp(0.0, 10.0) as usize;
                r.set("Strain", format!("{}{}", "▮".repeat(n), "▯".repeat(10 - n)));
                r.set("Fish", if f.running { "running" } else { "resting" });
            }
            match end_of {
                Some(Outcome::Landed) => {
                    let records = world
                        .get_resource::<RpgRecords>()
                        .cloned()
                        .unwrap_or_default();
                    let def = records.fish.get(&f.fish).cloned().unwrap_or_default();
                    let _ = engine::core::registry::call_api(
                        world,
                        "rpg.give",
                        serde_json::json!({"item": def.item, "count": 1}),
                    );
                    tell(
                        world,
                        "fish",
                        "Landed",
                        &format!("{}, {:.1} kg", def.name, f.weight_kg),
                    );
                    story(world, "fish_caught", h, &def.item, f64::from(f.weight_kg));
                    ripple(world, float);
                    end(world, h);
                    return;
                }
                Some(o) => {
                    let why = if o == Outcome::Snapped {
                        "The line snapped"
                    } else {
                        "It ran off all the line and was gone"
                    };
                    tell(world, "fish", "Lost", why);
                    story(world, "fish_lost", h, &f.fish, f64::from(f.weight_kg));
                    end(world, h);
                    return;
                }
                None => a.phase = Phase::Fighting(f),
            }
        }
    }
    world.entity_mut(h).insert(a);
    pose_gear(world, h, float, bend);
}

/// The rod up from the right hand towards the float, the line from its tip, the float.
fn pose_gear(world: &mut World, h: Entity, float: DVec3, bend: f32) {
    let (fist, facing) = {
        let body = world.get::<GlobalTransform>(h).copied();
        let pose = world.get::<SkeletonPose>(h);
        let from_pose = body.zip(pose).and_then(|(b, p)| {
            let i = p.index_of("hand_r")?;
            p.bone_world(&b, i).map(|(hand, _)| hand)
        });
        let t = world.get::<Transform>(h).copied().unwrap_or_default();
        let fallback = t.translation + (t.rotation * Vec3::new(0.3, 0.1, -0.2)).as_dvec3();
        (from_pose.unwrap_or(fallback), t.rotation * Vec3::NEG_Z)
    };
    let to = (float - fist)
        .as_vec3()
        .with_y(0.0)
        .normalize_or(facing.with_y(0.0));
    // Held up at forty degrees, lower as the fish pulls it down.
    let up = (0.75 - 0.35 * bend).clamp(0.25, 0.85);
    let dir = (to * (1.0 - up) + Vec3::Y * up).normalize();
    // Bowed towards the float as the line is strained: a curve from the fist along `dir`,
    // its tip pulled round and down.
    let towards = (float - fist).as_vec3().normalize_or(dir);
    let bowed = (dir + (towards - dir) * (0.85 * bend).min(0.9)).normalize_or(dir);
    let reach = ROD_M * (1.0 - 0.12 * bend);
    let knee = fist + (dir * (ROD_M * 0.5)).as_dvec3();
    let tip = fist + (bowed * reach).as_dvec3();
    let along = |u: f64| {
        let v = 1.0 - u;
        fist * (v * v) + knee * (2.0 * u * v) + tip * (u * u)
    };
    let gear: Vec<(Entity, Gear)> = {
        let mut q = world.query::<(Entity, &Gear)>();
        q.iter(world).map(|(e, g)| (e, *g)).collect()
    };
    // The line sags between the tip and the float, less as it is strained.
    let mid = tip.lerp(float, 0.55) - DVec3::Y * f64::from(0.35 * (1.0 - bend).max(0.0));
    for (e, g) in gear {
        let Some(mut t) = world.get_mut::<Transform>(e) else {
            continue;
        };
        match g {
            Gear::Rod(k) => {
                let (a, b) = (along(f64::from(k) / 3.0), along(f64::from(k + 1) / 3.0));
                let d = (b - a).as_vec3();
                let len = d.length().max(0.01);
                t.translation = a.lerp(b, 0.5);
                t.rotation = Quat::from_rotation_arc(Vec3::Y, d / len);
                // A little long, so the joints overlap.
                t.scale = Vec3::new(1.0, len + 0.02, 1.0);
            }
            Gear::Float => t.translation = float,
            Gear::Line(k) => {
                let (a, b) = if k == 0 { (tip, mid) } else { (mid, float) };
                let d = (b - a).as_vec3();
                let len = d.length().max(0.01);
                t.translation = a.lerp(b, 0.5);
                t.rotation = Quat::from_rotation_arc(Vec3::Y, d / len);
                t.scale = Vec3::new(1.0, len, 1.0);
            }
        }
    }
}

/// For the tour: a cast from where the player stands, as if they had pressed at the water.
pub fn tour_cast(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let spot = {
        let mut q = world.query_filtered::<(Entity, &Interactable), With<FishingSpot>>();
        q.iter(world).find(|(_, i)| i.enabled).map(|(e, _)| e)
    };
    match spot {
        Some(s) => cast(world, h, s),
        None => tracing::warn!("tour: no water to cast a line into"),
    }
}

/// For the tour: the fish takes the bait now.
pub fn tour_bite(world: &mut World) {
    let Some(h) = hero(world) else { return };
    if let Some(mut a) = world.get_mut::<Angling>(h)
        && matches!(a.phase, Phase::Waiting(_))
    {
        a.phase = Phase::Waiting(0.0);
    }
}

/// For the tour: struck at the bite, and `fish` (`kg`) on the line with `line_m` of it out,
/// the line strained `tension` and the fish running or resting.
pub fn tour_fight(
    world: &mut World,
    fish: &str,
    kg: f32,
    line_m: f32,
    tension: f32,
    running: bool,
) {
    let Some(h) = hero(world) else { return };
    if world
        .get::<Angling>(h)
        .is_some_and(|a| !matches!(a.phase, Phase::Fighting(_)))
        && let Some(s) = world.get::<Using>(h).map(|u| u.target)
    {
        strike(world, h, s);
    }
    let def = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.fish.get(fish).cloned());
    let Some(def) = def else { return };
    if let Some(mut a) = world.get_mut::<Angling>(h) {
        let mut f = Fight::new(&def, kg, line_m, 5, 7);
        f.tension = tension;
        f.running = running;
        f.left_s = 30.0;
        a.line0 = a.line0.max(line_m);
        a.phase = Phase::Fighting(Box::new(f));
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (offer_spot, read_reel, use_spot, angle).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::{WaterQuery, WaterSample};

    /// A lake past z = -4, two metres deep, its surface at 0.
    struct Lake;
    impl WaterQuery for Lake {
        fn sample(&self, p: DVec3) -> Option<WaterSample> {
            (p.z < -4.0).then_some(WaterSample {
                surface_height: 0.0,
                depth: 2.0,
                velocity: Vec3::ZERO,
                normal: Vec3::Y,
            })
        }
    }

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        register(&mut app);
        app.insert_resource(Water(std::sync::Arc::new(Lake)));
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_xyz(0.0, 0.3 + 0.95, 0.0),
            ))
            .id();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            serde_json::json!({"name": "Wren", "origin": "valley_hand",
                   "points": ["agility", "endurance"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update_n(2);
        (app, h)
    }

    fn spot(app: &mut App) -> Option<(Entity, Interactable)> {
        let mut q = app
            .world
            .query_filtered::<(Entity, &Interactable), With<FishingSpot>>();
        q.iter(&app.world).next().map(|(e, i)| (e, i.clone()))
    }

    fn press(app: &mut App, h: Entity, target: Entity) {
        app.world.write_message(Interact {
            actor: h,
            target,
            from: DVec3::ZERO,
        });
        app.update_n(1);
    }

    fn heard(app: &App, kind: &str) -> bool {
        let ev = app
            .world
            .resource::<bevy_ecs::message::Messages<engine::world::StoryEvent>>();
        ev.get_cursor().read(ev).any(|e| e.kind == kind)
    }

    #[test]
    fn a_rod_by_the_water_casts_and_a_patient_hand_lands_a_fish() {
        let (mut app, h) = app();
        // No rod: the water offers nothing.
        app.update_n(8);
        assert!(spot(&mut app).is_none_or(|(_, i)| !i.enabled));
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.give",
            serde_json::json!({"item": "fishing_rod", "count": 1}),
        )
        .unwrap();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.give",
            serde_json::json!({"item": "worms", "count": 2}),
        )
        .unwrap();
        app.update_n(8);
        let (s, i) = spot(&mut app).expect("a spot over the lake");
        assert!(i.enabled && i.verb == "Cast a line");
        let at = app.world.get::<Transform>(s).unwrap().translation;
        assert!(at.z < -4.0 && at.y.abs() < 1e-6, "{at}");
        // Cast: the float out, a worm on the hook.
        press(&mut app, h, s);
        let a = app.world.get::<Angling>(h).cloned().expect("a line out");
        assert!(a.bait && a.water == "lake");
        // The float went in with a plop the water and the sound hear.
        let splashes = app
            .world
            .resource::<bevy_ecs::message::Messages<engine::world::WaterSplash>>();
        assert!(
            splashes
                .get_cursor()
                .read(splashes)
                .any(|s| s.source == Some(h))
        );
        assert_eq!(app.world.get::<Belongings>(h).unwrap().count("worms"), 1);
        let gear = {
            let mut q = app.world.query::<&Gear>();
            q.iter(&app.world).count()
        };
        assert_eq!(gear, 6, "three lengths of rod, two of line, the float");
        // Something bites.
        if let Some(mut a) = app.world.get_mut::<Angling>(h) {
            a.phase = Phase::Waiting(0.01);
        }
        app.update_n(1);
        assert!(matches!(
            app.world.get::<Angling>(h).unwrap().phase,
            Phase::Biting(_)
        ));
        assert_eq!(app.world.get::<Interactable>(s).unwrap().verb, "Strike!");
        press(&mut app, h, s);
        let Phase::Fighting(f) = app.world.get::<Angling>(h).unwrap().phase.clone() else {
            panic!("no fish on");
        };
        let records = RpgRecords::base();
        let def = records.fish.get(&f.fish).unwrap().clone();
        assert!(def.waters.iter().any(|w| w == "lake"));
        // Reel only while it rests and the line isn't strained.
        let mut landed = false;
        for _ in 0..(150 * 60) {
            let Some(Phase::Fighting(f)) = app.world.get::<Angling>(h).map(|a| a.phase.clone())
            else {
                landed = true;
                break;
            };
            let reel = !f.running && f.tension < 0.6;
            app.world.entity_mut(h).insert(Reel(reel));
            app.update_n(1);
            if heard(&app, "fish_caught") {
                landed = true;
                break;
            }
        }
        assert!(landed);
        assert!(heard(&app, "fish_caught"), "the story hears the catch");
        assert_eq!(app.world.get::<Belongings>(h).unwrap().count(&def.item), 1);
        assert!(app.world.get::<Angling>(h).is_none());
        assert!(app.world.get::<Using>(h).is_none());
        let gear = {
            let mut q = app.world.query::<&Gear>();
            q.iter(&app.world).count()
        };
        assert_eq!(gear, 0);
    }

    #[test]
    fn reeling_hard_against_a_big_pike_snaps_the_line() {
        let (mut app, h) = app();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.give",
            serde_json::json!({"item": "fishing_rod", "count": 1}),
        )
        .unwrap();
        app.update_n(8);
        let (s, _) = spot(&mut app).unwrap();
        press(&mut app, h, s);
        assert!(!app.world.get::<Angling>(h).unwrap().bait, "no worms");
        let records = RpgRecords::base();
        let pike = records.fish.get("pike").unwrap().clone();
        if let Some(mut a) = app.world.get_mut::<Angling>(h) {
            a.line0 = 8.0;
            a.phase = Phase::Fighting(Box::new(Fight::new(&pike, 7.5, 8.0, 4, 3)));
        }
        app.world.entity_mut(h).insert(Reel(true));
        let mut lost = false;
        for _ in 0..(60 * 60) {
            app.update_n(1);
            if heard(&app, "fish_lost") {
                lost = true;
                break;
            }
            if app.world.get::<Angling>(h).is_none() {
                break;
            }
        }
        assert!(lost, "the line held against a pike reeled hard");
        assert_eq!(app.world.get::<Belongings>(h).unwrap().count("pike"), 0);
        // Walking off with a line out reels it in.
        press(&mut app, h, s);
        assert!(app.world.get::<Angling>(h).is_some());
        app.world.get_mut::<Transform>(h).unwrap().translation.x += 5.0;
        app.update_n(1);
        assert!(app.world.get::<Angling>(h).is_none());
    }
}
