//! NPC days: villagers keep a schedule on the game clock. They sleep in their own beds, eat,
//! go to work at their anvil, stall or field, sit in the inn in the evening, go to the altar,
//! and come in out of the rain, walking there over the layered grid (up and down stairs,
//! opening the doors on the way and shutting them behind them) and using the spot they came
//! for ([`UseSpot`]: they claim it with [`SpotTaken`] and play its action).
//!
//! * A [`Schedule`] is a stack of [`Block`]s (from, to, activity, which spots, which room,
//!   which weekdays): the first block that matches the hour and the day runs, as the Creation
//!   Kit's package stack runs the first package whose conditions pass, and Gothic's daily
//!   routines (`TA_Min(start, end, state, waypoint)`) are such lists.
//! * Where a resident is and what it does follows from its schedule, the clock
//!   ([`GameClock`]), the weather and a hash of its id and the day, never from a random
//!   generator or from where it happened to walk. So a resident far from every focus (or
//!   whose cell is not loaded) costs nothing: when it is needed again, after a wait or a sleep
//!   ([`TimeSkipped`]) or when it wakes from [`Resting`], it is placed at its block's spot,
//!   mid-task, as Gothic places its far ("shrunk") NPCs and Bethesda's NPCs re-evaluate their
//!   packages after a wait. A save needs only the clock and what deviates (a walk under way:
//!   [`ResidentState`]); a villager at work behind a door reloads at work.
//! * Spots: of the block's kinds, open at the hour, usable by the resident (its own id, a
//!   household or faction it belongs to, or anyone's); for sleep and work only its own or its
//!   groups'. Its own before its group's before anyone's, then a hash of its id, the spot and
//!   the day (so villagers sit in different chairs each evening, the same on every load).
//!   Residents choose in the order of their ids, so two never pick the same spot.
//! * Rain and snow: a block whose spot is not under a roof ([`Indoors::sheltered`]) gives way
//!   to sheltering, in its home room (a chair or the hearth there, else the room itself), else
//!   any roofed spot it may use.
//! * A resident that is also an active [`Npc`](crate::Npc) is left to the fighter brain; an
//!   inactive one (`Npc::active` false: a villager given a fighter's body and looks) lives its
//!   day here.

use std::hash::{Hash, Hasher};

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{
    GameClock, Ground, GroundWear, Indoors, Interact, Interactable, MoveIntent, Portal, PortalKind,
    SpotKind, SpotTaken, TimeSkipped, UseSpot, Water, WeatherState,
};

use crate::agent::{Npc, NpcMotor};
use crate::locomotion::{Footfall, MoverState};
use crate::nav::{NavAgent, NavGrid, NavLinkKind, NavLinks, PathStatus};
use crate::rest::Resting;
use crate::world_model::TacticalWorld;
use engine_world::locomotion::LocomotionState;

/// What a resident does during a [`Block`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Sleep,
    Eat,
    Work,
    /// The inn or the tavern: sit, drink, talk.
    Inn,
    Worship,
    /// Stand about near its spot (a wall to lean on, the well).
    #[default]
    Wander,
    /// Out of the rain: home, or any roof.
    Shelter,
    /// Keep watch at a post.
    Guard,
}

impl Activity {
    pub const ALL: [Activity; 8] = [
        Activity::Sleep,
        Activity::Eat,
        Activity::Work,
        Activity::Inn,
        Activity::Worship,
        Activity::Wander,
        Activity::Shelter,
        Activity::Guard,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Activity::Sleep => "sleep",
            Activity::Eat => "eat",
            Activity::Work => "work",
            Activity::Inn => "inn",
            Activity::Worship => "worship",
            Activity::Wander => "wander",
            Activity::Shelter => "shelter",
            Activity::Guard => "guard",
        }
    }

    /// The spot kinds it looks for when its block names none, best first.
    pub fn spots(self) -> Vec<SpotKind> {
        use SpotKind::*;
        match self {
            Activity::Sleep => vec![Bed],
            Activity::Eat => vec![Chair, Hearth],
            Activity::Work => vec![Anvil, Workbench, Stall, Counter, Field],
            Activity::Inn => vec![Chair, Counter, Lean],
            Activity::Worship => vec![Altar, Chair],
            Activity::Wander => vec![Lean],
            Activity::Shelter => vec![Chair, Hearth, Lean],
            Activity::Guard => vec![Post],
        }
    }

    /// Only its own spots, or its household's or faction's (a bed, a workplace), never just
    /// anyone's.
    pub fn own_only(self) -> bool {
        matches!(self, Activity::Sleep | Activity::Work)
    }
}

