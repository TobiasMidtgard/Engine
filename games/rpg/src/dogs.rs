//! The village dogs (the NPC module's town dog, [`TownDog`]): Cinder, the smith's, lies by
//! Garr Holm's door in the West End, and Burr, Imke Dunmore's, by the gate inside Halfbell's
//! yard ([`DOGS`]), where it minds the gate at night beside the guards (and knows a groom of
//! Halfbell's stable as its own).
//!
//! * **Its day.** By day it goes its rounds as any town dog does: it begs at the market's
//!   stalls, trots after the children at their games and goes up to anyone standing about to
//!   be patted; when the hue and cry goes up it runs after the culprit with the crowd, standing
//!   off them and barking. At night it lies at the door.
//! * **Its nose.** At night ([`night`]) it smells and hears anyone moving near ([`reach`]): a
//!   walker farther off than one creeping, a runner farther still, and much farther off when
//!   they are upwind of it, the wind carrying their scent to it (the weather's [`WindField`]);
//!   come at it from downwind and it smells nothing until they are almost on it. Half as far
//!   through a wall. It lifts its head (`sniff`, story event `dog_stirs`), and if they are
//!   still near after [`STIR_S`] it is up and out at them, standing off and barking (the town
//!   dog's hue: [`TownCues::hues`]). A bark is a loud noise: those asleep near get up and come
//!   to their doors with a light (the NPC module's roused sleeper, "Who's there?"), and whoever
//!   sees a stranger about their house at night raises the cry. It gives over once they are
//!   away ([`LOSE_S`]) or after [`BAY_MOST_S`], and lies down again.
//! * **Fed.** E by it with meat, fish, cheese or bread ("Give Cinder the jerky"): the hero
//!   tosses it underhand (`toss_scrap`) and it catches and eats it (story event `dog_fed`).
//!   Fed, it lets the hero be that night ([`FED_QUIET_H`]); fed on two days, it knows them
//!   ([`DogFriends`], kept in saves; story event `dog_friend`): at night it comes up wagging
//!   instead of barking, and E by it ("Pat Cinder") has it come to be patted (`pat_dog`).
//!
//! * **What is hidden.** A body hidden in a box within [`SNIFF_OUT_M`] of it (the dead; the
//!   living nearer, [`SNIFF_LIVING`]) it noses out: it goes to the box (to the door of the
//!   house it is in) and stands barking at it (story event `dog_onto`). After [`LOOK_AFTER_S`]
//!   the nearest of the village or the watch awake and free within [`LOOK_M`] comes to see
//!   what it has ("What is it, boy?"), opens the box, hauls the body out and finds it (the
//!   searches' look in a box: the alarm follows). Story event `dog_found`.
//!
//! What the dog does is the NPC module's: the game only tells its town-dog brain whom to bay
//! at and whom to greet, through the town's cues ([`DogCues`], written between the townsfolk's
//! day and the animals' thinking each step).

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::StoryEvent;
use engine::world::WindField;
use engine::world::animation::AnimationTrigger;
use engine::world::interact::{Interact, Interactable};
use engine::world::interior::Indoors;
use engine::world::locomotion::{LocomotionMode, LocomotionState};
use engine_anim::build::humanoid as clip;
use engine_npc::NpcClock;
use engine_npc::town_dog::{CATCH_S, DogJob, EAT_S, GOING_MOST_S, TownCues, TownDog};
use engine_npc::wildlife::{Animal, Species};
use engine_rpg::{Belongings, RpgRecords};
use engine_ui::toast::{self, ToastKind};
use serde::{Deserialize, Serialize};

use crate::flow::hero;
use crate::people::Person;

/// The West End's dog's name, and whose it is: the house it lies at and its master (person
/// record).
pub const DOG_NAME: &str = "Cinder";
const HOUSE: &str = "holm";
const MASTER: &str = "garr";
/// Its own stream of rolls.
const SEED: u64 = 0x0b4a_c4e2_d06e_5317;
/// Halfbell's yard dog.
pub const YARD_DOG: &str = "Burr";

/// Where a dog lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kennel {
    /// Beside the door of a house of the West End (its id in [`crate::village::HOUSES`]).
    Door(&'static str),
    /// Inside Halfbell's yard by the gate, to the side the guard doesn't stand, facing it.
    HalfbellGate,
}

/// A dog the game keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DogDef {
    pub name: &'static str,
    pub kennel: Kennel,
    /// Its master (person record).
    pub master: &'static str,
    /// How far it goes from home (m).
    pub range: f32,
    /// Its own stream of rolls.
    pub seed: u64,
    /// The origin whose hero it knows as one of its own house.
    pub own: Option<&'static str>,
}

