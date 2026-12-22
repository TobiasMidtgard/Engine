//! What the story asks of a villager, and fire: two things that come before a resident's day.
//!
//! * An [`Errand`] (put on a [`Resident`](crate::days::Resident) by a game or a quest) outranks
//!   its schedule: walk somewhere, go up to someone and ask, search rooms for someone, follow
//!   someone down the road. It walks on the same legs as the day (stairs, doors single file,
//!   ladders, roads) and says what happened as a [`StoryEvent`] (`arrive`, `ask`, `found`,
//!   `searched`, `lost`), with the errand's name as the event's `item`, so a quest file waits
//!   for "the wardens asked" without any code knowing who the wardens are. The Seal Wardens of
//!   the opening are residents with errands.
//! * Fire outranks both. Heat ([`HeatField`]) in or near where a resident is raises its alarm,
//!   and the alarm passes to anyone near who sees them run. Inside, it gets out by the nearest
//!   door, running; outside, by a hash of its id, about a third fetch water (from a `well` spot:
//!   draw, carry, throw at the fire's edge, again) and the rest gather round the fire at a
//!   safe distance and watch it, the children and the old further back (a resident in a
//!   `child` or `elder` group). Bystanders of a burning timber building in the fire services'
//!   reports keep about 15 to 30 meters; a bucket thrower comes to 6 or 7.
//! * A fire is heard too ([`hear_the_fire`]): a beam giving way, a room flashing over, a cloud
//!   of flour going up (the fire module's `beam_falls`, `room_flashover` and `flour_flash`
//!   [`StoryEvent`]s) is a crash or a bang that everyone near takes the alarm from at once,
//!   without waiting to feel the heat, and a [`NoiseEvent`] that animals bolt from and
//!   fighters turn to.
//!
//! Searching follows the stealth games' searchers (Thief's guards, Hitman's, Alien:
//! Isolation's): a fixed list of places (the room's middle, then every hiding place in it,
//! nearest first), a look round at each, then on; they see what is in sight and in front of
//! them, and a hider tucked into a hiding place only from right beside it. Following keeps a
//! set gap behind, stopping when the quarry stops (a tail, not a chase).

use std::hash::{Hash, Hasher};

use engine_core::prelude::*;
use engine_world::{
    DamageEvent, DamageKind, Douse, HeatField, Indoors, NoiseEvent, PersistentId, PersistentIds,
    Room, SpotKind, StoryEvent,
};

use crate::world_model::Sight;

/// Someone an errand is about: by its [`PersistentId`] (kept in saves) or, for a body that has
/// none, by entity (not saved).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Whom {
    pub id: Option<u64>,
    #[serde(skip)]
    pub entity: Option<Entity>,
}

impl Whom {
    pub fn entity(e: Entity) -> Self {
        Self {
            id: None,
            entity: Some(e),
        }
    }

    pub fn id(id: PersistentId) -> Self {
        Self {
            id: Some(id.0),
            entity: None,
        }
    }

    /// The entity now: the one it was given, else the one with its id.
    pub fn resolve(&self, ids: Option<&PersistentIds>) -> Option<Entity> {
        self.entity
            .or_else(|| ids.and_then(|ids| ids.get(PersistentId(self.id?))))
    }
}

/// What an [`Errand`] asks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "task")]
pub enum Task {
    /// Walk (or run) to `at`, face `facing`, and play `action` there (empty: stand).
    GoTo {
        at: DVec3,
        #[serde(default)]
        facing: Option<Vec3>,
        #[serde(default)]
        action: String,
    },
    /// Walk up to `whom`, stop at talking distance facing them, and say so (`ask`); go after
    /// them if they walk off.
    Ask { whom: Whom },
    /// Search these rooms (by name, or the rooms whose names begin with it), in order, for
    /// `whom`: `found` when it sees them, `searched` when it has looked everywhere.
    Search { rooms: Vec<String>, whom: Whom },
    /// Keep `gap` meters behind `whom` (on the road when it is far), stopping when they stop.
    Follow { whom: Whom, gap: f32 },
}

/// An errand for a resident: it outranks the schedule until the game takes it off. Saved with
/// the game (its progress is in the resident's state).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Errand {
    pub task: Task,
    /// Run, not walk.
    #[serde(default)]
    pub run: bool,
    /// The quest's name for it: the `item` of the events it writes ("wardens.ask").
    #[serde(default)]
    pub name: String,
}

