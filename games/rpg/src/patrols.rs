//! Guards remember (the crime page's "Guards remember": "Rob the same district three times and
//! the patrols double; climb the same roofs and someone posts a watch on them. When your
//! reputation grows, guards who hear your name look at you twice. When it grows very large, some
//! of them decide they are not paid enough.").
//!
//! * **Districts and their heat.** A district is the smallest town, lane or farm of the story's
//!   places a point is in (the West End, the village round the square, the farm, Halfbell).
//!   What is done there ([`Heat`]: a theft, a felt hand, a body found or hidden, a door found
//!   open, a watchman missed) counts for [`HEAT_DAYS`]; one night's work in one place counts
//!   once ([`SAME_VISIT_H`]). Three is a hot district (story event `district_hot`). Kept in
//!   saves. Crime clusters this way in the world too: the houses near a burglary run a raised
//!   risk for a couple of weeks after it (Johnson and Bowers 2004), and doubling the patrols at
//!   such hot spots is what cuts it (Sherman and Weisburd's Minneapolis trial, 1995).
//! * **The doubled watch.** A hot district with a watch post gets a second watchman at night
//!   ([`NIGHT_FROM`] to [`NIGHT_TO`]): a man hired for the nights ([`BEAT_MAN`], a person record
//!   brought in only then) walks a beat with a lantern from the post to every place something
//!   was done (a house's outer door when it was done inside) and back, stopping at each for a
//!   quarter hour or so and looking all round ([`STOP_H`]: Koper's ten to fifteen minutes a
//!   stop, which deter longest). He and the post's own watch are watchful all night
//!   ([`crate::watch`]). By day he goes home.
//! * **The roofs watched.** The hero up on the roofs of a district (standing on something
//!   [`ROOF_UP_M`] over the land outdoors) is counted once each half hour; at [`ROOFS_AT`] a
//!   roof watch is posted there at night ([`ROOF_MAN`]): a man with a lantern standing back from
//!   the roofs the hero walked, looking up at them. One who sees the hero up there shouts and
//!   rouses the place.
//! * **Looked at twice.** A guard who sees a hero whose fame or infamy is
//!   [`TWICE_LEVEL`] or more within [`TWICE_M`] stops, turns to look, glances off and snaps
//!   back (the animation's `double_take`, its round 81: "Wait. Aren't you the one they talk
//!   about?" or "I know that face.") and is watchful; once a day each. Story event
//!   `looked_twice` (actor the guard, target the hero, item `fame` or `infamy`).
//! * **Not paid enough.** With infamy of [`SHY_LEVEL`] (or a guard who knows the hero for a
//!   killer) and weapons out within [`SHY_M`], a guard may decide it isn't worth it (by
//!   difficulty, [`shy_chance`]): backs off with both hands up and open (the animation's
//!   `placate`, [`PLACATE_S`]), "Not for what they pay me.", and leaves the hero be.
//!   Story event `not_paid`. Shakespeare's watch had it already: "How if a' will not stand?"
//!   "Why, then, take no note of him, but let him go" (Much Ado, III.iii).

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::AnimationTrigger;
use engine::world::combat::{CombatDifficulty, DifficultyTier};
use engine::world::interior::Indoors;
use engine::world::locomotion::{LocomotionMode, LocomotionState};
use engine::world::{GameClock, MindEffect, MindKind, NoiseEvent, StoryEvent};
use engine_anim::build::humanoid::LOOK_ROUND_CLIP;
use engine_npc::days::Resident;
use engine_rpg::defeat::FoeKind;
use engine_rpg::reputation::{View, fame_level};
use engine_rpg::{Foe, RpgEvent};
use engine_script::quest_world::{StoryWorld, place_center};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::flow::hero;
use crate::people::{People, Person};
use crate::searches::say;

/// What is done in a district counts this long, days.
pub const HEAT_DAYS: f64 = 14.0;
/// A district this many deeds deep is hot.
pub const HOT_AT: usize = 3;
/// Deeds in one district this close together are one night's work, game hours.
pub const SAME_VISIT_H: f64 = 1.0;
/// The doubled watch walks between these hours.
pub const NIGHT_FROM: f64 = 20.0;
pub const NIGHT_TO: f64 = 6.0;
/// A stop on the beat, game hours (12 minutes).
pub const STOP_H: f64 = 0.2;
/// At a stop: this near it, m (flat).
const AT_STOP_M: f64 = 1.3;
/// A leg not walked in this long is given up for the next, s.
const LEG_FOR_S: f32 = 75.0;
/// Up on the roofs: feet this far over the land, m.
pub const ROOF_UP_M: f64 = 2.2;
/// The roofs of a district count once in this long, game hours.
const ROOF_EVERY_H: f64 = 0.5;
/// This many times up on a district's roofs and they are watched.
pub const ROOFS_AT: usize = 3;
/// The roof watch stands this far back from the roofs he watches, m.
const ROOF_BACK_M: f64 = 7.0;
/// He sees the hero up there within this, m.
const ROOF_SEES_M: f64 = 22.0;
/// The fame or infamy level (0..4, [`engine_rpg::reputation::FAME_LEVELS`]) a guard looks twice
/// at, and how near.
pub const TWICE_LEVEL: usize = 2;
pub const TWICE_M: f64 = 9.0;
/// How long the second look lasts, s.
const STARE_S: f32 = 3.5;
/// The infamy level some guards won't face, and how near weapons out.
pub const SHY_LEVEL: usize = 3;
pub const SHY_M: f64 = 12.0;
/// How far one who won't face you backs off, m, and is afraid, s.
const BACK_OFF_M: f64 = 9.0;
const AFRAID_S: f32 = 40.0;
/// One who backs off keeps their hands up this long, s.
pub const PLACATE_S: f32 = 6.0;
/// Seconds between looks round the districts.
const SCAN_S: f32 = 0.5;
/// The story's place kinds that are districts.
const DISTRICT_KINDS: [&str; 3] = ["town", "lane", "farm"];
/// The person records hired for a doubled watch and a roof watch.
pub const BEAT_MAN: &str = "night_beat";
pub const ROOF_MAN: &str = "roof_watch";
/// The faction of the village's watch.
const WATCH: &str = "faction.village_watch";