/// One entry of a [`Schedule`]: from when to when, what, where.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    /// Hours of the day `[from, to)`; wraps past midnight when `to < from` (sleep 22 to 6);
    /// equal is the whole day.
    pub from: f32,
    pub to: f32,
    pub activity: Activity,
    /// The spot kinds wanted, best first; empty takes the activity's own ([`Activity::spots`]).
    pub spots: Vec<SpotKind>,
    /// Only spots in this room, or in rooms whose names begin with it ("valley.inn" takes the
    /// taproom and the rooms upstairs); empty: anywhere.
    pub room: String,
    /// Only on these days of the week (0 = the weekday of the game's first day); empty: every
    /// day.
    pub days: Vec<u8>,
    /// In rain or snow, a spot that is not under a roof gives way to sheltering.
    pub shelter_in_rain: bool,
}

impl Default for Block {
    fn default() -> Self {
        Self {
            from: 0.0,
            to: 0.0,
            activity: Activity::Wander,
            spots: Vec::new(),
            room: String::new(),
            days: Vec::new(),
            shelter_in_rain: true,
        }
    }
}

impl Block {
    pub fn new(from: f32, to: f32, activity: Activity) -> Self {
        Self {
            from,
            to,
            activity,
            ..Default::default()
        }
    }

    /// Only spots in `room` (or the rooms whose names begin with it).
    pub fn in_room(mut self, room: impl Into<String>) -> Self {
        self.room = room.into();
        self
    }

    /// Only spots of these kinds.
    pub fn at(mut self, spots: impl IntoIterator<Item = SpotKind>) -> Self {
        self.spots = spots.into_iter().collect();
        self
    }

    /// Only on these weekdays.
    pub fn on(mut self, days: impl IntoIterator<Item = u8>) -> Self {
        self.days = days.into_iter().collect();
        self
    }

    /// The spot kinds it takes, best first.
    pub fn kinds(&self) -> Vec<SpotKind> {
        if self.spots.is_empty() {
            self.activity.spots()
        } else {
            self.spots.clone()
        }
    }

    /// Does it run at `hour` on `weekday`?
    pub fn runs(&self, hour: f64, weekday: u64) -> bool {
        (self.days.is_empty() || self.days.iter().any(|&d| d as u64 == weekday))
            && engine_world::clock::hour_in(hour, self.from as f64, self.to as f64)
    }

    fn room_matches(&self, room: &str) -> bool {
        self.room.is_empty() || room.starts_with(&self.room)
    }
}

/// A resident's day: a stack of [`Block`]s, the first that runs wins (put the market day
/// before the everyday work). An hour no block covers is spent wandering near home.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    pub blocks: Vec<Block>,
    /// Days in the game's week.
    pub week: u8,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            blocks: Vec::new(),
            week: 7,
        }
    }
}

impl Schedule {
    /// The block running at `hour` on `weekday`, by index.
    pub fn block_at(&self, hour: f64, weekday: u64) -> Option<usize> {
        self.blocks.iter().position(|b| b.runs(hour, weekday))
    }

    /// A working villager's day: sleep from 22 to 6, breakfast at home, work from 7 to 12 and
    /// from 13 to 18 (lunch at home between), the inn from 18 to 21, then home.
    pub fn villager(home: &str, inn: &str) -> Self {
        Self {
            blocks: vec![
                Block::new(22.0, 6.0, Activity::Sleep),
                Block::new(6.0, 7.0, Activity::Eat).in_room(home),
                Block::new(7.0, 12.0, Activity::Work),
                Block::new(12.0, 13.0, Activity::Eat).in_room(home),
                Block::new(13.0, 18.0, Activity::Work),
                Block::new(18.0, 21.0, Activity::Inn).in_room(inn),
                Block::new(21.0, 22.0, Activity::Wander).in_room(home),
            ],
            week: 7,
        }
    }
}

/// Someone who lives in the world by a [`Schedule`]: a villager, a smith, an innkeeper. Its body
/// is moved by the fallback mover (or a movement module) from the `MoveIntent` it is given.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[require(
    ResidentState,
    MoveIntent,
    NpcMotor,
    LocomotionState,
    MoverState,
    NavAgent,
    AnimationParams,
    Footfall
)]
#[serde(default)]
pub struct Resident {
    /// Its record id ("npc.ilse"): the owner [`UseSpot`]s name, and the seed of its choices.
    pub id: String,
    /// Households and factions it belongs to ("household.smith", "faction.millers").
    pub groups: Vec<String>,
    /// Its home room, by [`engine_world::Room::name`] (where it shelters).
    pub home: String,
    pub schedule: Schedule,
}

impl Resident {
    pub fn new(id: impl Into<String>, schedule: Schedule) -> Self {
        Self {
            id: id.into(),
            schedule,
            ..Default::default()
        }
    }

    pub fn of(mut self, group: impl Into<String>) -> Self {
        self.groups.push(group.into());
        self
    }

    pub fn home(mut self, room: impl Into<String>) -> Self {
        self.home = room.into();
        self
    }
}

