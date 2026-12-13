//! Weddings: on the rest day's afternoon two of the town are wed at the church door before
//! their kin and neighbours, walk out between two rows of guests throwing grain over them, and
//! lead the wedding party through the streets to the green, where the town drinks their health
//! (and, the rest day's dance being on, dances).
//!
//! * **When.** A `wed` story event (actor and target the two) weds them now. Else, on the rest
//!   day after dinner ([`FROM_H`] to [`UNTIL_H`]), dry, the town holds one wedding: two grown
//!   folk at leisure, of different households, not wed already, picked by the day.
//! * **At the church door.** The vows were said at the church door, in the open, so all could
//!   witness them. The couple stand before the door ([`crate::funeral::DOOR_OUT_M`] out) facing
//!   each other, hands joined (param `hold_hands`); the priest in the doorway (param `pray`);
//!   the households and the neighbours in a half ring before them ([`RING_M`]). The priest
//!   asks each ([`BarkLine::Vows`]), each answers ([`BarkLine::IWill`]), a ring is given
//!   (trigger `give_ring`), the priest blesses them, and the guests cheer (trigger `cheer`,
//!   [`BarkLine::Hurrah`]). [`VOWS_S`] in all.
//! * **The grain.** The guests make two rows along the way out ([`AISLE_SIDE_M`] either side)
//!   and throw grain over the couple as they pass (trigger `throw`, [`Wedding::throws`]); each
//!   falls in behind once they are by.
//! * **Through the streets.** The couple lead, arm in arm, at a stroll ([`PACE_MPS`]), the
//!   guests behind in rows. Those at leisure by the way stop, face them and wave (param
//!   `wave`); some call out.
//! * **The green.** At the green (the dance's, [`crate::merry::greens`]), else the inn's door,
//!   else the church door again: the guests stand round the couple and drink their health
//!   (trigger `toast`, [`BarkLine::Toast`]) for [`FEAST_S`]; then everyone goes back to their
//!   afternoon, which on the rest day is the dance on that same green.
//!
//! Story words: `wedding` (actor and target the couple, place the church, amount the guests:
//! the bells), `wedded` (actor and target the couple, as the vows are made), `shower` (actor a
//! guest, target one of the couple, item `grain`), `feast` (place, amount the party).
//!
//! After the medieval English parish wedding: vows exchanged *in facie ecclesiae*, at the
//! church door before witnesses, the ring blessed and given, then a nuptial mass and the
//! wedding ale (Brooke, *The Medieval Idea of Marriage*, 1989; Hanawalt, *The Ties That Bound*,
//! 1986). The grain over the couple for plenty is the older custom the rice later took over.

use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};
use crate::funeral::{Mourner, Way};