impl Errand {
    pub fn new(task: Task) -> Self {
        Self {
            task,
            run: false,
            name: String::new(),
        }
    }

    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn running(mut self) -> Self {
        self.run = true;
        self
    }

    pub fn whom(&self) -> Option<&Whom> {
        match &self.task {
            Task::Ask { whom } | Task::Search { whom, .. } | Task::Follow { whom, .. } => {
                Some(whom)
            }
            Task::GoTo { .. } => None,
        }
    }
}

/// How far an errand has got (in [`ResidentState`](crate::days::ResidentState), saved).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ErrandProgress {
    /// The errand this is the progress of (a different one starts over).
    pub of: Option<Task>,
    /// Search: the places to look, and the one it is at.
    pub stops: Vec<DVec3>,
    pub stop: usize,
    /// It said what it came to say (`arrive`, `ask`, `found`, `searched`).
    pub done: bool,
    /// Searching: how long it has looked round where it stands, seconds.
    pub looked: f32,
    /// Asking, following: where its quarry was when it last set its goal, and the goal.
    pub mark: Option<DVec3>,
    pub goal: Option<DVec3>,
}

impl Task {
    /// Into a new frame (`WorldShift`).
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        if let Task::GoTo { at, facing, .. } = self {
            *at = s.point(*at);
            *facing = facing.map(|f| crate::shift::level(s, f));
        }
    }
}

impl ErrandProgress {
    /// Into a new frame (`WorldShift`).
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        if let Some(t) = &mut self.of {
            t.shift(s);
        }
        for p in &mut self.stops {
            *p = s.point(*p);
        }
        self.mark = self.mark.map(|p| s.point(p));
        self.goal = self.goal.map(|p| s.point(p));
    }
}

/// Talking distance: an asker stops this far from whom it asks (meters).
pub const ASK_GAP_M: f64 = 1.4;
/// An asker whose listener walks this far off goes after them again (meters).
pub const ASK_FOLLOW_M: f64 = 3.0;
/// A searcher looks round this long at each place (seconds).
pub const LOOK_S: f32 = 2.5;
/// A searcher sees someone this far off, in front of it, in the clear (meters); anyone this
/// close whichever way it faces.
pub const SEE_M: f64 = 10.0;
pub const SENSE_M: f64 = 2.0;
/// Someone this near a hiding place is in it, and is seen only from this close to it.
pub const IN_HIDE_M: f64 = 0.9;
pub const CHECK_HIDE_M: f64 = 1.6;
/// A follower sets a new goal when its quarry has moved this far from the last (meters).
pub const FOLLOW_STEP_M: f64 = 2.5;

/// The spot kind of a hiding place: a searcher looks in each one in the rooms it searches.
pub fn hide_kind() -> SpotKind {
    SpotKind::Other("hide".into())
}

/// The spot kind of a well (where water is drawn in a fire).
pub fn well_kind() -> SpotKind {
    SpotKind::Other("well".into())
}

/// Where to stand to be `gap` from `them`, coming from `me`: on the line between, or where it
/// stands if it is already that close.
pub fn gap_point(me: DVec3, them: DVec3, gap: f64) -> DVec3 {
    let d = DVec3::new(me.x - them.x, 0.0, me.z - them.z);
    let len = d.length();
    if len <= gap {
        return me;
    }
    them + d / len * gap
}