/// The dogs the game keeps.
pub const DOGS: [DogDef; 2] = [
    DogDef {
        name: DOG_NAME,
        kennel: Kennel::Door(HOUSE),
        master: MASTER,
        range: 20.0,
        seed: SEED,
        own: None,
    },
    DogDef {
        name: YARD_DOG,
        kennel: Kennel::HalfbellGate,
        master: "imke_dunmore",
        range: 14.0,
        seed: 0x5a1f_be11_d09b_7a2d,
        own: Some("rookery_groom"),
    },
];
/// The yard dog lies this far in from Halfbell's gate (m) and this far to the side (by the
/// wall past the first guard's post, out of the gateway), looking at the gateway.
const GATE_IN: f64 = 1.6;
const GATE_ASIDE: f64 = 4.2;
/// It lies this far to the side of its door (m), and this far out from the wall.
const BESIDE_DOOR: f64 = 1.3;
const OFF_WALL: f64 = 0.6;
/// How near (m) it notices one walking, on still air through no wall ([`reach`]).
pub const NOSE_M: f64 = 9.0;
/// It lifts its head this long (s) before it is up and at them.
pub const STIR_S: f32 = 1.6;
/// Out of its nose this long (s), it gives over; it bays at most this long (s).
pub const LOSE_S: f32 = 6.0;
pub const BAY_MOST_S: f32 = 45.0;
/// After giving over it lies on this long (s) before anything stirs it again.
pub const SETTLE_S: f32 = 60.0;
/// Fed, it lets the hero be this long (game hours); fed on this many days, it knows them.
pub const FED_QUIET_H: f64 = 14.0;
pub const FRIEND_DAYS: usize = 2;
/// The hero feeds or pats it from this near (m).
pub const FEED_M: f64 = 2.4;
/// It noses out a body hidden in a box this near (m), a living one this much nearer; someone
/// this near (m) comes to see what it barks at after this long (s); it gives up barking at
/// what nobody comes for after this long (s).
pub const SNIFF_OUT_M: f64 = 7.0;
pub const SNIFF_LIVING: f64 = 0.6;
pub const LOOK_M: f64 = 40.0;
pub const LOOK_AFTER_S: f32 = 5.0;
pub const ONTO_MOST_S: f32 = 120.0;
/// What a dog will take, best first (any other meat or fish too).
pub const DOG_FOOD: [&str; 12] = [
    "bone",
    "jerky",
    "roast_meat",
    "mutton",
    "venison",
    "boar_meat",
    "goat_meat",
    "rabbit_meat",
    "smoked_fish",
    "grilled_fish",
    "cheese_wedge",
    "bread",
];

/// One of the village dogs the game minds ([`DOGS`]).
#[derive(Component, Debug, Clone, Copy)]
pub struct VillageDog;

/// What its nose is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sniff {
    /// Lying, nobody near.
    #[default]
    Asleep,
    /// Its head up: someone near.
    Stirred,
    /// Up and at them, barking.
    Baying,
    /// Given over: lying on a while.
    Settled,
}

/// A village dog's nose at night.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct Nose {
    pub sniff: Sniff,
    /// How long in this state (s).
    pub t: f32,
    /// How long whom it bays at has been away (s).
    away: f32,
    /// Whom it smelled.
    pub who: Option<Entity>,
}

/// A dog barking at a body hidden in a box: the body, the box, where it stands barking (the
/// box, or the door of the house it is in), how long (s), and who came to look.
#[derive(Component, Debug, Clone, Copy)]
pub struct Onto {
    pub body: Entity,
    pub chest: Entity,
    pub at: DVec3,
    pub t: f32,
    pub looker: Option<Entity>,
}

/// The dogs the hero has fed: on which days, and when last. Kept in saves.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DogFriends {
    pub fed: Vec<Fed>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fed {
    pub dog: String,
    /// The game days it was fed on (`floor(hours / 24)`).
    pub days: Vec<i64>,
    /// When it was last fed (game hours).
    pub last_h: f64,
}

impl DogFriends {
    fn of(&self, dog: &str) -> Option<&Fed> {
        self.fed.iter().find(|f| f.dog == dog)
    }

    /// Whether `dog` knows the hero (fed on [`FRIEND_DAYS`] days).
    pub fn friend(&self, dog: &str) -> bool {
        self.of(dog).is_some_and(|f| f.days.len() >= FRIEND_DAYS)
    }

    /// Whether `dog` was fed lately enough to let the hero be (`now`: game hours).
    pub fn quiet(&self, dog: &str, now: f64) -> bool {
        self.of(dog)
            .is_some_and(|f| now - f.last_h >= 0.0 && now - f.last_h < FED_QUIET_H)
    }

    /// `dog` fed at `now` (game hours); whether this made it know the hero.
    pub fn feed(&mut self, dog: &str, now: f64) -> bool {
        let was = self.friend(dog);
        let day = (now / 24.0).floor() as i64;
        match self.fed.iter_mut().find(|f| f.dog == dog) {
            Some(f) => {
                if !f.days.contains(&day) {
                    f.days.push(day);
                }
                f.last_h = now;
            }
            None => self.fed.push(Fed {
                dog: dog.to_string(),
                days: vec![day],
                last_h: now,
            }),
        }
        !was && self.friend(dog)
    }
}

/// What the game tells the dogs' town-dog brains this step: whom to bay at (where), whom to go
/// up to (where, facing). Written into the town's cues each step ([`cue`]).
#[derive(Resource, Debug, Clone, Default)]
pub struct DogCues {
    pub hue: Vec<(Entity, DVec3)>,
    pub greet: Vec<(Entity, DVec3, Vec3)>,
    /// Hues the game put in the town's cues last step (taken back out once over).
    put: Vec<Entity>,
}

/// The prompt by a dog: which, and whether it feeds (else pats) it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
struct DogReach {
    dog: Option<Entity>,
    food: bool,
}

/// After dark for a dog: from nine at night to six in the morning (game hours, any day).
pub fn night(hours: f64) -> bool {
    let h = hours.rem_euclid(24.0);
    !(6.0..21.0).contains(&h)
}

