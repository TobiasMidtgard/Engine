//! Horses that give you away (the wiki's Stealth, "Animals": "Dogs bark, geese honk, horses
//! stamp"): the riding module's horses at night.
//!
//! * **Uneasy.** At night a horse that isn't the hero's own smells, hears and sees a stranger
//!   about (the dog's [`crate::dogs::reach`], a little shorter: from one walking about
//!   [`NOSE_M`], less crouched and less still, more running; further downwind of them, nearer
//!   upwind, half through a wall). It snorts and paws the ground (the animation module's
//!   `paw`) every [`PAW_EVERY_S`] while they are about, a snort heard [`SNORT_M`] off (story
//!   event `horse_uneasy`).
//! * **Alarm.** Pawed [`PAWS_TO_ALARM`] times, a stranger right at it ([`CLOSE_M`]) or one
//!   running at it ([`RUN_AT_M`]), and it goes up on its hind legs whinnying (`rear`): a noise
//!   that wakes sleepers within [`WHINNY_M`] (the NPC module's rousing: up, a light to the
//!   door, a look out), and everyone awake within [`HEARD_M`] knows something has upset the
//!   horses: the near and the watchful come to look, the rest look that way. The horses near
//!   it start pawing too (`horse_alarm`). Once a horse has given the hero away it doesn't
//!   again for [`AGAIN_S`].
//! * **Known.** The hero's own horses, the one they ride, the ones of the place they come from
//!   (Ostrow's cob knows his valley hand of nine years, Halfbell's stable its groom), and one
//!   fed an apple, a turnip or a handful of oats in the last [`TREAT_DAYS`] days ("Give Bracken
//!   the apple": [`HorseTreats`], kept in saves; story event `horse_fed`) take no notice; a
//!   good hand with animals (the skill) gets nearer before one minds them. Nobody up on a horse
//!   upsets the others, and by day horses are used to people.
//!
//! As real horses, prey animals that blow a loud snort at what they don't know and set the
//! rest watching, and the old stable-yard way with a strange horse: a quiet hand and an apple.

use std::collections::HashMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::AnimalCall;
use engine::world::interact::{Interact, Interactable};
use engine::world::locomotion::{LocomotionMode, LocomotionState};
use engine::world::{GameClock, NoiseEvent, StoryEvent, WindField, hour_in};
use engine_anim::actions::AnimalActions;
use engine_rpg::horses::Steeds;
use engine_rpg::{Belongings, Progress, RpgRecords, Skills};
use engine_ui::toast::{self, ToastKind};
use serde::{Deserialize, Serialize};

use crate::flow::hero;
use crate::riding::{Horse, Mounted};

/// Horses mind strangers from dusk ...
pub const NIGHT_FROM: f64 = 20.0;
/// ... to dawn.
pub const NIGHT_TO: f64 = 6.0;
/// A horse notices one walking this far off in still air (m): the dog's reach, scaled.
pub const NOSE_M: f64 = 7.0;
/// Someone about this long (s) before it minds them.
pub const NOTICE_S: f32 = 0.8;
/// While they are about it snorts and paws this often (s) ...
pub const PAW_EVERY_S: f64 = 4.0;
/// ... the snort heard this far (m: under the NPC module's quiet, so it wakes nobody) ...
pub const SNORT_M: f32 = 7.5;
/// ... and after this many paws it goes up whinnying, ...
pub const PAWS_TO_ALARM: u32 = 3;
/// ... at once for a stranger this near (m) ...
pub const CLOSE_M: f64 = 2.2;
/// ... or running at it this near (m).
pub const RUN_AT_M: f64 = 6.0;
/// The whinny's reach as a noise (m): it wakes sleepers this near.
pub const WHINNY_M: f32 = 20.0;
/// Everyone awake this far off knows the horses are upset (m) ...
pub const HEARD_M: f64 = 30.0;
/// ... and those this near (or watchful) come to look.
pub const GO_LOOK_M: f64 = 14.0;
/// The horses this near one that goes up start pawing too (m).
pub const HERD_M: f64 = 10.0;
/// A horse that gave the hero away doesn't again for this long (s).
pub const AGAIN_S: f64 = 90.0;
/// Paws are forgotten after this long without the stranger about (s).
pub const CALM_S: f64 = 20.0;
/// A horse fed by the hand knows it this many days.
pub const TREAT_DAYS: f64 = 3.0;
/// What a horse takes from the hand, best first.
pub const TREATS: [&str; 3] = ["apple", "turnip", "oats"];
/// The hero feeds a horse from this near its middle (m).
const FEED_M: f64 = 2.6;
/// The horses that know the hero by where they come from: (origin, the horse's home or where
/// it is sold).
pub const KNOWN_BY_ORIGIN: [(&str, &str); 2] = [
    ("valley_hand", "farm"),
    ("rookery_groom", "halfbell.stable"),
];
/// The animal-handling skill at 100 takes this much off how far a horse minds the hero.
pub const HANDLING_OFF: f64 = 0.4;