/// The places a search goes, in order: each room (in the order named), its middle, then its
/// hiding places, nearest first from the place before.
pub fn search_stops(indoors: &Indoors, rooms: &[String], hides: &[(DVec3, String)]) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = Vec::new();
    for name in rooms {
        let mut matched: Vec<&engine_world::interior::RoomEntry> = indoors
            .rooms
            .iter()
            .filter(|r| r.name.starts_with(name.as_str()))
            .collect();
        matched.sort_by(|a, b| a.name.cmp(&b.name));
        for r in matched {
            if let Some(c) = room_floor(r) {
                out.push(c);
            }
            let mut left: Vec<DVec3> = hides
                .iter()
                .filter(|(_, room)| room == &r.name)
                .map(|(p, _)| *p)
                .collect();
            while !left.is_empty() {
                let from = out.last().copied().unwrap_or(left[0]);
                let (k, _) = left
                    .iter()
                    .enumerate()
                    .map(|(k, p)| (k, p.distance(from)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .unwrap();
                out.push(left.swap_remove(k));
            }
        }
    }
    out
}

/// The middle of a room's floor (its first box), world space.
pub fn room_floor(r: &engine_world::interior::RoomEntry) -> Option<DVec3> {
    let b = r.boxes.first()?;
    let inv = r.to_local.inverse();
    let c = inv.transform_point3(b.center.as_dvec3());
    Some(c - inv.transform_vector3(DVec3::Y * b.half_extents.y as f64))
}

/// A point on a room's floor picked by `hash`, kept `margin` meters off its walls: where
/// someone with no spot stands about (so a full taproom does not pile everyone into its
/// middle).
pub fn room_point(r: &engine_world::interior::RoomEntry, hash: u64, margin: f32) -> Option<DVec3> {
    let b = r.boxes.first()?;
    let u = |k: u32| ((hash >> (k * 16)) & 0xffff) as f32 / 65535.0 * 2.0 - 1.0;
    let hx = (b.half_extents.x - margin).max(0.0);
    let hz = (b.half_extents.z - margin).max(0.0);
    let local = b.center + Vec3::new(u(0) * hx, -b.half_extents.y, u(1) * hz);
    Some(r.to_local.inverse().transform_point3(local.as_dvec3()))
}

/// Does a searcher at `eye`, facing `facing`, see `them` (their chest)? In front within
/// [`SEE_M`] in the clear, or within [`SENSE_M`] any way; one in a hiding place only from
/// within [`CHECK_HIDE_M`] of it.
pub fn sees(
    sight: &Sight,
    eye: DVec3,
    facing: Vec3,
    them: DVec3,
    hiding_in: Option<DVec3>,
    ignore: &[Entity],
) -> bool {
    if let Some(h) = hiding_in {
        let flat = DVec2::new(h.x - eye.x, h.z - eye.z).length();
        return flat <= CHECK_HIDE_M && (h.y - (eye.y - 1.6)).abs() < 1.5;
    }
    let to = them - eye;
    let d = to.length();
    if d > SEE_M {
        return false;
    }
    let ahead = to.as_vec3().with_y(0.0).normalize_or_zero().dot(facing) > 0.25;
    (ahead || d <= SENSE_M) && sight.visibility(eye, them, ignore) > 0.4
}

// ------------------------------------------------------------------------------------------
// Fire
// ------------------------------------------------------------------------------------------

/// Heat this far over the air (°C) is a fire.
pub const FIRE_C: f32 = 80.0;
/// Heat this far over the air where a resident stands sends it out at once.
pub const SCORCH_C: f32 = 12.0;
/// A resident looks this far round itself for fire (meters): two rings.
pub const FIRE_LOOK_M: [f64; 2] = [9.0, 22.0];
/// How often a resident looks for fire (seconds).
pub const FIRE_LOOK_S: f64 = 0.5;
/// The alarm passes to residents this near one who has it (meters) after this long (seconds:
/// they hear the shout and see them run).
pub const ALARM_PASS_M: f64 = 25.0;
pub const ALARM_PASS_S: f64 = 1.5;
/// A fire cold this long (seconds) is out: the alarm ends.
pub const ALARM_END_S: f64 = 60.0;
/// How far a fire's crash carries as an alarm (m) and as a noise, by its story word: a beam
/// falling, a room flashing over (windows bursting, the roar), a flour cloud going up.
pub fn crash(kind: &str) -> Option<(f64, f32)> {
    match kind {
        "beam_falls" => Some((30.0, 70.0)),
        "room_flashover" => Some((30.0, 80.0)),
        "flour_flash" => Some((45.0, 150.0)),
        _ => None,
    }
}
/// Out of the fire's way (meters from it, and no heat where it stands).
pub const CLEAR_M: f64 = 14.0;
/// Those this close to a crash (a beam coming down, a flashover, a flour blast) cower for
/// [`COWER_S`] before they run (Hitman's nested panic zones: prone within 5 m).
pub const COWER_M: f64 = 5.0;
pub const COWER_S: f64 = 2.5;
/// Bystanders watch from this far (meters); the children and the old from further.
pub const WATCH_M: [f64; 2] = [16.0, 24.0];
pub const WATCH_FAR_M: [f64; 2] = [28.0, 34.0];
/// A bucket is thrown from this far from the fire (meters).
pub const THROW_M: f64 = 6.5;
/// A thrown bucket lands this far into the flames (meters, past their edge toward the fire),
/// spreads this wide (meters) and holds this much water (kg); it leaves the bucket this fast
/// (m/s) and falls on the fire at this.
pub const BUCKET_INTO_M: f64 = 1.0;
pub const BUCKET_SPREAD_M: f32 = 1.0;
pub const BUCKET_KG: f32 = 10.0;
pub const BUCKET_SPEED: f32 = 4.0;
pub const BUCKET_FALL: f32 = 1.5;
/// Without a heat field to find the flames by, it lands this far on (meters).
pub const BUCKET_REACH_M: f64 = 3.0;

/// The water of a bucket thrown from `from` at a fire at `fire`, by `who`: on the flames'
/// edge, a meter into them, found along the throw by the heat.
pub fn bucket(from: DVec3, fire: DVec3, who: Entity, heat: Option<&HeatField>) -> Douse {
    let to = DVec3::new(fire.x - from.x, 0.0, fire.z - from.z);
    let far = to.length();
    let dir = to.normalize_or(DVec3::X);
    let edge = heat.and_then(|h| {
        (0..=(far / 0.5) as u32)
            .map(|k| k as f64 * 0.5)
            .find(|&d| h.sample(from + dir * d + DVec3::Y * 0.5) > FIRE_C)
    });
    let reach = match edge {
        Some(d) => (d + BUCKET_INTO_M).min(far),
        None => far.min(BUCKET_REACH_M),
    };
    let at = from + dir * reach;
    Douse {
        at: DVec3::new(at.x, from.y + 0.2, at.z),
        radius: BUCKET_SPREAD_M,
        water_kg: BUCKET_KG,
        velocity: dir.as_vec3() * BUCKET_SPEED - Vec3::Y * BUCKET_FALL,
        source: Some(who),
    }
}

/// Drawing water at the well (seconds), and the throw (seconds).
pub const DRAW_S: f64 = 3.0;
pub const THROW_S: f64 = 1.2;
/// Getting out through the smoke, a resident coughs about this often (seconds; its hash
/// spreads it over the next second and a half so a crowd does not cough as one).
pub const COUGH_S: f64 = 3.0;

/// When a resident getting out next coughs.
pub fn next_cough(id: &str, now: f64, coughs: u64) -> f64 {
    now + COUGH_S + (mix((id, "cough", coughs)) % 1500) as f64 / 1000.0
}
/// Of every hundred residents, this many fetch water (when there is a well).
pub const FETCHERS_PCT: u64 = 35;

// Bucket chains. Before fire engines with hoses, a town fought a fire with two lines from the
// well, pump or trough to the fire: full buckets passed up one, the empties passed back down the
// other, with women and children often on the empty line (Hedrick 2021, "The Fire Bucket",
// Fire Fighters Assoc. of Missouri; Alexandria's Friendship Firehouse; Marblehead's buckets,
// Dowd 2024). The buckets were leather, 1.5 to 3 gallons (6 to 11 kg of water); each household
// owned its own, its name painted on, and fetched it back from the pile after the fire. The aim
// was to keep the fire from the next houses more than to save the burning one. Where there are
// too few hands for the whole way, the end of the line nearest the well carries it the rest
// (the self-balancing "bucket brigade" of Bartholdi and Eisenstein, 1996).

/// A chain forms once this many are fetching water from one well for one fire (a crowd: fewer
/// each run for it).
pub const CHAIN_MIN: usize = 8;
/// Hands in a chain stand this far apart (meters): an arm's reach each way at most, closer
/// when there are more of them than the way needs.
pub const CHAIN_GAP_M: [f64; 2] = [1.3, 1.9];
/// The full line and the empty line stand this far either side of the way (meters).
pub const CHAIN_SIDE_M: f64 = 0.7;
/// Handing a full bucket on takes this long (seconds), and turning back for the next this.
pub const PASS_S: f64 = 1.1;
/// Of every hundred grown villagers who stood watching, this many come to join a chain once
/// there is one (the children and the old carry the empties instead).
pub const JOIN_PCT: u64 = 60;
/// At most this many carry empties back, each up to this many buckets at a time, picking them
/// up and setting them down in this long (seconds).
pub const CARRIERS: usize = 4;
pub const EMPTIES_AT_ONCE: u32 = 4;
pub const PICK_S: f64 = 1.0;
/// With nobody to carry them, the empties go back down the line about this fast (m/s); along
/// the empty line they are tossed from one to the next, at most this far (m) a second.
pub const EMPTIES_BACK_MS: f64 = 2.5;
pub const TOSS_MS: f64 = 3.0;
/// A fire this long cold (seconds) is out: they stop and come to look.
pub const OUT_S: f64 = 8.0;
/// After it is out they look from this far (meters), the chain fetching its buckets first.
pub const LOOK_M: [f64; 2] = [7.0, 11.0];

/// Who joins a chain once there is one: by a hash of its id; the children and the old all
/// come to carry the empties back.
pub fn joins_chain(id: &str, frail: bool) -> Option<FireRole> {
    if frail {
        Some(FireRole::Empties)
    } else {
        (mix((id, "chain")) % 100 < JOIN_PCT).then_some(FireRole::Water)
    }
}

/// Where a villager stands to look at what is left once the fire is out: on its own side, a
/// little round by its hash, nearer than it watched from.
pub fn look_point(fire: DVec3, me: DVec3, id: &str) -> (DVec3, Vec3) {
    let h = mix((id, "look"));
    let away = DVec3::new(me.x - fire.x, 0.0, me.z - fire.z);
    let base = if away.length() > 0.5 {
        away.z.atan2(away.x)
    } else {
        (h % 628) as f64 / 100.0
    };
    let a = base + (((h >> 12) % 1000) as f64 / 1000.0 - 0.5) * 0.7;
    let r = LOOK_M[0] + (LOOK_M[1] - LOOK_M[0]) * ((h >> 24) % 1000) as f64 / 1000.0;
    let at = fire + DVec3::new(a.cos() * r, 0.0, a.sin() * r);
    let at = DVec3::new(at.x, me.y, at.z);
    (at, (fire - at).as_vec3().with_y(0.0).normalize_or_zero())
}

/// A bucket chain from a well to a fire: who stands where, the buckets in their hands and the
/// empties' piles at either end.
#[derive(Debug, Clone, Default)]
pub struct Chain {
    pub well: DVec3,
    pub fire: DVec3,
    /// The full line, well end first.
    pub line: Vec<Entity>,
    /// Where each of the line stands, and what it holds, till when it is busy.
    pub stations: Vec<DVec3>,
    pub hands: Vec<Hand>,
    pub busy: Vec<f64>,
    /// The end nearest the well is short of it: the first of the line carries from the well.
    pub carries: bool,
    /// The empty line (when there are more hands than the full line needs), fire end first,
    /// tossing the empties back down to the well.
    pub back: Vec<Entity>,
    pub back_stations: Vec<DVec3>,
    pub back_hands: Vec<Hand>,
    pub back_busy: Vec<f64>,
    /// Those carrying empties back, each with how many it has and whether it is going to the
    /// well with them.
    pub carriers: Vec<(Entity, u32, f64)>,
    /// Empties waiting at the well, at the fire's end, and on their way back down the line
    /// (when they get to the well).
    pub at_well: u32,
    pub at_fire: u32,
    pub coming: Vec<f64>,
    pub throws: u32,
}

impl Chain {
    /// Where the line ends at the fire (the thrower's spot), the way from there to the well
    /// and across it.
    pub fn ends(well: DVec3, fire: DVec3) -> (DVec3, DVec3, DVec3) {
        let d = DVec3::new(well.x - fire.x, 0.0, well.z - fire.z);
        let up = if d.length() > 0.3 {
            d.normalize()
        } else {
            DVec3::X
        };
        let front = fire + up * THROW_M;
        let side = DVec3::new(-up.z, 0.0, up.x);
        (DVec3::new(front.x, well.y, front.z), up, side)
    }

    /// Lay out a chain of these hands (sorted) from `well` to `fire`: as many as the way needs
    /// at an arm's reach in the full line, the rest in the empty line beside it.
    pub fn new(well: DVec3, fire: DVec3, mut line: Vec<Entity>, carriers: Vec<Entity>) -> Self {
        let (front, up, side) = Self::ends(well, fire);
        let way = DVec2::new(well.x - front.x, well.z - front.z).length();
        let fits = (way / CHAIN_GAP_M[0]).floor() as usize + 1;
        let mut back = if line.len() > fits {
            line.split_off(fits)
        } else {
            Vec::new()
        };
        back.truncate(fits);
        let n = line.len().max(1);
        let gap = if n > 1 {
            (way / (n - 1) as f64).clamp(CHAIN_GAP_M[0], CHAIN_GAP_M[1])
        } else {
            0.0
        };
        let reach = gap * (n - 1) as f64;
        let stations = (0..n)
            .map(|i| {
                let back = (reach - gap * i as f64).min(way);
                front + up * back + side * CHAIN_SIDE_M
            })
            .collect();
        // The empty line: evenly from the fire's end to the well, on the other side.
        let m = back.len();
        let back_stations = (0..m)
            .map(|i| {
                let along = if m > 1 {
                    way * i as f64 / (m - 1) as f64
                } else {
                    0.0
                };
                front + up * along.min(way - 1.0).max(0.0) - side * CHAIN_SIDE_M
            })
            .collect();
        let buckets = (line.len() + back.len() + carriers.len()) as u32;
        Self {
            well,
            fire,
            stations,
            hands: vec![Hand::Empty; n],
            busy: vec![0.0; n],
            carries: reach < way - 1.0,
            back_stations,
            back_hands: vec![Hand::Empty; m],
            back_busy: vec![0.0; m],
            back,
            carriers: carriers.into_iter().map(|c| (c, 0, 0.0)).collect(),
            at_well: buckets,
            line,
            ..Default::default()
        }
    }

    /// Where the empties are piled at the fire's end and at the well (on the empty line's side).
    pub fn piles(&self) -> (DVec3, DVec3) {
        let (front, up, side) = Self::ends(self.well, self.fire);
        (
            front + up * 1.5 - side * CHAIN_SIDE_M * 1.5,
            self.well - up * 0.8 - side * 1.2,
        )
    }
}

/// What a resident does in a fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FireRole {
    /// Getting out and away.
    #[default]
    Flee,
    /// Fetching water: to the well, drawing, carrying it to the fire, throwing.
    Water,
    /// Standing back and watching.
    Watch,
    /// Carrying the empty buckets back from the fire to the well for a bucket chain (the
    /// children and the old, mostly).
    Empties,
}