/// Where a resident is in its day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Not placed yet (just spawned or loaded).
    #[default]
    New,
    /// Walking to its spot.
    Going,
    /// At its spot, doing what it came for.
    Using,
    /// No spot to go to: standing about where it is.
    Idle,
}

/// What a resident is doing. Saved with the game (`ResidentState` is registered), so a walk
/// under way goes on after a load; its spot is found again by where it is.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResidentState {
    /// The running block, by index into the schedule.
    pub block: Option<usize>,
    pub activity: Activity,
    /// Sheltering from the rain instead of the block's own spot.
    pub sheltering: bool,
    /// Where its spot is (the spot is found again by it after a load).
    pub target: Option<DVec3>,
    /// Which way to face there.
    pub facing: Option<Vec3>,
    pub phase: Phase,
    /// The action it plays at the spot ("sleep", "sit", "hammer").
    pub action: String,
    /// The spot it holds.
    #[serde(skip)]
    pub spot: Option<Entity>,
    /// A door it opened on the way and shuts once through it.
    #[serde(skip)]
    door: Option<Entity>,
    /// A ladder or doorway it is crossing: from, to, progress 0..1, seconds it takes, and
    /// whether it climbs (a ladder) or walks (a door).
    #[serde(skip)]
    crossing: Option<(DVec3, DVec3, f32, f32, bool)>,
    /// World time of its next path plan.
    #[serde(skip)]
    next_plan: f64,
    /// The road points it follows on a long trip, and the target they lead to.
    #[serde(skip)]
    road: Vec<DVec2>,
    #[serde(skip)]
    road_for: Option<DVec3>,
    /// Getting up from the spot it left: kept there (where, facing) until this world time.
    #[serde(skip)]
    rise: Option<(DVec3, Option<f32>, f64)>,
    /// Where the mover puts it this step instead of walking it (placed, at its spot, on a
    /// ladder): written here, applied by the NPC mover, the one system that moves residents.
    #[serde(skip)]
    pub(crate) hold: Option<Hold>,
}

/// A resident held in place for a step ([`ResidentState::hold`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hold {
    pub at: DVec3,
    /// Yaw to face (radians about +Y, 0 faces -Z).
    pub yaw: Option<f32>,
    /// How far to go there this step: 1 = at once.
    pub blend: f32,
    /// Walking there (the mover shows the step as a walk); otherwise placed, sat or climbing.
    pub walk: bool,
}

impl Hold {
    /// Where `t` goes this step.
    pub(crate) fn apply(&self, t: &mut Transform) {
        if self.blend >= 1.0 {
            t.translation = self.at;
        } else {
            t.translation = t.translation.lerp(self.at, self.blend as f64);
        }
        if let Some(yaw) = self.yaw {
            let q = Quat::from_rotation_y(yaw);
            t.rotation = if self.blend >= 1.0 {
                q
            } else {
                t.rotation.slerp(q, self.blend)
            };
        }
    }
}

/// The action a resident plays at a spot: the spot's own, else its kind's (a bed is slept in,
/// a chair sat on); the animation module plays the param of that name. Empty: it stands.
pub fn spot_action(s: &UseSpot) -> &str {
    if !s.action.is_empty() {
        return &s.action;
    }
    match s.kind {
        SpotKind::Bed => "sleep",
        SpotKind::Chair => "sit",
        SpotKind::Anvil => "hammer",
        SpotKind::Field => "hoe",
        SpotKind::Lean => "lean",
        _ => "",
    }
}

/// How long getting up from a spot's action takes before walking off, seconds (the
/// animation module's get-up clips: out of a chair, out of bed).
fn get_up_secs(action: &str) -> Option<f64> {
    match action {
        "sit" => Some(1.0),
        "sleep" => Some(1.5),
        _ => None,
    }
}

fn yaw_of(f: Option<Vec3>) -> Option<f32> {
    f.map(|f| (-f.x).atan2(-f.z))
}

/// What the schedule asks for right now: the activity, the spot (entity, position, facing,
/// action) or a place without a spot.
#[derive(Debug, Clone, PartialEq)]
struct Want {
    block: Option<usize>,
    activity: Activity,
    sheltering: bool,
    spot: Option<Entity>,
    at: Option<DVec3>,
    facing: Option<Vec3>,
    action: String,
}

/// A spot as the planner sees it this step.
struct SpotInfo {
    entity: Entity,
    spot: UseSpot,
    at: DVec3,
    facing: Vec3,
    taken_by: Option<Entity>,
    sheltered: bool,
    room: String,
}