/// Something done in a district (or the hero seen up on its roofs): where and when.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Deed {
    pub district: String,
    /// Game hours.
    pub at_h: f64,
    pub what: String,
    pub p: [f64; 3],
}

impl Deed {
    fn point(&self) -> DVec3 {
        DVec3::from_array(self.p)
    }
}

/// What has been done in each district, and the hero's walks on its roofs. Kept in saves.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Heat {
    pub deeds: Vec<Deed>,
    pub roofs: Vec<Deed>,
}

fn recent<'a>(list: &'a [Deed], d: &'a str, now: f64) -> impl Iterator<Item = &'a Deed> + 'a {
    list.iter()
        .filter(move |x| x.district == d && now - x.at_h <= HEAT_DAYS * 24.0)
}

impl Heat {
    /// Deeds counted in district `d` now.
    pub fn count(&self, d: &str, now: f64) -> usize {
        recent(&self.deeds, d, now).count()
    }

    pub fn hot(&self, d: &str, now: f64) -> bool {
        self.count(d, now) >= HOT_AT
    }

    /// The middle of the roofs the hero walked in `d`, once they are watched.
    pub fn roofs_watched(&self, d: &str, now: f64) -> Option<DVec3> {
        let ps: Vec<DVec3> = recent(&self.roofs, d, now).map(Deed::point).collect();
        (ps.len() >= ROOFS_AT).then(|| ps.iter().copied().sum::<DVec3>() / ps.len() as f64)
    }

    /// Where things were done in `d` lately, oldest first.
    pub fn places(&self, d: &str, now: f64) -> Vec<DVec3> {
        recent(&self.deeds, d, now).map(Deed::point).collect()
    }

    /// Adds a deed, unless it is part of the same night's work as one already counted there.
    /// Whether it counted.
    pub fn add(&mut self, d: &str, what: &str, p: DVec3, now: f64) -> bool {
        self.deeds.retain(|x| now - x.at_h <= HEAT_DAYS * 24.0);
        if self
            .deeds
            .iter()
            .any(|x| x.district == d && (now - x.at_h).abs() < SAME_VISIT_H)
        {
            return false;
        }
        self.deeds.push(Deed {
            district: d.to_string(),
            at_h: now,
            what: what.to_string(),
            p: p.to_array(),
        });
        true
    }

    /// Counts the hero up on `d`'s roofs at `p`, once each [`ROOF_EVERY_H`]. Whether it counted.
    pub fn add_roof(&mut self, d: &str, p: DVec3, now: f64) -> bool {
        self.roofs.retain(|x| now - x.at_h <= HEAT_DAYS * 24.0);
        if self
            .roofs
            .iter()
            .any(|x| x.district == d && (now - x.at_h).abs() < ROOF_EVERY_H)
        {
            return false;
        }
        self.roofs.push(Deed {
            district: d.to_string(),
            at_h: now,
            what: "roof".into(),
            p: p.to_array(),
        });
        true
    }
}

/// The districts (id, middle, reach), from the story's places.
#[derive(Resource, Debug, Clone, Default)]
pub struct Districts {
    pub all: Vec<(String, DVec3, f64)>,
    key: (u64, usize),
}

/// A watchman of the doubled watch or the roof watch, and where he is on his beat.
#[derive(Debug, Clone)]
pub struct Beat {
    pub district: String,
    pub man: Entity,
    /// The roof watch (standing at one place looking up), else the night's beat.
    pub roofs: bool,
    pub stops: Vec<(DVec3, Vec3)>,
    pub at: usize,
    stopped_until: Option<f64>,
    t: f32,
    going_home: f32,
}

/// The doubled watches and roof watches out now.
#[derive(Resource, Debug, Clone, Default)]
pub struct Patrols {
    pub beats: Vec<Beat>,
}

/// One who looked twice at the hero today (the day).
#[derive(Component, Debug, Clone, Copy)]
pub struct LookedTwice {
    pub day: u64,
    t: f32,
    staring: bool,
}

/// One backing off with their hands up, how long so far (s).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Placating {
    t: f32,
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world
        .get::<engine::world::animation::AnimationParams>(e)
        .cloned()
        .unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