/// A resident's alarm (in its state; not saved: after a load the heat raises it again).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Alarm {
    /// Where the fire is (the hottest place it knows).
    pub fire: DVec3,
    /// When it last knew the fire was burning (world seconds).
    pub burning: f64,
    pub role: FireRole,
    /// Fetching water: 0 to the well, 1 drawing, 2 carrying, 3 throwing; and since when.
    pub step: u8,
    pub step_at: f64,
    /// The well it draws from.
    pub well: Option<DVec3>,
    /// When it took the alarm (world seconds).
    pub since: f64,
    /// Where it is making for now (out of the way, the fire's edge), and where it watches from.
    pub goal: Option<DVec3>,
    pub watch: Option<(DVec3, Vec3)>,
    /// Buckets thrown.
    pub throws: u32,
    /// Getting out through the smoke: when it next coughs (world seconds).
    pub next_cough: f64,
    /// A crash right beside it: down on its knees, hands over its head, until then (world
    /// seconds), before it runs.
    pub cower_until: f64,
    /// Its place in a bucket chain (0 at the well end) and what it is doing there.
    pub link: Option<Link>,
    /// When it saw the fire was out (world seconds): it comes to look, and fetches its bucket.
    pub out: Option<f64>,
}

/// A villager's place in a bucket chain, as the chain gives it out each step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Link {
    /// 0 at the well end.
    pub slot: u16,
    /// Where it stands, and the way it faces (to take or to give).
    pub at: DVec3,
    pub face: Vec3,
    /// What it has in hand.
    pub hand: Hand,
}

