//! Birds that give you away (the wiki's Stealth, "Animals": "a startled flock of birds tells
//! everyone within a hundred metres that something is moving").
//!
//! * **The flocks.** Rooks feed on the West End's green and in the kitchen gardens behind the
//!   north row (the NPC module's birds: they feed on the ground, look up at someone coming,
//!   and go up together at about 24 m from one walking, 10 m from one creeping, 32 m from
//!   one running).
//! * **Put up.** When [`UP_TOGETHER`] or more of a flock go up within [`UP_WINDOW_S`] of each
//!   other, startled by the hero, everyone awake within [`HEARD_M`] knows something is moving
//!   there: those within [`GO_LOOK_M`] hear the racket as a noise and go to look (the NPC
//!   module's "Who's there?"), and so does anyone watchful ([`crate::watch`]) within the
//!   hundred metres; the rest stop and stare that way a moment ("Hm?"). Once a flock has
//!   given the hero away it doesn't again for [`AGAIN_S`]. Story event `birds_up` (actor the
//!   hero, item the breed).
//! * So go round them, or creep past well out, or put them up when nobody is near enough to
//!   care.

use std::collections::HashMap;

use engine::prelude::*;
use engine::world::{NoiseEvent, StoryEvent};
use engine_npc::StandIn;
use engine_npc::notice::{CURIOUS, Notices, SEARCH, Stage, Suspect};
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_ui::toast::{self, ToastKind};

use crate::flow::hero;

/// A flock going up is known to everyone awake this far off (m) ...
pub const HEARD_M: f64 = 100.0;
/// ... and those this near (or watchful) go to look; the rest stop and look that way.
pub const GO_LOOK_M: f64 = 30.0;
/// The racket's reach as a noise (m): under the NPC module's loud-noise rousing.
pub const RACKET_M: f32 = 30.0;
/// This many of a flock going up within this long (s) is the flock put up.
pub const UP_TOGETHER: usize = 3;
pub const UP_WINDOW_S: f32 = 1.5;
/// A flock that gave the hero away doesn't again for this long (s).
pub const AGAIN_S: f32 = 60.0;

/// The village's flocks: id, breed, how many, where (the lane's frame, m), how far they range.
pub const FLOCKS: [(u32, &str, usize, [f64; 2], f32); 2] = [
    (9301, "rook", 7, [3.5, 9.0], 9.0),
    (9302, "rook", 9, [-6.0, -15.5], 11.0),
];

/// One of the village's birds, of the flock with this id.
#[derive(Component, Debug, Clone, Copy)]
pub struct VillageBird(pub u32);

/// What the flocks are doing: each bird in the air or not, those that went up lately (flock,
/// where, when), and when each flock last gave the hero away.
#[derive(Resource, Debug, Default, Clone)]
pub struct Flocks {
    up: HashMap<Entity, bool>,
    went: Vec<(u32, DVec3, f32)>,
    gave: HashMap<u32, f32>,
    t: f32,
}

/// A small hash for the birds' scatter.
fn jitter(seed: u64) -> f64 {
    let x = seed
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .rotate_left(17)
        .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    (x >> 40) as f64 / (1u64 << 24) as f64
}

/// The flocks put down on their ground once the village stands (`Update`, now and then).
fn put_down(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 2.0;
    let Some(site) = world.get_resource::<crate::stage::Site>().copied() else {
        return;
    };
    let have: Vec<u32> = world
        .query::<&VillageBird>()
        .iter(world)
        .map(|b| b.0)
        .collect();
    for (id, breed, n, [x, z], range) in FLOCKS {
        if have.contains(&id) {
            continue;
        }
        let home = site.at(crate::village::lane(x, z));
        for k in 0..n {
            let s = u64::from(id) * 131 + k as u64;
            let a = jitter(s) * std::f64::consts::TAU;
            let r = 0.6 + 2.6 * jitter(s ^ 0x55);
            let at = home + DVec3::new(a.cos() * r, 0.0, a.sin() * r);
            let yaw = (jitter(s ^ 0xaa) * std::f64::consts::TAU) as f32;
            world.spawn((
                Name::new(format!("{breed} {}", k + 1)),
                Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)),
                Animal {
                    home: Some(home),
                    range,
                    breed: Some(breed.to_string()),
                    ..Animal::new(Species::Bird)
                },
                Herd(id),
                StandIn::default(),
                VillageBird(id),
            ));
        }
    }
}

