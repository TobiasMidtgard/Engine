//! Hunting and survival in the Valley (G15; the rules are engine_rpg's `survival` and
//! `hunting`, engine-design/rpg-gap-plan/hunting-rpg.md).
//!
//! * **The air on you** ([`feel_the_air`]): the hero's [`Surroundings`] from the weather (the
//!   air at their height, wind, rain or snow, sun), the room they are in, the nearest fire and
//!   the water they stand in, for the rules' cold, heat and wet.
//! * **Spoor** ([`Spoor`], [`lay_spoor`]): every deer, boar, wolf, fox, bear and rabbit leaves a
//!   print each stride, kept a game day; a wounded one bleeds a drop every few meters (the
//!   particles module's blood marks, which everyone sees).
//! * **Reading tracks** ([`read_tracks`]): crouched, the hero reads the prints near them that
//!   are young enough for their Perception (and the Hunter perk): they show pale on the ground,
//!   older fainter, the grass parted over the nearest of them and a glowing mote over each at
//!   the grass tops (the reader's eye, as a hunter's sense in RDR2's Eagle Eye), and a line says
//!   what made the freshest, how old it is and which way it went.
//! * **Clean kills**: a body is skinned at the grade its death earned (see `craft`).
//!
//! The story can lay a trail to follow (`rpg.lay_trail`) and ask what the hero can read
//! (`rpg.tracks`).

use std::collections::HashMap;

use engine::prelude::*;
use engine::world::LocomotionState;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine_npc::{Animal, NpcVitals, Species};
use engine_rpg::survival::{Needs, Surroundings};
use engine_rpg::{Attributes, Skills};
use engine_ui::toast::{self, ToastKind};
use serde_json::{Value, json};

use crate::flow::hero;

/// Prints are kept this long (game hours), and at most this many.
const KEEP_H: f64 = 24.0;
const MAX_PRINTS: usize = 6000;
/// The hero reads prints this near.
pub const READ_M: f64 = 25.0;
/// At most this many prints show at once.
const SHOWN: usize = 90;
/// A wounded animal bleeds a drop every this many meters.
const BLOOD_EVERY_M: f64 = 2.6;
/// The grass is parted over this many of the read prints nearest the hero (the renderer bends
/// grass round the 16 benders nearest the camera; the hero and its wake take three), and this
/// wide (m).
const PARTED: usize = 9;
const PARTED_R: f32 = 0.3;
/// A read print's mote hangs this high over it, at the grass tops (m), this big (m).
const MOTE_UP_M: f64 = 0.5;
const MOTE_R: f32 = 0.028;

/// One print: where, which way the animal went (x, z), what made it, when, and whether it was
/// blood.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Print {
    pub pos: DVec3,
    pub dir: [f32; 2],
    pub species: Species,
    pub at_h: f64,
    pub blood: bool,
    pub left: bool,
}

/// The Valley's spoor: every print an animal left in the last game day.
#[derive(Resource, Debug, Default)]
pub struct Spoor {
    pub prints: Vec<Print>,
    /// Each animal's last print and last drop of blood, and which foot is next.
    last: HashMap<Entity, (DVec3, DVec3, bool)>,
}

/// Which animals leave prints worth reading, and their stride (m).
pub fn stride(s: Species) -> Option<f64> {
    Some(match s {
        Species::Deer => 1.3,
        Species::Boar => 0.9,
        Species::Wolf => 1.2,
        Species::Fox => 0.8,
        Species::Bear => 1.5,
        Species::Rabbit => 0.7,
        _ => return None,
    })
}

/// "red deer", "wolf", for the reading line.
pub fn track_name(s: Species) -> &'static str {
    match s {
        Species::Deer => "Red deer",
        Species::Boar => "Boar",
        Species::Wolf => "Wolf",
        Species::Fox => "Fox",
        Species::Bear => "Bear",
        Species::Rabbit => "Rabbit",
        _ => "Animal",
    }
}

fn game_h(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn ground_y(world: &World, x: f64, z: f64, or: f64) -> f64 {
    world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(x, or + 2.0, z)))
        .unwrap_or(or)
}

/// A drop of blood on the ground (the particles module's mark, if it is there).
fn bleed_at(world: &mut World, p: DVec3) {
    let _ = engine::core::registry::call_api(
        world,
        "vfx.mark",
        json!({"kind": "blood", "position": [p.x, p.y + 0.02, p.z], "radius": 0.14,
               "life": 1800.0, "strength": 0.9}),
    );
}

