//! The rest day's dance on the green. On the rest day's afternoon, dry, the townsfolk with
//! nothing to do gather on the green (a `dance` spot the game puts down, else a yard named
//! for a green, else the market) and dance a ring dance round the piper, while the old and the
//! tired stand round and clap.
//!
//! * **The ring.** Up to [`MOST`] dancers hand in hand on a ring wide enough for them
//!   ([`SPACING_M`] apart, near enough to hold hands, at least [`MIN_R`]), facing in. The figure is the branle's: a
//!   double to the left (eight beats), a single back to the right (four), then in to the
//!   middle and back out (four), so the ring creeps round to the left ([`figure`]). Each step
//!   is a step and a close, on the beat ([`BEAT_S`]).
//! * **The piper** stands in the middle and plays (`pipe`), or just outside a ring too small
//!   for it ([`PIPER_IN_R`]); with no one to pipe, the first
//!   dancer leads the song (a carole: the leader sings, the ring answers).
//! * **Round about.** Those who don't dance stand in a looser ring outside ([`WATCH_GAP_M`]),
//!   face the dancers and clap (`clap`). A dancer dances a while ([`DANCE_S`]) and stands out
//!   to get its breath ([`REST_S`]); a watcher with breath steps into the ring when there is
//!   room.
//! * **Over.** The afternoon is over ([`TO_H`]), it rains, or too few are left: everyone goes
//!   back to their day (`dance_ends`).
//! * **Guests.** The game can put one of its own in the ring (the hero): [`Dances::guest`]
//!   each frame with where it is. A guest near a dance joins its ring as a dancer (in order
//!   round it by where it stands, counted in the ring's size) and stays until the game drops
//!   it ([`Dances::unguest`]); [`Dance::place_of`] gives its place and facing. The town never
//!   moves, poses or speaks for a guest, and a guest alone doesn't start a dance.
//!
//! After the carole and the branle of the late middle ages (Arbeau's *Orchésographie*, 1589,
//! for the branle double and simple; Mullally, *The Carole*, 2011): a closed ring hand in
//! hand moving to the left, the dances of holy-day afternoons on the green or the churchyard,
//! with a piper or the dancers' own song.

use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Around, Want};

/// The dance runs these hours of the rest day (by each one's own hour).
pub const FROM_H: f64 = 14.0;
pub const TO_H: f64 = 17.0;
/// Free folk this near the green come to it (m).
pub const GATHER_M: f64 = 70.0;
/// A dance needs this many dancers ...
pub const FEWEST: usize = 4;
/// ... and takes this many at most in the ring.
pub const MOST: usize = 12;
/// Hand in hand: this far apart round the ring, centre to centre (m; hands join within
/// about 1.2 m) ...
pub const SPACING_M: f64 = 1.1;
/// ... on a ring at least this wide (radius, m).
pub const MIN_R: f64 = 0.75;
/// The piper stands in the middle of a ring at least this wide (radius, m); in a smaller one
/// there is no room, and it stands just outside ([`PIPE_OUT_M`]).
pub const PIPER_IN_R: f64 = 1.6;
pub const PIPE_OUT_M: f64 = 1.2;
/// One beat (s): a step, or a close.
pub const BEAT_S: f64 = 0.5;
/// One step along the ring (m).
pub const STEP_M: f64 = 0.42;
/// In to the middle this far (m).
pub const IN_M: f64 = 0.8;
/// The onlookers stand this far outside the ring (m).
pub const WATCH_GAP_M: f64 = 2.4;
/// A dancer dances this long (s, give or take a third) ...
pub const DANCE_S: f64 = 150.0;
/// ... then stands out this long to get its breath (s).
pub const REST_S: f64 = 60.0;
/// Walking to the ring, a new mark only once its place is this far from the old (m).
pub const REGOAL_M: f64 = 1.5;
/// On its place in the ring within this, it is held there and steps with the ring (m).
pub const ON_RING_M: f64 = 1.2;

/// What one does at the dance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Dancer,
    Piper,
    Onlooker,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub who: Entity,
    pub part: Part,
    /// Since when it has had this part.
    pub since: f64,
    /// How long it dances before it stands out (s).
    pub stamina: f64,
    /// Where it is walking to (kept steady, see [`REGOAL_M`]).
    pub goal: Option<DVec3>,
}