/// The rest day's wedding begins between these hours (after dinner, before the dance is
/// over).
pub const FROM_H: f64 = 13.25;
pub const UNTIL_H: f64 = 15.0;
/// No two to wed when the town looked: it looks again this much later (s).
pub const LOOK_AGAIN_S: f64 = 20.0;
/// Guests come from this far (meters); this many at most, and a wedding needs this many.
pub const GATHER_M: f64 = 140.0;
pub const GUESTS_MOST: usize = 14;
pub const GUESTS_FEWEST: usize = 3;
/// At the door: the couple this far either side of the middle (meters), the priest this far
/// back toward the door.
pub const COUPLE_SIDE_M: f64 = 0.45;
pub const PRIEST_BACK_M: f64 = 1.1;
/// The guests' half ring before the door: its rows' radii, this many to a row.
pub const RING_M: [f64; 2] = [3.0, 4.1];
pub const RING_ROW: usize = 7;
/// In place within this (meters), or this long (s), and the vows begin.
pub const IN_PLACE_M: f64 = 1.2;
pub const ASSEMBLE_MOST_S: f64 = 75.0;
/// The vows: in all (s), and when each line is said (s after they begin).
pub const VOWS_S: f64 = 34.0;
pub const ASK_FIRST_S: f64 = 2.0;
pub const ANSWER_FIRST_S: f64 = 7.0;
pub const ASK_SECOND_S: f64 = 11.0;
pub const ANSWER_SECOND_S: f64 = 16.0;
pub const RING_S: f64 = 21.0;
pub const BLESS_S: f64 = 26.0;
/// The rows of guests along the way out: the first pair this far out (meters), each next pair
/// this much further, this far either side of the way.
pub const AISLE_FROM_M: f64 = 2.5;
pub const AISLE_GAP_M: f64 = 1.3;
pub const AISLE_SIDE_M: f64 = 1.4;
/// The couple wait this long (s) for the rows to form before they walk out.
pub const AISLE_WAIT_S: f64 = 8.0;
/// A guest throws while the couple are within this along the way of it (meters), a handful
/// every this often (s), at most this many; it falls in behind once they are this far past.
pub const THROW_M: f64 = 2.6;
pub const THROW_EVERY_S: f64 = 1.1;
pub const THROWS_MOST: u8 = 2;
pub const FALL_IN_M: f64 = 4.0;
/// A handful in the air this long (s), and kept this long after it lands (s).
pub const FLIGHT_S: f64 = 0.9;
pub const KEEP_S: f64 = 1.5;
/// A stroll (m/s); the couple side by side this far from the middle; the guests' first row
/// this far behind, each next row this much further, this many abreast this far apart
/// (meters).
pub const PACE_MPS: f64 = 0.9;
pub const ARM_M: f64 = 0.32;
pub const BEHIND_M: f64 = 2.0;
pub const ROW_M: f64 = 1.0;
pub const ABREAST: usize = 3;
pub const ABREAST_M: f64 = 0.85;
/// The street: those at leisure this near the couple (meters) stop and wave until they are
/// this far past; one in this many calls out.
pub const SEE_M: f64 = 18.0;
pub const PAST_M: f64 = 12.0;
pub const CALL_IN: u64 = 3;
/// The feast: the guests round the couple (radii, meters; this many to a row), and how long
/// (s).
pub const FEAST_RING_M: [f64; 2] = [2.4, 3.3];
pub const FEAST_ROW: usize = 9;
pub const FEAST_S: f64 = 45.0;
/// The toast, the cheers after it (s after the feast begins).
pub const TOAST_S: f64 = 3.0;
pub const FEAST_CHEER_S: f64 = 7.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn flat_dir(d: DVec3) -> DVec3 {
    DVec3::new(d.x, 0.0, d.z).normalize_or_zero()
}

/// Would `m` do to be wed (grown, not the priest, at leisure and calm)?
fn marriageable(m: &Mourner) -> bool {
    m.calm && m.at_leisure && !m.child && !m.elder && !m.priest
}

/// Of one household (sharing a household or a home)?
fn kin(a: &Mourner, b: &Mourner) -> bool {
    a.households.iter().any(|h| b.households.contains(h))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Priest,
    /// The first (0) or the second (1) of the couple.
    Couple(u8),
    /// A guest, in order (the households first).
    Guest(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    Gathering { since: f64 },
    Vows { since: f64, said: u8 },
    Walking { since: f64, s: f64 },
    Feast { since: f64, said: u8 },
}

/// A handful of grain thrown over the couple.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Toss {
    pub by: Entity,
    pub from: DVec3,
    pub to: DVec3,
    pub at: f64,
}

impl Toss {
    /// Where it is `t` (world clock) along its flight: thrown up and falling on them.
    pub fn position(&self, t: f64) -> DVec3 {
        let k = ((t - self.at) / FLIGHT_S).clamp(0.0, 1.0);
        let peak = self.from.y.max(self.to.y) + 1.1;
        let y = self.from.y * (1.0 - k) * (1.0 - 2.0 * k)
            + peak * 4.0 * k * (1.0 - k)
            + self.to.y * k * (2.0 * k - 1.0);
        let xz = self.from.lerp(self.to, k);
        DVec3::new(xz.x, y, xz.z)
    }
}