/// How near (m) a dog notices one moving as `mode` (`moving`: over the ground), with the wind
/// `wind` (m/s, the way the air goes) and `to_dog` the way from them to it; `walled`: a wall
/// between. Downwind of them it has them much farther off, upwind nearer.
pub fn reach(mode: LocomotionMode, moving: bool, wind: Vec3, to_dog: DVec3, walled: bool) -> f64 {
    use LocomotionMode as M;
    let base = match mode {
        M::Sprint | M::Dash | M::Slide => 18.0,
        M::Run => 14.0,
        M::Crouch if moving => 5.0,
        M::Crouch => 2.5,
        M::Idle if !moving => 3.5,
        _ => NOSE_M,
    };
    let w = wind.with_y(0.0);
    let d = to_dog.with_y(0.0).as_vec3().normalize_or_zero();
    let strength = (w.length() / 4.0).clamp(0.0, 1.0);
    // +1: the wind carries their scent straight to it.
    let c = w.normalize_or_zero().dot(d);
    let k = 1.0 + strength * if c > 0.0 { 0.75 * c } else { 0.45 * c };
    base * f64::from(k) * if walled { 0.5 } else { 1.0 }
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    (a - b).with_y(0.0).length()
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn hero_feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn facing(world: &World, e: Entity) -> Vec3 {
    world.get::<Transform>(e).map_or(Vec3::NEG_Z, |t| {
        (t.rotation * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z)
    })
}

fn dog_name(world: &World, d: Entity) -> String {
    world
        .get::<Name>(d)
        .map_or(DOG_NAME.to_string(), |n| n.as_str().to_string())
}

fn dog_now(world: &World, d: Entity) -> f64 {
    world.get::<NpcClock>(d).map_or(0.0, |c| c.now)
}

/// Where the dog lies at `house` (farm frame) and which way it looks: beside the door, out
/// toward the lane.
fn rest_of(house: &crate::village::House) -> (DVec3, Vec3) {
    let o = house.point(0.0, 0.0, 0.0);
    let out = (house.point(0.0, 0.0, 1.0) - o).normalize_or(DVec3::Z);
    let side = (house.point(1.0, 0.0, 0.0) - o).normalize_or(DVec3::X);
    // The doorstep is a step (1 m) out from the wall.
    let at = house.doorstep() + side * BESIDE_DOOR - out * (1.0 - OFF_WALL);
    (at, out.as_vec3())
}

/// Whether the hero is moving over the ground, and how.
fn going(world: &World, h: Entity) -> (LocomotionMode, bool) {
    world
        .get::<LocomotionState>(h)
        .map_or((LocomotionMode::Idle, false), |l| {
            (l.mode, l.velocity.with_y(0.0).length() > 0.3)
        })
}

fn indoors(world: &World, p: DVec3) -> bool {
    world
        .get_resource::<Indoors>()
        .is_some_and(|i| i.sheltered(p + DVec3::Y * 0.5))
}

/// A village dog as [`sniff_out`] sees it: where, what it is onto, its job, its nose.
type DogSeen = (Entity, DVec3, Option<Onto>, Option<DogJob>, Sniff);
type DogItem<'a> = (
    Entity,
    &'a Transform,
    Option<&'a Onto>,
    Option<&'a TownDog>,
    &'a Nose,
);

/// Where a dog of [`DOGS`] lies (world) and which way it looks, if that place is in the world.
fn rest(world: &mut World, kennel: Kennel) -> Option<(DVec3, Vec3)> {
    match kennel {
        Kennel::Door(id) => {
            let site = world.get_resource::<crate::stage::Site>().copied()?;
            let house = crate::village::HOUSES
                .iter()
                .find(|h| h.id == id)
                .copied()?;
            let (rest, out) = rest_of(&house);
            Some((site.at(rest), out))
        }
        Kennel::HalfbellGate => {
            let g = crate::gates::gate(world)?;
            let at = g.middle + g.inward.as_dvec3() * GATE_IN - g.along.as_dvec3() * GATE_ASIDE;
            let at = at.with_y(g.middle.y);
            let look = (g.middle - at)
                .with_y(0.0)
                .as_vec3()
                .normalize_or(-g.inward);
            Some((at, look))
        }
    }
}

/// Each dog by its home once its master is in the world (`Update`, now and then).
fn kennel(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 1.0;
    let have: Vec<String> = world
        .query_filtered::<&Name, With<VillageDog>>()
        .iter(world)
        .map(|n| n.as_str().to_string())
        .collect();
    for def in DOGS {
        if have.iter().any(|n| n == def.name) {
            continue;
        }
        let master = world
            .query::<(Entity, &Person)>()
            .iter(world)
            .find(|(_, p)| p.id == def.master)
            .map(|(e, _)| e);
        let Some(master) = master else { continue };
        let Some((rest, out)) = rest(world, def.kennel) else {
            continue;
        };
        let mut at = Transform::from_translation(rest);
        at.look_to(out, Vec3::Y);
        world.spawn((
            Name::new(def.name),
            at,
            Animal {
                home: Some(rest),
                range: def.range,
                ..Animal::new(Species::Dog)
            },
            TownDog::new(rest, out, Some(master), def.seed),
            VillageDog,
            Nose::default(),
        ));
    }
}

/// Whether the dog named `dog` knows the hero `h` as one of its own house (by their origin).
pub fn own(world: &World, dog: &str, h: Entity) -> bool {
    let origin = world
        .get::<engine_rpg::Progress>(h)
        .map_or("", |p| p.origin.as_str());
    DOGS.iter()
        .any(|d| d.name == dog && d.own.is_some_and(|o| o == origin))
}