fn mix(parts: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

/// Centimeters, for hashing a position.
fn cm(p: DVec3) -> [i64; 3] {
    [p.x, p.y, p.z].map(|c| (c * 100.0).round() as i64)
}

/// Is it raining or snowing hard enough to come in?
fn wet(weather: Option<&WeatherState>) -> bool {
    weather.is_some_and(|w| w.is_raining() || w.precipitation_mm_h > 1.0)
}

/// The best free spot of `kinds` for `who` (see the module docs), or `None`.
#[allow(clippy::too_many_arguments)]
fn choose_spot<'a>(
    who: &Resident,
    me: Entity,
    kinds: &[SpotKind],
    room: &dyn Fn(&str) -> bool,
    own_only: bool,
    need_roof: bool,
    hour: f64,
    day: u64,
    spots: &'a [SpotInfo],
    claimed: &[Entity],
) -> Option<&'a SpotInfo> {
    let mut best: Option<(u64, &SpotInfo)> = None;
    for s in spots {
        let Some(rank) = kinds.iter().position(|k| *k == s.spot.kind) else {
            continue;
        };
        if s.taken_by.is_some_and(|by| by != me) || claimed.contains(&s.entity) {
            continue;
        }
        if !s.spot.open_at(hour) || !room(&s.room) || (need_roof && !s.sheltered) {
            continue;
        }
        let tier = if s.spot.owner == who.id {
            0
        } else if !s.spot.owner.is_empty() && who.groups.contains(&s.spot.owner) {
            1
        } else if s.spot.owner.is_empty() && !own_only {
            2
        } else {
            continue;
        };
        // Its own before its group's before anyone's, a better kind before a worse one, then
        // a hash of who, which spot and the day.
        let score = (tier as u64) << 60
            | (rank.min(15) as u64) << 56
            | (mix((&who.id, cm(s.at), day)) >> 8);
        if best.is_none_or(|b| score < b.0) {
            best = Some((score, s));
        }
    }
    best.map(|b| b.1)
}

/// The middle of a room's first box, world space.
fn room_center(indoors: &Indoors, name: &str) -> Option<DVec3> {
    let r = indoors.room(name)?;
    let b = r.boxes.first()?;
    let c = r.to_local.inverse().transform_point3(b.center.as_dvec3());
    Some(
        c - r
            .to_local
            .inverse()
            .transform_vector3(DVec3::Y * b.half_extents.y as f64),
    )
}

/// What `who` wants at `hour`, given the spots and the weather.
#[allow(clippy::too_many_arguments)]
fn want(
    who: &Resident,
    me: Entity,
    clock: &GameClock,
    raining: bool,
    indoors: Option<&Indoors>,
    spots: &[SpotInfo],
    claimed: &[Entity],
) -> Want {
    let hour = clock.hour();
    let day = clock.day();
    let weekday = clock.weekday(who.schedule.week.max(1) as u64);
    let block = who.schedule.block_at(hour, weekday);
    let b = block.map(|i| &who.schedule.blocks[i]);
    let activity = b.map_or(Activity::Wander, |b| b.activity);
    let to_want = |s: &SpotInfo, activity: Activity, sheltering: bool| Want {
        block,
        activity,
        sheltering,
        spot: Some(s.entity),
        at: Some(s.at),
        facing: Some(s.facing),
        action: spot_action(&s.spot).to_string(),
    };
    let found = b.and_then(|b| {
        choose_spot(
            who,
            me,
            &b.kinds(),
            &|room| b.room_matches(room),
            activity.own_only(),
            false,
            hour,
            day,
            spots,
            claimed,
        )
    });
    let shelter = raining
        && b.is_none_or(|b| b.shelter_in_rain)
        && found.is_none_or(|s| !s.sheltered)
        && indoors.is_some();
    if !shelter {
        if let Some(s) = found {
            return to_want(s, activity, false);
        }
        // No spot: stand about in its block's room, or at home.
        let room = b.map(|b| b.room.as_str()).filter(|r| !r.is_empty());
        let at = indoors.and_then(|i| room_center(i, room.unwrap_or(&who.home)));
        return Want {
            block,
            activity,
            sheltering: false,
            spot: None,
            at,
            facing: None,
            action: String::new(),
        };
    }
    // In out of the rain: a seat at home, then home itself, then any roofed seat it may use.
    let kinds = Activity::Shelter.spots();
    let home = &who.home;
    let in_home = |room: &str| !home.is_empty() && room.starts_with(home.as_str());
    let any = |_: &str| true;
    if let Some(s) = choose_spot(
        who, me, &kinds, &in_home, false, true, hour, day, spots, claimed,
    ) {
        return to_want(s, Activity::Shelter, true);
    }
    if let Some(at) = indoors.and_then(|i| room_center(i, home)) {
        return Want {
            block,
            activity: Activity::Shelter,
            sheltering: true,
            spot: None,
            at: Some(at),
            facing: None,
            action: String::new(),
        };
    }
    if let Some(s) = choose_spot(
        who, me, &kinds, &any, false, true, hour, day, spots, claimed,
    ) {
        return to_want(s, Activity::Shelter, true);
    }
    // Nowhere dry: stay at the block's own spot.
    match found {
        Some(s) => to_want(s, activity, false),
        None => Want {
            block,
            activity,
            sheltering: false,
            spot: None,
            at: None,
            facing: None,
            action: String::new(),
        },
    }
}