/// One wedding under way.
#[derive(Debug, Clone, PartialEq)]
pub struct Wedding {
    /// The couple's ids.
    pub ids: [String; 2],
    /// From before the church door to the green.
    pub way: Way,
    pub party: Vec<(Entity, Role)>,
    /// Stopped by the way and waving.
    waving: Vec<Entity>,
    /// Those who have seen them pass (stopped or not).
    passed: Vec<Entity>,
    /// Handfuls thrown, by guest.
    thrown: Vec<(Entity, u8, f64)>,
    stage: Stage,
}

impl Wedding {
    fn role(&self, who: Entity) -> Option<Role> {
        self.party.iter().find(|w| w.0 == who).map(|w| w.1)
    }

    /// The couple.
    pub fn couple(&self) -> Vec<Entity> {
        let mut c: Vec<(u8, Entity)> = self
            .party
            .iter()
            .filter_map(|w| match w.1 {
                Role::Couple(k) => Some((k, w.0)),
                _ => None,
            })
            .collect();
        c.sort();
        c.into_iter().map(|c| c.1).collect()
    }

    pub fn guests(&self) -> usize {
        self.party
            .iter()
            .filter(|w| matches!(w.1, Role::Guest(_)))
            .count()
    }

    pub fn vows(&self) -> bool {
        matches!(self.stage, Stage::Vows { .. })
    }

    pub fn walking(&self) -> bool {
        matches!(self.stage, Stage::Walking { .. })
    }

    pub fn feasting(&self) -> bool {
        matches!(self.stage, Stage::Feast { .. })
    }

    /// Who is stopped by the way, waving.
    pub fn waving(&self) -> &[Entity] {
        &self.waving
    }

    /// The door, the way out from it and its right.
    fn door(&self) -> (DVec3, DVec3, DVec3) {
        let (at, dir) = self.way.at(0.0);
        (at, dir, DVec3::new(-dir.z, 0.0, dir.x))
    }

    /// How far along the way the couple are (0 before they set off).
    fn along(&self) -> f64 {
        match self.stage {
            Stage::Gathering { .. } | Stage::Vows { .. } => 0.0,
            Stage::Walking { s, .. } => s,
            Stage::Feast { .. } => self.way.len(),
        }
    }

    /// A guest's place in the rows out of the door: (how far along, which side).
    fn aisle(&self, k: usize) -> (f64, f64) {
        let along = AISLE_FROM_M + (k / 2) as f64 * AISLE_GAP_M;
        let side = if k.is_multiple_of(2) { -1.0 } else { 1.0 };
        (along.min((self.way.len() - 1.0).max(0.5)), side)
    }

    /// Has the couple gone by guest `k`'s place in the rows?
    fn fallen_in(&self, k: usize) -> bool {
        match self.stage {
            Stage::Walking { s, .. } => s > self.aisle(k).0 + FALL_IN_M,
            Stage::Feast { .. } => true,
            _ => false,
        }
    }