/// What a link in a bucket chain has in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hand {
    #[default]
    Empty,
    /// Drawing a bucket at the well.
    Drawing,
    /// A full bucket.
    Full,
    /// Handing it on to the next.
    Giving,
    /// Taking it from the one before, still turned to them till the pass is over.
    Taking,
    /// Throwing it on the fire.
    Throwing,
    /// A stack of empties (a carrier).
    Empties,
}

impl Alarm {
    /// Into a new frame (`WorldShift`).
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        self.fire = s.point(self.fire);
        self.well = self.well.map(|p| s.point(p));
        self.goal = self.goal.map(|p| s.point(p));
        self.watch = self
            .watch
            .map(|(p, f)| (s.point(p), crate::shift::level(s, f)));
    }

    pub fn new(fire: DVec3, now: f64) -> Self {
        Self {
            fire,
            burning: now,
            role: FireRole::Flee,
            step: 0,
            step_at: now,
            well: None,
            since: now,
            goal: None,
            watch: None,
            throws: 0,
            next_cough: now,
            cower_until: 0.0,
            link: None,
            out: None,
        }
    }
}

/// The hottest place round `pos` (its own spot and two rings), and how hot: a fire if over
/// [`FIRE_C`].
pub fn hottest(heat: &HeatField, pos: DVec3) -> (DVec3, f32) {
    let mut best = (pos, heat.sample(pos));
    for r in FIRE_LOOK_M {
        for k in 0..8 {
            let a = k as f64 * std::f64::consts::TAU / 8.0;
            let p = pos + DVec3::new(a.cos() * r, 0.0, a.sin() * r);
            let h = heat.sample(p);
            if h > best.1 {
                best = (p, h);
            }
        }
    }
    best
}