/// World resources the planner reads.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct DaysWorld<'w> {
    time: Res<'w, Time>,
    clock: Option<Res<'w, GameClock>>,
    weather: Option<Res<'w, WeatherState>>,
    indoors: Option<Res<'w, Indoors>>,
    nav: ResMut<'w, NavGrid>,
    world: Res<'w, TacticalWorld>,
    ground: Res<'w, Ground>,
    water: Res<'w, Water>,
    wear: Option<Res<'w, GroundWear>>,
    links: Option<Res<'w, NavLinks>>,
    roads: Option<Res<'w, crate::roads::NavRoads>>,
}

type ResidentItem<'a> = (
    Entity,
    &'a Resident,
    &'a mut ResidentState,
    &'a Transform,
    &'a mut MoveIntent,
    &'a mut NavAgent,
    Option<&'a NpcMotor>,
    Option<&'a mut AnimationParams>,
    Has<Resting>,
    Option<&'a Npc>,
);

type SpotItem<'a> = (
    Entity,
    &'a UseSpot,
    &'a Transform,
    &'a GlobalTransform,
    Has<ChildOf>,
    Option<&'a SpotTaken>,
);

/// Seconds between path plans of a walking resident.
const REPLAN_S: f64 = 1.0;
/// Close enough to a spot to take it, meters.
const ARRIVE_M: f64 = 0.45;
/// How near a shut door a resident stops to open it, meters.
const DOOR_REACH_M: f64 = 1.1;
/// Ladder pace, meters a second (the animation module's climb reads best at 0.3 to 0.45).
const CLIMB_MPS: f32 = 0.38;
/// Trips longer than this (meters across) go by road when roads join the ends: the grid
/// searches about a hundred meters round a walker.
const ROAD_TRIP_M: f64 = 80.0;
/// A road point this near (meters) is passed.
const ROAD_PASS_M: f64 = 6.0;