/// Its nose at night: whom it stirs at and bays at, whom it greets (`Update`).
fn nose(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let mut cues = DogCues {
        put: world
            .get_resource::<DogCues>()
            .map(|c| c.put.clone())
            .unwrap_or_default(),
        ..Default::default()
    };
    let h = hero(world);
    let now_h = hours(world);
    let dark = night(now_h);
    let wind = world
        .get_resource::<WindField>()
        .map_or(Vec3::ZERO, |w| w.prevailing);
    let dogs: Vec<(Entity, Nose, DVec3)> = world
        .query_filtered::<(Entity, &Nose, &Transform), With<VillageDog>>()
        .iter(world)
        .map(|(e, n, t)| (e, *n, t.translation))
        .collect();
    for (d, mut n, dp) in dogs {
        n.t += dt;
        let name = dog_name(world, d);
        let (friend, quiet) = world
            .get_resource::<DogFriends>()
            .map_or((false, false), |f| (f.friend(&name), f.quiet(&name, now_h)));
        let job = world.get::<TownDog>(d).map(|t| t.job);
        let Some((h, hp)) = h.and_then(|h| Some((h, hero_feet(world, h)?))) else {
            world.entity_mut(d).insert(Nose::default());
            continue;
        };
        let friend = friend || own(world, &name, h);
        let (mode, moving) = going(world, h);
        let walled = indoors(world, hp) != indoors(world, dp);
        let r = reach(mode, moving, wind, dp - hp, walled);
        let gap = flat(dp, hp);
        let lying = matches!(job, Some(DogJob::Lie | DogJob::Home));
        // One it knows it knows by sight, as far as it would smell one walking.
        let r = if friend { r.max(NOSE_M) } else { r };
        match n.sniff {
            Sniff::Asleep => {
                if dark && lying && gap <= r {
                    n.who = Some(h);
                    n.t = 0.0;
                    if friend {
                        // It knows them: up and over to them, wagging.
                        greet(world, d, h);
                        n.sniff = Sniff::Settled;
                    } else if quiet {
                        // Fed tonight: its head up a moment, and down again.
                        trigger(world, d, "sniff");
                        n.sniff = Sniff::Settled;
                    } else {
                        trigger(world, d, "sniff");
                        n.sniff = Sniff::Stirred;
                        world.write_message(StoryEvent {
                            kind: "dog_stirs".into(),
                            actor: Some(h),
                            target: Some(d),
                            ..Default::default()
                        });
                    }
                }
            }
            Sniff::Stirred => {
                if !dark || quiet || friend {
                    n.sniff = Sniff::Settled;
                    n.t = 0.0;
                } else if gap > r * 1.25 && n.t > 1.0 {
                    n.sniff = Sniff::Asleep;
                    n.t = 0.0;
                } else if n.t >= STIR_S {
                    n.sniff = Sniff::Baying;
                    n.t = 0.0;
                    n.away = 0.0;
                }
            }
            Sniff::Baying => {
                n.away = if gap > (r * 1.6).max(12.0) {
                    n.away + dt
                } else {
                    0.0
                };
                if n.away >= LOSE_S || n.t >= BAY_MOST_S || quiet || friend || !dark {
                    n.sniff = Sniff::Settled;
                    n.t = 0.0;
                } else {
                    cues.hue.push((h, hp));
                }
            }
            Sniff::Settled => {
                if n.t >= SETTLE_S {
                    n.sniff = Sniff::Asleep;
                    n.t = 0.0;
                }
            }
        }
        // Going up to the hero: where they stand, the way they face, while it does.
        if matches!(job, Some(DogJob::Greet { who, .. }) if who == h) {
            cues.greet.push((h, hp, facing(world, h)));
        }
        world.entity_mut(d).insert(n);
    }
    world.insert_resource(cues);
}

/// Sends dog `d` up to the hero `h` to be patted.
fn greet(world: &mut World, d: Entity, h: Entity) {
    let now = dog_now(world, d);
    if let Some(mut t) = world.get_mut::<TownDog>(d) {
        t.job = DogJob::Greet {
            who: h,
            there: None,
        };
        t.since = now;
        t.until = now + GOING_MOST_S;
    }
    trigger(world, d, "wag");
}

/// The game's word into the town's cues, after the townsfolk's day writes them and before the
/// animals think (`FixedUpdate`).
fn cue(world: &mut World) {
    let Some(c) = world.get_resource::<DogCues>().cloned() else {
        return;
    };
    let culprits: Vec<Entity> = world
        .get_resource::<engine_npc::law::Crimes>()
        .map(|cr| cr.hues.iter().map(|h| h.culprit).collect())
        .unwrap_or_default();
    let Some(mut town) = world.get_resource_mut::<TownCues>() else {
        return;
    };
    // Last step's hues that are over (and not the law's own) out again.
    for e in &c.put {
        if !c.hue.iter().any(|h| h.0 == *e) && !culprits.contains(e) {
            town.hues.retain(|h| h.0 != *e);
        }
    }
    for &(e, at) in &c.hue {
        match town.hues.iter_mut().find(|h| h.0 == e) {
            Some(h) => h.1 = at,
            None => town.hues.push((e, at, false)),
        }
    }
    for &(e, at, f) in &c.greet {
        if !town.idle.iter().any(|i| i.0 == e) {
            town.idle.push((e, at, f));
        }
    }
    let put = c.hue.iter().map(|h| h.0).collect();
    world.resource_mut::<DogCues>().put = put;
}

