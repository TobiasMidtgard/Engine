//! Funerals: the dead are carried from their house to the grave, the priest ahead, four bearers
//! with the coffin on their shoulders, the household behind; the street stops and bows as it
//! passes; at the grave the priest prays, the household kneels and keens, and the coffin goes
//! down. A mound of earth is left.
//!
//! * **When.** The game says when: a `bury` story event (item the dead's id; actor the body
//!   if it still lies in the world, else place the household, `household.miller`). The
//!   scripting module's law buries the town's dead at ten the first morning after; the
//!   procession is what the town does then.
//! * **Where.** From before the door of the dead's home ([`DOOR_OUT_M`] out) to a grave: the
//!   nearest free [`UseSpot`] of kind `Other("grave")`, else before the church door. No grave
//!   and no church, or fewer than four to carry them: no procession.
//! * **Who.** The bearers are the household's grown folk, then the nearest able neighbours;
//!   the priest leads ([`AHEAD_M`]); the household walks behind, in rows ([`ROW_M`]); some of
//!   the neighbours at leisure follow on. All gather before the door ([`ASSEMBLE_MOST_S`] at
//!   most), the coffin on trestles, then the bearers lift it (trigger `lift`, param
//!   `carry_coffin`) and the cortege walks the way at a slow pace ([`PACE_MPS`]), each held
//!   on its place in the column.
//! * **The street.** Whoever is at leisure near the way stops, faces the coffin and bows
//!   (param `bow`) until it has gone by; one in [`JOIN_IN`] falls in behind.
//! * **The grave.** The bearers set it down (trigger `set_down`); the priest stands at its head
//!   and prays (param `pray`, bark `prayer`), the household kneels at its side (param
//!   `mourn`, bark `keen`), the rest stand round. After [`PRAY_S`] the coffin is lowered
//!   (trigger `lower` on the bearers) and a mound left; everyone goes back to their day (the
//!   household to its mourning, [`crate::dead`]).
//!
//! Story words: `knell` (place the church or grave, as the bell should toll), `funeral` (actor
//! the priest or a mourner, item the dead's id, amount how many walk), `buried` (item the
//! dead's id, place where).
//!
//! In a medieval parish the corpse was carried on a bier or in a coffin by neighbours from the
//! house to the churchyard, the priest going before with the cross, the bell tolling, the
//! family behind; those met on the way stood still and uncovered (Daniell, *Death and Burial
//! in Medieval England*, 1997; Duffy, *The Stripping of the Altars*, 1992).
//!
//! [`UseSpot`]: engine_world::UseSpot

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The [`UseSpot`](engine_world::UseSpot) kind of a grave (`SpotKind::Other`).
pub const GRAVE_KIND: &str = "grave";
/// The cortege forms this far out before the dead's door (meters).
pub const DOOR_OUT_M: f64 = 4.0;
/// Bearers and mourners are gathered from this far (meters).
pub const GATHER_M: f64 = 160.0;
/// Bearers: this far before and behind the coffin's middle, and to each side (meters).
pub const BEAR_ALONG_M: f64 = 0.8;
pub const BEAR_SIDE_M: f64 = 0.42;
/// The coffin on the shoulder: its middle this high (meters). On the trestles, this high.
pub const SHOULDER_Y: f64 = 1.5;
pub const TRESTLE_Y: f64 = 0.55;
/// The priest goes this far ahead of the coffin (meters).
pub const AHEAD_M: f64 = 3.2;
/// The household's first row this far behind the coffin, each next row this much further,
/// this many abreast this far apart (meters).
pub const BEHIND_M: f64 = 2.4;
pub const ROW_M: f64 = 1.0;
pub const ABREAST: usize = 3;
pub const ABREAST_M: f64 = 0.85;
/// Gathering: the bearers and the priest at their places within this (meters), or this long
/// (s), and they set off.
pub const IN_PLACE_M: f64 = 1.2;
pub const ASSEMBLE_MOST_S: f64 = 90.0;
/// A slow walk (m/s).
pub const PACE_MPS: f64 = 0.7;
/// Neighbours at leisure this near the door (meters) follow; most followers.
pub const FOLLOW_M: f64 = 18.0;
pub const FOLLOWERS_MOST: usize = 8;
/// The street: those at leisure this near the coffin (meters) stop and bow until it is this
/// far past them (meters); one in this many falls in behind.
pub const SEE_M: f64 = 20.0;
pub const PAST_M: f64 = 14.0;
pub const JOIN_IN: u64 = 3;
/// At the grave: the priest at its head, the household at its side, the rest round it
/// (meters).
pub const HEAD_M: f64 = 1.5;
pub const SIDE_M: f64 = 1.1;
pub const ROUND_M: [f64; 2] = [2.6, 3.5];
/// The prayers at the grave (s), a line every this often (s).
pub const PRAY_S: f64 = 50.0;
pub const PRAYER_EVERY_S: f64 = 14.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// A resident as a funeral sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Mourner {
    pub who: Entity,
    pub pos: DVec3,
    pub id: String,
    /// Its households ("household.miller") and home ("home:mill").
    pub households: Vec<String>,
    pub child: bool,
    pub elder: bool,
    pub priest: bool,
    /// Not caught up in anything else (a fire, a hue, a fright).
    pub calm: bool,
    /// At leisure (free to follow or stop and watch).
    pub at_leisure: bool,
}