/// A guard who decided today whether the hero is worth facing (the day, and whether they
/// backed off).
#[derive(Component, Debug, Clone, Copy)]
pub struct Decided {
    pub day: u64,
    pub backed_off: bool,
}

fn now(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn hour(world: &World) -> f64 {
    world.get_resource::<GameClock>().map_or(12.0, |c| c.hour())
}

fn day(world: &World) -> u64 {
    world.get_resource::<GameClock>().map_or(0, |c| c.day())
}

/// The night, for the doubled watch.
pub fn night(hour: f64) -> bool {
    engine::world::hour_in(hour, NIGHT_FROM, NIGHT_TO)
}

fn feet(world: &World, e: Entity) -> Option<DVec3> {
    let t = world.get::<Transform>(e)?;
    Some(if world.get::<crate::Hero>(e).is_some() {
        t.translation - DVec3::Y * 0.95
    } else {
        t.translation
    })
}

fn land(world: &World, x: f64, z: f64) -> Option<f64> {
    world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(x, 1000.0, z)))
}

// ---------------------------------------------------------------- districts and heat

/// The districts from the story's places (`Update`, when they change).
fn find_districts(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 5.0;
    let Some(sw) = world.get_resource::<StoryWorld>() else {
        return;
    };
    let key = (sw.version, sw.places.len());
    let have = world.get_resource::<Districts>().map(|d| d.key);
    if have == Some(key)
        && world
            .get_resource::<Districts>()
            .is_some_and(|d| !d.all.is_empty())
    {
        return;
    }
    let places: Vec<_> = sw
        .places
        .iter()
        .filter(|p| DISTRICT_KINDS.contains(&p.kind.as_str()))
        .cloned()
        .collect();
    let mut all = Vec::new();
    for p in &places {
        if let Some(c) = place_center(world, p) {
            all.push((p.id.clone(), c, p.radius_m()));
        }
    }
    world.insert_resource(Districts { all, key });
}

/// The district `p` is in: the smallest that holds it.
pub fn district_at(world: &World, p: DVec3) -> Option<String> {
    world
        .get_resource::<Districts>()?
        .all
        .iter()
        .filter(|(_, c, r)| (p - *c).with_y(0.0).length() <= *r)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(id, ..)| id.clone())
}

/// Something `what` was done at `p`: counted in its district. Whether it counted.
pub fn note(world: &mut World, what: &str, p: DVec3) -> bool {
    let Some(d) = district_at(world, p) else {
        return false;
    };
    note_in(world, &d, what, p, now(world))
}

/// [`note`] in district `d` at game hour `at_h` (a story's, the tour's).
pub fn note_in(world: &mut World, d: &str, what: &str, p: DVec3, at_h: f64) -> bool {
    let t = now(world);
    let mut heat = world.get_resource_or_insert_with(Heat::default);
    let before = heat.hot(d, t);
    if !heat.add(d, what, p, at_h) {
        return false;
    }
    let hot = heat.hot(d, t);
    if hot && !before {
        world.write_message(StoryEvent {
            kind: "district_hot".into(),
            item: d.into(),
            ..Default::default()
        });
    }
    true
}

fn pos(world: &World, e: Option<Entity>) -> Option<DVec3> {
    world.get::<Transform>(e?).map(|t| t.translation)
}