/// Where a dog barks at box `chest` (world): at the box out of doors; in a house of the
/// West End, at its door.
fn bark_spot(world: &World, chest: DVec3) -> DVec3 {
    let room = world
        .get_resource::<Indoors>()
        .and_then(|i| i.room_at(chest + DVec3::Y * 0.3).filter(|r| r.indoor))
        .map(|r| r.name.clone());
    let Some(room) = room else { return chest };
    let site = world
        .get_resource::<crate::stage::Site>()
        .copied()
        .unwrap_or_default();
    crate::village::HOUSES
        .iter()
        .find(|h| room == format!("westend.{}", h.id))
        .map_or(chest, |h| site.at(h.doorstep()))
}

/// Taken up with something else, asleep or down.
fn not_free(world: &World, e: Entity) -> bool {
    world
        .get::<engine_rpg::Vitals>(e)
        .is_some_and(|v| v.down || v.health <= 0.0)
        || engine_rpg::takedowns::senseless(world, e)
        || crate::bodies::body(world, e).is_some()
        || crate::bodies::hidden(world, e)
        || crate::takedown::asleep_in_bed(world, e)
        || world.get::<crate::searches::Searching>(e).is_some()
        || world.get::<crate::searches::Rousing>(e).is_some()
        || world.get::<crate::alarm::Alarming>(e).is_some()
        || world.get::<crate::bell::Ringing>(e).is_some()
        || world.get::<crate::bodies::Waking>(e).is_some()
        || crate::bearers::bearing(world, e)
        || crate::helped::helping(world, e)
}