/// The horses fed by the hero: which (record id) and until when they know them (game hours).
/// Kept in saves.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HorseTreats {
    pub fed: Vec<(String, f64)>,
}

impl HorseTreats {
    /// Whether horse `id` knows the hero at `now_h` (game hours).
    pub fn knows(&self, id: &str, now_h: f64) -> bool {
        self.fed.iter().any(|(h, until)| h == id && now_h < *until)
    }

    /// Horse `id` fed at `now_h`.
    pub fn feed(&mut self, id: &str, now_h: f64) {
        self.fed.retain(|(h, until)| h != id && *until > now_h);
        self.fed.push((id.to_string(), now_h + TREAT_DAYS * 24.0));
    }
}

/// How one horse is taking the stranger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unease {
    /// Seconds the stranger has been about.
    pub near_s: f32,
    pub paws: u32,
    /// When it last pawed, and last went up (world s).
    pub pawed_at: f64,
    pub alarmed_at: f64,
}

impl Default for Unease {
    fn default() -> Self {
        Self {
            near_s: 0.0,
            paws: 0,
            pawed_at: f64::NEG_INFINITY,
            alarmed_at: f64::NEG_INFINITY,
        }
    }
}

/// The horses' unease, by horse.
#[derive(Resource, Debug, Default, Clone)]
pub struct Uneasy {
    pub of: HashMap<Entity, Unease>,
}

/// The prompt for feeding a horse by the hero (one entity, moved to the horse).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
struct FeedReach {
    horse: Option<Entity>,
}

fn now_s(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    (a - b).with_y(0.0).length()
}

fn night(world: &World) -> bool {
    let hour = world.get_resource::<GameClock>().map_or(12.0, |c| c.hour());
    hour_in(hour, NIGHT_FROM, NIGHT_TO)
}

fn hero_feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn going(world: &World, h: Entity) -> (LocomotionMode, bool) {
    world
        .get::<LocomotionState>(h)
        .map_or((LocomotionMode::Idle, false), |l| {
            (l.mode, l.velocity.with_y(0.0).length() > 0.3)
        })
}

fn running(mode: LocomotionMode) -> bool {
    matches!(
        mode,
        LocomotionMode::Run | LocomotionMode::Sprint | LocomotionMode::Dash
    )
}

fn indoors(world: &World, p: DVec3) -> bool {
    world
        .get_resource::<engine::world::interior::Indoors>()
        .is_some_and(|i| i.sheltered(p + DVec3::Y * 0.5))
}

/// How far off a horse minds someone going so (`to_horse`: from them to it).
pub fn reach(mode: LocomotionMode, moving: bool, wind: Vec3, to_horse: DVec3, walled: bool) -> f64 {
    crate::dogs::reach(mode, moving, wind, to_horse, walled) * (NOSE_M / crate::dogs::NOSE_M)
}

/// Whether horse `e` knows the hero: theirs, ridden by them, of where they come from, or fed
/// by them lately.
fn knows(world: &World, e: Entity, h: Entity, now_h: f64) -> bool {
    let Some(x) = world.get::<Horse>(e) else {
        return true;
    };
    let origin = world.get::<Progress>(h).map_or("", |p| p.origin.as_str());
    world.get::<Mounted>(h).is_some_and(|m| m.horse == e)
        || world.get::<Steeds>(h).is_some_and(|s| s.has(&x.def.id))
        || KNOWN_BY_ORIGIN
            .iter()
            .any(|&(o, place)| o == origin && (x.def.home == place || x.def.sold_at == place))
        || world
            .get_resource::<HorseTreats>()
            .is_some_and(|t| t.knows(&x.def.id, now_h))
}