/// Whether `e` is one of the village's folk who'd look (the NPC module's residents, whose
/// noticing this is; not lying senseless or dead). The watch near hear the racket.
fn cares(world: &World, e: Entity, h: Entity) -> bool {
    e != h
        && world.get::<engine_npc::days::ResidentState>(e).is_some()
        && crate::bodies::body(world, e).is_none()
}

/// Something the hero set off at `at`: everyone awake within `heard_m` (who isn't down)
/// knows. Those within `go_look_m`, and the watchful, come to look; the rest look that way
/// (the NPC module's notice, as heard).
pub fn heads_turn(world: &mut World, h: Entity, at: DVec3, heard_m: f64, go_look_m: f64) {
    let now = world.resource::<Time>().elapsed_secs_f64();
    let near: Vec<(Entity, f64)> = world
        .query::<(Entity, &Transform)>()
        .iter(world)
        .map(|(e, t)| (e, t.translation.distance(at)))
        .filter(|&(_, d)| d <= heard_m)
        .collect();
    let mut cued = Vec::new();
    for (e, d) in near {
        if !cares(world, e, h) {
            continue;
        }
        let to = if d <= go_look_m || crate::watch::is_watchful(world, e) {
            SEARCH
        } else {
            CURIOUS
        };
        cued.push((e, to));
    }
    if let Some(mut n) = world.get_resource_mut::<Notices>() {
        for (e, to) in cued {
            let k = match n.of.iter().position(|s| s.0 == e) {
                Some(k) => k,
                None => {
                    n.of.push((
                        e,
                        Suspect {
                            who: None,
                            level: 0.0,
                            stage: Stage::Unaware,
                            cue: at,
                            cue_at: now,
                            seen: None,
                            since: now,
                            there: None,
                            turn: 0,
                            calm_until: 0.0,
                            by_noise: true,
                        },
                    ));
                    n.of.len() - 1
                }
            };
            let s = &mut n.of[k].1;
            if s.stage == Stage::Noticed {
                continue;
            }
            s.level = s.level.max(to);
            s.cue = at;
            s.cue_at = now;
            s.by_noise = true;
            if s.stage == Stage::Search {
                s.there = None;
            }
        }
    }
}

/// The flock went up at `at`, startled by the hero: everyone awake near knows.
pub fn put_up(world: &mut World, h: Entity, at: DVec3, breed: &str) {
    // Near: a racket, heard and gone to look at (the NPC module's hearing).
    world.write_message(NoiseEvent {
        position: at + DVec3::Y * 1.5,
        radius: RACKET_M,
        source: None,
    });
    // Further, to the hundred metres: they stop and look that way; the watchful go.
    heads_turn(world, h, at, HEARD_M, GO_LOOK_M);
    world.write_message(StoryEvent {
        kind: "birds_up".into(),
        actor: Some(h),
        item: breed.into(),
        ..Default::default()
    });
    // (No UI in a headless world: the toasts need its theme.)
    if world.contains_resource::<engine_ui::Theme>() {
        let what = if breed == "rook" {
            "The rooks"
        } else {
            "The birds"
        };
        toast::notify(
            world,
            ToastKind::Bad,
            "gilt_character",
            &format!("{what} went up"),
            "Everyone near will look this way.",
            4.0,
        );
    }
}