    /// Where `role` stands now and the point it looks at, and the way it faces.
    fn place(&self, role: Role) -> (DVec3, DVec3, DVec3) {
        let (door, out, right) = self.door();
        let head = DVec3::Y * 1.5;
        match self.stage {
            Stage::Gathering { .. } | Stage::Vows { .. } => {
                let mid = door;
                match role {
                    Role::Priest => {
                        let at = mid - out * PRIEST_BACK_M;
                        (at, out, mid + head)
                    }
                    Role::Couple(k) => {
                        let side = if k == 0 { -1.0 } else { 1.0 };
                        let at = mid + right * side * COUPLE_SIDE_M;
                        (at, -right * side, mid + head)
                    }
                    Role::Guest(k) => {
                        let row = (k / RING_ROW) % 2;
                        let j = k % RING_ROW;
                        let a =
                            std::f64::consts::PI * (0.1 + 0.8 * (j as f64 + 0.5) / RING_ROW as f64);
                        let way = -right * a.cos() + out * a.sin();
                        let at = mid + way * RING_M[row];
                        (at, -way, mid + head)
                    }
                }
            }
            Stage::Walking { s, .. } => {
                let (mid, dir) = self.way.at(s);
                let side = DVec3::new(-dir.z, 0.0, dir.x);
                match role {
                    Role::Priest => (door - out * PRIEST_BACK_M, out, mid + head),
                    Role::Couple(k) => {
                        let sgn = if k == 0 { -1.0 } else { 1.0 };
                        let at = mid + side * sgn * ARM_M;
                        (at, dir, at + dir * 6.0 + head)
                    }
                    Role::Guest(k) if !self.fallen_in(k) => {
                        let (along, sgn) = self.aisle(k);
                        let (p, d) = self.way.at(along);
                        let r = DVec3::new(-d.z, 0.0, d.x);
                        let at = p + r * sgn * AISLE_SIDE_M;
                        (at, -r * sgn, mid + head)
                    }
                    Role::Guest(k) => {
                        let row = (k / ABREAST) as f64;
                        let col = (k % ABREAST) as f64 - (ABREAST as f64 - 1.0) * 0.5;
                        let at = mid - dir * (BEHIND_M + row * ROW_M) + side * col * ABREAST_M;
                        (at, dir, mid + head)
                    }
                }
            }
            Stage::Feast { .. } => {
                let (end, dir) = self.way.at(self.way.len());
                let side = DVec3::new(-dir.z, 0.0, dir.x);
                match role {
                    Role::Priest => (end, dir, end + head),
                    Role::Couple(k) => {
                        let sgn = if k == 0 { -1.0 } else { 1.0 };
                        let at = end + side * sgn * ARM_M;
                        // Facing back the way they came, to the guests.
                        (at, -dir, at - dir * 3.0 + head)
                    }
                    Role::Guest(k) => {
                        let row = (k / FEAST_ROW) % 2;
                        let n = FEAST_ROW as f64;
                        let a =
                            std::f64::consts::TAU * ((k % FEAST_ROW) as f64 + 0.5 * row as f64) / n;
                        let way = -dir * a.cos() + side * a.sin();
                        let at = end + way * FEAST_RING_M[row];
                        (at, -way, end + head)
                    }
                }
            }
        }
    }
}

/// The town's weddings.
#[derive(Resource, Debug, Default)]
pub struct Weddings {
    /// No weddings (tests and films that aren't about them).
    pub quiet: bool,
    /// `wed` story events heard: the two.
    pub(crate) heard: Vec<(Entity, Entity)>,
    /// Those wed, by id.
    wed: Vec<String>,
    /// The last day the town found a couple to wed.
    looked: Option<u64>,
    /// Found none: it looks again from then (world clock, s).
    retry_at: f64,
    weddings: Vec<Wedding>,
    /// Handfuls of grain in the air (and just landed).
    pub throws: Vec<Toss>,
    /// Lines this step: (speaker, at, line).
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    /// Animation triggers this step.
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    /// Whose poses to put down.
    left: Vec<Entity>,
}

impl Weddings {
    pub fn weddings(&self) -> &[Wedding] {
        &self.weddings
    }

    /// `who`'s part in a wedding, if any.
    pub fn role(&self, who: Entity) -> Option<Role> {
        self.weddings.iter().find_map(|w| w.role(who))
    }

    /// Stopped by the way, waving to a wedding party.
    pub fn waving(&self, who: Entity) -> bool {
        self.weddings.iter().any(|w| w.waving.contains(&who))
    }

    /// In a wedding party or waving to one.
    pub fn busy(&self, who: Entity) -> bool {
        self.role(who).is_some() || self.waving(who)
    }

    /// Wed (or being wed).
    pub fn wed(&self, id: &str) -> bool {
        self.wed.iter().any(|w| w == id)
    }

    /// Does the town look for a couple now (so `folk` should be gathered)?
    pub(crate) fn looking(&self, day: u64, weekday: u64, hour: f64, fair: bool, now: f64) -> bool {
        !self.heard.is_empty()
            || (!self.quiet
                && fair
                && now >= self.retry_at
                && weekday == crate::trades::REST_DAY as u64
                && (FROM_H..UNTIL_H).contains(&hour)
                && self.looked != Some(day)
                && self.weddings.is_empty())
    }