/// Every animal that walks leaves prints; a wounded one bleeds (`Update`).
pub fn lay_spoor(world: &mut World, mut every: Local<u32>) {
    *every += 1;
    if !every.is_multiple_of(4) {
        return;
    }
    let now = game_h(world);
    let animals: Vec<(Entity, DVec3, Species, bool)> = {
        let mut q = world.query::<(Entity, &Transform, &Animal, Option<&NpcVitals>)>();
        q.iter(world)
            .filter(|(_, _, a, v)| stride(a.species).is_some() && v.is_none_or(|v| v.health > 0.0))
            .map(|(e, t, a, v)| {
                let hurt = v.is_some_and(|v| v.health < 0.75 * v.max_health);
                (e, t.translation, a.species, hurt)
            })
            .collect()
    };
    world.init_resource::<Spoor>();
    let mut bleed = Vec::new();
    let mut new = Vec::new();
    {
        let mut spoor = world.resource_mut::<Spoor>();
        for (e, p, species, hurt) in animals {
            let step = stride(species).unwrap_or(1.0);
            let (last, last_blood, left) = *spoor.last.entry(e).or_insert((p, p, false));
            let d = DVec2::new(p.x - last.x, p.z - last.z);
            if d.length() >= step {
                let dir = d.normalize_or_zero().as_vec2();
                new.push(Print {
                    pos: p,
                    dir: [dir.x, dir.y],
                    species,
                    at_h: now,
                    blood: false,
                    left,
                });
                let lb = if hurt && p.distance(last_blood) >= BLOOD_EVERY_M {
                    bleed.push(p);
                    p
                } else {
                    last_blood
                };
                spoor.last.insert(e, (p, lb, !left));
            }
        }
    }
    for mut print in new {
        print.pos.y = ground_y(world, print.pos.x, print.pos.z, print.pos.y);
        world.resource_mut::<Spoor>().prints.push(print);
    }
    for p in bleed {
        let y = ground_y(world, p.x, p.z, p.y);
        let at = DVec3::new(p.x, y, p.z);
        bleed_at(world, at);
        world.resource_mut::<Spoor>().prints.push(Print {
            pos: at,
            dir: [0.0, 1.0],
            species: Species::Deer,
            at_h: now,
            blood: true,
            left: false,
        });
    }
    let mut spoor = world.resource_mut::<Spoor>();
    if every.is_multiple_of(240) || spoor.prints.len() > MAX_PRINTS {
        spoor.prints.retain(|p| now - p.at_h < KEEP_H);
        let n = spoor.prints.len();
        if n > MAX_PRINTS {
            spoor.prints.drain(0..n - MAX_PRINTS);
        }
    }
}

/// Lays a trail of `species` prints from `from` to `to` (world x, z), the newest at `to`,
/// `age_h` old there and older back along it at the animal's pace; with `blood`, drops of
/// blood along it too.
pub fn lay_trail(
    world: &mut World,
    species: Species,
    from: DVec2,
    to: DVec2,
    age_h: f64,
    blood: bool,
) -> usize {
    let now = game_h(world);
    let step = stride(species).unwrap_or(1.0);
    let len = from.distance(to);
    let n = (len / step).floor() as usize;
    if n == 0 {
        return 0;
    }
    let dir = (to - from).normalize_or_zero();
    // A walking deer covers about a meter a second: older back along the trail.
    let pace_h = 1.0 / 3600.0;
    let side = DVec2::new(-dir.y, dir.x);
    let mut laid = 0;
    let mut since_blood = 0.0;
    for k in 0..=n {
        let t = k as f64 / n as f64;
        // A gentle wander either side of the line.
        let wander = (t * std::f64::consts::TAU * 1.5).sin() * 1.2;
        let p = from + (to - from) * t + side * wander;
        let y = ground_y(world, p.x, p.y, 0.0);
        let at_h = now - age_h - (len * (1.0 - t)) * pace_h;
        let print = Print {
            pos: DVec3::new(p.x, y, p.y),
            dir: [dir.x as f32, dir.y as f32],
            species,
            at_h,
            blood: false,
            left: k % 2 == 0,
        };
        world.init_resource::<Spoor>();
        world.resource_mut::<Spoor>().prints.push(print);
        laid += 1;
        since_blood += step;
        if blood && since_blood >= BLOOD_EVERY_M {
            since_blood = 0.0;
            let at = DVec3::new(p.x + side.x * 0.3, y, p.y + side.y * 0.3);
            bleed_at(world, at);
            world.resource_mut::<Spoor>().prints.push(Print {
                blood: true,
                pos: at,
                ..print
            });
        }
    }
    laid
}