/// A dance on a green.
#[derive(Debug, Clone, PartialEq)]
pub struct Dance {
    pub key: u64,
    /// The middle of the ring (feet), and the green's name.
    pub at: DVec3,
    pub place: String,
    pub since: f64,
    /// Where round the ring the first place is (radians, before the figure turns it).
    pub turn: f64,
    /// In the ring in order round it, the piper, the onlookers.
    pub members: Vec<Member>,
    /// The steps in to the middle so far (for the whoops and the leader's verses).
    pub figures: u64,
}

impl Dance {
    pub fn dancers(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|m| m.part == Part::Dancer)
    }

    /// The ring's radius for the dancers it has.
    pub fn radius(&self) -> f64 {
        // Neighbours SPACING_M apart across the chord (the hands join straight across).
        let n = self.dancers().count().max(3) as f64;
        (SPACING_M / (2.0 * (std::f64::consts::PI / n).sin())).max(MIN_R)
    }

    /// Where `who` should be at `now`, and the way it faces (the middle, for the ring and the
    /// onlookers; the ring for the piper).
    pub fn place_of(&self, who: Entity, now: f64) -> Option<(DVec3, Vec3)> {
        let m = self.members.iter().find(|m| m.who == who)?;
        let r = self.radius();
        let t = now - self.since;
        match m.part {
            Part::Dancer => {
                let n = self.dancers().count().max(1);
                let i = self.dancers().position(|d| d.who == who)?;
                let (arc, inward) = figure(t);
                let a = self.turn + std::f64::consts::TAU * i as f64 / n as f64 + arc * STEP_M / r;
                let out = DVec3::new(a.cos(), 0.0, a.sin());
                // In toward the middle, no further than leaves the ring shoulder to shoulder
                // (and clear of a piper there).
                let tight = 0.65 / (2.0 * (std::f64::consts::PI / n as f64).sin());
                let floor = if r >= PIPER_IN_R {
                    tight.max(0.8)
                } else {
                    tight
                };
                let deep = IN_M.min(r - floor).max(0.0);
                let at = self.at + out * (r - inward * deep);
                // Facing in, turned toward the way the ring steps (left is round the way the
                // angle grows).
                let going = figure(t + 0.1).0 - arc;
                let along = DVec3::new(-a.sin(), 0.0, a.cos()) * going.signum();
                let face = if going.abs() > 1e-4 {
                    (-out * 0.55 + along * 0.85).normalize()
                } else {
                    -out
                };
                Some((at, face.as_vec3()))
            }
            Part::Piper if r >= PIPER_IN_R => {
                // Turning slowly to play to each side of the ring.
                let a = t * 0.12;
                Some((self.at, Vec3::new(a.cos() as f32, 0.0, a.sin() as f32)))
            }
            Part::Piper => {
                // A small ring: just outside it, playing in.
                let a = (self.key % 61) as f64 / 61.0 * std::f64::consts::TAU;
                let out = DVec3::new(a.cos(), 0.0, a.sin());
                Some((self.at + out * (r + PIPE_OUT_M), (-out).as_vec3()))
            }
            Part::Onlooker => {
                let n = self
                    .members
                    .iter()
                    .filter(|m| m.part == Part::Onlooker)
                    .count()
                    .max(1);
                let i = self
                    .members
                    .iter()
                    .filter(|m| m.part == Part::Onlooker)
                    .position(|o| o.who == who)?;
                // Spread round, half a place off the dancers, a little in and out.
                let a = std::f64::consts::TAU
                    * ((i as f64 + 0.5) / n as f64 + (self.key % 97) as f64 / 97.0);
                let out = DVec3::new(a.cos(), 0.0, a.sin());
                let wobble = 0.35 * (((self.key ^ i as u64) % 3) as f64 - 1.0);
                Some((self.at + out * (r + WATCH_GAP_M + wobble), (-out).as_vec3()))
            }
        }
    }
}