/// Where a funeral goes: before the door, to the grave (the way between, from the grid).
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    pub from: DVec3,
    pub to: DVec3,
    /// The grave spot (claimed while the funeral is at it), if it is one.
    pub grave: Option<Entity>,
    /// The church or grave, for the bell.
    pub place: String,
    pub points: Vec<DVec3>,
}

impl Way {
    pub(crate) fn len(&self) -> f64 {
        self.points.windows(2).map(|w| flat(w[0], w[1])).sum()
    }

    /// Where along the way `s` meters is, and the way it heads.
    pub fn at(&self, s: f64) -> (DVec3, DVec3) {
        let mut left = s.max(0.0);
        let mut heading = DVec3::NEG_Z;
        for w in self.points.windows(2) {
            let d = flat(w[0], w[1]);
            if d < 1e-6 {
                continue;
            }
            let dir = DVec3::new(w[1].x - w[0].x, 0.0, w[1].z - w[0].z) / d;
            heading = dir;
            if left <= d {
                return (w[0].lerp(w[1], left / d), dir);
            }
            left -= d;
        }
        (*self.points.last().unwrap_or(&self.to), heading)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Priest,
    Bearer(usize),
    /// Of the household, in walking order.
    Kin(usize),
    /// A neighbour following, in order.
    Follower(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    Gathering { since: f64 },
    Walking { s: f64 },
    AtGrave { since: f64, prayers: u32 },
}

/// Where the coffin is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Coffin {
    On { at: DVec3, yaw: f32 },
    Carried(Entity),
    Gone,
}

/// One funeral under way.
#[derive(Debug, Clone, PartialEq)]
pub struct Funeral {
    pub dead: String,
    pub way: Way,
    pub walkers: Vec<(Entity, Role)>,
    /// Stopped by the way and bowing: (who, until the coffin is past).
    bowing: Vec<Entity>,
    /// Those who have seen it pass (stopped or not).
    passed: Vec<Entity>,
    stage: Stage,
    coffin: Coffin,
    /// The coffin as shown: what and its entity.
    shown: Option<(Coffin, Entity)>,
}

impl Funeral {
    fn role(&self, who: Entity) -> Option<Role> {
        self.walkers.iter().find(|w| w.0 == who).map(|w| w.1)
    }

    /// Where the coffin's middle is along the way, and the heading.
    fn middle(&self) -> (DVec3, DVec3) {
        match self.stage {
            Stage::Gathering { .. } => self.way.at(0.0),
            Stage::Walking { s } => self.way.at(s),
            Stage::AtGrave { .. } => self.way.at(self.way.len()),
        }
    }