/// What the hero can read from here: the prints within [`READ_M`] young enough for them,
/// freshest first.
pub fn readable(world: &mut World, h: Entity) -> Vec<Print> {
    let Some(at) = world.get::<Transform>(h).map(|t| t.translation) else {
        return Vec::new();
    };
    let raining = world
        .get_resource::<engine::world::WeatherState>()
        .is_some_and(|w| w.precipitation_mm_h > 0.3);
    let limit = engine_rpg::hunting::track_limit_h(
        world.get::<Attributes>(h),
        world.get::<Skills>(h),
        world.get::<Needs>(h),
        raining,
    );
    let now = game_h(world);
    let Some(spoor) = world.get_resource::<Spoor>() else {
        return Vec::new();
    };
    let mut v: Vec<Print> = spoor
        .prints
        .iter()
        .filter(|p| p.pos.distance(at) <= READ_M && now - p.at_h <= limit && now >= p.at_h)
        .copied()
        .collect();
    v.sort_by(|a, b| b.at_h.total_cmp(&a.at_h));
    v
}

/// "a few minutes", "a quarter hour", "an hour", "half a day".
pub fn age_words(h: f64) -> String {
    let m = (h * 60.0).max(0.0);
    match m {
        m if m < 8.0 => "a few minutes old".into(),
        m if m < 22.0 => "a quarter hour old".into(),
        m if m < 45.0 => "half an hour old".into(),
        m if m < 90.0 => "an hour old".into(),
        m if m < 600.0 => format!("{} hours old", (m / 60.0).round()),
        _ => "half a day old".into(),
    }
}

/// "north", "south-west", for a heading (x, z; −Z is north).
pub fn compass(dir: [f32; 2]) -> &'static str {
    let a = (dir[0]).atan2(-dir[1]).to_degrees();
    let a = (a + 360.0) % 360.0;
    const NAMES: [&str; 8] = [
        "north",
        "north-east",
        "east",
        "south-east",
        "south",
        "south-west",
        "west",
        "north-west",
    ];
    NAMES[(((a + 22.5) / 45.0) as usize) % 8]
}

/// The line for what is read (freshest first): the freshest prints, what made them, how old,
/// which way they go, and whether it bleeds.
pub fn reading_line(prints: &[Print], now: f64) -> Option<String> {
    let Some(p) = prints.iter().find(|p| !p.blood) else {
        return prints
            .first()
            .map(|b| format!("Blood, {}", age_words(now - b.at_h)));
    };
    let bleeding = prints
        .iter()
        .any(|q| q.blood && q.pos.distance(p.pos) < 8.0 && (q.at_h - p.at_h).abs() < 0.25);
    Some(format!(
        "{} tracks, {}, going {}{}",
        track_name(p.species),
        age_words(now - p.at_h),
        compass(p.dir),
        if bleeding { ". It is bleeding" } else { "" }
    ))
}

/// The prints showing now and what they were shown for.
#[derive(Resource, Debug, Default)]
pub struct Shown {
    ents: Vec<Entity>,
    /// The prints shown (bits of position and time), to redraw only on a change.
    key: u64,
    /// Reading (crouched) since this game hour; the line said.
    reading: bool,
}

/// Reads afresh (the line said again, the prints drawn again): for a new place.
pub fn reread(world: &mut World) {
    world.init_resource::<Shown>();
    let mut s = world.resource_mut::<Shown>();
    s.reading = false;
    s.key = 0;
}

