//! Crowds (wave 3, the Lowmarket): a market district full of people who stroll in twos and
//! threes, stop at stalls, stop to talk, keep to the right, make way, are shoved aside by
//! someone barging through, and run for the ways out when something terrible happens.
//!
//! Research: engine-design/rpg-gap-plan/npc-wave3-research.md (Assassin's Creed Unity's crowd
//! tiers, Hitman's crowd zones and panic, Watch Dogs 2's relayed reactions, the pedestrian
//! studies on groups and passing on the right, Karamouzas et al.'s time-to-collision steering).
//!
//! * A [`CrowdDistrict`] (a box about its transform, how many, a seed, its ways out) fills
//!   itself with [`CrowdAgent`]s once: people with a body (an inactive [`Npc`], so they get
//!   looks and a body as villagers do) but no fighter's mind. 60% come in groups of two to
//!   four.
//! * **Where they go**: a stall in the district (its [`UseSpot`] of kind `Stall` or
//!   `Counter`: they stand before it a while and look), else somewhere in the district. The
//!   way is found on the NPC grid; groups walk abreast behind their first member.
//! * **How they walk**: each looks a few seconds ahead and steps out of the way of whoever it
//!   would walk into (the time-to-collision power law), passes oncoming people on the right,
//!   and keeps its own pace (N(1.3, 0.2) m/s, slower in a bigger group).
//! * **Detail by distance** (AC Unity's tiers): within [`NEAR_M`] of a focus it steers every
//!   step, within [`MID_M`] ten times a second, beyond four times; between, it keeps going the
//!   way it was.
//! * **The player**: barging into someone at a run shoves them aside, they stumble and shout
//!   after you ("Watch it!", [`BarkLine::WatchIt`]) and give you a wide berth for a while.
//! * **Panic** (Hitman's nested zones): a loud noise (a shot, a crash, a scream: a
//!   [`NoiseEvent`] of [`PANIC_LOUD`] m or more), a blow or a death in the district. Within
//!   [`COWER_M`] they cower first; within [`FLEE_M`] they run for the way out away from it;
//!   within [`ALERT_M`] they stop and stare; and fright spreads: a calm one near someone
//!   running joins them a moment later (Watch Dogs 2). A frightened district stays frightened
//!   ([`CrowdDistrict::calm_after_s`] `None`), or calms down after that long.
//! * **Weather**: in the rain (or as a storm brews, [`crate::storm`]) the strollers make for
//!   the nearest way out or doorway at a brisk walk (a hand over the head in the rain,
//!   param `cover_head`) and go in; [`OUT_AGAIN_S`] after it has cleared they come out again
//!   by the ways out and doorways near the district, a group at a time.

use std::hash::{Hash, Hasher};

use bevy_platform::collections::HashMap;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{
    DamageEvent, Died, Ground, LocomotionState, MoveIntent, NoiseEvent, SimulationFocus, SpotKind,
    UseSpot, Water,
};

use crate::agent::{Npc, NpcMotor, NpcWeapon};
use crate::bark::{BarkLine, Barks};
use crate::nav::{NavAgent, NavGrid, NavLinks, PathStatus};
use crate::rest::Resting;
use crate::world_model::TacticalWorld;

/// Steering every step within this of a focus (m) ...
pub const NEAR_M: f64 = 12.0;
/// ... ten times a second within this, four times a second beyond.
pub const MID_M: f64 = 40.0;
/// How far ahead (s) it looks for someone to walk into, and how far round (m).
const HORIZON_S: f32 = 3.0;
const LOOK_M: f64 = 5.0;
/// A body's radius for keeping apart (m).
const BODY_R: f32 = 0.32;
/// Noises at least this loud (their radius, m) frighten a crowd.
pub const PANIC_LOUD: f32 = 40.0;
/// Hitman's zones about what frightened them (m): cower, run, stop and stare.
pub const COWER_M: f64 = 5.0;
pub const FLEE_M: f64 = 25.0;
pub const ALERT_M: f64 = 45.0;
/// Fright spreads to the calm this near someone running (m), after a moment (s).
const SPREAD_M: f64 = 6.0;
const SPREAD_S: (f64, f64) = (0.3, 1.2);
/// Barged at this speed or more (m/s), within this (m), they are shoved and stumble.
const BARGE_MPS: f32 = 2.6;
const BARGE_M: f64 = 0.9;
/// How long one shoved keeps a wide berth (s).
const ANNOYED_S: f64 = 20.0;
/// How long at a stall (s) and in a talk (s), as ranges.
const BROWSE_S: (f64, f64) = (8.0, 40.0);
const CHAT_S: (f64, f64) = (10.0, 30.0);
/// Chance two calm strollers passing near stop to talk (Skyrim's 10% within 7 m, a little
/// closer here: the market is busy).
const CHAT_CHANCE: f64 = 0.1;
const CHAT_M: f64 = 2.5;
/// The run speed `MoveIntent::direction` is a share of (the crowd's motors keep the default).
const RUN: f32 = 4.5;
/// On a piece of a ring, a goal nearer than this (m) is walked to straight while its way
/// is planned.
const BEELINE_M: f64 = 6.0;
/// On a piece of a ring, a stroll goes at most this far along it (m): short ways, planned
/// quickly, that keep to the curve.
const ARC_STROLL_M: f64 = 45.0;

/// How far ahead a stroller looks for an edge it would walk off (m: there and a little
/// further, so the grid's half-metre cells never let it right up to the lip), and the most
/// it steps up or down there (stairs are less).
const EDGE_LOOK_M: [f32; 2] = [0.6, 1.1];
const EDGE_STEP_M: f64 = 0.75;
/// ... and what it may step up onto there (the mover's step, m).
const STEP_UP_M: f32 = 0.4;

/// Grid chunks the edge check may work out a step (the rest wait: nobody steps where the
/// ground isn't known).
const FOOTING_BUILDS: usize = 2;

/// Is there somewhere to stand at `to` (X/Z) from `from`: a surface within a step of its
/// height (not a drop). Where the grid isn't worked out yet it is worked out (`builds` a
/// step at most); past that, no.
fn footing(w: &mut CrowdWorld, builds: &mut usize, from: DVec3, to: DVec3) -> bool {
    let probe = DVec3::new(to.x, from.y + EDGE_STEP_M, to.z);
    let mut got = w.nav.peek(probe);
    if got.is_none() && !w.nav.built_at(probe) && *builds < FOOTING_BUILDS {
        *builds += 1;
        w.nav.ctx(&w.world, &w.ground, &w.water).sample(probe);
        got = w.nav.peek(probe);
    }
    // (The grid's cell may still be the deck's where its edge cuts through it: the very
    // surface underfoot there, as the mover finds it.)
    got.is_some_and(|(h, _)| (h - from.y).abs() <= EDGE_STEP_M)
        && w.world
            .surface_height_with(to, from.y, STEP_UP_M, &w.ground, &mut w.near)
            >= from.y - EDGE_STEP_M
}