    /// The couples to wed now: those the game named, else the rest day's one.
    pub(crate) fn due(
        &mut self,
        folk: &[Mourner],
        day: u64,
        weekday: u64,
        hour: f64,
        fair: bool,
        now: f64,
    ) -> Vec<(Entity, Entity)> {
        let mut out: Vec<(Entity, Entity)> = std::mem::take(&mut self.heard)
            .into_iter()
            .filter(|(a, b)| a != b && !self.busy(*a) && !self.busy(*b))
            .collect();
        if self.quiet {
            return Vec::new();
        }
        if out.is_empty() && self.looking(day, weekday, hour, fair, now) {
            let free: Vec<&Mourner> = folk
                .iter()
                .filter(|m| marriageable(m) && !self.wed(&m.id) && !self.busy(m.who))
                .collect();
            let first = free
                .iter()
                .min_by_key(|m| mix((&m.id, day, "wed")))
                .copied();
            let second = first.and_then(|f| {
                free.iter()
                    .filter(|m| m.who != f.who && !kin(f, m))
                    .min_by_key(|m| mix((&m.id, day, "wed")))
                    .copied()
            });
            if let (Some(a), Some(b)) = (first, second) {
                out.push((a.who, b.who));
                self.looked = Some(day);
            } else {
                self.retry_at = now + LOOK_AGAIN_S;
            }
        }
        out
    }

    /// A wedding begins at the church door (`way.from`): the couple, the priest, and the guests
    /// (the households first) from `folk`. False if too few would come.
    pub(crate) fn begin(
        &mut self,
        couple: (Entity, Entity),
        way: Way,
        folk: &[Mourner],
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) -> bool {
        let of = |e: Entity| folk.iter().find(|m| m.who == e);
        let (Some(a), Some(b)) = (of(couple.0), of(couple.1)) else {
            return false;
        };
        let free = |m: &&Mourner| {
            m.calm
                && !self.busy(m.who)
                && m.who != a.who
                && m.who != b.who
                && flat(m.pos, way.from) < GATHER_M
        };
        let near =
            |x: &&Mourner, y: &&Mourner| flat(x.pos, way.from).total_cmp(&flat(y.pos, way.from));
        let priest = folk
            .iter()
            .filter(free)
            .filter(|m| m.priest)
            .min_by(near)
            .map(|m| m.who);
        let mut households: Vec<&Mourner> = folk
            .iter()
            .filter(free)
            .filter(|m| Some(m.who) != priest && (kin(m, a) || kin(m, b)))
            .collect();
        households.sort_by(near);
        let mut others: Vec<&Mourner> = folk
            .iter()
            .filter(free)
            .filter(|m| m.at_leisure && Some(m.who) != priest && !kin(m, a) && !kin(m, b))
            .collect();
        others.sort_by(near);
        let guests: Vec<Entity> = households
            .iter()
            .chain(others.iter())
            .map(|m| m.who)
            .take(GUESTS_MOST)
            .collect();
        if guests.len() < GUESTS_FEWEST {
            return false;
        }
        let mut party = vec![(a.who, Role::Couple(0)), (b.who, Role::Couple(1))];
        party.extend(priest.map(|p| (p, Role::Priest)));
        party.extend(guests.iter().enumerate().map(|(k, &g)| (g, Role::Guest(k))));
        events.push(StoryEvent {
            kind: "wedding".into(),
            actor: Some(a.who),
            target: Some(b.who),
            item: format!("{} {}", a.id, b.id),
            place: way.place.clone(),
            amount: guests.len() as f64,
        });
        self.wed.push(a.id.clone());
        self.wed.push(b.id.clone());
        self.weddings.push(Wedding {
            ids: [a.id.clone(), b.id.clone()],
            way,
            party,
            waving: Vec::new(),
            passed: Vec::new(),
            thrown: Vec::new(),
            stage: Stage::Gathering { since: now },
        });
        true
    }