    /// `role`'s place in the column with the coffin's middle at `mid` heading `dir`.
    fn place(&self, role: Role, mid: DVec3, dir: DVec3) -> DVec3 {
        let right = DVec3::new(-dir.z, 0.0, dir.x);
        match role {
            Role::Priest => mid + dir * AHEAD_M,
            Role::Bearer(k) => {
                let along = if k < 2 { BEAR_ALONG_M } else { -BEAR_ALONG_M };
                let side = if k % 2 == 0 {
                    -BEAR_SIDE_M
                } else {
                    BEAR_SIDE_M
                };
                mid + dir * along + right * side
            }
            Role::Kin(k) | Role::Follower(k) => {
                let k = match role {
                    Role::Follower(_) => k + self.kin().div_ceil(ABREAST) * ABREAST,
                    _ => k,
                };
                let row = (k / ABREAST) as f64;
                let col = (k % ABREAST) as f64 - (ABREAST as f64 - 1.0) * 0.5;
                mid - dir * (BEHIND_M + row * ROW_M) + right * col * ABREAST_M
            }
        }
    }

    /// `role`'s place round the grave (`at`, the way heading `dir` into it).
    fn round_grave(&self, role: Role, at: DVec3, dir: DVec3) -> DVec3 {
        let right = DVec3::new(-dir.z, 0.0, dir.x);
        match role {
            Role::Priest => at + dir * HEAD_M,
            Role::Kin(k) => {
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let along = (k / 2) as f64 * 0.8 - 0.4;
                at + right * side * SIDE_M - dir * along
            }
            Role::Bearer(k) | Role::Follower(k) => {
                let n = match role {
                    Role::Bearer(_) => k,
                    _ => 4 + k,
                };
                // Round the foot and the far side, away from the head.
                let a = std::f64::consts::PI * (0.35 + 1.3 * (n as f64 + 0.5) / 12.0);
                let back = -dir;
                let way = back * a.cos() + right * a.sin();
                at + way * ROUND_M[(n / 6) % 2] + back * 0.4
            }
        }
    }

    fn kin(&self) -> usize {
        self.walkers
            .iter()
            .filter(|w| matches!(w.1, Role::Kin(_)))
            .count()
    }

    fn followers(&self) -> usize {
        self.walkers
            .iter()
            .filter(|w| matches!(w.1, Role::Follower(_)))
            .count()
    }

    /// Walking: the coffin carried.
    pub fn walking(&self) -> bool {
        matches!(self.stage, Stage::Walking { .. })
    }

    /// At the grave.
    pub fn at_grave(&self) -> bool {
        matches!(self.stage, Stage::AtGrave { .. })
    }

    /// The bearers.
    pub fn bearers(&self) -> Vec<Entity> {
        let mut b: Vec<(usize, Entity)> = self
            .walkers
            .iter()
            .filter_map(|w| match w.1 {
                Role::Bearer(k) => Some((k, w.0)),
                _ => None,
            })
            .collect();
        b.sort();
        b.into_iter().map(|b| b.1).collect()
    }

    /// The coffin entity as shown, if any.
    pub fn coffin(&self) -> Option<Entity> {
        self.shown.map(|s| s.1)
    }
}

/// The village's funerals.
#[derive(Resource, Debug, Default)]
pub struct Funerals {
    /// No funerals (tests and films that want the dead left alone).
    pub quiet: bool,
    /// `bury` story events heard: (the body, the dead's id, a household).
    pub(crate) heard: Vec<(Option<Entity>, String, String)>,
    /// The dead already buried or being buried, by id.
    done: Vec<String>,
    funerals: Vec<Funeral>,
    /// Lines this step: (speaker, at, line).
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    /// Animation triggers this step.
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    /// Whose poses to put down.
    left: Vec<Entity>,
    /// Mounds left: (where, yaw), to spawn.
    mounds: Vec<(DVec3, f32)>,
}

impl Funerals {
    /// The funerals under way.
    pub fn funerals(&self) -> &[Funeral] {
        &self.funerals
    }

    /// `who`'s part in a funeral, if any.
    pub fn role(&self, who: Entity) -> Option<Role> {
        self.funerals.iter().find_map(|f| f.role(who))
    }

    /// Stopped by the way, bowing as a coffin passes.
    pub fn bowing(&self, who: Entity) -> bool {
        self.funerals.iter().any(|f| f.bowing.contains(&who))
    }

    /// Walking in a funeral, at a grave, or bowing to one.
    pub fn busy(&self, who: Entity) -> bool {
        self.role(who).is_some() || self.bowing(who)
    }