fn print_meshes(p: &Print, fade: f32) -> Vec<(DVec3, Quat, [f32; 3], StandardMaterial)> {
    let yaw = (-p.dir[0]).atan2(-p.dir[1]);
    let turn = Quat::from_rotation_y(yaw);
    let side = if p.left { -1.0 } else { 1.0 };
    let off = |x: f32, z: f32| (turn * Vec3::new(x, 0.0, z)).as_dvec3();
    let base = p.pos + off(0.11 * side, 0.0) + DVec3::Y * 0.012;
    let glow = 0.25 + 0.75 * fade;
    let pale = StandardMaterial::hex(0xd9c79a)
        .with_roughness(1.0)
        .with_emissive([1.0, 0.86, 0.55], 0.55 * glow);
    if p.blood {
        let red = StandardMaterial::hex(0x5a0c08)
            .with_roughness(0.35)
            .with_emissive([1.0, 0.12, 0.06], 0.35 * glow);
        return vec![(p.pos + DVec3::Y * 0.01, turn, [0.2, 0.01, 0.2], red)];
    }
    match p.species {
        // A cloven hoof: two halves.
        Species::Deer | Species::Boar => {
            let (w, l) = if p.species == Species::Deer {
                (0.035, 0.08)
            } else {
                (0.04, 0.065)
            };
            vec![
                (base + off(-0.025, 0.0), turn, [w, 0.01, l], pale),
                (base + off(0.025, 0.0), turn, [w, 0.01, l], pale),
            ]
        }
        // A paw: the pad and the toes ahead of it.
        Species::Wolf | Species::Fox | Species::Bear => {
            let k = match p.species {
                Species::Bear => 2.2,
                Species::Fox => 0.7,
                _ => 1.0,
            };
            vec![
                (base, turn, [0.06 * k, 0.01, 0.055 * k], pale),
                (
                    base + off(0.0, -0.06 * k),
                    turn,
                    [0.07 * k, 0.01, 0.03 * k],
                    pale,
                ),
            ]
        }
        // A rabbit's long hind feet side by side.
        _ => vec![
            (base + off(-0.03, 0.0), turn, [0.03, 0.01, 0.1], pale),
            (base + off(0.03, 0.0), turn, [0.03, 0.01, 0.1], pale),
        ],
    }
}

/// Crouched, the hero reads the tracks round them (`Update`, a few times a second).
pub fn read_tracks(world: &mut World, mut every: Local<u32>) {
    *every += 1;
    if !every.is_multiple_of(10) {
        return;
    }
    world.init_resource::<Shown>();
    let Some(h) = hero(world) else { return };
    let crouched = world
        .get::<LocomotionState>(h)
        .is_some_and(|l| l.mode == engine::world::LocomotionMode::Crouch);
    let prints = if crouched {
        readable(world, h)
    } else {
        Vec::new()
    };
    let now = game_h(world);
    let shown: Vec<Print> = prints.iter().take(SHOWN).copied().collect();
    let key = shown.iter().fold(0xcbf2_9ce4_8422_2325_u64, |k, p| {
        (k ^ (p.pos.x * 10.0) as i64 as u64 ^ ((p.pos.z * 10.0) as i64 as u64).rotate_left(21))
            .wrapping_mul(0x0100_0000_01b3)
    });
    let said = world.resource::<Shown>().reading;
    if crouched && !said {
        // Indoors (a cellar, a barrow) there is no ground to read: say only what is there.
        let at = world.get::<Transform>(h).map(|t| t.translation);
        let indoors = at.is_some_and(|p| {
            world
                .get_resource::<engine::world::interior::Indoors>()
                .is_some_and(|i| i.room_at(p).is_some())
        });
        let line = reading_line(&prints, now)
            .or_else(|| (!indoors).then(|| "No tracks you can read here".to_string()));
        if let Some(line) = line {
            toast::notify(world, ToastKind::Info, "ui_search", "Tracks", &line, 4.5);
        }
        // Something to read: the hero bends to it (the animation module's study_track).
        if !prints.is_empty() {
            world.write_message(AnimationTrigger {
                entity: h,
                name: "study_track".into(),
            });
        }
        world.resource_mut::<Shown>().reading = true;
    } else if !crouched && said {
        world.resource_mut::<Shown>().reading = false;
    }
    if world.resource::<Shown>().key == key
        && (crouched || world.resource::<Shown>().ents.is_empty())
    {
        return;
    }
    let old = std::mem::take(&mut world.resource_mut::<Shown>().ents);
    for e in old {
        if world.get_entity(e).is_ok() {
            world.despawn(e);
        }
    }
    let limit = engine_rpg::hunting::track_limit_h(
        world.get::<Attributes>(h),
        world.get::<Skills>(h),
        world.get::<Needs>(h),
        false,
    )
    .max(0.01);
    let mut ents = Vec::new();
    let me = world
        .get::<Transform>(h)
        .map_or(DVec3::ZERO, |t| t.translation);
    let mut nearest: Vec<&Print> = shown.iter().collect();
    nearest.sort_by(|a, b| a.pos.distance(me).total_cmp(&b.pos.distance(me)));
    for p in &shown {
        let fade = (1.0 - ((now - p.at_h) / limit) as f32).clamp(0.0, 1.0);
        for (at, rot, size, m) in print_meshes(p, fade) {
            let e = world
                .spawn((
                    Name::new("track print"),
                    Transform::from_translation(at).with_rotation(rot),
                    MeshRenderer::new(Shape::Cuboid { size }, m).without_shadows(),
                ))
                .id();
            ents.push(e);
        }
        // Over the grass, where the eye finds it: gold for a print, red for blood, fainter
        // as it ages.
        let glow = 0.35 + 0.65 * fade;
        let (hex, tint) = if p.blood {
            (0x7a1410, [1.0, 0.16, 0.08])
        } else {
            (0xe8d29a, [1.0, 0.82, 0.45])
        };
        let mote = StandardMaterial::hex(hex)
            .with_roughness(1.0)
            .with_emissive(tint, 2.4 * glow);
        let e = world
            .spawn((
                Name::new("track mote"),
                Transform::from_translation(p.pos + DVec3::Y * MOTE_UP_M),
                MeshRenderer::new(
                    Shape::Sphere {
                        radius: MOTE_R,
                        segments: 8,
                    },
                    mote,
                )
                .without_shadows(),
            ))
            .id();
        ents.push(e);
    }
    // The grass parted over the nearest, so the prints themselves show through it.
    for p in nearest.into_iter().filter(|p| !p.blood).take(PARTED) {
        let e = world
            .spawn((
                Name::new("track parting"),
                Transform::from_translation(p.pos + DVec3::Y * f64::from(PARTED_R) * 0.6),
                engine::render::GrassBender { radius: PARTED_R },
            ))
            .id();
        ents.push(e);
    }
    let mut s = world.resource_mut::<Shown>();
    s.ents = ents;
    s.key = key;
}