/// Keep every resident's day (`FixedUpdate`, `NpcSet::Prepare`, after the far ones rest).
#[allow(clippy::too_many_arguments)]
pub(crate) fn live_days(
    mut commands: Commands,
    mut w: DaysWorld,
    mut skipped: MessageReader<TimeSkipped>,
    mut residents: Query<ResidentItem>,
    spots: Query<SpotItem, Without<Resident>>,
    mut portals: Query<(&mut Portal, Has<Interactable>)>,
    mut interact: MessageWriter<Interact>,
) {
    let skip = skipped.read().count() > 0;
    let Some(clock) = w.clock.as_deref().copied() else {
        return;
    };
    if residents.is_empty() {
        return;
    }
    let now = w.time.elapsed_secs_f64();
    let raining = wet(w.weather.as_deref());
    let indoors = w.indoors.as_deref();
    let infos: Vec<SpotInfo> = spots
        .iter()
        .map(|(e, s, t, g, child, taken)| {
            // A root spot by its own transform (current at once, before transforms
            // propagate: a spot spawned this step counts); a spot on a house by the house's.
            let (at, fwd) = if child {
                (g.translation(), g.forward())
            } else {
                (t.translation, t.rotation * Vec3::NEG_Z)
            };
            SpotInfo {
                entity: e,
                spot: s.clone(),
                at,
                facing: Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero(),
                taken_by: taken.map(|t| t.by),
                sheltered: indoors.is_some_and(|i| i.sheltered(at)),
                room: if s.room.is_empty() {
                    indoors
                        .and_then(|i| i.room_at(at))
                        .map(|r| r.name.clone())
                        .unwrap_or_default()
                } else {
                    s.room.clone()
                },
            }
        })
        .collect();
    // In the order of their ids, so the same residents get the same spots every time.
    let mut order: Vec<(String, Entity)> = residents
        .iter()
        .filter(|item| item.9.is_none_or(|n| !n.active))
        .map(|(e, r, ..)| (r.id.clone(), e))
        .collect();
    order.sort();
    let mut claimed: Vec<Entity> = Vec::new();
    // Spots held by residents keep them for this step's choices.
    for (_, e) in &order {
        if let Ok((_, _, st, ..)) = residents.get(*e)
            && let Some(s) = st.spot
        {
            claimed.push(s);
        }
    }
    for (_, e) in order {
        let Ok((me, who, mut st, t, mut intent, mut nav, motor, mut anim, resting, _)) =
            residents.get_mut(e)
        else {
            continue;
        };
        // Where the mover holds it this step, if anywhere (it walks otherwise).
        let mut hold: Option<Hold> = None;
        // Its own spot is free for it to keep.
        claimed.retain(|&s| Some(s) != st.spot);
        // A spot found again after a load (by where it is).
        if st.spot.is_none()
            && let Some(at) = st.target
            && let Some(s) = infos.iter().find(|s| s.at.distance(at) < 0.05)
            && s.taken_by.is_none_or(|by| by == me)
        {
            st.spot = Some(s.entity);
        }
        let wanted = want(who, me, &clock, raining, indoors, &infos, &claimed);
        let changed = st.phase == Phase::New
            || wanted.block != st.block
            || wanted.sheltering != st.sheltering
            || wanted.at.is_some() != st.target.is_some()
            || (wanted.spot != st.spot && st.phase != Phase::Using)
            || st
                .spot
                .is_some_and(|s| !infos.iter().any(|i| i.entity == s));
        if changed {
            // Leave the old spot.
            if let Some(old) = st.spot.take()
                && Some(old) != wanted.spot
                && let Ok(mut ec) = commands.get_entity(old)
            {
                ec.remove::<SpotTaken>();
            }
            if let Some(a) = anim.as_deref_mut()
                && !st.action.is_empty()
            {
                a.set(&st.action, 0.0);
            }
            // A resident that was placed (loaded) mid-walk to this very block goes on walking.
            let resume = st.phase == Phase::New
                && st.block == wanted.block
                && st
                    .target
                    .zip(wanted.at)
                    .is_some_and(|(a, b)| a.distance(b) < 0.05);
            let place = skip || resting || (st.phase == Phase::New && !resume);
            // Out of a chair or a bed, it gets up where it was before it walks off.
            st.rise = None;
            if !place
                && st.phase == Phase::Using
                && let (Some(secs), Some(at)) = (get_up_secs(&st.action), st.target)
            {
                st.rise = Some((at, yaw_of(st.facing), now + secs));
            }
            st.block = wanted.block;
            st.activity = wanted.activity;
            st.sheltering = wanted.sheltering;
            st.spot = wanted.spot;
            st.target = wanted.at;
            st.facing = wanted.facing;
            st.action = wanted.action.clone();
            st.crossing = None;
            nav.clear();
            if let Some(s) = st.spot {
                if let Ok(mut ec) = commands.get_entity(s) {
                    ec.insert(SpotTaken { by: me });
                }
                claimed.push(s);
            }
            st.phase = if st.target.is_some() {
                Phase::Going
            } else {
                Phase::Idle
            };
            if place && let Some(at) = st.target {
                // Where the clock puts it, at once: nobody is looking (far, or the time was
                // skipped, or it was just spawned).
                let mut ctx = w.nav.ctx(&w.world, &w.ground, &w.water);
                let at = if st.spot.is_some() {
                    at
                } else {
                    ctx.nearest_walkable(at, 3.0).unwrap_or(at)
                };
                hold = Some(Hold {
                    at,
                    yaw: yaw_of(st.facing),
                    blend: 1.0,
                    walk: false,
                });
                st.phase = if st.spot.is_some() {
                    Phase::Using
                } else {
                    Phase::Idle
                };
            }
        } else if let Some(s) = st.spot {
            claimed.push(s);
            // Claimed again after a load (claims are not saved).
            if infos.iter().any(|i| i.entity == s && i.taken_by.is_none())
                && let Ok(mut ec) = commands.get_entity(s)
            {
                ec.insert(SpotTaken { by: me });
            }
        }
        'body: {
            if resting {
                *intent = MoveIntent::default();
                break 'body;
            }
            if let Some((at, yaw, until)) = st.rise {
                if now < until {
                    hold = Some(Hold {
                        at,
                        yaw,
                        blend: 1.0,
                        walk: false,
                    });
                    *intent = MoveIntent::default();
                    break 'body;
                }
                st.rise = None;
            }
            match st.phase {
                Phase::New | Phase::Idle => {
                    *intent = MoveIntent::default();
                }
                Phase::Using => {
                    *intent = MoveIntent {
                        look: st.facing,
                        ..Default::default()
                    };
                    // Settle onto the spot (unless it was just put there).
                    if hold.is_none()
                        && let Some(at) = st.target
                        && st.spot.is_some()
                    {
                        hold = Some(Hold {
                            at,
                            yaw: yaw_of(st.facing),
                            blend: 0.2,
                            walk: false,
                        });
                    }
                    if let Some(a) = anim.as_deref_mut()
                        && !st.action.is_empty()
                    {
                        a.set(&st.action, 1.0);
                    }
                }
                Phase::Going => {
                    let Some(goal) = st.target else {
                        st.phase = Phase::Idle;
                        break 'body;
                    };
                    let dt = w.time.delta_secs();
                    let walk = motor.map_or(1.6, |m| m.walk_speed);
                    let run = motor.map_or(4.5, |m| m.run_speed).max(0.1);
                    // Crossing a ladder (up or down it at a ladder's pace) or a doorway (single
                    // file, at a walk), held on the line between its ends.
                    if let Some((a, b, k, secs, climb)) = st.crossing {
                        let k = (k + dt / secs.max(0.1)).min(1.0);
                        // Through a door it faces its way; on a ladder it faces the rungs (from
                        // the foot toward the top, whichever way it climbs).
                        let mut dir = (b - a).as_vec3().with_y(0.0).normalize_or_zero();
                        if climb && b.y < a.y {
                            dir = -dir;
                        }
                        hold = Some(Hold {
                            at: a.lerp(b, k as f64),
                            yaw: (dir != Vec3::ZERO).then(|| (-dir.x).atan2(-dir.z)),
                            blend: 1.0,
                            walk: !climb,
                        });
                        *intent = MoveIntent::default();
                        if climb && let Some(an) = anim.as_deref_mut() {
                            an.set("climb", if k < 1.0 { 1.0 } else { 0.0 });
                        }
                        if k >= 1.0 {
                            st.crossing = None;
                            if nav.path.len() > 1 {
                                nav.path.remove(0);
                            }
                        } else {
                            st.crossing = Some((a, b, k, secs, climb));
                        }
                        break 'body;
                    }
                    let pos = t.translation;
                    let flat = DVec2::new(goal.x - pos.x, goal.z - pos.z).length();
                    if flat < ARRIVE_M && (goal.y - pos.y).abs() < 1.0 {
                        st.phase = if st.spot.is_some() {
                            Phase::Using
                        } else {
                            Phase::Idle
                        };
                        nav.clear();
                        *intent = MoveIntent::default();
                        break 'body;
                    }
                    // A long trip: by road, the grid walking from road point to road point.
                    if st.road_for != Some(goal) {
                        st.road_for = Some(goal);
                        st.road = match w.roads.as_deref() {
                            Some(r)
                                if DVec2::new(goal.x - pos.x, goal.z - pos.z).length()
                                    > ROAD_TRIP_M =>
                            {
                                r.route(DVec2::new(pos.x, pos.z), DVec2::new(goal.x, goal.z))
                            }
                            _ => Vec::new(),
                        };
                    }
                    while let Some(&p) = st.road.first() {
                        let here = DVec2::new(pos.x, pos.z);
                        // Passed: near it, or nearer the one after it than it is.
                        let passed = here.distance(p) < ROAD_PASS_M
                            || st
                                .road
                                .get(1)
                                .is_some_and(|&q| here.distance(q) < p.distance(q));
                        if !passed {
                            break;
                        }
                        st.road.remove(0);
                    }
                    let goal = match st.road.first() {
                        Some(p) => {
                            let at = DVec3::new(p.x, pos.y, p.y);
                            DVec3::new(p.x, w.ground.height(at).unwrap_or(pos.y), p.y)
                        }
                        None => goal,
                    };
                    if nav.goal.is_none_or(|g| g.distance(goal) > 0.5)
                        || (nav.path.is_empty() && now >= st.next_plan)
                        || (nav.status == Some(PathStatus::Partial) && now >= st.next_plan)
                    {
                        let mut ctx = w
                            .nav
                            .ctx(&w.world, &w.ground, &w.water)
                            .worn(w.wear.as_deref())
                            .linked(w.links.as_deref());
                        let mut path = std::mem::take(&mut nav.path);
                        let status = ctx.find_path(pos, goal, &mut |_| 0.0, &mut path);
                        nav.path = path;
                        nav.status = Some(status);
                        nav.goal = Some(goal);
                        nav.planned_at = now;
                        st.next_plan = now + REPLAN_S;
                    }
                    let Some(next) = nav.next_waypoint(pos, 0.35) else {
                        *intent = MoveIntent::default();
                        break 'body;
                    };
                    // A ladder or a doorway from here to the next waypoint: crossed on its line.
                    let link = w.links.as_deref().and_then(|l| {
                        let (link, back) = l.at(pos, next)?;
                        let (a, b) = if back {
                            (link.b, link.a)
                        } else {
                            (link.a, link.b)
                        };
                        match link.kind {
                            NavLinkKind::Ladder => Some((a, b, true)),
                            NavLinkKind::Door => Some((a, b, false)),
                            NavLinkKind::Jump => None,
                        }
                    });
                    // A shut door between here and the next waypoint: stop at it and open it.
                    if let Some(ind) = indoors
                        && let Some((door, d)) = door_ahead(ind, pos, next)
                        // At a doorway's link it is as near as it gets before going through.
                        && (d <= DOOR_REACH_M || link.is_some_and(|l| !l.2))
                        && let Ok((mut p, game_door)) = portals.get_mut(door)
                        && p.open < 0.6
                    {
                        if !game_door {
                            p.open = 1.0;
                        } else if st.door != Some(door) {
                            interact.write(Interact {
                                actor: me,
                                target: door,
                                from: pos,
                            });
                        }
                        st.door = Some(door);
                        *intent = MoveIntent {
                            look: Some((next - pos).as_vec3().with_y(0.0).normalize_or_zero()),
                            ..Default::default()
                        };
                        break 'body;
                    }
                    if let Some((a, b, climb)) = link
                        && DVec2::new(a.x - pos.x, a.z - pos.z).length() < 0.5
                    {
                        let pace = if climb { CLIMB_MPS } else { walk };
                        let secs = (pos.distance(b) as f32 / pace.max(0.1)).max(0.5);
                        st.crossing = Some((pos, b, 0.0, secs, climb));
                        *intent = MoveIntent::default();
                        break 'body;
                    }
                    // Through a door it opened: shut it behind it.
                    if let Some(door) = st.door
                        && let Some(ind) = indoors
                        && let Some(pe) = ind.portals.iter().find(|p| p.entity == door)
                        && pe.center.distance(pos) > 1.6
                    {
                        if let Ok((mut p, game_door)) = portals.get_mut(door) {
                            if game_door {
                                interact.write(Interact {
                                    actor: me,
                                    target: door,
                                    from: pos,
                                });
                            } else {
                                p.open = 0.0;
                            }
                        }
                        st.door = None;
                    }
                    let dir = (next - pos).as_vec3().with_y(0.0);
                    let len = dir.length();
                    // Slow down onto the spot.
                    let pace = if nav.path.len() <= 1 {
                        (len / 1.5).clamp(0.35, 1.0)
                    } else {
                        1.0
                    };
                    *intent = MoveIntent {
                        direction: dir.normalize_or_zero() * (walk / run * pace),
                        look: (len > 0.05).then(|| dir / len),
                        ..Default::default()
                    };
                }
            }
        }
        st.hold = hold;
    }
}