/// How much nearer than a stranger the hero gets for their way with animals (1: none).
fn handling(world: &World, h: Entity) -> f64 {
    let level = world
        .get::<Skills>(h)
        .map_or(0, |s| s.level("animal_handling"));
    1.0 - HANDLING_OFF * (f64::from(level) / 100.0).min(1.0)
}

fn horse_name(world: &World, e: Entity) -> String {
    world
        .get::<Horse>(e)
        .map_or("The horse".into(), |x| x.def.name.clone())
}

fn call(world: &mut World, horse: Entity, what: &str, urgency: f32) {
    let Some(at) = world.get::<Transform>(horse).map(|t| t.translation) else {
        return;
    };
    world.write_message(AnimalCall {
        entity: horse,
        position: at + DVec3::Y * 1.5,
        species: "horse".into(),
        call: what.into(),
        urgency,
    });
}

fn act(world: &mut World, horse: Entity, what: &str) {
    if let Some(mut a) = world.get_mut::<AnimalActions>(horse) {
        a.request(what);
    }
}

/// Horse `e` snorts and paws at the stranger `h`.
pub fn paw(world: &mut World, e: Entity, h: Entity) {
    let now = now_s(world);
    let Some(at) = world.get::<Transform>(e).map(|t| t.translation) else {
        return;
    };
    act(world, e, "paw");
    call(world, e, "snort", 0.6);
    world.write_message(NoiseEvent {
        position: at + DVec3::Y * 1.2,
        radius: SNORT_M,
        source: None,
    });
    let mut uneasy = world.resource_mut::<Uneasy>();
    let u = uneasy.of.entry(e).or_default();
    u.paws += 1;
    u.pawed_at = now;
    world.write_message(StoryEvent {
        kind: "horse_uneasy".into(),
        actor: Some(e),
        target: Some(h),
        item: horse_name(world, e),
        ..Default::default()
    });
}

/// Whether horse `e` has pawed or gone up in the last `secs` (s).
pub fn stirred(world: &World, e: Entity, secs: f64) -> bool {
    let now = now_s(world);
    world
        .get_resource::<Uneasy>()
        .and_then(|u| u.of.get(&e))
        .is_some_and(|u| now - u.pawed_at <= secs || now - u.alarmed_at <= secs)
}

/// Horse `e` goes up whinnying: sleepers near wake, the awake near come to look, the horses
/// near start pawing.
pub fn alarm(world: &mut World, e: Entity, h: Entity) {
    let Some(at) = world.get::<Transform>(e).map(|t| t.translation) else {
        return;
    };
    let now = now_s(world);
    act(world, e, "rear");
    call(world, e, "whinny", 1.0);
    world.write_message(NoiseEvent {
        position: at + DVec3::Y * 1.5,
        radius: WHINNY_M,
        source: None,
    });
    crate::flocks::heads_turn(world, h, at, HEARD_M, GO_LOOK_M);
    world.resource_mut::<Uneasy>().of.insert(
        e,
        Unease {
            alarmed_at: now,
            ..Unease::default()
        },
    );
    // The rest of the stable take it up.
    let herd: Vec<Entity> = world
        .query_filtered::<(Entity, &Transform), With<Horse>>()
        .iter(world)
        .filter(|(o, t)| *o != e && flat(t.translation, at) <= HERD_M)
        .map(|(o, _)| o)
        .collect();
    let now_h = hours(world);
    for o in herd {
        if !knows(world, o, h, now_h) {
            let pawed = world
                .get_resource::<Uneasy>()
                .and_then(|u| u.of.get(&o))
                .is_some_and(|u| now - u.pawed_at < 1.0);
            if !pawed {
                paw(world, o, h);
            }
        }
    }
    let name = horse_name(world, e);
    world.write_message(StoryEvent {
        kind: "horse_alarm".into(),
        actor: Some(e),
        target: Some(h),
        item: name.clone(),
        ..Default::default()
    });
    // (No UI in a headless world: the toasts need its theme.)
    if world.contains_resource::<engine_ui::Theme>() {
        toast::notify(
            world,
            ToastKind::Bad,
            "gilt_character",
            &format!("{name} is whinnying"),
            "Anyone near will come to see what upset the horses.",
            4.0,
        );
    }
}