/// The middle of a fire near `at` (its hottest place, climbing the heat in shrinking steps), and
/// how hot it is there.
pub fn fire_middle(heat: &HeatField, at: DVec3) -> (DVec3, f32) {
    let mut best = (at, heat.sample(at));
    for step in [2.0, 1.0, 0.5] {
        loop {
            let from = best.0;
            for k in 0..8 {
                let a = k as f64 * std::f64::consts::TAU / 8.0;
                let p = from + DVec3::new(a.cos() * step, 0.0, a.sin() * step);
                let h = heat.sample(p);
                if h > best.1 {
                    best = (p, h);
                }
            }
            if best.0 == from {
                break;
            }
        }
    }
    best
}

/// What a resident does once out of the fire's way, by a hash of its id: fetch water (when
/// there is a well) or watch.
pub fn fire_role(id: &str, has_well: bool, frail: bool) -> FireRole {
    if has_well && !frail && mix((id, "fire")) % 100 < FETCHERS_PCT {
        FireRole::Water
    } else {
        FireRole::Watch
    }
}

/// Where a bystander watches from: on its own side of the fire (as it came out), a little
/// round by its hash, at the watching distance.
pub fn watch_point(fire: DVec3, me: DVec3, id: &str, frail: bool) -> (DVec3, Vec3) {
    let h = mix((id, "watch"));
    let away = DVec3::new(me.x - fire.x, 0.0, me.z - fire.z);
    let base = if away.length() > 0.5 {
        away.z.atan2(away.x)
    } else {
        (h % 628) as f64 / 100.0
    };
    let turn = ((h >> 12) % 1000) as f64 / 1000.0 - 0.5;
    let a = base + turn * 0.9;
    let [lo, hi] = if frail { WATCH_FAR_M } else { WATCH_M };
    let r = lo + (hi - lo) * ((h >> 24) % 1000) as f64 / 1000.0;
    let at = fire + DVec3::new(a.cos() * r, 0.0, a.sin() * r);
    let face = (fire - at).as_vec3().with_y(0.0).normalize_or_zero();
    (at, face)
}