/// What is done in the districts (`Update`).
fn hear(
    world: &mut World,
    mut stories: Local<MessageCursor<StoryEvent>>,
    mut rpg: Local<MessageCursor<RpgEvent>>,
) {
    let evs: Vec<StoryEvent> = world
        .get_resource::<Messages<StoryEvent>>()
        .map(|m| stories.read(m).cloned().collect())
        .unwrap_or_default();
    let me = hero(world);
    for ev in evs {
        let at = match ev.kind.as_str() {
            "crime" | "hid_body" => pos(world, me),
            "found_body" => pos(world, ev.actor),
            "trace_found" if ev.item == "door" => pos(world, ev.target).or(pos(world, ev.actor)),
            "watch_missing" => pos(world, ev.target),
            _ => None,
        };
        if let Some(p) = at {
            note(world, &ev.kind, p);
        }
    }
    let stole: Vec<Entity> = world
        .get_resource::<Messages<RpgEvent>>()
        .map(|m| {
            rpg.read(m)
                .filter_map(|e| match e {
                    RpgEvent::Stole { who, .. } => Some(*who),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    for who in stole {
        if let Some(p) = pos(world, Some(who)) {
            note(world, "stole", p);
        }
    }
}

/// The hero up on the roofs of a district (`Update`).
fn on_roofs(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = SCAN_S;
    let Some(p) = hero(world).and_then(|h| up_on_roof(world, h)) else {
        return;
    };
    let Some(d) = district_at(world, p) else {
        return;
    };
    let t = now(world);
    world
        .get_resource_or_insert_with(Heat::default)
        .add_roof(&d, p, t);
}

/// Where `h` stands up on a roof (feet), if they do: on their feet outdoors, well over the land.
pub fn up_on_roof(world: &World, h: Entity) -> Option<DVec3> {
    let loco = world.get::<LocomotionState>(h)?;
    let standing = matches!(
        loco.mode,
        LocomotionMode::Idle
            | LocomotionMode::Walk
            | LocomotionMode::Run
            | LocomotionMode::Sprint
            | LocomotionMode::Crouch
    );
    if !loco.grounded || !standing {
        return None;
    }
    let f = feet(world, h)?;
    if world
        .get_resource::<Indoors>()
        .is_some_and(|i| i.room_at(f).is_some())
    {
        return None;
    }
    let ground = land(world, f.x, f.z)?;
    (f.y - ground > ROOF_UP_M).then_some(f)
}

// ---------------------------------------------------------------- the doubled watch

/// Whether `e` is one of the watch or a guard.
pub fn is_guard(world: &World, e: Entity) -> bool {
    world.get::<Foe>(e).is_some_and(|f| f.0 == FoeKind::Watch)
        || world
            .get::<Resident>(e)
            .is_some_and(|r| r.groups.iter().any(|g| g == WATCH))
}

/// Down, out cold, dead, asleep or hidden.
fn out_of_it(world: &World, e: Entity) -> bool {
    world.get::<Transform>(e).is_none()
        || crate::bodies::body(world, e).is_some()
        || crate::bodies::hidden(world, e)
        || engine_rpg::takedowns::senseless(world, e)
        || crate::takedown::asleep_in_bed(world, e)
        || world
            .get::<engine_rpg::Vitals>(e)
            .is_some_and(|v| v.down || v.health <= 0.0)
}

/// Taken up with something of the game's (a search, the alarm, a bell).
fn busy(world: &World, e: Entity) -> bool {
    world.get::<crate::searches::Searching>(e).is_some()
        || world.get::<crate::searches::Rousing>(e).is_some()
        || world.get::<crate::alarm::Alarming>(e).is_some()
        || world.get::<crate::bell::Ringing>(e).is_some()
        || world.get::<crate::bodies::Waking>(e).is_some()
        || crate::helped::helping(world, e)
        || crate::bearers::bearing(world, e)
}

fn errand(world: &mut World, e: Entity, at: DVec3, face: DVec3, run: bool, name: &str) {
    let ok = call_api(
        world,
        "npc.errand",
        json!({"who": e.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [face.x, face.y, face.z], "run": run, "name": name}),
    )
    .is_ok();
    if !ok && let Some(mut b) = world.get_mut::<engine_npc::NpcBrain>(e) {
        b.order = Some(engine_npc::NpcOrder::MoveTo { at });
    }
}

fn errand_off(world: &mut World, e: Entity) {
    let _ = call_api(
        world,
        "npc.errand",
        json!({"who": e.to_bits(), "off": true}),
    );
    crate::searches::let_go(world, e, None);
}

/// A district's watch post (feet, the way it looks), by its name (`<district> watch post`).
pub fn post_of(world: &mut World, d: &str) -> Option<(DVec3, Vec3)> {
    let name = format!("{d} watch post");
    let mut q = world.query::<(&Name, &Transform)>();
    q.iter(world)
        .find(|(n, _)| n.as_str() == name)
        .map(|(_, t)| {
            let f = (t.rotation * Vec3::NEG_Z)
                .with_y(0.0)
                .normalize_or(Vec3::NEG_Z);
            (t.translation, f)
        })
}

/// Where a beat stops for a deed at `p`: outside the house's outer door when it was done
/// indoors, else where it was done; facing out over it.
fn stop_for(world: &World, p: DVec3, post: DVec3) -> (DVec3, Vec3) {
    if let Some(ind) = world.get_resource::<Indoors>()
        && let Some(room) = ind.room_at(p)
    {
        let door = ind.portals_of(&room.name).find_map(|e| {
            let n = if e.portal.front.is_empty() {
                Some(e.normal)
            } else if e.portal.back.is_empty() {
                Some(-e.normal)
            } else {
                None
            }?;
            let out = n.with_y(0.0).normalize_or(Vec3::Z);
            Some((e.center + (out * 1.4).as_dvec3(), out))
        });
        if let Some((at, out)) = door {
            let floor = land(world, at.x, at.z).unwrap_or(post.y);
            return (DVec3::new(at.x, floor, at.z), -out);
        }
    }
    let face = (p - post).as_vec3().with_y(0.0).normalize_or(Vec3::Z);
    (p, face)
}

/// The night's beat in `d`: the post, then the places something was done (nearest next), at
/// most six, three metres apart at the least.
fn beat_stops(world: &mut World, d: &str, post: (DVec3, Vec3)) -> Vec<(DVec3, Vec3)> {
    let t = now(world);
    let places = world
        .get_resource::<Heat>()
        .map(|h| h.places(d, t))
        .unwrap_or_default();
    let mut left: Vec<(DVec3, Vec3)> = places
        .into_iter()
        .map(|p| stop_for(world, p, post.0))
        .collect();
    let mut stops = vec![post];
    let mut here = post.0;
    while !left.is_empty() && stops.len() < 7 {
        let (i, _) = left
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.0.distance(here).total_cmp(&b.1.0.distance(here)))
            .expect("not empty");
        let s = left.swap_remove(i);
        if stops.iter().all(|x| x.0.distance(s.0) >= 3.0) {
            here = s.0;
            stops.push(s);
        }
    }
    stops
}

/// Brings in a hired man (`id`'s record) at `at`; a plain watchman where the record is
/// missing.
fn hire(world: &mut World, id: &str, at: DVec3, face: Vec3) -> Option<Entity> {
    let def = match world.get_resource::<People>() {
        Some(p) => p.0.get(id).cloned(),
        None => crate::people::records(world).0.get(id).cloned(),
    };
    let e = match def {
        Some(def) => crate::people::spawn(world, &def, Some(at)).ok()?,
        None => world
            .spawn((
                Name::new("Hired watchman"),
                Transform::from_translation(at),
                GlobalTransform::default(),
                Person { id: id.into() },
            ))
            .id(),
    };
    if let Some(mut t) = world.get_mut::<Transform>(e)
        && let Some(q) = crate::alarm::facing_turn(face)
    {
        t.rotation = q;
    }
    Some(e)
}

/// The doubled watches and roof watches: hired at nightfall in a hot (or roof-walked) district,
/// walking their beats or standing their watch, home by day (`Update`).
fn patrol(world: &mut World, mut next: Local<f32>) {
    let dt = world.resource::<Time>().delta_secs();
    let mut beats = world.get_resource::<Patrols>().cloned().unwrap_or_default();
    // Walking, stopping and looking every frame; hiring twice a second.
    *next -= dt;
    let scan = *next <= 0.0;
    if scan {
        *next = SCAN_S;
    }
    let (t, is_night) = (now(world), night(hour(world)));
    let me = hero(world).and_then(|h| feet(world, h));
    if scan && is_night {
        let districts: Vec<String> = world
            .get_resource::<Districts>()
            .map(|d| d.all.iter().map(|x| x.0.clone()).collect())
            .unwrap_or_default();
        let heat = world.get_resource::<Heat>().cloned().unwrap_or_default();
        for d in districts {
            let hot = heat.hot(&d, t);
            let roofs = heat.roofs_watched(&d, t);
            for (wanted, roof_job) in [(hot, false), (roofs.is_some(), true)] {
                if !wanted
                    || beats
                        .beats
                        .iter()
                        .any(|b| b.district == d && b.roofs == roof_job)
                {
                    continue;
                }
                let Some(post) = post_of(world, &d) else {
                    continue;
                };
                let stops = if roof_job {
                    let Some(m) = roofs else { continue };
                    vec![roof_stand(world, m, post.0)]
                } else {
                    beat_stops(world, &d, post)
                };
                // Comes in at the stop furthest from the hero.
                let from = stops
                    .iter()
                    .max_by(|a, b| {
                        let far = |p: DVec3| me.map_or(0.0, |m| p.distance(m));
                        far(a.0).total_cmp(&far(b.0))
                    })
                    .copied()
                    .unwrap_or(post);
                let id = if roof_job { ROOF_MAN } else { BEAT_MAN };
                let Some(man) = hire(world, id, from.0, from.1) else {
                    continue;
                };
                crate::watch::watchful(world, man, "patrol");
                // The post's own watch is watchful the night through too.
                let own: Vec<Entity> = {
                    let mut q = world.query::<(Entity, &Transform)>();
                    q.iter(world)
                        .filter(|(_, tr)| tr.translation.distance(post.0) <= 40.0)
                        .map(|(e, _)| e)
                        .collect()
                };
                for e in own {
                    if e != man && is_guard(world, e) && !out_of_it(world, e) {
                        crate::watch::watchful(world, e, "patrol");
                    }
                }
                let at = stops.iter().position(|s| s.0 == from.0).unwrap_or(0);
                world.write_message(StoryEvent {
                    kind: if roof_job {
                        "roof_watch"
                    } else {
                        "patrol_doubled"
                    }
                    .into(),
                    actor: Some(man),
                    item: d.clone(),
                    ..Default::default()
                });
                beats.beats.push(Beat {
                    district: d.clone(),
                    man,
                    roofs: roof_job,
                    stops,
                    at,
                    stopped_until: Some(t),
                    t: 0.0,
                    going_home: 0.0,
                });
            }
        }
    }
    let mut keep = Vec::new();
    for mut b in beats.beats {
        if world.get_entity(b.man).is_err() {
            continue;
        }
        // Taken down, dead, hidden: his beat is over (the body stays).
        if out_of_it(world, b.man) {
            continue;
        }
        if !is_night {
            // Home by day: gone once the hero is well off.
            if b.going_home == 0.0 {
                errand_off(world, b.man);
            }
            b.going_home += dt;
            let far = me.is_none_or(|m| {
                world
                    .get::<Transform>(b.man)
                    .is_none_or(|tr| tr.translation.distance(m) > 30.0)
            });
            if far || b.going_home > 120.0 {
                world.despawn(b.man);
                continue;
            }
            keep.push(b);
            continue;
        }
        if busy(world, b.man) {
            keep.push(b);
            continue;
        }
        b.t += dt;
        let Some(&(stop, face)) = b.stops.get(b.at) else {
            continue;
        };
        match b.stopped_until {
            Some(until) => {
                if !b.roofs && t >= until {
                    // On to the next stop.
                    b.at = (b.at + 1) % b.stops.len();
                    b.stopped_until = None;
                    b.t = 0.0;
                    let (n, f) = b.stops[b.at];
                    if b.stops.len() > 1 {
                        errand(world, b.man, n, n + (f * 3.0).as_dvec3(), false, "rpg.beat");
                    } else {
                        b.stopped_until = Some(t + STOP_H);
                    }
                }
            }
            None => {
                let there = world
                    .get::<Transform>(b.man)
                    .is_some_and(|tr| (tr.translation - stop).with_y(0.0).length() < AT_STOP_M);
                if there || b.t > LEG_FOR_S {
                    // The errand stays on: he stands his stop facing out over it.
                    if let Some(mut tr) = world.get_mut::<Transform>(b.man)
                        && let Some(q) = crate::alarm::facing_turn(face)
                    {
                        tr.rotation = q;
                    }
                    if !b.roofs {
                        world.write_message(AnimationTrigger {
                            entity: b.man,
                            name: LOOK_ROUND_CLIP.into(),
                        });
                    }
                    b.stopped_until = Some(t + STOP_H);
                }
            }
        }
        if b.roofs {
            roof_sighting(world, &b);
        }
        keep.push(b);
    }
    world.insert_resource(Patrols { beats: keep });
}

/// Where a roof watch stands to watch roofs round `m`: back from them toward the post, on the
/// ground, facing them.
fn roof_stand(world: &World, m: DVec3, post: DVec3) -> (DVec3, Vec3) {
    let away = (post - m).with_y(0.0).normalize_or(DVec3::X);
    let at = m + away * ROOF_BACK_M;
    let floor = land(world, at.x, at.z).unwrap_or(post.y);
    let face = (m - at).as_vec3().with_y(0.0).normalize_or(Vec3::Z);
    (DVec3::new(at.x, floor, at.z), face)
}

/// A roof watch who sees the hero up on the roofs shouts and rouses the place.
fn roof_sighting(world: &mut World, b: &Beat) {
    let Some(h) = hero(world) else {
        return;
    };
    let Some(up) = up_on_roof(world, h) else {
        return;
    };
    let Some(mp) = world.get::<Transform>(b.man).map(|t| t.translation) else {
        return;
    };
    if up.distance(mp) > ROOF_SEES_M
        || world
            .get::<crate::watch::Watchful>(b.man)
            .is_some_and(|w| w.why == "on_roof")
    {
        return;
    }
    let lit = crate::sneak::light_on(world, h);
    // Looking up is what he is there for: half again as far.
    if !crate::bodies::sees(world, b.man, h, up + DVec3::Y, lit, 1.5) {
        return;
    }
    say(
        world,
        b.man,
        Some(h),
        "You! Up on the roof! Come down from there!",
    );
    world.write_message(NoiseEvent {
        position: mp + DVec3::Y * 1.6,
        radius: 30.0,
        source: Some(b.man),
    });
    let _ = call_api(
        world,
        "npc.alert",
        json!({"position": [up.x, up.y, up.z], "radius": 25.0}),
    );
    world.write_message(StoryEvent {
        kind: "seen_on_roof".into(),
        actor: Some(b.man),
        target: Some(h),
        item: b.district.clone(),
        ..Default::default()
    });
    crate::watch::watchful(world, b.man, "on_roof");
}

// ---------------------------------------------------------------- the hero's name

/// The hero's fame and infamy levels (0..4).
pub fn name_levels(world: &World, h: Entity) -> (usize, usize) {
    View::of(world, h, now(world)).map_or((0, 0), |v| {
        let (f, i) = v.fame();
        (fame_level(f), fame_level(i))
    })
}

/// What a guard says looking twice, by which the hero is known for.
pub fn twice_words(infamous: bool) -> &'static str {
    if infamous {
        "I know that face."
    } else {
        "Wait. Aren't you the one they talk about?"
    }
}

/// How likely a guard is to decide a hero with weapons out isn't worth facing, by difficulty.
pub fn shy_chance(tier: DifficultyTier) -> f32 {
    match tier {
        DifficultyTier::Easy => 0.6,
        DifficultyTier::Medium => 0.4,
        DifficultyTier::Hard => 0.25,
        DifficultyTier::VeryHard => 0.15,
        DifficultyTier::Extreme => 0.05,
    }
}

/// A guard's own roll for the day, 0..1.
fn roll(e: Entity, day: u64) -> f32 {
    let x = e
        .to_bits()
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(day.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    ((x >> 40) % 10_000) as f32 / 10_000.0
}

/// `guard` looks twice at the hero (`h`): stops and turns to look, says so, watchful.
pub fn look_twice(world: &mut World, guard: Entity, h: Entity, infamous: bool) {
    let d = day(world);
    let (Some(gp), Some(hp)) = (pos(world, Some(guard)), pos(world, Some(h))) else {
        return;
    };
    errand(world, guard, gp, hp, false, "rpg.look_twice");
    if let Some(mut t) = world.get_mut::<Transform>(guard)
        && let Some(q) = crate::alarm::facing_turn((hp - gp).as_vec3())
    {
        t.rotation = q;
    }
    world.write_message(AnimationTrigger {
        entity: guard,
        name: engine_anim::build::humanoid::DOUBLE_TAKE.into(),
    });
    say(world, guard, Some(h), twice_words(infamous));
    crate::watch::watchful(world, guard, "named");
    world.entity_mut(guard).insert(LookedTwice {
        day: d,
        t: 0.0,
        staring: true,
    });
    world.write_message(StoryEvent {
        kind: "looked_twice".into(),
        actor: Some(guard),
        target: Some(h),
        item: if infamous { "infamy" } else { "fame" }.into(),
        ..Default::default()
    });
}

/// `guard` decides the hero isn't worth it: backs off and leaves them be.
pub fn back_off(world: &mut World, guard: Entity, h: Entity) {
    let (Some(gp), Some(hp)) = (pos(world, Some(guard)), pos(world, Some(h))) else {
        return;
    };
    let away = (gp - hp).with_y(0.0).normalize_or(DVec3::X);
    errand(
        world,
        guard,
        gp + away * BACK_OFF_M,
        hp,
        true,
        "rpg.not_paid",
    );
    world.write_message(MindEffect {
        target: guard,
        kind: MindKind::Fear,
        secs: AFRAID_S,
        source: Some(h),
    });
    param(world, guard, engine_anim::build::humanoid::PLACATE, 1.0);
    world.entity_mut(guard).insert(Placating::default());
    say(world, guard, Some(h), "Not for what they pay me.");
    world.write_message(StoryEvent {
        kind: "not_paid".into(),
        actor: Some(guard),
        target: Some(h),
        ..Default::default()
    });
}

/// Guards who see a known hero look twice; with a feared one's weapons out some back off
/// (`Update`).
fn the_name(world: &mut World, mut next: Local<f32>) {
    let dt = world.resource::<Time>().delta_secs();
    // The second looks end.
    let staring: Vec<(Entity, LookedTwice)> = world
        .query::<(Entity, &LookedTwice)>()
        .iter(world)
        .filter(|(_, l)| l.staring)
        .map(|(e, l)| (e, *l))
        .collect();
    for (e, mut l) in staring {
        l.t += dt;
        if l.t >= STARE_S {
            l.staring = false;
            errand_off(world, e);
        }
        world.entity_mut(e).insert(l);
    }
    // The hands come down.
    let placating: Vec<(Entity, Placating)> = world
        .query::<(Entity, &Placating)>()
        .iter(world)
        .map(|(e, p)| (e, *p))
        .collect();
    for (e, mut p) in placating {
        p.t += dt;
        if p.t >= PLACATE_S {
            param(world, e, engine_anim::build::humanoid::PLACATE, 0.0);
            world.entity_mut(e).remove::<Placating>();
        } else {
            world.entity_mut(e).insert(p);
        }
    }
    *next -= dt;
    if *next > 0.0 {
        return;
    }
    *next = SCAN_S;
    let Some(h) = hero(world) else {
        return;
    };
    let Some(hp) = pos(world, Some(h)) else {
        return;
    };
    let (fame, infamy) = name_levels(world, h);
    let armed = world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out);
    let d = day(world);
    let near: Vec<(Entity, f64)> = {
        let mut q = world.query::<(Entity, &Transform)>();
        q.iter(world)
            .map(|(e, t)| (e, t.translation.distance(hp)))
            .filter(|&(e, dist)| e != h && dist <= SHY_M.max(TWICE_M))
            .collect()
    };
    let lit = crate::sneak::light_on(world, h);
    let tier = world
        .get_resource::<CombatDifficulty>()
        .map_or(DifficultyTier::Medium, |c| c.tier);
    for (g, dist) in near {
        if !is_guard(world, g) || out_of_it(world, g) || busy(world, g) {
            continue;
        }
        if !crate::bodies::sees(world, g, h, hp, lit, 1.0) {
            continue;
        }
        // One who backed off today keeps out of the hero's way.
        if world
            .get::<Decided>(g)
            .is_some_and(|x| x.day == d && x.backed_off)
        {
            continue;
        }
        let knows_killer = world
            .get::<engine::world::Regard>(g)
            .is_some_and(|r| r.of == h && r.fears);
        if armed && (infamy >= SHY_LEVEL || knows_killer) && dist <= SHY_M {
            let decided = world.get::<Decided>(g).is_some_and(|x| x.day == d);
            if !decided {
                let backs = roll(g, d) < shy_chance(tier);
                world.entity_mut(g).insert(Decided {
                    day: d,
                    backed_off: backs,
                });
                if backs {
                    back_off(world, g, h);
                    continue;
                }
            }
        }
        let looked = world.get::<LookedTwice>(g).is_some_and(|l| l.day == d);
        if !looked && fame.max(infamy) >= TWICE_LEVEL && dist <= TWICE_M {
            look_twice(world, g, h, infamy > fame);
        }
    }
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Heat>()
        .init_resource::<Districts>()
        .init_resource::<Patrols>()
        .save_resource::<Heat>()
        .add_systems(
            Update,
            (find_districts, hear, on_roofs, patrol, the_name).chain(),
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    fn app(hour: f64) -> App {
        let mut app = App::new();
        // No records: a plain watchman is hired.
        app.world.insert_resource(People::default());
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 30.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        app.world.insert_resource(GameClock::at(3, hour));
        crate::searches::register(&mut app);
        crate::watch::register(&mut app);
        register(&mut app);
        app
    }

    #[test]
    fn three_nights_of_work_make_a_district_hot_and_one_spree_counts_once() {
        let mut h = Heat::default();
        let p = DVec3::ZERO;
        assert!(h.add("westend", "stole", p, 100.0));
        // The same night, a second house: one visit.
        assert!(!h.add("westend", "stole", p, 100.5));
        assert!(h.add("westend", "crime", p, 124.0));
        assert!(!h.hot("westend", 124.0));
        assert!(
            h.add("village", "stole", p, 125.0),
            "another district counts apart"
        );
        assert!(h.add("westend", "found_body", p, 150.0));
        assert!(h.hot("westend", 150.0));
        assert!(!h.hot("village", 150.0));
        // A fortnight on, it has cooled.
        assert!(!h.hot("westend", 150.0 + HEAT_DAYS * 24.0 + 30.0));
    }

    #[test]
    fn three_walks_on_the_roofs_post_a_roof_watch_looking_at_them() {
        let mut h = Heat::default();
        assert!(h.add_roof("westend", DVec3::new(0.0, 4.0, 0.0), 10.0));
        assert!(
            !h.add_roof("westend", DVec3::new(1.0, 4.0, 0.0), 10.2),
            "half an hour apart"
        );
        assert!(h.add_roof("westend", DVec3::new(2.0, 4.0, 0.0), 11.0));
        assert!(h.roofs_watched("westend", 11.0).is_none());
        assert!(h.add_roof("westend", DVec3::new(4.0, 4.0, 3.0), 12.0));
        let m = h.roofs_watched("westend", 12.0).expect("watched");
        assert!((m.x - 2.0).abs() < 1e-9 && (m.z - 1.0).abs() < 1e-9);
        let (at, face) = roof_stand(&World::new(), m, DVec3::new(30.0, 0.0, 1.0));
        assert!((at - m).with_y(0.0).length() > ROOF_BACK_M - 0.01);
        assert!(
            face.dot((m - at).as_vec3().with_y(0.0).normalize()) > 0.99,
            "looking at them"
        );
    }

    #[test]
    fn a_hot_district_hires_a_night_beat_who_walks_to_each_place_and_stops() {
        let mut app = app(22.0);
        app.world.spawn((
            Name::new("westend watch post"),
            Transform::from_translation(DVec3::new(0.0, 0.0, 0.0)),
            GlobalTransform::default(),
        ));
        app.world.insert_resource(Districts {
            all: vec![("westend".into(), DVec3::ZERO, 40.0)],
            key: (u64::MAX, 0),
        });
        let t = now(&app.world);
        for (i, x) in [8.0, 16.0, 24.0].into_iter().enumerate() {
            assert!(note_in(
                &mut app.world,
                "westend",
                "stole",
                DVec3::new(x, 0.0, 5.0),
                t - 30.0 * i as f64,
            ));
        }
        assert!(app.world.resource::<Heat>().hot("westend", t));
        for _ in 0..30 {
            app.update();
        }
        let b = app.world.resource::<Patrols>().beats[0].clone();
        assert!(!b.roofs);
        assert_eq!(b.stops.len(), 4, "the post and three places");
        assert!(crate::watch::is_watchful(&app.world, b.man));
        // Walked to his next stop (no NPC AI here): he stops there and looks round.
        app.world
            .resource_mut::<GameClock>()
            .set_hour(22.0 + STOP_H + 0.05);
        for _ in 0..30 {
            app.update();
        }
        let b = app.world.resource::<Patrols>().beats[0].clone();
        let (stop, _) = b.stops[b.at];
        app.world.get_mut::<Transform>(b.man).unwrap().translation = stop;
        for _ in 0..10 {
            app.update();
        }
        let b2 = app.world.resource::<Patrols>().beats[0].clone();
        assert_eq!(b2.at, b.at);
        assert!(b2.stopped_until.is_some(), "stopped at the place");
        // Morning: he goes home (no hero to see him go).
        app.world.resource_mut::<GameClock>().set_hour(7.0);
        for _ in 0..30 {
            app.update();
        }
        assert!(app.world.resource::<Patrols>().beats.is_empty());
        assert!(app.world.get_entity(b.man).is_err());
    }

    #[test]
    fn harder_watches_are_paid_enough_and_the_rolls_are_their_own() {
        assert!(shy_chance(DifficultyTier::Easy) > shy_chance(DifficultyTier::Medium));
        assert!(shy_chance(DifficultyTier::Medium) > shy_chance(DifficultyTier::Hard));
        assert!(shy_chance(DifficultyTier::Extreme) > 0.0);
        let mut w = World::new();
        let a = w.spawn_empty().id();
        let b = w.spawn_empty().id();
        assert_eq!(roll(a, 3), roll(a, 3), "the same all day");
        assert!(roll(a, 3) != roll(b, 3) || roll(a, 4) != roll(b, 4));
        assert!((0.0..1.0).contains(&roll(a, 9)));
        assert_ne!(twice_words(true), twice_words(false));
    }
}