/// The horses mind strangers about at night (`Update`).
fn mind(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs().clamp(0.0, 0.1);
    let Some(h) = hero(world) else { return };
    let Some(hp) = hero_feet(world, h) else {
        return;
    };
    // Up on a horse, the others take no notice.
    let is_night = night(world) && world.get::<Mounted>(h).is_none();
    let hand = handling(world, h);
    let now = now_s(world);
    let now_h = hours(world);
    let wind = world
        .get_resource::<WindField>()
        .map_or(Vec3::ZERO, |w| w.prevailing);
    let (mode, moving) = going(world, h);
    let horses: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), With<Horse>>()
        .iter(world)
        .map(|(e, t)| (e, t.translation))
        .collect();
    for (e, at) in horses {
        let mut u = world
            .get_resource::<Uneasy>()
            .and_then(|u| u.of.get(&e).copied())
            .unwrap_or_default();
        let gap = flat(at, hp);
        let about = is_night
            && !knows(world, e, h, now_h)
            && gap
                <= hand
                    * reach(
                        mode,
                        moving,
                        wind,
                        at - hp,
                        indoors(world, hp) != indoors(world, at),
                    );
        if about {
            u.near_s += dt;
        } else {
            u.near_s = (u.near_s - dt).max(0.0);
            if now - u.pawed_at > CALM_S {
                u.paws = 0;
            }
        }
        world.resource_mut::<Uneasy>().of.insert(e, u);
        if !about || u.near_s < NOTICE_S || now - u.alarmed_at < AGAIN_S {
            continue;
        }
        let startled = gap <= CLOSE_M || (running(mode) && moving && gap <= RUN_AT_M);
        let beat = now - u.pawed_at >= PAW_EVERY_S;
        if startled || (beat && u.paws >= PAWS_TO_ALARM) {
            alarm(world, e, h);
        } else if beat {
            paw(world, e, h);
        }
    }
}

/// The treat the hero carries for a horse, best first.
fn treat_of(world: &World, h: Entity) -> Option<&'static str> {
    let b = world.get::<Belongings>(h)?;
    TREATS.into_iter().find(|t| b.count(t) > 0)
}

fn item_name(world: &World, item: &str) -> String {
    world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(item))
        .map_or(item.replace('_', " "), |d| d.name.to_lowercase())
}

/// Offers a horse that doesn't know the hero a treat from their hand (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let now_h = hours(world);
    let horse = match (hero_feet(world, h), treat_of(world, h)) {
        (Some(me), Some(_)) if world.get::<Mounted>(h).is_none() => {
            let near: Vec<(Entity, f64)> = world
                .query_filtered::<(Entity, &Transform), With<Horse>>()
                .iter(world)
                .map(|(e, t)| (e, flat(t.translation, me)))
                .filter(|&(_, d)| d <= FEED_M)
                .collect();
            near.into_iter()
                .filter(|&(e, _)| !knows(world, e, h, now_h))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(e, _)| e)
        }
        _ => None,
    };
    let now = FeedReach { horse };
    let found = world
        .query::<(Entity, &FeedReach)>()
        .iter(world)
        .next()
        .map(|(e, r)| (e, *r));
    let (re, was) = match found {
        Some(r) => r,
        None => {
            let e = world
                .spawn((
                    Name::new("by the horse"),
                    FeedReach::default(),
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "Feed the horse".into(),
                        reach_m: FEED_M as f32 + 0.4,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, FeedReach::default())
        }
    };
    if now != was {
        let verb = horse.and_then(|e| {
            let t = treat_of(world, h)?;
            Some(format!(
                "Give {} the {}",
                horse_name(world, e),
                item_name(world, t)
            ))
        });
        if let Some(mut i) = world.get_mut::<Interactable>(re) {
            i.enabled = verb.is_some();
            if let Some(v) = verb {
                i.verb = v;
            }
        }
        world.entity_mut(re).insert(now);
    }
    // At its head height, a little over its middle.
    if let Some(p) = horse.and_then(|e| world.get::<Transform>(e).map(|t| t.translation)) {
        let t = Transform::from_translation(p + DVec3::Y * 1.3);
        world.entity_mut(re).insert((t, GlobalTransform::from(t)));
    }
}