/// The air on the hero, for the rules' cold, heat and wet (`Update`, twice a second).
pub fn feel_the_air(world: &mut World, mut every: Local<u32>) {
    *every += 1;
    if *every % 30 != 1 {
        return;
    }
    let Some(h) = hero(world) else { return };
    let Some(at) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let w = world
        .get_resource::<engine::world::WeatherState>()
        .cloned()
        .unwrap_or_default();
    let indoors = world
        .get_resource::<engine::world::interior::Indoors>()
        .is_some_and(|i| !i.focus_room.is_empty());
    let fire_m = {
        let mut q = world.query::<(&GlobalTransform, &engine_fire::Burning)>();
        q.iter(world)
            .filter(|(_, b)| b.intensity > 0.05)
            .map(|(t, _)| t.translation().distance(at) as f32)
            .reduce(f32::min)
    };
    let in_water = world
        .get_resource::<engine::world::Water>()
        .and_then(|wq| wq.0.sample(at))
        .is_some_and(|s| s.surface_height > at.y + 1.0);
    let snow = matches!(
        w.precipitation_kind,
        engine::world::PrecipitationKind::Snow | engine::world::PrecipitationKind::Sleet
    );
    let sun = (w.sun_direction.y * 1.5).clamp(0.0, 1.0) * (1.0 - 0.8 * w.cloud_cover);
    let s = Surroundings {
        air_c: w.temperature_c - w.lapse_rate * (at.y.max(0.0) as f32),
        wind_ms: w.wind.length(),
        rain_mm_h: w.precipitation_mm_h,
        snow,
        // Indoors, or in under a doorway's lintel (round 70).
        sheltered: indoors || crate::shelter::under_a_lintel(world, at),
        fire_m,
        in_water,
        sun,
        // The moon the sky shows (a werebeast's change at the full).
        moon: world
            .get_resource::<engine_weather::Sky>()
            .map_or(0.0, |s| s.moon_phase),
    };
    world.entity_mut(h).insert(s);
}