    /// The step: gathering, the vows, the grain, the streets, the green.
    pub(crate) fn tend(
        &mut self,
        folk: &[Mourner],
        now: f64,
        dt: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.said.clear();
        self.triggers.clear();
        self.throws.retain(|t| now - t.at < FLIGHT_S + KEEP_S);
        if self.quiet {
            for w in self.weddings.drain(..) {
                self.left.extend(w.party.iter().map(|p| p.0));
                self.left.extend(w.waving);
            }
            return;
        }
        let pos = |who: Entity| folk.iter().find(|m| m.who == who).map(|m| m.pos);
        let mut ended = Vec::new();
        for (i, w) in self.weddings.iter_mut().enumerate() {
            w.party.retain(|p| folk.iter().any(|m| m.who == p.0));
            w.waving.retain(|b| folk.iter().any(|m| m.who == *b));
            let couple = w.couple();
            // Without the two of them there is no wedding.
            if couple.len() < 2 {
                ended.push(i);
                continue;
            }
            let priest = w.party.iter().find(|p| p.1 == Role::Priest).map(|p| p.0);
            let say = |said: &mut Vec<(Entity, DVec3, BarkLine)>, who: Option<Entity>, line| {
                if let Some(who) = who
                    && let Some(at) = pos(who)
                {
                    said.push((who, at, line));
                }
            };
            match w.stage {
                Stage::Gathering { since } => {
                    let ready = w
                        .party
                        .iter()
                        .filter(|p| matches!(p.1, Role::Couple(_) | Role::Priest))
                        .all(|p| pos(p.0).is_some_and(|at| flat(at, w.place(p.1).0) < IN_PLACE_M));
                    if ready || now - since > ASSEMBLE_MOST_S {
                        w.stage = Stage::Vows {
                            since: now,
                            said: 0,
                        };
                    }
                }
                Stage::Vows { since, said } => {
                    let t = now - since;
                    // The asking and the answering, the ring, the blessing, in order.
                    let lines = [
                        ASK_FIRST_S,
                        ANSWER_FIRST_S,
                        ASK_SECOND_S,
                        ANSWER_SECOND_S,
                        RING_S,
                        BLESS_S,
                    ];
                    let mut said = said;
                    while (said as usize) < lines.len() && t >= lines[said as usize] {
                        // Without a priest the two say their vows to each other.
                        let asker = |k: usize| priest.or(Some(couple[1 - k]));
                        match said {
                            0 => say(&mut self.said, asker(0), BarkLine::Vows),
                            1 => say(&mut self.said, Some(couple[0]), BarkLine::IWill),
                            2 => say(&mut self.said, asker(1), BarkLine::Vows),
                            3 => {
                                say(&mut self.said, Some(couple[1]), BarkLine::IWill);
                            }
                            4 => {
                                self.triggers.push((couple[0], "give_ring"));
                                events.push(StoryEvent {
                                    kind: "wedded".into(),
                                    actor: Some(couple[0]),
                                    target: Some(couple[1]),
                                    item: format!("{} {}", w.ids[0], w.ids[1]),
                                    place: w.way.place.clone(),
                                    amount: w.guests() as f64,
                                });
                            }
                            _ => {
                                say(&mut self.said, priest, BarkLine::Blessing);
                                for p in w.party.iter().filter(|p| matches!(p.1, Role::Guest(_))) {
                                    self.triggers.push((p.0, "cheer"));
                                }
                                for p in w
                                    .party
                                    .iter()
                                    .filter(|p| matches!(p.1, Role::Guest(_)))
                                    .take(3)
                                {
                                    say(&mut self.said, Some(p.0), BarkLine::Hurrah);
                                }
                            }
                        }
                        said += 1;
                    }
                    w.stage = Stage::Vows { since, said };
                    if t >= VOWS_S {
                        w.stage = Stage::Walking { since: now, s: 0.0 };
                        // The priest goes back to the church.
                        if let Some(p) = priest {
                            w.party.retain(|q| q.0 != p);
                            self.left.push(p);
                        }
                    }
                }
                Stage::Walking { since, s } => {
                    let len = w.way.len();
                    let s = if now - since < AISLE_WAIT_S {
                        s
                    } else {
                        (s + PACE_MPS * dt).min(len)
                    };
                    w.stage = Stage::Walking { since, s };
                    let (mid, dir) = w.way.at(s);
                    // The rows throw as the couple pass.
                    for p in w.party.iter() {
                        let Role::Guest(k) = p.1 else { continue };
                        if w.fallen_in(k) {
                            continue;
                        }
                        let (along, _) = w.aisle(k);
                        if (along - s).abs() > THROW_M {
                            continue;
                        }
                        let n = w.thrown.iter().position(|t| t.0 == p.0);
                        let (count, last) = n
                            .map(|n| (w.thrown[n].1, w.thrown[n].2))
                            .unwrap_or((0, f64::NEG_INFINITY));
                        if count >= THROWS_MOST || now - last < THROW_EVERY_S {
                            continue;
                        }
                        let Some(from) = pos(p.0) else { continue };
                        let at = couple[(count as usize + k) % 2];
                        let to = pos(at).unwrap_or(mid) + DVec3::Y * 1.7;
                        self.throws.push(Toss {
                            by: p.0,
                            from: from + DVec3::Y * 1.5,
                            to,
                            at: now,
                        });
                        self.triggers.push((p.0, "throw"));
                        events.push(StoryEvent {
                            kind: "shower".into(),
                            actor: Some(p.0),
                            target: Some(at),
                            item: "grain".into(),
                            place: w.way.place.clone(),
                            amount: 1.0,
                        });
                        match n {
                            Some(n) => w.thrown[n] = (p.0, count + 1, now),
                            None => w.thrown.push((p.0, 1, now)),
                        }
                    }
                    // The street stops and waves.
                    for m in folk {
                        if !m.at_leisure
                            || !m.calm
                            || w.passed.contains(&m.who)
                            || w.party.iter().any(|p| p.0 == m.who)
                            || flat(m.pos, mid) > SEE_M
                        {
                            continue;
                        }
                        w.passed.push(m.who);
                        w.waving.push(m.who);
                        if mix((&m.id, &w.ids, "call")).is_multiple_of(CALL_IN) {
                            self.said.push((m.who, m.pos, BarkLine::Hurrah));
                        }
                    }
                    let past: Vec<Entity> = w
                        .waving
                        .iter()
                        .copied()
                        .filter(|&b| {
                            pos(b).is_none_or(|p| (p - mid).dot(dir) < 0.0 && flat(p, mid) > PAST_M)
                        })
                        .collect();
                    w.waving.retain(|b| !past.contains(b));
                    self.left.extend(past);
                    if s >= len {
                        w.stage = Stage::Feast {
                            since: now,
                            said: 0,
                        };
                        self.left.append(&mut w.waving);
                        events.push(StoryEvent {
                            kind: "feast".into(),
                            actor: Some(couple[0]),
                            target: Some(couple[1]),
                            item: format!("{} {}", w.ids[0], w.ids[1]),
                            place: w.way.place.clone(),
                            amount: w.party.len() as f64,
                        });
                    }
                }
                Stage::Feast { since, said } => {
                    let t = now - since;
                    let guests: Vec<Entity> = w
                        .party
                        .iter()
                        .filter(|p| matches!(p.1, Role::Guest(_)))
                        .map(|p| p.0)
                        .collect();
                    let mut said = said;
                    if said == 0 && t >= TOAST_S {
                        for p in &w.party {
                            self.triggers.push((p.0, "toast"));
                        }
                        say(&mut self.said, guests.first().copied(), BarkLine::Toast);
                        said = 1;
                    }
                    if said == 1 && t >= FEAST_CHEER_S {
                        for &g in guests.iter().skip(1).take(3) {
                            say(&mut self.said, Some(g), BarkLine::Hurrah);
                        }
                        said = 2;
                    }
                    w.stage = Stage::Feast { since, said };
                    if t >= FEAST_S {
                        ended.push(i);
                    }
                }
            }
        }
        for &i in ended.iter().rev() {
            let w = self.weddings.remove(i);
            self.left.extend(w.party.iter().map(|p| p.0));
            self.left.extend(w.waving.iter().copied());
        }
    }