/// Birds going up, and flocks put up by the hero (`Update`).
fn watch_flocks(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let dt = world.resource::<Time>().delta_secs();
    let birds: Vec<(Entity, u32, bool, Option<Entity>, DVec3)> = world
        .query::<(Entity, &VillageBird, &AnimalMind, &Transform)>()
        .iter(world)
        .map(|(e, b, m, t)| {
            (
                e,
                b.0,
                m.state == AnimalState::Flying,
                m.threat,
                t.translation,
            )
        })
        .collect();
    let mut f = world.remove_resource::<Flocks>().unwrap_or_default();
    f.t += dt;
    let now = f.t;
    for (e, flock, up, threat, at) in birds {
        let was = f.up.insert(e, up).unwrap_or(up);
        if up && !was && threat == Some(h) {
            f.went.push((flock, at, now));
        }
    }
    f.went.retain(|w| now - w.2 <= UP_WINDOW_S);
    f.gave.retain(|_, t| now - *t < AGAIN_S);
    let mut put = Vec::new();
    for (id, breed, ..) in FLOCKS {
        if f.gave.contains_key(&id) {
            continue;
        }
        let ups: Vec<DVec3> = f.went.iter().filter(|w| w.0 == id).map(|w| w.1).collect();
        if ups.len() >= UP_TOGETHER {
            let at = ups.iter().copied().sum::<DVec3>() / ups.len() as f64;
            f.gave.insert(id, now);
            put.push((at, breed));
        }
    }
    world.insert_resource(f);
    for (at, breed) in put {
        put_up(world, h, at, breed);
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<Flocks>()
        .add_systems(Update, (put_down, watch_flocks).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((engine::input::InputPlugin, engine::world::WorldPlugin));
        app.init_resource::<Notices>();
        register(&mut app);
        app
    }

    fn person(app: &mut App, name: &str, p: DVec3) -> Entity {
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(p),
                engine_npc::days::ResidentState::default(),
            ))
            .id()
    }

    fn bird(app: &mut App, p: DVec3) -> Entity {
        app.world
            .spawn((
                Transform::from_translation(p),
                AnimalMind::default(),
                VillageBird(9301),
            ))
            .id()
    }

    /// Three rooks put up by the hero within a moment: the near go to look, those further
    /// stop and look that way, those past the hundred metres know nothing, and the flock
    /// doesn't give the hero away again at once. Put up by something else, nothing.
    #[test]
    fn a_flock_put_up_is_known_a_hundred_metres_round() {
        let mut app = app();
        let h = app
            .world
            .spawn((
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, 20.0)),
            ))
            .id();
        let near = person(&mut app, "Near", DVec3::new(10.0, 0.0, 0.0));
        let far = person(&mut app, "Far", DVec3::new(70.0, 0.0, 0.0));
        let gone = person(&mut app, "Gone", DVec3::new(140.0, 0.0, 0.0));
        let birds: Vec<Entity> = (0..3)
            .map(|k| bird(&mut app, DVec3::new(f64::from(k), 0.0, 0.0)))
            .collect();
        app.update();
        // A fox puts two up: not the hero's doing.
        for &b in &birds[..2] {
            let mut m = app.world.get_mut::<AnimalMind>(b).unwrap();
            m.state = AnimalState::Flying;
            m.threat = Some(near);
        }
        app.update();
        assert!(app.world.resource::<Notices>().of.is_empty());
        // Down again, and the hero puts all three up.
        for &b in &birds[..2] {
            app.world.get_mut::<AnimalMind>(b).unwrap().state = AnimalState::Perched;
        }
        app.update();
        for &b in &birds {
            let mut m = app.world.get_mut::<AnimalMind>(b).unwrap();
            m.state = AnimalState::Flying;
            m.threat = Some(h);
        }
        app.update();
        let n = app.world.resource::<Notices>().clone();
        let level = |e: Entity| n.of(e).map(|s| s.level);
        assert_eq!(level(near), Some(SEARCH), "near: goes to look");
        assert_eq!(level(far), Some(CURIOUS), "further: looks that way");
        assert_eq!(level(gone), None, "past the hundred metres");
        assert!(n.of(far).unwrap().cue.distance(DVec3::new(1.0, 0.0, 0.0)) < 1e-6);
        // Down and up again at once: no second give-away.
        app.world.resource_mut::<Notices>().of.clear();
        for &b in &birds {
            app.world.get_mut::<AnimalMind>(b).unwrap().state = AnimalState::Perched;
        }
        app.update();
        for &b in &birds {
            app.world.get_mut::<AnimalMind>(b).unwrap().state = AnimalState::Flying;
        }
        app.update();
        assert!(app.world.resource::<Notices>().of.is_empty());
    }
}