/// The size class that keeps a pelt.
pub fn size_of(s: Species) -> engine_rpg::hunting::Size {
    use engine_rpg::hunting::Size;
    match s {
        Species::Rabbit | Species::Rat | Species::Bird => Size::Small,
        Species::Bear | Species::Horse => Size::Massive,
        _ => Size::Large,
    }
}

/// An animal calmed by the hero's Brinewing feather: its own skittishness, to put back.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Calmed(pub f32);

/// Animals near the hero are calmer while they carry the Brinewing feather (keepsakes): their
/// flight distance times [`engine_rpg::keepsakes::FEATHER_CALM`] (`Update`, twice a second).
pub fn calm_animals(world: &mut World, mut every: Local<u32>) {
    *every += 1;
    if !(*every).is_multiple_of(30) {
        return;
    }
    let Some(h) = hero(world) else { return };
    let k = engine_rpg::keepsakes::calm_factor(world, h);
    let me = world
        .get::<Transform>(h)
        .map_or(DVec3::ZERO, |t| t.translation);
    let mut q = world.query::<(Entity, &GlobalTransform, &Animal, Option<&Calmed>)>();
    let (calm, settle): (Vec<_>, Vec<_>) = q
        .iter(world)
        .filter_map(|(e, t, a, c)| {
            let near = t.translation().distance(me) < CALM_M;
            match (k < 1.0 && near, c) {
                (true, None) => Some((e, Some(a.skittishness))),
                (false, Some(_)) => Some((e, None)),
                _ => None,
            }
        })
        .partition(|(_, own)| own.is_some());
    for (e, own) in calm {
        let own = own.unwrap_or(1.0);
        if let Some(mut a) = world.get_mut::<Animal>(e) {
            a.skittishness = own * k;
        }
        world.entity_mut(e).insert(Calmed(own));
    }
    for (e, _) in settle {
        let own = world.get::<Calmed>(e).map_or(1.0, |c| c.0);
        if let Some(mut a) = world.get_mut::<Animal>(e) {
            a.skittishness = own;
        }
        world.entity_mut(e).remove::<Calmed>();
    }
}

/// The feather calms animals this near the hero, m.
const CALM_M: f64 = 90.0;

// ---------------------------------------------------------------- the body in the wilds

/// From this chill the hero shivers (Chilly), fully at Freezing.
pub const SHIVER_FROM: f32 = 120.0;
pub const SHIVER_FULL: f32 = 500.0;
/// The hero holds their hands to a fire this near, m (standing still, cold).
pub const WARM_HANDS_M: f32 = 1.8;
/// Slower than this the hero stands still, m/s.
const STILL_MS: f32 = 0.3;
/// A tired hero yawns about this often, real s.
pub const YAWN_EVERY_S: f32 = 75.0;
/// The skinning kneel lasts this long before the hide comes up, real s.
pub const SKIN_S: f32 = 1.6;

/// Where the hero's skinning is (the kneel, then the hide taken up).
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct Skinning {
    pub left_s: f32,
}

fn set_param(world: &mut World, e: Entity, key: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if (p.get(key) - v).abs() > 0.02 {
        p.set(key, v);
        world.entity_mut(e).insert(p);
    }
}

/// How hard the cold shakes a body with this chill, 0..1.
pub fn shiver(chill: f32) -> f32 {
    ((chill - SHIVER_FROM) / (SHIVER_FULL - SHIVER_FROM)).clamp(0.0, 1.0)
}