/// The nearest of the village or the watch, awake and free, within [`LOOK_M`] of `at`.
fn looker(world: &mut World, at: DVec3) -> Option<Entity> {
    let near: Vec<(Entity, f64)> = world
        .query_filtered::<(Entity, &Transform), Or<(
            With<engine_npc::days::ResidentState>,
            With<engine_rpg::Foe>,
        )>>()
        .iter(world)
        .map(|(e, t)| (e, flat(t.translation, at)))
        .filter(|&(_, d)| d <= LOOK_M)
        .collect();
    near.into_iter()
        .filter(|&(e, _)| {
            (world.get::<engine_npc::days::ResidentState>(e).is_some()
                || crate::patrols::is_guard(world, e))
                && world.get::<crate::Hero>(e).is_none()
                && !not_free(world, e)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// Bodies hidden in boxes nosed out, barked at, and someone fetched to look (`Update`, after
/// [`nose`]).
fn sniff_out(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let hidden: Vec<(Entity, Entity, DVec3, bool)> = world
        .query::<(Entity, &crate::bodies::HiddenIn)>()
        .iter(world)
        .map(|(e, h)| (e, h.chest))
        .collect::<Vec<_>>()
        .into_iter()
        .filter_map(|(e, c)| {
            let p = world.get::<Transform>(c)?.translation;
            let dead = crate::bodies::body(world, e) == Some("dead");
            Some((e, c, p, dead))
        })
        .collect();
    let dogs: Vec<DogSeen> = world
        .query_filtered::<DogItem, With<VillageDog>>()
        .iter(world)
        .map(|(e, t, o, d, n)| (e, t.translation, o.copied(), d.map(|d| d.job), n.sniff))
        .collect();
    for (d, dp, onto, job, sniff) in dogs {
        let Some(mut o) = onto else {
            let busy = matches!(
                job,
                Some(DogJob::Bay { .. } | DogJob::Eat { .. } | DogJob::Greet { .. }) | None
            ) || matches!(sniff, Sniff::Stirred | Sniff::Baying);
            if busy {
                continue;
            }
            let pick = hidden
                .iter()
                .filter(|(b, _, p, dead)| {
                    world.get::<crate::bodies::Found>(*b).is_none()
                        && flat(*p, dp) <= SNIFF_OUT_M * if *dead { 1.0 } else { SNIFF_LIVING }
                })
                .min_by(|a, b| flat(a.2, dp).total_cmp(&flat(b.2, dp)))
                .copied();
            if let Some((body, chest, p, _)) = pick {
                let at = bark_spot(world, p);
                world.entity_mut(d).insert(Onto {
                    body,
                    chest,
                    at,
                    t: 0.0,
                    looker: None,
                });
                trigger(world, d, "sniff");
                world.write_message(StoryEvent {
                    kind: "dog_onto".into(),
                    actor: Some(d),
                    target: Some(body),
                    ..Default::default()
                });
            }
            continue;
        };
        o.t += dt;
        let still = world
            .get::<crate::bodies::HiddenIn>(o.body)
            .is_some_and(|h| h.chest == o.chest);
        if !still || o.t > ONTO_MOST_S {
            world.entity_mut(d).remove::<Onto>();
            continue;
        }
        if let Some(mut c) = world.get_resource_mut::<DogCues>() {
            c.hue.push((o.body, o.at));
        }
        if o.looker.is_none() && o.t >= LOOK_AFTER_S {
            let box_at = world.get::<Transform>(o.chest).map(|t| t.translation);
            if let (Some(p), Some(box_at)) = (looker(world, o.at), box_at)
                && crate::searches::begin(world, p, box_at, 1, None, false)
            {
                o.looker = Some(p);
                crate::searches::say(world, p, Some(d), "What is it, boy? What've you got?");
                world.write_message(StoryEvent {
                    kind: "dog_found".into(),
                    actor: Some(d),
                    target: Some(o.body),
                    item: world
                        .get::<Name>(o.chest)
                        .map_or(String::new(), |n| n.as_str().to_string()),
                    ..Default::default()
                });
            }
        }
        world.entity_mut(d).insert(o);
    }
}

/// The first dog food the hero carries.
fn food_of(world: &World, h: Entity) -> Option<String> {
    let b = world.get::<Belongings>(h)?;
    if let Some(f) = DOG_FOOD.iter().find(|f| b.count(f) > 0) {
        return Some((*f).to_string());
    }
    let records = world.get_resource::<RpgRecords>()?;
    b.stacks
        .iter()
        .find(|s| {
            s.count > 0
                && records
                    .items
                    .get(&s.item)
                    .is_some_and(|d| d.tags.iter().any(|t| t == "meat" || t == "fish"))
        })
        .map(|s| s.item.clone())
}

fn item_name(world: &World, item: &str) -> String {
    world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(item))
        .map_or(item.replace('_', " "), |d| d.name.to_lowercase())
}

/// The dog the hero could feed or pat: the nearest within reach, not baying or eating.
fn dog_by(world: &mut World, h: Entity) -> Option<Entity> {
    let me = hero_feet(world, h)?;
    world
        .query_filtered::<(Entity, &Transform, &TownDog), With<VillageDog>>()
        .iter(world)
        .filter(|(_, t, d)| {
            flat(t.translation, me) <= FEED_M
                && !matches!(d.job, DogJob::Bay { .. } | DogJob::Eat { .. })
        })
        .min_by(|a, b| flat(a.1.translation, me).total_cmp(&flat(b.1.translation, me)))
        .map(|(e, _, _)| e)
}

/// The prompt over a dog in reach (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let busy = crate::takedown::busy(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some();
    let dog = if busy { None } else { dog_by(world, h) };
    let food = dog.and_then(|_| food_of(world, h));
    let friend = dog.is_some_and(|d| {
        let name = dog_name(world, d);
        world
            .get_resource::<DogFriends>()
            .is_some_and(|f| f.friend(&name))
            || own(world, &name, h)
    });
    let now = DogReach {
        dog: dog.filter(|_| food.is_some() || friend),
        food: food.is_some(),
    };
    let reach = world
        .query::<(Entity, &DogReach)>()
        .iter(world)
        .next()
        .map(|(e, r)| (e, *r));
    let (re, was) = match reach {
        Some(r) => r,
        None => {
            let e = world
                .spawn((
                    Name::new("by the dog"),
                    DogReach::default(),
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "Pat the dog".into(),
                        reach_m: FEED_M as f32 + 0.6,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, DogReach::default())
        }
    };
    let verb = now.dog.map(|d| {
        let name = dog_name(world, d);
        match &food {
            Some(f) => format!("Give {name} the {}", item_name(world, f)),
            None => format!("Pat {name}"),
        }
    });
    if now != was
        || verb
            .as_ref()
            .is_some_and(|v| world.get::<Interactable>(re).is_some_and(|i| &i.verb != v))
    {
        if let Some(mut i) = world.get_mut::<Interactable>(re) {
            i.enabled = verb.is_some();
            if let Some(v) = verb {
                i.verb = v;
            }
        }
        world.entity_mut(re).insert(now);
    }
    if let Some(p) = now
        .dog
        .and_then(|d| world.get::<Transform>(d).map(|t| t.translation))
    {
        let t = Transform::from_translation(p + DVec3::Y * 0.5);
        world.entity_mut(re).insert((t, GlobalTransform::from(t)));
    }
}

/// The hero tosses dog `d` a bite of what they carry: it catches it and eats.
pub fn feed(world: &mut World, h: Entity, d: Entity) -> bool {
    let Some(food) = food_of(world, h) else {
        return false;
    };
    if let Some(mut b) = world.get_mut::<Belongings>(h)
        && b.remove(&food, 1).is_err()
    {
        return false;
    }
    if let (Some(me), Some(dp)) = (
        hero_feet(world, h),
        world.get::<Transform>(d).map(|t| t.translation),
    ) {
        crate::flow::face(world, h, (dp - me).as_vec3());
    }
    trigger(world, h, clip::TOSS_SCRAP_CLIP);
    let now = dog_now(world, d);
    if let Some(mut t) = world.get_mut::<TownDog>(d) {
        t.job = DogJob::Eat {
            caught: now + CATCH_S,
        };
        t.since = now;
        t.until = now + CATCH_S + EAT_S;
    }
    if let Some(mut n) = world.get_mut::<Nose>(d) {
        n.sniff = Sniff::Settled;
        n.t = 0.0;
    }
    let name = dog_name(world, d);
    let now_h = hours(world);
    let knows = world
        .get_resource_or_insert_with(DogFriends::default)
        .feed(&name, now_h);
    world.write_message(StoryEvent {
        kind: "dog_fed".into(),
        actor: Some(h),
        target: Some(d),
        item: food.clone(),
        ..Default::default()
    });
    if knows {
        world.write_message(StoryEvent {
            kind: "dog_friend".into(),
            actor: Some(h),
            target: Some(d),
            ..Default::default()
        });
    }
    // (No UI in a headless world: the toasts need its theme.)
    if world.contains_resource::<engine_ui::Theme>() {
        let text = if knows {
            format!("{name} knows you now. It won't bark at you at night.")
        } else {
            format!("{name} wolfs the {}.", item_name(world, &food))
        };
        toast::notify(world, ToastKind::Info, "gilt_character", &name, &text, 4.0);
    }
    true
}

/// E at the prompt (`Update`).
fn use_dog(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for u in uses {
        let Some(r) = world.get::<DogReach>(u.target).copied() else {
            continue;
        };
        let Some(d) = r.dog else { continue };
        if r.food {
            feed(world, h, d);
        } else {
            greet(world, d, h);
        }
    }
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<DogFriends>()
        .init_resource::<DogCues>()
        .init_resource::<TownCues>()
        .save_resource::<DogFriends>()
        .add_systems(Update, (kennel, offer, use_dog, nose, sniff_out).chain())
        .add_systems(
            FixedUpdate,
            cue.after(engine_npc::NpcSet::Prepare)
                .before(engine_npc::NpcSet::Decide),
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::GameClock;

    #[test]
    fn creeping_downwind_gets_nearer_than_walking_upwind() {
        let wind = Vec3::new(4.0, 0.0, 0.0);
        // The way from them to the dog: east, it lies downwind of them (their scent blown to
        // it); west, upwind (they are downwind of it).
        let dog_downwind = DVec3::new(1.0, 0.0, 0.0);
        let dog_upwind = -dog_downwind;
        let walk_upwind = reach(LocomotionMode::Walk, true, wind, dog_downwind, false);
        let walk_downwind = reach(LocomotionMode::Walk, true, wind, dog_upwind, false);
        let creep_downwind = reach(LocomotionMode::Crouch, true, wind, dog_upwind, false);
        assert!(walk_upwind > NOSE_M * 1.5, "{walk_upwind}");
        assert!(walk_downwind < NOSE_M * 0.6, "{walk_downwind}");
        assert!(creep_downwind < 3.0, "{creep_downwind}");
        assert!(
            reach(
                LocomotionMode::Sprint,
                true,
                Vec3::ZERO,
                dog_downwind,
                false
            ) > NOSE_M * 1.8
        );
        // Through a wall, half.
        let walled = reach(LocomotionMode::Walk, true, Vec3::ZERO, dog_downwind, true);
        assert!((walled - NOSE_M * 0.5).abs() < 1e-6);
    }

    #[test]
    fn fed_twice_on_two_days_it_knows_you() {
        let mut f = DogFriends::default();
        assert!(!f.feed("Cinder", 30.0));
        assert!(f.quiet("Cinder", 40.0));
        assert!(!f.quiet("Cinder", 50.0));
        // Again the same day: not yet.
        assert!(!f.feed("Cinder", 33.0));
        assert!(!f.friend("Cinder"));
        assert!(f.feed("Cinder", 58.0));
        assert!(f.friend("Cinder"));
        assert!(!f.friend("Rook"));
    }

    #[test]
    fn night_for_a_dog() {
        assert!(night(23.0) && night(2.0) && night(24.0 * 3.0 + 22.0));
        assert!(!night(12.0) && !night(6.0) && !night(20.9));
    }

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        register(&mut app);
        app
    }

    fn at_hour(app: &mut App, h: f64) {
        app.world.insert_resource(GameClock::at(0, h));
    }

    fn hero_at(app: &mut App, feet: DVec3, mode: LocomotionMode) -> Entity {
        app.world
            .spawn((
                crate::Hero,
                Transform::from_translation(feet + DVec3::Y * 0.95),
                LocomotionState {
                    mode,
                    velocity: Vec3::new(1.4, 0.0, 0.0),
                    grounded: true,
                    ..Default::default()
                },
                Belongings::default(),
            ))
            .id()
    }

    fn dog(app: &mut App) -> Entity {
        app.world
            .spawn((
                Name::new(DOG_NAME),
                Transform::default(),
                TownDog::new(DVec3::ZERO, Vec3::Z, None, 7),
                VillageDog,
                Nose::default(),
            ))
            .id()
    }

    /// At night a walker passing 4 m off is smelled (whatever way the weather's wind blows);
    /// the dog stirs and then bays, the hue in the town's cues; fed, it lets them be, and they
    /// are out of the cues.
    #[test]
    fn it_bays_at_a_walker_by_night_and_lets_one_who_fed_it_be() {
        let mut app = app();
        app.world.insert_resource(WindField {
            prevailing: Vec3::ZERO,
            ..Default::default()
        });
        at_hour(&mut app, 23.0);
        let d = dog(&mut app);
        let h = hero_at(&mut app, DVec3::new(4.0, 0.0, 0.0), LocomotionMode::Walk);
        app.update();
        assert_eq!(app.world.get::<Nose>(d).unwrap().sniff, Sniff::Stirred);
        for _ in 0..((STIR_S / 0.05) as usize + 4) {
            app.update();
        }
        assert_eq!(app.world.get::<Nose>(d).unwrap().sniff, Sniff::Baying);
        assert!(
            app.world
                .resource::<TownCues>()
                .hues
                .iter()
                .any(|x| x.0 == h),
            "in the cues"
        );
        // Fed: it eats, and lets them be.
        app.world
            .get_mut::<Belongings>(h)
            .unwrap()
            .add(&engine_rpg::RpgRecords::base(), "jerky", 1, None)
            .unwrap();
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(1.5, 0.95, 0.0);
        assert!(feed(&mut app.world, h, d));
        assert!(matches!(
            app.world.get::<TownDog>(d).unwrap().job,
            DogJob::Eat { .. }
        ));
        assert_eq!(app.world.get::<Belongings>(h).unwrap().count("jerky"), 0);
        for _ in 0..10 {
            app.update();
        }
        assert!(
            !app.world
                .resource::<TownCues>()
                .hues
                .iter()
                .any(|x| x.0 == h),
            "out of the cues"
        );
        let now = hours(&app.world);
        assert!(app.world.resource::<DogFriends>().quiet(DOG_NAME, now));
    }

    /// Halfbell's yard dog knows a groom of Halfbell's own stable: at night it comes up to them
    /// wagging instead of stirring at them; a stranger walking the same way it stirs at.
    #[test]
    fn the_yard_dog_knows_a_groom_of_its_own_stable() {
        let mut app = app();
        app.world.insert_resource(WindField {
            prevailing: Vec3::ZERO,
            ..Default::default()
        });
        at_hour(&mut app, 23.0);
        let d = dog(&mut app);
        app.world.entity_mut(d).insert(Name::new(YARD_DOG));
        let h = hero_at(&mut app, DVec3::new(4.0, 0.0, 0.0), LocomotionMode::Walk);
        app.world.entity_mut(h).insert(engine_rpg::Progress {
            origin: "rookery_groom".into(),
            ..Default::default()
        });
        assert!(own(&app.world, YARD_DOG, h) && !own(&app.world, DOG_NAME, h));
        app.update();
        assert_eq!(app.world.get::<Nose>(d).unwrap().sniff, Sniff::Settled);
        assert!(matches!(
            app.world.get::<TownDog>(d).unwrap().job,
            DogJob::Greet { .. }
        ));
        // A stranger, the dog lying again.
        app.world.get_mut::<engine_rpg::Progress>(h).unwrap().origin = "valley_hand".into();
        app.world.get_mut::<TownDog>(d).unwrap().job = DogJob::Lie;
        app.world.entity_mut(d).insert(Nose::default());
        app.update();
        assert_eq!(app.world.get::<Nose>(d).unwrap().sniff, Sniff::Stirred);
    }

    /// By day, or creeping downwind of it, it lies on.
    #[test]
    fn by_day_or_creeping_downwind_it_lies_on() {
        let mut app = app();
        app.world.insert_resource(WindField {
            // From the dog toward them: their scent blown away from it.
            prevailing: Vec3::new(4.0, 0.0, 0.0),
            ..Default::default()
        });
        at_hour(&mut app, 13.0);
        let d = dog(&mut app);
        hero_at(&mut app, DVec3::new(5.0, 0.0, 0.0), LocomotionMode::Walk);
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(app.world.get::<Nose>(d).unwrap().sniff, Sniff::Asleep);
        // At night, creeping 4 m off, the wind blowing from the dog to them.
        at_hour(&mut app, 23.0);
        let h = crate::flow::hero(&mut app.world).unwrap();
        app.world.get_mut::<LocomotionState>(h).unwrap().mode = LocomotionMode::Crouch;
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(4.0, 0.95, 0.0);
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(app.world.get::<Nose>(d).unwrap().sniff, Sniff::Asleep);
    }

    /// A dead man hidden in a chest 3 m from it: it noses him out and barks at the chest, and
    /// after a while the villager nearby comes to look in it.
    #[test]
    fn it_noses_out_the_dead_in_a_chest_and_fetches_someone() {
        let mut app = app();
        at_hour(&mut app, 13.0);
        let d = dog(&mut app);
        let chest = app
            .world
            .spawn((
                Name::new("crate by the smithy"),
                Transform::from_translation(DVec3::new(3.0, 0.0, 0.0)),
                engine_rpg::ItemContainer::with_loot("Chest", "valley_farm_chest"),
                crate::builder::FurnitureLook {
                    kind: showcase::furniture::Kind::Chest,
                    size: Vec3::new(0.9, 0.5, 0.55),
                    seed: 0,
                },
            ))
            .id();
        let body = app
            .world
            .spawn((
                Name::new("Hob"),
                Transform::from_translation(DVec3::new(3.0, 0.0, 0.0)),
                engine_rpg::Vitals {
                    health: 0.0,
                    ..Default::default()
                },
                crate::bodies::HiddenIn {
                    chest,
                    controller: None,
                    active: None,
                    drawn: Vec::new(),
                },
            ))
            .id();
        let v = app
            .world
            .spawn((
                Name::new("Garr Holm"),
                Transform::from_translation(DVec3::new(12.0, 0.0, 4.0)),
                engine_npc::days::ResidentState::default(),
                engine_rpg::Vitals::default(),
            ))
            .id();
        app.update();
        let o = *app.world.get::<Onto>(d).expect("onto it");
        assert_eq!(o.body, body);
        for _ in 0..((LOOK_AFTER_S / 0.05) as usize + 4) {
            app.update();
        }
        assert!(
            app.world
                .resource::<TownCues>()
                .hues
                .iter()
                .any(|h| h.0 == body),
            "barking at it"
        );
        assert_eq!(app.world.get::<Onto>(d).unwrap().looker, Some(v));
        assert!(app.world.get::<crate::searches::Searching>(v).is_some());
    }
}