    /// Buried (or being buried).
    pub fn buried(&self, id: &str) -> bool {
        self.done.iter().any(|d| d == id)
    }

    /// Those whose poses to put down.
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// Whose funeral the game asked for: (id, households). `body` gives a body's id and
    /// households.
    pub(crate) fn due(
        &mut self,
        body: impl Fn(Entity) -> Option<(String, Vec<String>)>,
    ) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for (e, id, house) in std::mem::take(&mut self.heard) {
            let (id, households) = match e.and_then(&body) {
                Some(b) => b,
                None => (
                    id,
                    if house.is_empty() {
                        Vec::new()
                    } else {
                        vec![house]
                    },
                ),
            };
            if id.is_empty() || self.buried(&id) || out.iter().any(|o| o.0 == id) {
                continue;
            }
            out.push((id, households));
        }
        if self.quiet {
            out.clear();
        }
        out
    }

    /// A funeral sets off from `way.from`: bearers, priest, household and followers chosen from
    /// `folk`. False if there are not four to carry them.
    pub(crate) fn begin(
        &mut self,
        id: &str,
        households: &[String],
        way: Way,
        folk: &[Mourner],
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) -> bool {
        let free = |m: &&Mourner| m.calm && !self.busy(m.who) && flat(m.pos, way.from) < GATHER_M;
        let near =
            |a: &&Mourner, b: &&Mourner| flat(a.pos, way.from).total_cmp(&flat(b.pos, way.from));
        let kin_of = |m: &Mourner| m.households.iter().any(|h| households.contains(h));
        let mut kin: Vec<&Mourner> = folk.iter().filter(free).filter(|m| kin_of(m)).collect();
        kin.sort_by(near);
        // Bearers: the household's grown folk first, then the nearest able neighbours.
        let able = |m: &&Mourner| !m.child && !m.elder && !m.priest;
        let mut bearers: Vec<Entity> = kin
            .iter()
            .filter(|m| able(m))
            .map(|m| m.who)
            .take(4)
            .collect();
        if bearers.len() < 4 {
            let mut others: Vec<&Mourner> = folk
                .iter()
                .filter(free)
                .filter(able)
                .filter(|m| !kin_of(m))
                .collect();
            others.sort_by(near);
            bearers.extend(others.iter().map(|m| m.who).take(4 - bearers.len()));
        }
        if bearers.len() < 4 {
            return false;
        }
        let priest = folk
            .iter()
            .filter(free)
            .filter(|m| m.priest && !bearers.contains(&m.who))
            .min_by(near)
            .map(|m| m.who);
        let mut walkers: Vec<(Entity, Role)> = Vec::new();
        walkers.extend(priest.map(|p| (p, Role::Priest)));
        walkers.extend(
            bearers
                .iter()
                .enumerate()
                .map(|(k, &b)| (b, Role::Bearer(k))),
        );
        for m in kin.iter().filter(|m| !bearers.contains(&m.who)) {
            let k = walkers
                .iter()
                .filter(|w| matches!(w.1, Role::Kin(_)))
                .count();
            walkers.push((m.who, Role::Kin(k)));
        }
        // Neighbours at leisure near the house follow.
        let mut near_by: Vec<&Mourner> = folk
            .iter()
            .filter(free)
            .filter(|m| m.at_leisure && !walkers.iter().any(|w| w.0 == m.who))
            .filter(|m| flat(m.pos, way.from) < FOLLOW_M)
            .collect();
        near_by.sort_by(near);
        for (k, m) in near_by.into_iter().take(FOLLOWERS_MOST / 2).enumerate() {
            walkers.push((m.who, Role::Follower(k)));
        }
        let (_, dir) = way.at(0.0);
        let yaw = (-dir.x as f32).atan2(-dir.z as f32);
        events.push(StoryEvent {
            kind: "knell".into(),
            actor: priest,
            target: None,
            item: id.to_string(),
            place: way.place.clone(),
            amount: 0.0,
        });
        self.done.push(id.to_string());
        self.funerals.push(Funeral {
            dead: id.to_string(),
            coffin: Coffin::On {
                at: way.from + DVec3::Y * TRESTLE_Y,
                yaw,
            },
            way,
            walkers,
            bowing: Vec::new(),
            passed: Vec::new(),
            stage: Stage::Gathering { since: now },
            shown: None,
        });
        true
    }