/// The stalls a district's strollers go to: those in it or this near it (m).
const STALL_OUT_M: f64 = 10.0;
/// ... and at most this far above or below its floor (m): a counter in the street under a
/// deck is no stall for those on it.
const STALL_RISE_M: f64 = 2.5;
/// Path plans a step at most (the rest wait their turn).
const PLANS_PER_STEP: usize = 6;

/// A district that keeps a crowd: a box `half` (X/Z, m) about its transform, or a piece of a
/// ring about it ([`CrowdArc`]: a terrace's promenade, a curved quay).
#[derive(Component, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CrowdDistrict {
    pub name: String,
    pub half: DVec2,
    pub count: u32,
    pub seed: u64,
    /// Ways out (world points): where the frightened run.
    pub exits: Vec<DVec3>,
    /// A frightened district calms after this long (s); `None`: it never does while you are
    /// there (Hitman's crowds).
    pub calm_after_s: Option<f32>,
    /// Keeps out in any weather (a covered market, a scene).
    pub weatherproof: bool,
    /// A piece of a ring about the transform instead of the box.
    pub arc: Option<CrowdArc>,
    /// The colours their stand-ins wear, one picked for each (empty: the stand-in's own);
    /// and with no alert orb or skill band over them.
    pub cloth: Vec<u32>,
    pub plain: bool,
    /// Filled already.
    #[serde(skip)]
    pub filled: bool,
    /// The next group's number, when the last of the frightened left (world s), and when the
    /// next newcomers may walk in.
    #[serde(skip)]
    pub next_group: u32,
    #[serde(skip)]
    pub last_left: f64,
    #[serde(skip)]
    pub next_arrival: f64,
    /// Gone in out of the weather (they come out again once it has cleared, from when).
    #[serde(skip)]
    pub sheltered: u32,
    #[serde(skip)]
    pub cleared_at: Option<f64>,
}

impl Default for CrowdDistrict {
    fn default() -> Self {
        Self {
            name: String::new(),
            half: DVec2::new(30.0, 30.0),
            count: 100,
            seed: 1,
            exits: Vec::new(),
            calm_after_s: None,
            weatherproof: false,
            arc: None,
            cloth: Vec::new(),
            plain: false,
            filled: false,
            next_group: 0,
            last_left: 0.0,
            next_arrival: 0.0,
            sheltered: 0,
            cleared_at: None,
        }
    }
}

/// A piece of a ring (X/Z, about the district's transform): between `inner` and `outer` m
/// from it, from angle `from` to `to` (radians from +X toward +Z, `to` above `from`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CrowdArc {
    pub inner: f64,
    pub outer: f64,
    pub from: f64,
    pub to: f64,
}

impl CrowdDistrict {
    fn contains(&self, center: DVec3, p: DVec3) -> bool {
        self.outside(center, p) <= 0.0
    }

    /// How far `p` is outside the district (m, X/Z), 0 inside.
    pub fn outside(&self, center: DVec3, p: DVec3) -> f64 {
        let d = DVec2::new(p.x - center.x, p.z - center.z);
        match self.arc {
            Some(a) => {
                let r = d.length();
                let dr = (a.inner - r).max(r - a.outer).max(0.0);
                // How far round past either end, as a length along the ring.
                let span = a.to - a.from;
                let past = (d.y.atan2(d.x) - a.from).rem_euclid(std::f64::consts::TAU);
                let da = if past <= span {
                    0.0
                } else {
                    (past - span).min(std::f64::consts::TAU - past) * r
                };
                dr.hypot(da)
            }
            None => {
                let dx = (d.x.abs() - self.half.x).max(0.0);
                let dz = (d.y.abs() - self.half.y).max(0.0);
                dx.hypot(dz)
            }
        }
    }

    /// Somewhere to stroll to from `from`: anywhere in a box ([`Self::point`]); on a piece of
    /// a ring, along it within [`ARC_STROLL_M`] either way.
    pub fn point_near(&self, center: DVec3, from: DVec3, u: f64, v: f64) -> DVec3 {
        let Some(a) = self.arc else {
            return self.point(center, u, v);
        };
        let span = a.to - a.from;
        let mid = (a.inner + a.outer) * 0.5;
        let here = ((from.z - center.z).atan2(from.x - center.x) - a.from)
            .rem_euclid(std::f64::consts::TAU)
            .min(span);
        let reach = ARC_STROLL_M / mid;
        let lo = (here - reach).max(0.0) / span;
        let hi = (here + reach).min(span) / span;
        // `point` keeps a twentieth of the span clear at either end.
        let v = ((lo + (hi - lo) * v) - 0.05) / 0.9;
        self.point(center, u, v.clamp(0.0, 1.0))
    }

    /// A point in the district from two numbers in 0..1 (evenly over its area; a margin of a
    /// tenth kept clear of its edges).
    pub fn point(&self, center: DVec3, u: f64, v: f64) -> DVec3 {
        match self.arc {
            Some(a) => {
                let (i, o) = (a.inner, a.outer);
                let m = (o - i) * 0.05;
                let (i, o) = (i + m, o - m);
                let r = (i * i + u * (o * o - i * i)).sqrt();
                let span = a.to - a.from;
                let t = a.from + span * (0.05 + 0.9 * v);
                center + DVec3::new(t.cos() * r, 0.0, t.sin() * r)
            }
            None => {
                center
                    + DVec3::new(
                        (u * 2.0 - 1.0) * self.half.x * 0.9,
                        0.0,
                        (v * 2.0 - 1.0) * self.half.y * 0.9,
                    )
            }
        }
    }
}

/// How someone in the crowd feels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Mood {
    #[default]
    Calm,
    /// Shoved: keeps a wide berth until then (world s).
    Annoyed { until: f64 },
    /// Heard or saw something: stops and stares that way until then.
    Alert { at: DVec3, until: f64 },
    /// Running from `from` for the way out since `since`; cowering first until `cower_until`.
    Panic {
        from: DVec3,
        since: f64,
        cower_until: f64,
    },
}

/// What it is about.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Errand {
    /// Not decided.
    #[default]
    None,
    /// Walking to a point.
    Stroll { to: DVec3 },
    /// At a stall (where it stands, which way it faces), until then.
    Browse { at: DVec3, face: Vec3, until: f64 },
    /// Talking with someone, until then.
    Chat { with: Entity, until: f64 },
    /// Stopped to watch a street player's show ([`crate::busker`]): where it stands, which way
    /// it faces, which show.
    Watch { at: DVec3, face: Vec3, show: u64 },
    /// Warming its hands at a lit brazier on a cold day ([`crate::cold`]): its place in the
    /// ring, facing the coals, until then (from when it gets there).
    Warm { at: DVec3, face: Vec3, until: f64 },
    /// Making for a way out or a doorway out of the rain or a coming storm, where it goes in
    /// (and is gone till it clears).
    Shelter { at: DVec3 },
}