/// The hero feeds horse `e` from the hand: it knows them for [`TREAT_DAYS`] days.
pub fn feed(world: &mut World, h: Entity, e: Entity) -> bool {
    let Some(treat) = treat_of(world, h) else {
        return false;
    };
    if let Some(mut b) = world.get_mut::<Belongings>(h)
        && b.remove(treat, 1).is_err()
    {
        return false;
    }
    let Some(id) = world.get::<Horse>(e).map(|x| x.def.id.clone()) else {
        return false;
    };
    if let (Some(me), Some(at)) = (
        hero_feet(world, h),
        world.get::<Transform>(e).map(|t| t.translation),
    ) {
        crate::flow::face(world, h, (at - me).as_vec3());
    }
    let now_h = hours(world);
    world
        .get_resource_or_insert_with(HorseTreats::default)
        .feed(&id, now_h);
    world.resource_mut::<Uneasy>().of.remove(&e);
    call(world, e, "nicker", 0.2);
    let name = horse_name(world, e);
    world.write_message(StoryEvent {
        kind: "horse_fed".into(),
        actor: Some(h),
        target: Some(e),
        item: treat.into(),
        ..Default::default()
    });
    if world.contains_resource::<engine_ui::Theme>() {
        toast::notify(
            world,
            ToastKind::Good,
            "heart",
            &format!("{name} took the {}", item_name(world, treat)),
            "It knows your hand now, and won't mind you about at night.",
            4.0,
        );
    }
    true
}