    /// The step: gathering, walking, the street, the grave.
    pub(crate) fn tend(
        &mut self,
        folk: &[Mourner],
        now: f64,
        dt: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.said.clear();
        self.triggers.clear();
        if self.quiet {
            for f in self.funerals.drain(..) {
                self.left.extend(f.walkers.iter().map(|w| w.0));
                self.left.extend(f.bowing);
            }
            return;
        }
        let pos = |who: Entity| folk.iter().find(|m| m.who == who).map(|m| m.pos);
        let mut ended = Vec::new();
        for (i, f) in self.funerals.iter_mut().enumerate() {
            // Gone from the world: out of it.
            f.walkers.retain(|w| folk.iter().any(|m| m.who == w.0));
            f.bowing.retain(|b| folk.iter().any(|m| m.who == *b));
            let (mid, dir) = f.middle();
            match f.stage {
                Stage::Gathering { since } => {
                    let ready = f
                        .walkers
                        .iter()
                        .filter(|w| matches!(w.1, Role::Bearer(_) | Role::Priest))
                        .all(|w| {
                            pos(w.0).is_some_and(|p| flat(p, f.place(w.1, mid, dir)) < IN_PLACE_M)
                        });
                    if f.bearers().len() < 4 {
                        ended.push(i);
                        continue;
                    }
                    if ready || now - since > ASSEMBLE_MOST_S {
                        for b in f.bearers() {
                            self.triggers.push((b, "lift"));
                        }
                        f.coffin = Coffin::Carried(f.bearers()[0]);
                        f.stage = Stage::Walking { s: 0.0 };
                        let lead = f
                            .walkers
                            .iter()
                            .find(|w| w.1 == Role::Priest)
                            .or(f.walkers.first())
                            .map(|w| w.0);
                        events.push(StoryEvent {
                            kind: "funeral".into(),
                            actor: lead,
                            target: None,
                            item: f.dead.clone(),
                            place: f.way.place.clone(),
                            amount: f.walkers.len() as f64,
                        });
                    }
                }
                Stage::Walking { s } => {
                    let len = f.way.len();
                    let s = (s + PACE_MPS * dt).min(len);
                    if s >= len {
                        for b in f.bearers() {
                            self.triggers.push((b, "set_down"));
                        }
                        let (at, dir) = f.way.at(len);
                        f.coffin = Coffin::On {
                            at: at + DVec3::Y * 0.25,
                            yaw: (-dir.x as f32).atan2(-dir.z as f32),
                        };
                        f.stage = Stage::AtGrave {
                            since: now,
                            prayers: 0,
                        };
                        self.left.append(&mut f.bowing);
                    } else {
                        f.stage = Stage::Walking { s };
                        // The street stops and bows; a few fall in behind.
                        let (mid, _) = f.way.at(s);
                        for m in folk {
                            if !m.at_leisure
                                || !m.calm
                                || f.passed.contains(&m.who)
                                || f.walkers.iter().any(|w| w.0 == m.who)
                                || flat(m.pos, mid) > SEE_M
                            {
                                continue;
                            }
                            f.passed.push(m.who);
                            let joins = f.followers() < FOLLOWERS_MOST
                                && mix((&m.id, &f.dead, "join")) % JOIN_IN == 0;
                            if joins {
                                let k = f.followers();
                                f.walkers.push((m.who, Role::Follower(k)));
                            } else {
                                f.bowing.push(m.who);
                            }
                        }
                        let past: Vec<Entity> = f
                            .bowing
                            .iter()
                            .copied()
                            .filter(|&b| {
                                pos(b).is_none_or(|p| {
                                    let behind = (p - mid).dot(dir) < 0.0;
                                    behind && flat(p, mid) > PAST_M
                                })
                            })
                            .collect();
                        f.bowing.retain(|b| !past.contains(b));
                        self.left.extend(past);
                    }
                }
                Stage::AtGrave { since, prayers } => {
                    let priest = f.walkers.iter().find(|w| w.1 == Role::Priest).map(|w| w.0);
                    let due = (((now - since) / PRAYER_EVERY_S).floor() as u32) + 1;
                    if prayers < due && now - since < PRAY_S {
                        if let Some(p) = priest.and_then(|p| pos(p).map(|at| (p, at))) {
                            self.said.push((p.0, p.1, BarkLine::Prayer));
                        }
                        // A keen from the household now and then.
                        if let Some(k) = f
                            .walkers
                            .iter()
                            .filter(|w| matches!(w.1, Role::Kin(_)))
                            .nth(prayers as usize % f.kin().max(1))
                            && let Some(at) = pos(k.0)
                        {
                            self.said.push((k.0, at, BarkLine::Keen));
                        }
                        f.stage = Stage::AtGrave {
                            since,
                            prayers: due,
                        };
                    }
                    if now - since >= PRAY_S {
                        for b in f.bearers() {
                            self.triggers.push((b, "lower"));
                        }
                        let (at, dir) = f.way.at(f.way.len());
                        self.mounds.push((at, (-dir.x as f32).atan2(-dir.z as f32)));
                        events.push(StoryEvent {
                            kind: "buried".into(),
                            actor: priest,
                            target: None,
                            item: f.dead.clone(),
                            place: f.way.place.clone(),
                            amount: f.walkers.len() as f64,
                        });
                        f.coffin = Coffin::Gone;
                        ended.push(i);
                    }
                }
            }
        }
        for &i in ended.iter().rev() {
            let f = &self.funerals[i];
            self.left.extend(f.walkers.iter().map(|w| w.0));
            self.left.extend(f.bowing.iter().copied());
            if f.shown.is_none() {
                self.funerals.remove(i);
            }
        }
    }