/// Someone in a crowd.
#[derive(Component, Debug, Clone)]
pub struct CrowdAgent {
    pub district: Entity,
    /// Its group (agents walking together share it) and its place in it (0 leads).
    pub group: u32,
    pub slot: u8,
    /// Its own pace (m/s).
    pub pace: f32,
    pub mood: Mood,
    pub errand: Errand,
    /// Which way it walks now (for the next steering, and those steering round it).
    pub heading: Vec3,
    /// Its own random stream.
    pub rng: u64,
    /// When it next steers (world s) and when it may next plan a path.
    pub next_steer: f64,
    pub next_plan: f64,
    /// When fright reaches it (spread from someone running near).
    pub frightened_at: Option<(f64, DVec3)>,
}

impl CrowdAgent {
    fn roll(&mut self) -> f64 {
        // xorshift64*
        let mut x = self.rng.max(1);
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, (a, b): (f64, f64)) -> f64 {
        a + (b - a) * self.roll()
    }

    pub fn frightened(&self) -> bool {
        matches!(self.mood, Mood::Panic { .. })
    }
}

fn mix(parts: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

/// Within this (m) of a way out, someone running from a fright has left the district.
pub const LEAVE_M: f64 = 2.0;
/// Once a district has calmed, newcomers walk in by its ways out, a group this often (s).
pub const ARRIVE_S: f64 = 1.5;
/// Making for shelter at least this quick (m/s); in when within this of it (m).
pub const SHELTER_MPS: f32 = 2.0;
pub const SHELTER_IN_M: f64 = 0.9;
/// Shelter is looked for within this (m).
pub const SHELTER_FROM_M: f64 = 60.0;
/// Out again this long after the weather has cleared (s).
pub const OUT_AGAIN_S: f64 = 20.0;
/// They come out again by the doorways within this of the district (m).
pub const OUT_FROM_M: f64 = 25.0;

/// Raining or snowing hard enough to go in (as the townsfolk judge it).
fn wet_now(w: &engine_world::WeatherState) -> bool {
    w.is_raining() || w.precipitation_mm_h > 1.0
}

/// The nearest way out of the district or doorway, within [`SHELTER_FROM_M`].
fn shelter_for(pos: DVec3, exits: &[DVec3], doorways: &[DVec3]) -> Option<DVec3> {
    exits
        .iter()
        .chain(doorways)
        .copied()
        .map(|p| (DVec2::new(p.x - pos.x, p.z - pos.z).length(), p))
        .filter(|(d, _)| *d <= SHELTER_FROM_M)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

/// Fills every district once, sends those who ran out by a way out on their way (they are
/// gone), and in a district that calms, lets people back in by its ways out a group at a time
/// once nobody there is frightened. In `Update`, off the fixed step: its spawns and despawns
/// land at the frame's end and add no sync point to the simulation.
pub(crate) fn fill_districts(
    mut commands: Commands,
    time: Res<Time>,
    mut districts: Query<(Entity, &Transform, &mut CrowdDistrict)>,
    agents: Query<(Entity, &Transform, &CrowdAgent)>,
    weather: Option<Res<engine_world::WeatherState>>,
    storm: Option<Res<crate::storm::Storm>>,
    showers: Option<Res<crate::showers::Showers>>,
) {
    let now = time.elapsed_secs_f64();
    let wet =
        weather.as_deref().is_some_and(wet_now) || storm.as_deref().is_some_and(|s| s.brewing);
    let doorways: Vec<DVec3> = showers
        .as_deref()
        .map(|sh| sh.covers.iter().map(|c| c.door).collect())
        .unwrap_or_default();
    for (de, t, mut d) in &mut districts {
        if d.filled {
            continue;
        }
        d.filled = true;
        let c = t.translation;
        let mut k = 0u32;
        while k < d.count {
            let g = d.next_group;
            k += spawn_group(&mut commands, de, &d, c, g, None, d.count - k);
            d.next_group += 1;
        }
    }
    // Out: the frightened who reach a way out.
    let mut present: Vec<(Entity, u32, bool)> = Vec::new();
    for (e, t, a) in &agents {
        let Ok((_, _, mut d)) = districts.get_mut(a.district) else {
            continue;
        };
        let p = t.translation;
        let out = matches!(a.mood, Mood::Panic { cower_until, .. } if now >= cower_until)
            && d.exits
                .iter()
                .any(|x| DVec2::new(x.x - p.x, x.z - p.z).length() <= LEAVE_M);
        if out {
            commands.entity(e).despawn();
            d.last_left = now;
            continue;
        }
        // In out of the weather at its way out or doorway.
        if let Errand::Shelter { at } = a.errand
            && wet
            && DVec2::new(at.x - p.x, at.z - p.z).length() <= SHELTER_IN_M
        {
            commands.entity(e).despawn();
            d.sheltered += 1;
            continue;
        }
        match present.iter_mut().find(|x| x.0 == a.district) {
            Some(x) => {
                x.1 += 1;
                x.2 |= a.frightened();
            }
            None => present.push((a.district, 1, a.frightened())),
        }
    }
    // In: newcomers, once it has calmed, or out again once the weather has cleared.
    for (de, t, mut d) in &mut districts {
        let (n, scared) = present
            .iter()
            .find(|x| x.0 == de)
            .map_or((0, false), |x| (x.1, x.2));
        if d.sheltered > 0 {
            if wet {
                d.cleared_at = None;
                continue;
            }
            let cleared = *d.cleared_at.get_or_insert(now);
            if scared || n >= d.count {
                d.sheltered = 0;
                continue;
            }
            if now - cleared < OUT_AGAIN_S || now < d.next_arrival {
                continue;
            }
            // From a way out or a doorway near the district, a group at a time.
            let c = t.translation;
            let near: Vec<DVec3> = d
                .exits
                .iter()
                .copied()
                .chain(
                    doorways
                        .iter()
                        .copied()
                        .filter(|p| d.outside(c, *p) <= OUT_FROM_M),
                )
                .collect();
            let g = d.next_group;
            let way = (!near.is_empty())
                .then(|| near[(mix((d.seed, &d.name, g, "out")) % near.len() as u64) as usize]);
            let k = spawn_group(
                &mut commands,
                de,
                &d,
                c,
                g,
                way,
                (d.count - n).min(d.sheltered),
            );
            d.sheltered = d.sheltered.saturating_sub(k);
            d.next_group += 1;
            d.next_arrival = now + ARRIVE_S;
            continue;
        }
        let Some(calm) = d.calm_after_s else {
            continue;
        };
        if scared || n >= d.count || d.exits.is_empty() {
            continue;
        }
        if now - d.last_left < calm as f64 || now < d.next_arrival {
            continue;
        }
        let g = d.next_group;
        let way = d.exits[(mix((d.seed, &d.name, g, "way")) % d.exits.len() as u64) as usize];
        spawn_group(
            &mut commands,
            de,
            &d,
            t.translation,
            g,
            Some(way),
            d.count - n,
        );
        d.next_group += 1;
        d.next_arrival = now + ARRIVE_S;
    }
}

/// How far apart the members of a group stand side by side (m).
const GROUP_GAP_M: f64 = 0.8;

/// One group (or someone alone) of district `de`, number `g`: somewhere in the district, or
/// at `at`. At most `max` people; returns how many.
fn spawn_group(
    commands: &mut Commands,
    de: Entity,
    d: &CrowdDistrict,
    c: DVec3,
    g: u32,
    at: Option<DVec3>,
    max: u32,
) -> u32 {
    let h = mix((d.seed, &d.name, g));
    let r = |salt: u64| (mix((h, salt)) >> 11) as f64 / (1u64 << 53) as f64;
    // 60% in groups of two to four (Moussaïd et al.: most walk with someone).
    let size = if r(1) < 0.6 {
        2 + (r(2) * 3.0) as u32
    } else {
        1
    }
    .min(max);
    let mut at = at.unwrap_or_else(|| d.point(c, r(3), r(4)));
    // Side by side: along the ring on a piece of one, else along X, or along Z where the
    // district is too narrow across for them (a lane along a terrace: across it they would
    // stand off its edge); the row kept inside the district.
    let row = (size as f64 - 1.0) * GROUP_GAP_M;
    let (along, first) = match d.arc {
        Some(_) => {
            let r = DVec3::new(at.x - c.x, 0.0, at.z - c.z).normalize_or(DVec3::X);
            (DVec3::new(-r.z, 0.0, r.x), 0.0)
        }
        None => {
            let (along, half) = if d.half.x < row + 0.5 && d.half.y > d.half.x {
                (DVec3::Z, d.half.y)
            } else {
                (DVec3::X, d.half.x)
            };
            let off = (at - c).dot(along);
            let fit = off.clamp(-half, (half - row).max(-half));
            at += along * (fit - off);
            (along, 0.0)
        }
    };
    // Pace N(1.3, 0.2) m/s (Box-Muller), 0.05 m/s slower for each in the group.
    let n = (-2.0 * r(5).max(1e-9).ln()).sqrt() * (std::f64::consts::TAU * r(6)).cos();
    let pace = (1.3 + 0.2 * n - 0.05 * (size as f64 - 1.0)).clamp(0.8, 1.9) as f32;
    for s in 0..size {
        let off = along * (first + s as f64 * GROUP_GAP_M);
        let mut e = commands.spawn((
            Transform::from_translation(at + off),
            Npc {
                active: false,
                ..Default::default()
            },
            NpcMotor {
                walk_speed: pace,
                ..Default::default()
            },
            MoveIntent::default(),
            LocomotionState::default(),
            // Empty-handed, in townsfolk's clothes (no side: see `visuals::character`).
            NpcWeapon::fists(),
            crate::visuals::StandIn {
                color: (!d.cloth.is_empty())
                    .then(|| d.cloth[(mix((h, s, "cloth")) % d.cloth.len() as u64) as usize]),
                plain: d.plain,
            },
            CrowdAgent {
                district: de,
                // Told apart from other districts' groups by its district's name.
                group: (h >> 32) as u32,
                slot: s as u8,
                pace,
                mood: Mood::Calm,
                errand: Errand::None,
                heading: Vec3::NEG_Z,
                rng: mix((h, s, "rng")) | 1,
                next_steer: 0.0,
                next_plan: r(7) * 2.0,
                frightened_at: None,
            },
        ));
        // No side in a fight and no fighter's eyes: nobody targets them, and they cost no
        // looking (their own fright comes from noises, blows and deaths).
        e.remove::<(crate::Faction, crate::skills::Perception)>();
    }
    size
}

/// What frightens a crowd this step: where, how much (a death or a blow counts as the
/// loudest noise).
fn frights(
    noise: &mut MessageReader<NoiseEvent>,
    hurts: &mut MessageReader<DamageEvent>,
    died: &mut MessageReader<Died>,
    crier: Option<Entity>,
) -> Vec<DVec3> {
    // The town crier's handbell is loud, but nobody runs from it.
    let mut out: Vec<DVec3> = noise
        .read()
        .filter(|n| n.radius >= PANIC_LOUD && (crier.is_none() || n.source != crier))
        .map(|n| n.position)
        .collect();
    out.extend(hurts.read().map(|h| h.point));
    out.extend(died.read().map(|d| d.point));
    out
}

type PlayerItem = (&'static Transform, Option<&'static LocomotionState>);

#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct CrowdWorld<'w, 's> {
    time: Res<'w, Time>,
    nav: ResMut<'w, NavGrid>,
    world: Res<'w, TacticalWorld>,
    ground: Res<'w, Ground>,
    water: Res<'w, Water>,
    /// Doorways and narrow stairs (`NavLinks`) the crowd walks through single file.
    links: Option<Res<'w, NavLinks>>,
    districts: Query<'w, 's, (&'static Transform, &'static CrowdDistrict), Without<CrowdAgent>>,
    stalls: Query<'w, 's, (&'static Transform, &'static UseSpot), Without<CrowdAgent>>,
    players: Query<'w, 's, PlayerItem, (With<SimulationFocus>, Without<CrowdAgent>)>,
    noise: MessageReader<'w, 's, NoiseEvent>,
    hurts: MessageReader<'w, 's, DamageEvent>,
    died: MessageReader<'w, 's, Died>,
    barks: ResMut<'w, Barks>,
    triggers: MessageWriter<'w, AnimationTrigger>,
    busking: Res<'w, crate::busker::Busking>,
    criers: Res<'w, crate::crier::Criers>,
    cold: Res<'w, crate::cold::Cold>,
    street: Res<'w, crate::street::Street>,
    weather: Option<Res<'w, engine_world::WeatherState>>,
    storm: Option<Res<'w, crate::storm::Storm>>,
    showers: Option<Res<'w, crate::showers::Showers>>,
    spells: Query<'w, 's, &'static crate::minds::Spellbound>,
    /// Scratch for the obstacles under a footing.
    near: Local<'s, Vec<u32>>,
}

type AgentItem<'a> = (
    Entity,
    &'a Transform,
    &'a mut CrowdAgent,
    &'a mut MoveIntent,
    &'a mut NavAgent,
    Option<&'a mut AnimationParams>,
    Has<Resting>,
);