/// The branle's figure at `t` seconds into the dance: how far round to the left the ring has
/// gone (steps, all the figures so far), and how far in it is (0 out, 1 in). Sixteen beats a
/// figure: a double left (eight beats, four steps each a step and a close), a single right
/// (four beats, two steps), in and out (four beats).
pub fn figure(t: f64) -> (f64, f64) {
    let beats = (t / BEAT_S).max(0.0);
    let n = (beats / 16.0).floor();
    let b = beats - n * 16.0;
    // A step and its close: the foot travels on the step, rests on the close.
    let stepping = |x: f64| {
        let k = x.floor();
        let f = x - k;
        let step = (k / 2.0).floor();
        if (k as i64) % 2 == 0 {
            step + smooth(f)
        } else {
            step + 1.0
        }
    };
    let (arc, inward) = if b < 8.0 {
        (stepping(b), 0.0)
    } else if b < 12.0 {
        (4.0 - stepping(b - 8.0), 0.0)
    } else {
        let f = (b - 12.0) / 2.0;
        (
            2.0,
            if f < 1.0 {
                smooth(f)
            } else {
                1.0 - smooth(f - 1.0)
            },
        )
    };
    // Each figure nets two steps to the left.
    (n * 2.0 + arc, inward)
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The dances going on.
#[derive(Resource, Debug, Default, Clone)]
pub struct Dances {
    /// No dancing (films, tests that aren't about it).
    pub quiet: bool,
    pub dances: Vec<Dance>,
    next_key: u64,
    /// Those whose `dance`, `pipe` or `clap` is set, to be let go when they leave.
    pub(crate) posed: Vec<Entity>,
    /// The game's own in the ring, and where each is ([`Dances::guest`]).
    pub guests: Vec<(Entity, DVec3)>,
}

impl Dances {
    /// Put `who` (not one of the townsfolk: the hero) in the ring of a dance near `pos`, or
    /// keep it there: call each frame with where it is. The game moves and poses it.
    pub fn guest(&mut self, who: Entity, pos: DVec3) {
        match self.guests.iter_mut().find(|g| g.0 == who) {
            Some(g) => g.1 = pos,
            None => self.guests.push((who, pos)),
        }
    }

    /// Take `who` out of the ring: it leaves at the next step.
    pub fn unguest(&mut self, who: Entity) {
        self.guests.retain(|g| g.0 != who);
    }

    pub fn of(&self, who: Entity) -> Option<&Dance> {
        self.dances
            .iter()
            .find(|d| d.members.iter().any(|m| m.who == who))
    }

    /// Those posed for the dance who are no longer at one (to stop their dancing, piping
    /// and clapping).
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        let dances = &self.dances;
        let (stay, gone): (Vec<Entity>, Vec<Entity>) = std::mem::take(&mut self.posed)
            .into_iter()
            .partition(|e| dances.iter().any(|d| d.members.iter().any(|m| m.who == *e)));
        self.posed = stay;
        gone
    }

    /// Where a dancer (or the piper) is held now and the way it faces, once it is on its place;
    /// and whether it steps there (a dancer does; the piper only turns).
    pub(crate) fn on_ring(&self, who: Entity, pos: DVec3, now: f64) -> Option<(DVec3, Vec3, bool)> {
        let d = self.of(who)?;
        let part = d.members.iter().find(|m| m.who == who)?.part;
        if part == Part::Onlooker {
            return None;
        }
        let (at, face) = d.place_of(who, now)?;
        (DVec2::new(at.x - pos.x, at.z - pos.z).length() < ON_RING_M).then_some((
            at,
            face,
            part == Part::Dancer,
        ))
    }
}

/// The spot kind a game puts down where the town dances (the green, the maypole).
pub fn dance_kind() -> engine_world::SpotKind {
    engine_world::SpotKind::Other(DANCE.into())
}

/// Its name.
pub const DANCE: &str = "dance";