    /// The coffins (and mounds) shown as the funerals want them.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        let wood = StandardMaterial::hex(0x5a3a22).with_roughness(0.7);
        let lid = StandardMaterial::hex(0x3a2414).with_roughness(0.6);
        let earth = StandardMaterial::hex(0x3e3022).with_roughness(0.95);
        let cross = StandardMaterial::hex(0x6a5038).with_roughness(0.8);
        for (at, yaw) in self.mounds.drain(..) {
            // The heaped earth, and a plain wooden cross at its head (the way the procession
            // came in, -Z in the mound's frame).
            let mound = commands
                .spawn((
                    Transform {
                        translation: at + DVec3::Y * 0.12,
                        rotation: Quat::from_rotation_y(yaw),
                        ..Default::default()
                    },
                    MeshRenderer::new(
                        Shape::Cuboid {
                            size: [0.95, 0.26, 2.05],
                        },
                        earth,
                    ),
                ))
                .id();
            for (size, y) in [([0.07, 0.95, 0.07], 0.35), ([0.5, 0.07, 0.07], 0.6)] {
                commands.spawn((
                    Transform::from_translation(DVec3::new(0.0, y, -1.12)),
                    MeshRenderer::new(Shape::Cuboid { size }, cross),
                    ChildOf(mound),
                ));
            }
        }
        let mut gone = Vec::new();
        for (i, f) in self.funerals.iter_mut().enumerate() {
            if f.shown.is_some_and(|s| s.0 == f.coffin) {
                continue;
            }
            if let Some((_, e)) = f.shown.take()
                && let Ok(mut ec) = commands.get_entity(e)
            {
                ec.despawn();
            }
            let place = match f.coffin {
                Coffin::Gone => {
                    gone.push(i);
                    continue;
                }
                Coffin::On { at, yaw } => Transform {
                    translation: at,
                    rotation: Quat::from_rotation_y(yaw),
                    ..Default::default()
                },
                // On the first bearer's shoulder (front left): its middle to the bearer's
                // right and behind, at shoulder height.
                Coffin::Carried(_) => {
                    Transform::from_translation(DVec3::new(BEAR_SIDE_M, SHOULDER_Y, BEAR_ALONG_M))
                }
            };
            let mut ec = commands.spawn((
                place,
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: [0.6, 0.4, 1.9],
                    },
                    wood,
                ),
            ));
            if let Coffin::Carried(b) = f.coffin {
                ec.insert(ChildOf(b));
            }
            let e = ec.id();
            commands.spawn((
                Transform::from_translation(DVec3::Y * 0.22),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: [0.66, 0.05, 1.98],
                    },
                    lid,
                ),
                ChildOf(e),
            ));
            f.shown = Some((f.coffin, e));
        }
        for &i in gone.iter().rev() {
            self.funerals.remove(i);
        }
        // Ended funerals whose coffin was never shown.
        self.funerals
            .retain(|f| !(f.coffin == Coffin::Gone && f.shown.is_none()));
    }

    /// Held on its place in a walking cortege: (where, the way it faces).
    pub(crate) fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, Vec3)> {
        let f = self
            .funerals
            .iter()
            .find(|f| f.walking() && f.role(who).is_some())?;
        let role = f.role(who)?;
        let (mid, dir) = f.middle();
        let at = f.place(role, mid, dir);
        // Only once it has fallen in (a late follower walks up first).
        (flat(at, pos) < IN_PLACE_M * 1.5).then_some((at, dir.as_vec3()))
    }
}