/// What the steering sees of everyone this step (kept between steps for the space).
#[derive(Default)]
pub(crate) struct CrowdScratch {
    /// Everyone: entity, where, velocity, group, frightened.
    seen: Vec<(Entity, DVec3, Vec3, u32, bool)>,
    cells: HashMap<(i32, i32), Vec<u32>>,
    /// Groups' leaders: where they are and which way they go.
    leaders: HashMap<u32, (DVec3, Vec3, f32)>,
}

const CELL: f64 = 2.5;

fn cell(p: DVec3) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.z / CELL).floor() as i32)
}

/// Moves every crowd (`NpcSet::Prepare`, after the residents' days, sharing their grid).
pub(crate) fn move_crowds(
    mut w: CrowdWorld,
    mut agents: Query<AgentItem>,
    mut scratch: Local<CrowdScratch>,
) {
    let now = w.time.elapsed_secs_f64();
    let crier = w.criers.crying().map(|c| c.crier);
    let new_frights = frights(&mut w.noise, &mut w.hurts, &mut w.died, crier);
    if agents.is_empty() {
        return;
    }
    let s = &mut *scratch;
    s.seen.clear();
    s.leaders.clear();
    for v in s.cells.values_mut() {
        v.clear();
    }
    for (e, t, a, intent, ..) in &agents {
        let v = intent.direction * RUN;
        let i = s.seen.len() as u32;
        s.seen.push((e, t.translation, v, a.group, a.frightened()));
        s.cells.entry(cell(t.translation)).or_default().push(i);
        if a.slot == 0 {
            s.leaders
                .insert(a.group, (t.translation, a.heading, a.pace));
        }
    }
    s.cells.retain(|_, v| !v.is_empty());
    let players: Vec<(DVec3, Vec3)> = w
        .players
        .iter()
        .map(|(t, l)| (t.translation, l.map_or(Vec3::ZERO, |l| l.velocity)))
        .collect();
    let stalls: Vec<(DVec3, Vec3)> = w
        .stalls
        .iter()
        .filter(|(_, s)| matches!(s.kind, SpotKind::Stall | SpotKind::Counter))
        .map(|(t, _)| {
            let f = t.rotation * Vec3::NEG_Z;
            (
                t.translation,
                Vec3::new(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z),
            )
        })
        .collect();
    let shows = w.busking.audiences();
    // The cold: how hunched those walking are, and the lit braziers' places (those taken by
    // the townsfolk and by strollers already there).
    let chill = w.cold.chill_now();
    let fires: Vec<(DVec3, Vec<(DVec3, DVec3)>)> = if chill >= crate::cold::WARM_WHEN {
        w.cold
            .lit_rings(&w.street)
            .map(|(m, r)| (m, r.to_vec()))
            .collect()
    } else {
        Vec::new()
    };
    let mut warm_taken: Vec<DVec3> = w.cold.warmers.iter().map(|x| x.at).collect();
    warm_taken.extend(agents.iter().filter_map(|(_, _, a, ..)| match a.errand {
        Errand::Warm { at, .. } => Some(at),
        _ => None,
    }));
    // Wet weather (rain, or a storm brewing): strollers make for the nearest way out or
    // doorway and go in; the rain on them, a hand over the head.
    let raining = w.weather.as_deref().is_some_and(wet_now);
    let wet = raining || w.storm.as_deref().is_some_and(|s| s.brewing);
    let doorways: Vec<DVec3> = w
        .showers
        .as_deref()
        .map(|sh| sh.covers.iter().map(|c| c.door).collect())
        .unwrap_or_default();
    let frame_s = w.time.delta_secs();
    let mut plans = 0usize;
    let mut builds = 0usize;
    for (me, t, mut a, mut intent, mut nav, mut anim, resting) in &mut agents {
        if resting {
            continue;
        }
        // Put to sleep (smoke, a drugged cup): it lies where it fell (the minds lay it down
        // and get it up) and goes on with its stroll after.
        if w.spells.get(me).is_ok_and(|m| m.out(now)) {
            if *intent != MoveIntent::default() {
                *intent = MoveIntent::default();
            }
            nav.clear();
            continue;
        }
        let a = &mut *a;
        let pos = t.translation;
        let Ok((dt, district)) = w.districts.get(a.district) else {
            continue;
        };
        let center = dt.translation;
        let on_ring = district.arc.is_some();
        // Fright: what happened near, or someone running past.
        for &f in &new_frights {
            if !district.contains(center, f) && f.distance(pos) > ALERT_M {
                continue;
            }
            let d = DVec2::new(f.x - pos.x, f.z - pos.z).length();
            if d <= FLEE_M {
                let cower = if d <= COWER_M { now + 1.5 } else { now };
                a.mood = Mood::Panic {
                    from: f,
                    since: now,
                    cower_until: cower,
                };
                a.next_steer = now;
                nav.clear();
            } else if d <= ALERT_M && !a.frightened() {
                a.mood = Mood::Alert {
                    at: f,
                    until: now + 4.0,
                };
                // Some take fright anyway, a moment later.
                if a.roll() < 0.3 {
                    let at = now + a.between(SPREAD_S);
                    a.frightened_at = Some((at, f));
                }
            }
        }
        if !a.frightened()
            && a.frightened_at.is_none()
            && let Some(&(_, p, ..)) = s
                .seen
                .iter()
                .find(|x| x.4 && x.1.distance(pos) < SPREAD_M && x.0 != me)
        {
            let at = now + a.between(SPREAD_S);
            a.frightened_at = Some((at, p));
        }
        if let Some((at, from)) = a.frightened_at
            && now >= at
            && !a.frightened()
        {
            a.mood = Mood::Panic {
                from,
                since: now,
                cower_until: now,
            };
            a.frightened_at = None;
            a.next_steer = now;
            nav.clear();
        }
        // Moods wear off (fright too, in a district that calms).
        match a.mood {
            Mood::Annoyed { until } | Mood::Alert { until, .. } if now >= until => {
                a.mood = Mood::Calm;
            }
            Mood::Panic { since, .. }
                if district
                    .calm_after_s
                    .is_some_and(|c| now - since >= c as f64) =>
            {
                a.mood = Mood::Calm;
                a.errand = Errand::None;
                nav.clear();
            }
            _ => {}
        }
        // Barged into by someone at a run: shoved aside, stumbles, shouts.
        if let Some(&(pp, pv)) = players.iter().find(|(p, v)| {
            v.length() >= BARGE_MPS && DVec2::new(p.x - pos.x, p.z - pos.z).length() < BARGE_M
        }) && !matches!(a.mood, Mood::Annoyed { .. } | Mood::Panic { .. })
        {
            let away = (pos - pp)
                .with_y(0.0)
                .normalize_or(pv.as_dvec3().normalize_or_zero());
            let side = DVec3::new(-pv.z as f64, 0.0, pv.x as f64).normalize_or_zero();
            let side = if (pos - pp).dot(side) >= 0.0 {
                side
            } else {
                -side
            };
            intent.dash_to = Some(pos + (away + side).normalize_or_zero() * 1.2);
            w.triggers.write(AnimationTrigger {
                entity: me,
                name: "stumble".into(),
            });
            w.barks.say_quietly(now, me, BarkLine::WatchIt, pos);
            a.mood = Mood::Annoyed {
                until: now + ANNOYED_S,
            };
            a.next_steer = now + 0.6;
            continue;
        }
        if now < a.next_steer {
            continue;
        }
        // Detail by distance from the nearest focus.
        let near = players
            .iter()
            .map(|(p, _)| p.distance(pos))
            .fold(f64::INFINITY, f64::min);
        a.next_steer = now
            + if near <= NEAR_M {
                0.0
            } else if near <= MID_M {
                0.1
            } else {
                0.25
            };
        intent.dash_to = None;
        let mut afraid = 0.0;
        let mut cower = 0.0;
        let mut talk = 0.0;
        // The weather: off to shelter, or (it has cleared) back to strolling.
        if matches!(a.mood, Mood::Calm | Mood::Annoyed { .. }) {
            let wet = wet && !district.weatherproof;
            match a.errand {
                Errand::Shelter { .. } if !wet => {
                    a.errand = Errand::None;
                    nav.clear();
                }
                Errand::Shelter { .. } => {}
                _ if wet => {
                    if let Some(at) = shelter_for(pos, &district.exits, &doorways) {
                        a.errand = Errand::Shelter { at };
                        nav.clear();
                    }
                }
                _ => {}
            }
        }
        // What it wants: where to, how fast, which way to face when there.
        let (goal, speed, face): (Option<DVec3>, f32, Option<Vec3>) = match a.mood {
            Mood::Panic {
                from, cower_until, ..
            } => {
                if now < cower_until {
                    cower = 1.0;
                    (
                        None,
                        0.0,
                        Some((from - pos).as_vec3().with_y(0.0).normalize_or_zero()),
                    )
                } else {
                    afraid = 1.0;
                    // The way out furthest round from what frightened it.
                    let out = district
                        .exits
                        .iter()
                        .copied()
                        .max_by(|x, y| {
                            let score = |e: DVec3| e.distance(from) - 0.5 * e.distance(pos);
                            score(*x).total_cmp(&score(*y))
                        })
                        .unwrap_or(pos + (pos - from).with_y(0.0).normalize_or_zero() * 40.0);
                    (Some(out), 4.2, None)
                }
            }
            Mood::Alert { at, .. } => (
                None,
                0.0,
                Some((at - pos).as_vec3().with_y(0.0).normalize_or_zero()),
            ),
            Mood::Calm | Mood::Annoyed { .. } if matches!(a.errand, Errand::Shelter { .. }) => {
                let Errand::Shelter { at } = a.errand else {
                    unreachable!()
                };
                (Some(at), (a.pace * 1.5).max(SHELTER_MPS), None)
            }
            Mood::Calm | Mood::Annoyed { .. } => {
                // A street player's show near: most stop and stand round it, a group together, each in
                // its own place on the ring.
                if !matches!(a.errand, Errand::Watch { .. } | Errand::Chat { .. })
                    && let Some(show) = shows.iter().find(|sh| {
                        sh.drawing
                            && DVec2::new(sh.middle.x - pos.x, sh.middle.z - pos.z).length()
                                < crate::busker::STROLLER_M
                            && mix((a.group, sh.key)) % 100 < crate::busker::STROLLERS_IN_100
                    })
                {
                    let u = (mix((a.group, a.slot, show.key, "where")) >> 11) as f64
                        / (1u64 << 53) as f64;
                    let b = ((u * 2.0 - 1.0) * show.spread as f64) as f32;
                    let r = show.ring_m
                        + 0.7 * ((mix((a.group, a.slot, show.key, "far")) % 100) as f64 / 100.0);
                    let f = show.facing;
                    let (sn, cs) = (b.sin() as f64, b.cos() as f64);
                    let d = DVec3::new(f.x * cs - f.z * sn, 0.0, f.x * sn + f.z * cs);
                    let at = show.middle + d * r;
                    a.errand = Errand::Watch {
                        at: DVec3::new(at.x, pos.y, at.z),
                        face: (-d).as_vec3(),
                        show: show.key,
                    };
                    nav.clear();
                }
                // A group member walks abreast of its leader.
                let lead = (a.slot > 0 && !matches!(a.errand, Errand::Watch { .. }))
                    .then(|| s.leaders.get(&a.group).copied())
                    .flatten();
                if let Some((lp, lh, lpace)) = lead {
                    let right = Vec3::new(-lh.z, 0.0, lh.x).as_dvec3();
                    let side = if a.slot % 2 == 1 {
                        (a.slot as f64).div_euclid(2.0) + 1.0
                    } else {
                        -(a.slot as f64 / 2.0)
                    };
                    let spot = lp + right * side * 0.8 - lh.as_dvec3() * 0.2;
                    // No room abreast (a narrow terrace, the edge of a quay): behind instead.
                    let spot = if footing(&mut w, &mut builds, pos, spot) {
                        spot
                    } else {
                        lp - lh.as_dvec3() * (0.9 * side.abs())
                    };
                    let gap = DVec2::new(spot.x - pos.x, spot.z - pos.z).length();
                    let sp = if gap < 0.4 {
                        0.0
                    } else {
                        lpace * (1.0 + (gap as f32 * 0.3).min(0.6))
                    };
                    (Some(spot), sp, Some(lh))
                } else {
                    match a.errand {
                        Errand::Watch { at, face, show }
                            if shows.iter().any(|sh| sh.key == show) =>
                        {
                            if DVec2::new(at.x - pos.x, at.z - pos.z).length() < 0.6 {
                                (None, 0.0, Some(face))
                            } else {
                                (Some(at), a.pace, Some(face))
                            }
                        }
                        Errand::Browse { at, face, until } if now < until => {
                            if DVec2::new(at.x - pos.x, at.z - pos.z).length() < 0.6 {
                                (None, 0.0, Some(face))
                            } else {
                                (Some(at), a.pace, Some(face))
                            }
                        }
                        Errand::Warm { at, face, until } if now < until && !fires.is_empty() => {
                            if DVec2::new(at.x - pos.x, at.z - pos.z).length() < 0.6 {
                                (None, 0.0, Some(face))
                            } else {
                                (Some(at), a.pace, Some(face))
                            }
                        }
                        Errand::Chat { with, until } if now < until => {
                            talk = 1.0;
                            let to = s
                                .seen
                                .iter()
                                .find(|x| x.0 == with)
                                .map(|x| (x.1 - pos).as_vec3().with_y(0.0).normalize_or_zero());
                            (None, 0.0, to)
                        }
                        Errand::Stroll { to }
                            if DVec2::new(to.x - pos.x, to.z - pos.z).length() > 1.0 =>
                        {
                            (Some(to), a.pace, None)
                        }
                        _ => {
                            // On a cold day, a free place at a lit brazier near, now and then.
                            let warm = (a.slot == 0
                                && a.roll() < crate::cold::STROLLER_IN_100 as f64 / 100.0)
                                .then(|| {
                                    fires
                                        .iter()
                                        .filter(|(m, _)| {
                                            DVec2::new(m.x - pos.x, m.z - pos.z).length()
                                                < crate::cold::STROLLER_M
                                        })
                                        .flat_map(|(_, r)| r.iter().copied())
                                        .filter(|(p, _)| {
                                            warm_taken.iter().all(|t| t.distance(*p) > 0.2)
                                        })
                                        .min_by(|x, y| {
                                            x.0.distance(pos).total_cmp(&y.0.distance(pos))
                                        })
                                })
                                .flatten();
                            // Something new: a stall (2 in 3), else somewhere in the district.
                            a.errand = if let Some((at, face)) = warm {
                                warm_taken.push(at);
                                Errand::Warm {
                                    at: DVec3::new(at.x, pos.y, at.z),
                                    face: face.as_vec3(),
                                    until: now + 1e9,
                                }
                            } else if let Some(near) = (!stalls.is_empty() && a.roll() < 0.67)
                                .then(|| {
                                    stalls
                                        .iter()
                                        .filter(|(p, _)| {
                                            district.outside(center, *p) < STALL_OUT_M
                                                && (p.y - center.y).abs() < STALL_RISE_M
                                        })
                                        .collect::<Vec<_>>()
                                })
                                .filter(|n| !n.is_empty())
                            {
                                let k = (a.roll() * near.len() as f64) as usize;
                                let (sp, sf) = *near[k.min(near.len() - 1)];
                                let lateral =
                                    Vec3::new(-sf.z, 0.0, sf.x).as_dvec3() * (a.roll() * 2.4 - 1.2);
                                let at = sp + sf.as_dvec3() * 1.3 + lateral;
                                let until = now + 1e9;
                                Errand::Browse {
                                    at: DVec3::new(at.x, pos.y, at.z),
                                    face: -sf,
                                    until,
                                }
                            } else {
                                let to = district.point_near(center, pos, a.roll(), a.roll());
                                Errand::Stroll {
                                    to: DVec3::new(to.x, pos.y, to.z),
                                }
                            };
                            nav.clear();
                            (None, 0.0, None)
                        }
                    }
                }
            }
        };
        // Arrived at a brazier: it warms its hands a while.
        if let Errand::Warm { at, face, until } = a.errand
            && until > now + 1e8
            && DVec2::new(at.x - pos.x, at.z - pos.z).length() < 0.6
        {
            let stay = a.between(crate::cold::STROLLER_S);
            a.errand = Errand::Warm {
                at,
                face,
                until: now + stay,
            };
        }
        // Arrived at a stall: it stays a while (the clock starts when it gets there).
        if let Errand::Browse { at, face, until } = a.errand
            && until > now + 1e8
            && DVec2::new(at.x - pos.x, at.z - pos.z).length() < 0.6
        {
            let stay = a.between(BROWSE_S);
            a.errand = Errand::Browse {
                at,
                face,
                until: now + stay,
            };
        }
        // Two calm strollers passing close may stop to talk.
        if matches!(a.mood, Mood::Calm)
            && a.slot == 0
            && matches!(a.errand, Errand::Stroll { .. })
            && let Some(&(other, _, _, theirs, _)) = s.seen.iter().find(|x| {
                x.0 != me
                    && x.3 != a.group
                    && !x.4
                    && x.1.distance(pos) < CHAT_M
                    && x.2.length() > 0.3
            })
        {
            // Both sides decide alike: by the pair of groups, not by who saw whom first (nor
            // by entity ids, which shift with anything else spawned).
            let pair = (a.group.min(theirs), a.group.max(theirs));
            let k = (mix((pair, (now / 10.0) as i64)) >> 11) as f64 / (1u64 << 53) as f64;
            if k < CHAT_CHANCE {
                let until = now + CHAT_S.0 + (CHAT_S.1 - CHAT_S.0) * k / CHAT_CHANCE;
                a.errand = Errand::Chat { with: other, until };
            }
        }
        // The way there on the grid, a few plans a step.
        let mut dir = Vec3::ZERO;
        if let Some(goal) = goal {
            let replan = nav.goal.is_none_or(|g| g.distance(goal) > 1.5)
                || (nav.path.is_empty() && now >= a.next_plan);
            if replan && plans < PLANS_PER_STEP && now >= a.next_plan {
                plans += 1;
                let mut ctx = w
                    .nav
                    .ctx(&w.world, &w.ground, &w.water)
                    .linked_on_foot(w.links.as_deref());
                let mut path = std::mem::take(&mut nav.path);
                let status = ctx.find_path(pos, goal, &mut |_| 0.0, &mut path);
                nav.path = path;
                nav.status = Some(status);
                nav.goal = Some(goal);
                nav.planned_at = now;
                a.next_plan = now + 1.0;
            }
            // A group member walks to its place by its leader; making for shelter, its own way.
            // With no way planned yet it walks straight there, but on a piece of a ring it
            // waits for one unless the goal is close: straight at a far goal cuts the corner
            // off a curved terrace, into its wall or over its lip.
            let near = !on_ring || DVec2::new(goal.x - pos.x, goal.z - pos.z).length() < BEELINE_M;
            let next =
                if a.slot > 0 && !a.frightened() && !matches!(a.errand, Errand::Shelter { .. }) {
                    Some(goal)
                } else {
                    nav.next_waypoint(pos, 0.5)
                        .or_else(|| (near || a.frightened()).then_some(goal))
                };
            // A stroll that can't be walked (the way ends short of it) is given up for another.
            if next.is_none()
                && a.slot == 0
                && matches!(a.errand, Errand::Stroll { .. })
                && nav.goal == Some(goal)
                && matches!(nav.status, Some(PathStatus::Partial | PathStatus::Failed))
            {
                a.errand = Errand::None;
            }
            if let Some(n) = next {
                dir = (n - pos).as_vec3().with_y(0.0).normalize_or_zero();
            }
        }
        let want_v = dir * speed;
        // Out of everyone's way: the time to collision with each one near (Karamouzas, Skinner
        // and Guy's power law), the player too, with a nudge to pass oncoming people on the
        // right.
        let mut push = Vec3::ZERO;
        let berth = if matches!(a.mood, Mood::Annoyed { .. }) {
            0.5
        } else {
            0.0
        };
        let c0 = cell(pos);
        // (Its own group only when they touch: they walk close, abreast.)
        let mut others: Vec<(DVec3, Vec3, f32, bool)> = Vec::new();
        for dx in -2..=2 {
            for dz in -2..=2 {
                if let Some(v) = s.cells.get(&(c0.0 + dx, c0.1 + dz)) {
                    for &i in v {
                        let (oe, op, ov, og, _) = s.seen[i as usize];
                        if oe != me && op.distance(pos) < LOOK_M {
                            let kin = og == a.group && !a.frightened();
                            others.push((op, ov, BODY_R * 2.0, kin));
                        }
                    }
                }
            }
        }
        for &(pp, pv) in &players {
            if pp.distance(pos) < LOOK_M {
                others.push((pp, pv, BODY_R * 2.0 + 0.2 + berth, false));
            }
        }
        for (op, ov, r, kin) in others {
            let x = (pos - op).as_vec3().with_y(0.0);
            let v = want_v - ov;
            let a2 = v.length_squared();
            let b = x.dot(v);
            let c = x.length_squared() - r * r;
            if c < 0.0 {
                // Overlapping: straight apart.
                push += x.normalize_or(Vec3::X) * 1.5;
                continue;
            }
            if kin {
                continue;
            }
            let disc = b * b - a2 * c;
            if a2 < 1e-6 || b >= 0.0 || disc <= 0.0 {
                continue;
            }
            let tau = (-b - disc.sqrt()) / a2;
            if tau <= 0.0 || tau > HORIZON_S {
                continue;
            }
            // Where they would touch, pushed apart, harder the sooner.
            let n = (x + v * tau).normalize_or_zero();
            let k = 1.5 * (HORIZON_S - tau) / (tau * tau + 0.3) / HORIZON_S;
            push += n * k;
            // Oncoming: a little to the right (about 70% pass that way).
            if dir != Vec3::ZERO && ov.normalize_or_zero().dot(dir) < -0.5 {
                push += Vec3::new(-dir.z, 0.0, dir.x) * 0.3 * k;
            }
        }
        let mut v = want_v + push.clamp_length_max(speed.max(0.6) * 1.2);
        let top = speed.max(0.6) * 1.15;
        v = v.clamp_length_max(top);
        // Never off an edge (a terrace's lip, a quay): turn along it, else stop.
        let mut safe = |w: &mut CrowdWorld, u: Vec3| {
            EDGE_LOOK_M.iter().all(|&d| {
                let to = pos + (u.normalize() * d).as_dvec3();
                footing(w, &mut builds, pos, to)
            })
        };
        if v.length() > 0.1 && !safe(&mut w, v) {
            v = [0.6f32, -0.6, 1.3, -1.3]
                .into_iter()
                .map(|t| Quat::from_rotation_y(t) * v * t.cos().max(0.3))
                .find(|&u| safe(&mut w, u))
                .unwrap_or(Vec3::ZERO);
        }
        if speed == 0.0 && push.length() < 0.25 {
            v = Vec3::ZERO;
        }
        intent.direction = v / RUN;
        intent.sprint = false;
        // Standing round a show, it keeps facing the show even as the crowd jostles it.
        let at_show = matches!(a.errand, Errand::Watch { at, .. }
            if DVec2::new(at.x - pos.x, at.z - pos.z).length() < 1.2);
        intent.look = face.filter(|f| *f != Vec3::ZERO && (v.length() < 0.3 || at_show));
        if v.length() > 0.2 {
            a.heading = v.normalize();
        }
        if let Some(an) = anim.as_deref_mut() {
            let clap = match a.errand {
                Errand::Watch { show, .. }
                    if matches!(a.mood, Mood::Calm | Mood::Annoyed { .. })
                        && shows.iter().any(|sh| sh.key == show && sh.bowing) =>
                {
                    1.0
                }
                _ => 0.0,
            };
            // At the brazier: hands to the coals. Else, walking or standing about in the cold,
            // hunched into its coat (eased in and out).
            let warming = matches!(a.errand, Errand::Warm { until, .. } if until < now + 1e8)
                && matches!(a.mood, Mood::Calm | Mood::Annoyed { .. });
            let to = if warming || afraid > 0.0 || cower > 0.0 || clap > 0.0 {
                0.0
            } else {
                chill
            };
            let was = an.values.get("chill").copied().unwrap_or(0.0);
            let step = frame_s / crate::cold::CHILL_EASE_S;
            let hunch = was + (to - was).clamp(-step, step);
            let hunch = if (hunch - was).abs() >= 0.02 || hunch == to {
                hunch
            } else {
                was
            };
            let covered = raining && matches!(a.errand, Errand::Shelter { .. }) && afraid == 0.0;
            // Watching a show (not clapping): arms folded or hands on the hips, by habit.
            let watching = matches!(a.errand, Errand::Watch { .. })
                && matches!(a.mood, Mood::Calm)
                && clap == 0.0
                && afraid == 0.0;
            let stance = if watching {
                crate::chat::habit_by(mix((a.group, a.slot, "stance")))
            } else {
                crate::chat::Stance::Down
            };
            crate::chat::set_stance(Some(&mut *an), stance);
            for (name, value) in [
                ("cover_head", if covered { 1.0 } else { 0.0 }),
                ("afraid", afraid),
                ("cower", cower),
                ("talk", talk),
                ("clap", clap),
                ("warm_hands", if warming { 1.0 } else { 0.0 }),
                ("chill", hunch),
                // Idle fidgets standing about, calm and not in a talk.
                (
                    "fidget",
                    if matches!(a.mood, Mood::Calm) && !matches!(a.errand, Errand::Chat { .. }) {
                        1.0
                    } else {
                        0.0
                    },
                ),
            ] {
                if an.values.get(name).copied().unwrap_or(0.0) != value {
                    an.set(name, value);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_random_stream_is_even_and_its_own() {
        let mut a = CrowdAgent {
            district: Entity::PLACEHOLDER,
            group: 0,
            slot: 0,
            pace: 1.3,
            mood: Mood::Calm,
            errand: Errand::None,
            heading: Vec3::NEG_Z,
            rng: 12345,
            next_steer: 0.0,
            next_plan: 0.0,
            frightened_at: None,
        };
        let n = 10_000;
        let mean = (0..n).map(|_| a.roll()).sum::<f64>() / n as f64;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
        let x = a.between((10.0, 20.0));
        assert!((10.0..20.0).contains(&x));
    }
}