/// E at the feeding prompt (`Update`).
fn use_feed(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        if let Some(FeedReach { horse: Some(e) }) = world.get::<FeedReach>(u.target).copied() {
            feed(world, u.actor, e);
        }
    }
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Uneasy>()
        .init_resource::<HorseTreats>()
        .save_resource::<HorseTreats>()
        .add_systems(Update, (mind, offer, use_feed).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_npc::notice::{Notices, SEARCH};

    #[derive(Resource, Default)]
    struct Heard(Vec<String>);

    fn record(mut evs: MessageReader<StoryEvent>, mut heard: ResMut<Heard>) {
        for e in evs.read() {
            heard.0.push(e.kind.clone());
        }
    }

    fn app(hour: f64) -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((engine::input::InputPlugin, engine::world::WorldPlugin));
        app.init_resource::<Notices>();
        app.init_resource::<Heard>();
        register(&mut app);
        app.add_systems(Update, record);
        set_hour(&mut app, hour);
        // Still air (the weather keeps the wind otherwise).
        app.world.insert_resource(engine::world::WindOverride {
            speed_m_s: Some(0.0),
        });
        app
    }

    fn set_hour(app: &mut App, hour: f64) {
        app.world.insert_resource(GameClock {
            timescale: 0.0,
            ..GameClock::at(2, hour)
        });
    }

    fn run(app: &mut App, n: usize) {
        for _ in 0..n {
            app.update();
        }
    }

    fn horse(app: &mut App, id: &str, name: &str, p: DVec3) -> Entity {
        let def = engine_rpg::horses::HorseDef {
            id: id.into(),
            name: name.into(),
            ..Default::default()
        };
        crate::riding::spawn(&mut app.world, &def, p, 0.0)
    }

    fn walker(app: &mut App, p: DVec3, mode: LocomotionMode) -> Entity {
        let l = LocomotionState {
            mode,
            velocity: Vec3::new(1.2, 0.0, 0.0),
            ..Default::default()
        };
        app.world
            .spawn((
                crate::Hero,
                Transform::from_translation(p + DVec3::Y * 0.95),
                l,
            ))
            .id()
    }

    fn count(app: &App, kind: &str) -> usize {
        app.world
            .resource::<Heard>()
            .0
            .iter()
            .filter(|k| k.as_str() == kind)
            .count()
    }

    /// At night a horse minds a stranger walking up: it paws and snorts every few seconds,
    /// then goes up whinnying, and the near come to look; crouched well off, it doesn't mind;
    /// by day nothing.
    #[test]
    fn a_horse_paws_then_whinnies_at_a_stranger_at_night() {
        let mut app = app(23.0);
        let x = horse(&mut app, "hazel", "Hazel", DVec3::ZERO);
        let h = walker(&mut app, DVec3::new(5.0, 0.0, 0.0), LocomotionMode::Walk);
        let groom = app
            .world
            .spawn((
                Name::new("Pim Hale"),
                Transform::from_translation(DVec3::new(-8.0, 0.0, 0.0)),
                engine_npc::days::ResidentState::default(),
            ))
            .id();
        run(&mut app, 25);
        assert_eq!(
            count(&app, "horse_uneasy"),
            1,
            "paws once it has minded them"
        );
        assert_eq!(count(&app, "horse_alarm"), 0);
        run(&mut app, (PAW_EVERY_S * 20.0) as usize * 2 + 5);
        assert_eq!(count(&app, "horse_uneasy"), 3, "and every few seconds");
        run(&mut app, (PAW_EVERY_S * 20.0) as usize + 5);
        assert_eq!(count(&app, "horse_alarm"), 1, "then up, whinnying");
        let level = app
            .world
            .resource::<Notices>()
            .of
            .iter()
            .find(|s| s.0 == groom)
            .map_or(0.0, |s| s.1.level);
        assert!(level >= SEARCH, "the near come to look");
        // It doesn't give them away again at once.
        run(&mut app, 200);
        assert_eq!(count(&app, "horse_alarm"), 1);
        // Crouched well off: nothing.
        app.world.resource_mut::<Uneasy>().of.clear();
        app.world.get_mut::<LocomotionState>(h).unwrap().mode = LocomotionMode::Crouch;
        let before = count(&app, "horse_uneasy");
        run(&mut app, 100);
        assert_eq!(count(&app, "horse_uneasy"), before);
        // By day, walking right up: nothing.
        app.world.get_mut::<LocomotionState>(h).unwrap().mode = LocomotionMode::Walk;
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(1.5, 0.95, 0.0);
        set_hour(&mut app, 11.0);
        run(&mut app, 100);
        assert_eq!(count(&app, "horse_uneasy"), before);
        assert!(app.world.get::<Horse>(x).is_some());
    }

    /// A stranger running at a horse at night sets it up at once; one fed an apple takes no
    /// notice for three days.
    #[test]
    fn a_horse_fed_from_the_hand_knows_the_hero() {
        let mut app = app(22.0);
        let x = horse(&mut app, "tuva", "Tuva", DVec3::ZERO);
        let h = walker(&mut app, DVec3::new(4.0, 0.0, 0.0), LocomotionMode::Run);
        run(&mut app, 25);
        assert_eq!(count(&app, "horse_alarm"), 1, "run at, up at once");
        app.world.entity_mut(h).insert(Belongings {
            stacks: vec![engine_rpg::Stack {
                item: "apple".into(),
                count: 1,
                ..Default::default()
            }],
            ..Default::default()
        });
        assert!(feed(&mut app.world, h, x));
        assert_eq!(app.world.get::<Belongings>(h).unwrap().count("apple"), 0);
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(1.5, 0.95, 0.0);
        app.world.resource_mut::<Uneasy>().of.clear();
        let before = (count(&app, "horse_uneasy"), count(&app, "horse_alarm"));
        run(&mut app, 200);
        assert_eq!(
            (count(&app, "horse_uneasy"), count(&app, "horse_alarm")),
            before,
            "fed: it knows them"
        );
        assert!(
            app.world
                .resource::<HorseTreats>()
                .knows("tuva", 2.0 * 24.0 + 22.0 + 1.0)
        );
        assert!(
            !app.world
                .resource::<HorseTreats>()
                .knows("tuva", 2.0 * 24.0 + 22.0 + 73.0)
        );
    }
}