/// Where someone running from the fire makes for: away from it, out of its way.
pub fn flee_point(fire: DVec3, me: DVec3) -> DVec3 {
    let away = DVec3::new(me.x - fire.x, 0.0, me.z - fire.z);
    let dir = if away.length() > 0.3 {
        away.normalize()
    } else {
        DVec3::X
    };
    fire + dir * (CLEAR_M + 4.0)
}

/// Frail in a fire: a child or one of the old (they stand further back, and fetch no water).
pub fn frail(groups: &[String]) -> bool {
    groups
        .iter()
        .any(|g| g.contains("child") || g.contains("elder"))
}

pub(crate) fn mix(parts: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

/// A fire is heard: everyone within [`crash`]'s reach of a beam falling, a room flashing over
/// or a flour cloud going up takes the alarm at once (from where it happened), and the crash
/// is a [`NoiseEvent`] for animals and fighters. Before the residents' day
/// (`FixedUpdate`, `NpcSet::Prepare`).
pub(crate) fn hear_the_fire(
    mut story: MessageReader<StoryEvent>,
    time: Res<Time>,
    things: Query<&GlobalTransform>,
    rooms: Query<(&Room, &GlobalTransform)>,
    mut residents: Query<(&Transform, &mut crate::days::ResidentState)>,
    mut noise: MessageWriter<NoiseEvent>,
) {
    let now = time.elapsed_secs_f64();
    for ev in story.read() {
        let Some((reach, loud)) = crash(&ev.kind) else {
            continue;
        };
        // Where: the beam or the sack, else the room's middle.
        let at = ev
            .target
            .and_then(|t| things.get(t).ok())
            .map(|g| g.translation())
            .or_else(|| {
                rooms
                    .iter()
                    .find(|(r, _)| !ev.place.is_empty() && r.name == ev.place)
                    .and_then(|(r, g)| {
                        let b = r.boxes.first()?;
                        Some(g.transform_point(b.center.as_dvec3()))
                    })
            });
        let Some(at) = at else {
            continue;
        };
        noise.write(NoiseEvent {
            position: at,
            radius: loud,
            source: ev.target,
        });
        for (t, mut st) in &mut residents {
            let d = t.translation.distance(at);
            if d > reach {
                continue;
            }
            let a = st.alarm.get_or_insert_with(|| Alarm::new(at, now));
            a.burning = now;
            if d <= COWER_M {
                a.cower_until = now + COWER_S;
            }
        }
    }
}

/// A fighter walking an errand (its own mind paused, as `npc.errand` leaves it) that takes a
/// blow fights back: its mind comes back on at once and it writes `broke_off` (the errand's
/// name as the `item`, the attacker as the `actor`). The errand stays on it until the game
/// takes it off. (`FixedUpdate`, `NpcSet::Decide`, before attacks are noticed.)
pub(crate) fn wake_on_blows(
    mut hurts: MessageReader<DamageEvent>,
    mut q: Query<(&mut crate::agent::Npc, &Errand, &crate::agent::NpcVitals)>,
    mut story: MessageWriter<StoryEvent>,
) {
    for h in hurts.read() {
        if h.kind == DamageKind::Bleed || h.amount <= 0.0 {
            continue;
        }
        let Ok((mut npc, errand, vitals)) = q.get_mut(h.target) else {
            continue;
        };
        if npc.active || vitals.downed {
            continue;
        }
        npc.active = true;
        story.write(StoryEvent {
            kind: "broke_off".into(),
            actor: h.source,
            target: Some(h.target),
            item: errand.name.clone(),
            ..Default::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gap_point_stops_short_on_the_way_in() {
        let p = gap_point(DVec3::new(10.0, 0.0, 0.0), DVec3::ZERO, 1.4);
        assert!((p.x - 1.4).abs() < 1e-9 && p.z.abs() < 1e-9);
        let here = DVec3::new(1.0, 0.0, 0.0);
        assert_eq!(gap_point(here, DVec3::ZERO, 1.4), here);
    }

    #[test]
    fn bystanders_stand_back_on_their_own_side_and_the_frail_further() {
        let fire = DVec3::ZERO;
        let me = DVec3::new(0.0, 0.0, 30.0);
        for id in ["npc.a", "npc.b", "npc.c", "npc.d"] {
            let (at, face) = watch_point(fire, me, id, false);
            let r = at.distance(fire);
            assert!((WATCH_M[0]..=WATCH_M[1]).contains(&r), "{id} at {r}");
            assert!(at.z > 0.0, "on its own side: {at}");
            assert!(face.dot((fire - at).as_vec3().normalize()) > 0.99);
            let (far, _) = watch_point(fire, me, id, true);
            assert!(far.distance(fire) >= WATCH_FAR_M[0]);
        }
    }

    #[test]
    fn about_a_third_fetch_water_and_never_the_frail() {
        let ids: Vec<String> = (0..300).map(|k| format!("npc.v{k}")).collect();
        let n = ids
            .iter()
            .filter(|id| fire_role(id, true, false) == FireRole::Water)
            .count();
        assert!((75..=135).contains(&n), "{n} of 300");
        assert!(
            ids.iter()
                .all(|id| fire_role(id, true, true) == FireRole::Watch)
        );
        assert!(
            ids.iter()
                .all(|id| fire_role(id, false, false) == FireRole::Watch)
        );
    }

    #[test]
    fn errands_read_as_records() {
        let e: Errand = serde_json::from_value(serde_json::json!({
            "task": {"task": "search", "rooms": ["valley.inn"], "whom": {"id": 7}},
            "name": "wardens.search"
        }))
        .unwrap();
        assert_eq!(e.whom().unwrap().id, Some(7));
        assert!(!e.run);
    }
}