    /// Those whose poses to put down.
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// Held on its place walking with the party: (where, the way it faces). The couple, and
    /// the guests fallen in behind them.
    pub(crate) fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, Vec3)> {
        let w = self
            .weddings
            .iter()
            .find(|w| w.walking() && w.role(who).is_some())?;
        let role = w.role(who)?;
        match role {
            Role::Couple(_) => {}
            Role::Guest(k) if w.fallen_in(k) => {}
            _ => return None,
        }
        let (at, face, _) = w.place(role);
        (flat(at, pos) < IN_PLACE_M * 1.5).then_some((at, face.as_vec3()))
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

/// Off with every wedding pose.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(
        anim,
        &[
            ("hold_hands", false),
            ("arm_in_arm", false),
            ("pray", false),
            ("wave", false),
        ],
    );
}

/// A part in a wedding, or waving to one.
pub(crate) fn wedding_want(
    ws: &Weddings,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let w = ws
        .weddings
        .iter()
        .find(|w| w.role(a.me).is_some() || w.waving.contains(&a.me))?;
    let want = |at: DVec3, face: DVec3, look: DVec3| Want {
        activity: Activity::Wedding,
        at: Some(at),
        facing: Some(flat_dir(face).as_vec3()),
        look: Some(look),
        ..Default::default()
    };
    if w.waving.contains(&a.me) {
        poses(anim, &[("wave", true)]);
        let (mid, _) = w.way.at(w.along());
        return Some(want(
            a.target.unwrap_or(a.pos),
            mid - a.pos,
            mid + DVec3::Y * 1.5,
        ));
    }
    let role = w.role(a.me)?;
    let couple = matches!(role, Role::Couple(_));
    poses(
        anim,
        &[
            ("hold_hands", couple && (w.vows() || w.feasting())),
            ("arm_in_arm", couple && w.walking()),
            ("pray", role == Role::Priest && w.vows()),
        ],
    );
    let (at, face, look) = w.place(role);
    Some(want(at, face, look))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folk(id: &str, n: u32, house: &str) -> Mourner {
        Mourner {
            who: Entity::from_raw_u32(n).unwrap(),
            pos: DVec3::new(n as f64, 0.0, 0.0),
            id: id.into(),
            households: vec![house.into()],
            child: false,
            elder: false,
            priest: false,
            calm: true,
            at_leisure: true,
        }
    }

    #[test]
    fn the_rest_day_weds_two_of_different_houses_once() {
        let mut town = vec![
            folk("npc.a", 1, "household.a"),
            folk("npc.b", 2, "household.a"),
            folk("npc.c", 3, "household.c"),
            folk("npc.d", 4, "household.d"),
        ];
        town[3].child = true;
        let mut w = Weddings::default();
        let rest = crate::trades::REST_DAY as u64;
        assert!(
            w.due(&town, 6, rest, 12.0, true, 0.0).is_empty(),
            "not before dinner"
        );
        assert!(
            w.due(&town, 6, rest - 1, 14.0, true, 0.0).is_empty(),
            "not on a work day"
        );
        assert!(
            w.due(&town, 6, rest, 14.0, false, 0.0).is_empty(),
            "not in the rain"
        );
        let due = w.due(&town, 6, rest, 14.0, true, 0.0);
        assert_eq!(due.len(), 1);
        let (a, b) = due[0];
        let id = |e: Entity| town.iter().find(|m| m.who == e).unwrap();
        assert!(!kin(id(a), id(b)), "not of one household");
        assert!(!id(a).child && !id(b).child);
        assert!(
            w.due(&town, 6, rest, 14.5, true, 1.0).is_empty(),
            "once a day"
        );
    }

    #[test]
    fn grain_is_thrown_up_and_falls_on_them() {
        let t = Toss {
            by: Entity::from_raw_u32(1).unwrap(),
            from: DVec3::new(0.0, 1.5, 0.0),
            to: DVec3::new(2.0, 1.7, 0.0),
            at: 10.0,
        };
        assert!(t.position(10.0).distance(t.from) < 1e-9);
        assert!(t.position(10.0 + FLIGHT_S).distance(t.to) < 1e-9);
        assert!(
            t.position(10.0 + FLIGHT_S * 0.5).y > 2.5,
            "it goes up first"
        );
    }
}