/// The cold shakes the hero; standing cold by a fire they warm their hands; tired, they yawn
/// now and then; skinning, they kneel, then take the hide up (the animation module's hunting
/// cues: `chill`, `warm_hands`, `skin`, `yawn`, `take_hide`). `Update`.
pub fn body_cues(world: &mut World, mut yawn_s: Local<f32>, mut was_tired: Local<bool>) {
    let Some(h) = hero(world) else { return };
    let dt = world.resource::<Time>().delta_secs();
    let needs = world.get::<Needs>(h).cloned().unwrap_or_default();
    let cold = shiver(needs.chill);
    set_param(world, h, "chill", cold);
    let still = world
        .get::<LocomotionState>(h)
        .is_none_or(|l| Vec2::new(l.velocity.x, l.velocity.z).length() < STILL_MS);
    let fire = world
        .get::<Surroundings>(h)
        .and_then(|s| s.fire_m)
        .is_some_and(|m| m <= WARM_HANDS_M);
    set_param(
        world,
        h,
        "warm_hands",
        if fire && still && needs.chill >= SHIVER_FROM * 0.6 {
            1.0
        } else {
            0.0
        },
    );
    // Tired: a yawn when it comes on, and now and then after.
    let tired = needs.weary_stage() >= 1;
    *yawn_s -= dt;
    if tired && (!*was_tired || *yawn_s <= 0.0) && still {
        world.write_message(AnimationTrigger {
            entity: h,
            name: "yawn".into(),
        });
        *yawn_s = YAWN_EVERY_S;
    }
    *was_tired = tired;
    // Skinning: down on the knees, then the hide comes up.
    let mut sk = *world.resource::<Skinning>();
    if sk.left_s > 0.0 {
        sk.left_s -= dt;
        if sk.left_s <= 0.0 {
            set_param(world, h, "skin", 0.0);
            world.write_message(AnimationTrigger {
                entity: h,
                name: "take_hide".into(),
            });
        } else {
            set_param(world, h, "skin", 1.0);
        }
        *world.resource_mut::<Skinning>() = sk;
    }
}

/// The hero starts skinning a kill (the kneel, then the hide).
pub fn start_skinning(world: &mut World) {
    world.init_resource::<Skinning>();
    world.resource_mut::<Skinning>().left_s = SKIN_S;
}

pub fn register(app: &mut App) {
    app.init_resource::<Spoor>()
        .init_resource::<Shown>()
        .init_resource::<Skinning>()
        .add_systems(
            Update,
            (
                (feel_the_air, lay_spoor, read_tracks).chain(),
                calm_animals,
                body_cues,
            ),
        );
    app.register_api(
        "rpg.lay_trail",
        "Lays a trail for the hero to read: {species (deer, boar, wolf, fox, bear, rabbit), \
         from: [x, z], to: [x, z] (world), age_min (how old at `to`, default 10), blood}. \
         Returns {laid}.",
        r#"{"species": "deer", "from": [100, -40], "to": [120, -60], "age_min": 10}"#,
        |world, args| {
            let species = match args
                .get("species")
                .and_then(Value::as_str)
                .unwrap_or("deer")
            {
                "deer" => Species::Deer,
                "boar" => Species::Boar,
                "wolf" => Species::Wolf,
                "fox" => Species::Fox,
                "bear" => Species::Bear,
                "rabbit" => Species::Rabbit,
                s => return Err(format!("no tracks for '{s}'")),
            };
            let xz = |k: &str| -> Result<DVec2, String> {
                let a: [f64; 2] = serde_json::from_value(args.get(k).cloned().unwrap_or_default())
                    .map_err(|_| format!("'{k}' must be [x, z]"))?;
                Ok(DVec2::from_array(a))
            };
            let age = args.get("age_min").and_then(Value::as_f64).unwrap_or(10.0) / 60.0;
            let blood = args.get("blood").and_then(Value::as_bool).unwrap_or(false);
            let laid = lay_trail(world, species, xz("from")?, xz("to")?, age, blood);
            Ok(json!({"laid": laid}))
        },
    )
    .register_api(
        "rpg.tracks",
        "What the hero can read from where they stand: {count, freshest: {species, age_min, \
         going, blood, distance_m}, line}.",
        "{}",
        |world, _| {
            let h = hero(world).ok_or("no hero")?;
            let now = game_h(world);
            let at = world
                .get::<Transform>(h)
                .map(|t| t.translation)
                .unwrap_or_default();
            let v = readable(world, h);
            let freshest = v.first().map(|p| {
                json!({"species": p.species.name(), "age_min": (now - p.at_h) * 60.0,
                       "going": compass(p.dir), "blood": p.blood,
                       "distance_m": p.pos.distance(at)})
            });
            Ok(json!({"count": v.len(), "freshest": freshest,
                      "line": reading_line(&v, now)}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heading_reads_as_a_compass_point_and_an_age_in_words() {
        assert_eq!(compass([0.0, -1.0]), "north");
        assert_eq!(compass([1.0, 0.0]), "east");
        assert_eq!(compass([-0.7, 0.7]), "south-west");
        assert_eq!(age_words(0.05), "a few minutes old");
        assert_eq!(age_words(0.25), "a quarter hour old");
        assert_eq!(age_words(3.0), "3 hours old");
    }
}