/// The nearest door ([`PortalKind::Door`]) the straight walk from `a` to `b` goes through,
/// and how far it is from `a` (meters, across).
fn door_ahead(indoors: &Indoors, a: DVec3, b: DVec3) -> Option<(Entity, f64)> {
    let mut best: Option<(Entity, f64)> = None;
    for p in &indoors.portals {
        if p.portal.kind != PortalKind::Door {
            continue;
        }
        let n = p.normal.as_dvec3();
        let (da, db) = ((a - p.center).dot(n), (b - p.center).dot(n));
        // Coming up to it: the far side of it, or the walk ends right at it.
        let crosses = (da > 0.0) != (db > 0.0);
        let near = da.abs().min(db.abs()) < 0.3;
        if !crosses && !near {
            continue;
        }
        let t = if crosses { da / (da - db) } else { 0.0 };
        let hit = a + (b - a) * t;
        let off = hit - p.center;
        let (hx, hy) = (p.axis_x.as_dvec3(), p.axis_y.as_dvec3());
        let (ux, uy) = (
            off.dot(hx) / hx.length_squared(),
            off.dot(hy) / hy.length_squared(),
        );
        if ux.abs() > 1.3 || uy.abs() > 1.6 {
            continue;
        }
        let d = DVec2::new(p.center.x - a.x, p.center.z - a.z).length();
        if best.is_none_or(|b| d < b.1) {
            best = Some((p.entity, d));
        }
    }
    best
}