/// Where the town dances: the `dance` spots, else the middle of each open yard named for a
/// green, else of the market (feet on the ground).
pub(crate) fn greens(
    spots: impl Iterator<Item = DVec3>,
    indoors: Option<&engine_world::Indoors>,
    ground: &dyn Fn(DVec3) -> Option<f64>,
) -> Vec<(DVec3, String)> {
    let mut out: Vec<(DVec3, String)> = spots.map(|p| (p, DANCE.to_string())).collect();
    if !out.is_empty() {
        return out;
    }
    let Some(ind) = indoors else {
        return out;
    };
    for want in [
        &(|n: &str| n.contains("green")) as &dyn Fn(&str) -> bool,
        &|n: &str| n == crate::trades::MARKET_ROOM,
    ] {
        for r in ind.rooms.iter().filter(|r| !r.indoor && want(&r.name)) {
            let c = r.to_local.inverse().translation;
            let c = DVec3::new(c.x, ground(c).unwrap_or(c.y), c.z);
            out.push((c, r.name.clone()));
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

/// Is it the dance's hours for `who`: the rest day's afternoon by its own hour, with nothing
/// to do (its day says wander)?
pub(crate) fn dance_hours(who: &crate::days::Resident, hour: f64, day: u64, weekday: u64) -> bool {
    weekday == crate::trades::REST_DAY as u64
        && (FROM_H..TO_H).contains(&who.own_hour(hour, day))
        && who
            .block_for(hour, day, weekday)
            .is_some_and(|b| who.schedule.blocks[b].activity == Activity::Wander)
}

/// Would `who` rather look on than dance today: the old and the priest always, the shy one
/// day in five.
pub(crate) fn looks_on(who: &crate::days::Resident, day: u64) -> bool {
    who.groups
        .iter()
        .any(|g| g == "trade.elder" || g == "trade.priest")
        || crate::errands::mix((&who.id, day, "shy")).is_multiple_of(5)
}

/// A green to dance on: someone free (its position) picks the nearest green to it.
pub(crate) fn green_near(greens: &[(DVec3, String)], pos: DVec3) -> Option<&(DVec3, String)> {
    greens
        .iter()
        .filter(|g| flat(g.0, pos) <= GATHER_M)
        .min_by(|a, b| flat(a.0, pos).total_cmp(&flat(b.0, pos)))
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// Who is free to come, by entity: where it is, whether it would rather look on (the old),
/// and its id.
#[derive(Clone)]
pub(crate) struct Free {
    pub who: Entity,
    pub pos: DVec3,
    pub looks_on: bool,
    pub id: String,
}

/// Form, fill and end the dances; who dances, who pipes, who looks on.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_dances(
    d: &mut Dances,
    free: &[Free],
    greens: &[(DVec3, String)],
    day: u64,
    now: f64,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) {
    if d.quiet {
        d.dances.clear();
        return;
    }
    // The game's guests, free to dance.
    let guests: Vec<Entity> = d.guests.iter().map(|g| g.0).collect();
    let is_guest = |e: Entity| guests.contains(&e);
    let all: Vec<Free> = free
        .iter()
        .filter(|f| !is_guest(f.who))
        .cloned()
        .chain(d.guests.iter().map(|&(who, pos)| Free {
            who,
            pos,
            looks_on: false,
            id: "guest".into(),
        }))
        .collect();
    let free = all.as_slice();
    let is_free = |e: Entity| free.iter().find(|f| f.who == e);
    // Those called away leave; a dance with too few dancers and no one to fill it is over.
    for dance in &mut d.dances {
        dance.members.retain(|m| is_free(m.who).is_some());
    }
    d.dances.retain(|dance| {
        let left = dance
            .members
            .iter()
            .filter(|m| m.part != Part::Onlooker || now - m.since >= REST_S)
            .count();
        let over = left < FEWEST;
        if over {
            events.push(StoryEvent {
                kind: "dance_ends".into(),
                item: dance.place.clone(),
                place: dance.place.clone(),
                ..Default::default()
            });
        }
        !over
    });
    // A new dance on a green with enough free folk about it.
    for g in greens {
        if d.dances.iter().any(|x| flat(x.at, g.0) < 1.0) {
            continue;
        }
        let near: Vec<&Free> = free
            .iter()
            .filter(|f| {
                green_near(greens, f.pos).is_some_and(|n| flat(n.0, g.0) < 1.0)
                    && d.of(f.who).is_none()
                    && !is_guest(f.who)
            })
            .collect();
        if near.iter().filter(|f| !f.looks_on).count() < FEWEST {
            continue;
        }
        d.next_key += 1;
        let key = crate::errands::mix((&g.1, day, d.next_key));
        // The piper: one of the old if any look on, else the one the day picks.
        let piper = near
            .iter()
            .filter(|f| f.looks_on)
            .chain(near.iter())
            .min_by_key(|f| crate::errands::mix((&f.id, day, "pipe")))
            .map(|f| f.who);
        let mut members = Vec::new();
        if let Some(p) = piper {
            members.push(Member {
                who: p,
                part: Part::Piper,
                since: now,
                stamina: f64::INFINITY,
                goal: None,
            });
        }
        let dance = Dance {
            key,
            at: g.0,
            place: g.1.clone(),
            since: now,
            turn: 0.0,
            members,
            figures: 0,
        };
        events.push(StoryEvent {
            kind: "dance".into(),
            actor: piper,
            item: g.1.clone(),
            place: g.1.clone(),
            ..Default::default()
        });
        if let Some(p) = piper {
            let at = near.iter().find(|f| f.who == p).map_or(g.0, |f| f.pos);
            barks.say_quietly(now, p, BarkLine::StrikeUp, at);
        }
        d.dances.push(dance);
    }
    // Free folk near a dance join it: in the ring while there is room, else looking on.
    for f in free {
        if d.of(f.who).is_some() {
            continue;
        }
        let Some(dance) = d
            .dances
            .iter_mut()
            .find(|x| green_near(greens, f.pos).is_some_and(|n| flat(n.0, x.at) < 1.0))
        else {
            continue;
        };
        let ring = dance.dancers().count();
        let part = if !f.looks_on && ring < MOST {
            Part::Dancer
        } else {
            Part::Onlooker
        };
        let u = (crate::errands::mix((&f.id, day, "stamina")) >> 11) as f64 / (1u64 << 53) as f64;
        dance.members.push(Member {
            who: f.who,
            part,
            since: if part == Part::Onlooker && !f.looks_on {
                now - REST_S
            } else {
                now
            },
            // (A guest dances until the game takes it out.)
            stamina: if is_guest(f.who) {
                f64::INFINITY
            } else {
                DANCE_S * (0.67 + 0.67 * u)
            },
            goal: None,
        });
        if part == Part::Dancer {
            place_in_ring(dance, free, now);
        }
    }
    // Tired dancers stand out; rested onlookers who would dance step in.
    for dance in &mut d.dances {
        let mut changed = false;
        let ring = dance.dancers().count();
        let mut out_one = false;
        for m in &mut dance.members {
            if m.part == Part::Dancer && now - m.since > m.stamina && ring > FEWEST && !out_one {
                m.part = Part::Onlooker;
                m.since = now;
                m.goal = None;
                out_one = true;
                changed = true;
            }
        }
        let ring = dance.dancers().count();
        if ring < MOST
            && let Some(m) = dance.members.iter_mut().find(|m| {
                m.part == Part::Onlooker
                    && now - m.since >= REST_S
                    && free.iter().any(|f| f.who == m.who && !f.looks_on)
            })
        {
            m.part = Part::Dancer;
            m.since = now;
            m.goal = None;
            changed = true;
        }
        if changed {
            place_in_ring(dance, free, now);
        }
        // A whoop on the way in, now and then; the leader's verse when there's no piper.
        // (Counted by the steps in: the twelfth beat of each figure.)
        let beats = (now - dance.since) / BEAT_S;
        let figures = if beats < 12.0 {
            0
        } else {
            ((beats - 12.0) / 16.0).floor() as u64 + 1
        };
        if figures != dance.figures {
            dance.figures = figures;
            let ds: Vec<Entity> = dance
                .dancers()
                .map(|m| m.who)
                .filter(|&e| !is_guest(e))
                .collect();
            if !ds.is_empty() {
                let h = crate::errands::mix((dance.key, figures));
                if !dance.members.iter().any(|m| m.part == Part::Piper) {
                    let at = free
                        .iter()
                        .find(|f| f.who == ds[0])
                        .map_or(dance.at, |f| f.pos);
                    barks.say_quietly(now, ds[0], BarkLine::Carol, at);
                } else if h % 3 == 0 {
                    let w = ds[(h >> 8) as usize % ds.len()];
                    let at = free.iter().find(|f| f.who == w).map_or(dance.at, |f| f.pos);
                    barks.say_quietly(now, w, BarkLine::Whoop, at);
                }
            }
        }
    }
}

/// Put the ring in order round the middle by where each dancer is now, so no one has to cross
/// the ring to get to its place.
fn place_in_ring(dance: &mut Dance, free: &[Free], now: f64) {
    let at = dance.at;
    let angle = |e: Entity| {
        free.iter()
            .find(|f| f.who == e)
            .map_or(0.0, |f| (f.pos.z - at.z).atan2(f.pos.x - at.x))
    };
    let (mut ring, rest): (Vec<Member>, Vec<Member>) = std::mem::take(&mut dance.members)
        .into_iter()
        .partition(|m| m.part == Part::Dancer);
    ring.sort_by(|a, b| angle(a.who).total_cmp(&angle(b.who)));
    for m in &mut ring {
        m.goal = None;
    }
    // The first place where the first of them stands (the ring turned so far taken off), so
    // each has the least way to go: the places are spread evenly from there.
    let n = ring.len().max(1) as f64;
    let first = ring.first().map_or(0.0, |m| angle(m.who));
    let mean_off = ring
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let want = first + std::f64::consts::TAU * i as f64 / n;
            let d = angle(m.who) - want;
            d.sin().atan2(d.cos())
        })
        .sum::<f64>()
        / n;
    dance.members = ring;
    dance.members.extend(rest);
    let r = dance.radius();
    dance.turn = first + mean_off - figure(now - dance.since).0 * STEP_M / r;
}

/// What a member of a dance wants this step: its place, facing in, and its pose.
pub(crate) fn dance_want(
    d: &mut Dances,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let now = a.now;
    let dance = d
        .dances
        .iter_mut()
        .find(|x| x.members.iter().any(|m| m.who == a.me))?;
    let (place, face) = dance.place_of(a.me, now)?;
    let centre = dance.at;
    let m = dance.members.iter_mut().find(|m| m.who == a.me)?;
    let part = m.part;
    // Walking there: a steady mark, kept while the ring turns under it.
    let goal = match m.goal {
        Some(g) if flat(g, place) < REGOAL_M || flat(a.pos, place) < ON_RING_M => g,
        _ => place,
    };
    m.goal = Some(goal);
    let on = flat(a.pos, place) < ON_RING_M * 2.0;
    if let Some(an) = anim {
        for (name, want) in [
            ("dance", part == Part::Dancer && on),
            ("pipe", part == Part::Piper && on),
            ("clap", part == Part::Onlooker && on),
        ] {
            let v = if want { 1.0 } else { 0.0 };
            if an.values.get(name).copied().unwrap_or(0.0) != v {
                an.set(name, v);
            }
        }
    }
    if !d.posed.contains(&a.me) {
        d.posed.push(a.me);
    }
    Some(Want {
        activity: Activity::Dance,
        at: Some(goal),
        facing: Some(face),
        look: Some(if part == Part::Piper {
            a.pos + face.as_dvec3() * 4.0 + DVec3::Y * 1.5
        } else {
            centre + DVec3::Y * 1.5
        }),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_branle_goes_left_two_and_comes_back_one_then_in_and_out() {
        // A double left: four steps by beat eight.
        assert!((figure(8.0 * BEAT_S).0 - 4.0).abs() < 1e-9);
        // A single right: back two by beat twelve.
        assert!((figure(12.0 * BEAT_S).0 - 2.0).abs() < 1e-9);
        // In at beat fourteen, out again by sixteen.
        assert!((figure(14.0 * BEAT_S).1 - 1.0).abs() < 1e-9);
        assert!(figure(15.99 * BEAT_S).1 < 0.01);
        // Each figure nets two to the left, and the ring never jumps.
        assert!((figure(16.0 * BEAT_S).0 - 2.0).abs() < 1e-9);
        let mut last = figure(0.0);
        for k in 1..2000 {
            let f = figure(k as f64 * 0.01);
            assert!(
                (f.0 - last.0).abs() < 0.05 && (f.1 - last.1).abs() < 0.05,
                "{k}"
            );
            last = f;
        }
    }

    #[test]
    fn the_ring_is_wide_enough_for_its_dancers() {
        let mut dance = Dance {
            key: 1,
            at: DVec3::ZERO,
            place: "green".into(),
            since: 0.0,
            turn: 0.0,
            members: Vec::new(),
            figures: 0,
        };
        for k in 0..12 {
            dance.members.push(Member {
                who: Entity::from_raw_u32(k + 1).unwrap(),
                part: Part::Dancer,
                since: 0.0,
                stamina: 100.0,
                goal: None,
            });
        }
        let r = dance.radius();
        assert!(r >= MIN_R);
        let a = dance.place_of(dance.members[0].who, 0.0).unwrap().0;
        let b = dance.place_of(dance.members[1].who, 0.0).unwrap().0;
        assert!((a.distance(b) - SPACING_M).abs() < 0.1, "{}", a.distance(b));
    }
}