/// Sets the named poses on or off (only those that change).
fn poses(anim: Option<&mut AnimationParams>, poses: &[(&str, bool)]) {
    if let Some(an) = anim {
        for &(n, on) in poses {
            let v = if on { 1.0 } else { 0.0 };
            if an.values.get(n).copied().unwrap_or(0.0) != v {
                an.set(n, v);
            }
        }
    }
}

/// Off with every funeral pose.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(
        anim,
        &[
            ("carry_coffin", false),
            ("pray", false),
            ("mourn", false),
            ("bow", false),
        ],
    );
}

/// A part in a funeral, or bowing by the way.
pub(crate) fn funeral_want(
    fs: &Funerals,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let f = fs
        .funerals
        .iter()
        .find(|f| f.role(a.me).is_some() || f.bowing.contains(&a.me))?;
    let (mid, dir) = f.middle();
    let coffin = mid + DVec3::Y * 1.0;
    let want = |at: DVec3, face: DVec3, look: DVec3| Want {
        activity: Activity::Funeral,
        at: Some(at),
        facing: Some(face.normalize_or_zero().as_vec3()),
        look: Some(look),
        ..Default::default()
    };
    if f.bowing.contains(&a.me) {
        poses(anim, &[("bow", true)]);
        let face = DVec3::new(mid.x - a.pos.x, 0.0, mid.z - a.pos.z);
        return Some(want(a.target.unwrap_or(a.pos), face, coffin));
    }
    let role = f.role(a.me)?;
    let grave = f.at_grave();
    let bearer = matches!(role, Role::Bearer(_));
    poses(
        anim,
        &[
            ("carry_coffin", bearer && f.walking()),
            ("pray", grave && role == Role::Priest),
            ("mourn", grave && matches!(role, Role::Kin(_))),
            (
                "bow",
                grave && matches!(role, Role::Bearer(_) | Role::Follower(_)),
            ),
        ],
    );
    if grave {
        let (at, dir) = f.way.at(f.way.len());
        let place = f.round_grave(role, at, dir);
        let face = DVec3::new(at.x - place.x, 0.0, at.z - place.z);
        return Some(want(place, face, at + DVec3::Y * 0.3));
    }
    let place = f.place(role, mid, dir);
    Some(want(place, dir, place + dir * 6.0 + DVec3::Y * 1.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_is_walked_by_distance() {
        let way = Way {
            from: DVec3::ZERO,
            to: DVec3::new(10.0, 0.0, 10.0),
            grave: None,
            place: String::new(),
            points: vec![
                DVec3::ZERO,
                DVec3::new(10.0, 0.0, 0.0),
                DVec3::new(10.0, 0.0, 10.0),
            ],
        };
        assert!((way.len() - 20.0).abs() < 1e-9);
        let (p, d) = way.at(5.0);
        assert!(p.distance(DVec3::new(5.0, 0.0, 0.0)) < 1e-9 && d.x > 0.99);
        let (p, d) = way.at(15.0);
        assert!(p.distance(DVec3::new(10.0, 0.0, 5.0)) < 1e-9 && d.z > 0.99);
        let (p, _) = way.at(99.0);
        assert!(p.distance(way.to) < 1e-9);
    }
}