/// A resident's state for `npc.days` and the page's overlay.
pub fn describe(who: &Resident, st: &ResidentState) -> serde_json::Value {
    serde_json::json!({
        "id": who.id,
        "activity": st.activity.name(),
        "sheltering": st.sheltering,
        "phase": st.phase,
        "action": st.action,
        "target": st.target.map(|p| [p.x, p.y, p.z]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_block_that_runs_wins() {
        let mut s = Schedule::villager("home", "inn");
        // A market on weekday 3 from 8 to 14, before the everyday work.
        s.blocks.insert(
            0,
            Block::new(8.0, 14.0, Activity::Work)
                .at([SpotKind::Stall])
                .on([3]),
        );
        assert_eq!(s.block_at(23.0, 0), Some(1));
        assert_eq!(s.block_at(3.0, 0), Some(1), "sleep wraps past midnight");
        assert_eq!(
            s.blocks[s.block_at(9.0, 0).unwrap()].kinds()[0],
            SpotKind::Anvil
        );
        assert_eq!(s.block_at(9.0, 3), Some(0), "market day");
        assert_eq!(
            s.blocks[s.block_at(19.0, 3).unwrap()].activity,
            Activity::Inn
        );
    }

    #[test]
    fn schedules_read_as_records() {
        let json = serde_json::json!({
            "blocks": [
                {"from": 22, "to": 6, "activity": "sleep"},
                {"from": 6, "to": 22, "activity": "work", "spots": ["field"], "room": ""}
            ]
        });
        let s: Schedule = serde_json::from_value(json).unwrap();
        assert_eq!(s.week, 7);
        assert_eq!(s.blocks[1].kinds(), vec![SpotKind::Field]);
        assert!(s.blocks[0].shelter_in_rain);
    }
}
