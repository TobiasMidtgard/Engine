//! Children at play. The children of a town who are out and about at the same time (their
//! day's free hours, out of doors, dry) find each other and play: tag, then hide and seek, then
//! tag again.
//!
//! * **Tag.** One is "it" ([`Game::it`]). It stands and counts to three ([`FREEZE_S`]), then
//!   runs after the nearest of the others; they run from it once it comes near ([`FLEE_M`]),
//!   each turning off its own way and keeping to the playing ground ([`PLAY_R`]), and dance
//!   about out of reach when it is far. Touched ([`TAG_M`]), that one is it ("You're it!",
//!   `tagged`); no tagging straight back ([`NO_BACK_S`]).
//! * **Hide and seek.** The seeker stands at the base with its back turned and counts
//!   ([`COUNT_S`]) while the others run and hide: hiding places the game marks (`hide`), or
//!   round a corner out of the base's sight ([`HIDE_M`]). "Ready or not, here I come!": it
//!   goes round the likely places, nearest first, and whoever it sees ([`SEE_M`], or close by
//!   any way) is found ("Found you!", `found_you`) and runs back to the base. All found, or
//!   [`SEEK_S`] up ("Come out, come out!"), the first found seeks next.
//! * **Called in.** A meal, the rain, a fright, a hue: the game breaks up; one left alone
//!   goes back to its day.
//!
//! After Iona and Peter Opie, *Children's Games in Street and Playground* (1969): tag ("he",
//! "it") with its counting, its "no returns" and its dodging, and hide and seek with its
//! counting at the "den" and the first found seeking next; groups of three to six of an age,
//! close to home.

use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Around, Resident, Want};
use crate::world_model::Sight;

/// Children about this near each other play together (m) ...
pub const GATHER_M: f64 = 45.0;
/// ... this many at most.
pub const MOST: usize = 6;
/// The playing ground for tag: this far from the middle (m).
pub const PLAY_R: f64 = 8.0;
/// Runners run from "it" once it is this near (m) ...
pub const FLEE_M: f64 = 6.0;
/// ... and it touches them this near (m).
pub const TAG_M: f64 = 0.9;
/// A chase this long, and the reach grows to [`TAG_LONG_M`] (one gets tired) (s).
pub const LONG_CHASE_S: f64 = 12.0;
pub const TAG_LONG_M: f64 = 1.4;
/// Chased this long, a runner tires and slows to a walk (s).
pub const TIRE_S: f64 = 6.0;
/// The new "it" counts to three (s).
pub const FREEZE_S: f64 = 1.5;
/// No tagging straight back the one who tagged you (s).
pub const NO_BACK_S: f64 = 4.0;
/// A game of tag lasts this long (s), then hide and seek.
pub const TAG_S: f64 = 100.0;
/// The seeker counts this long (s).
pub const COUNT_S: f64 = 12.0;
/// Hiding places this far from the base (m).
pub const HIDE_M: [f64; 2] = [6.0, 18.0];
/// The seeker sees a hider this far in front (m) ...
pub const SEE_M: f64 = 14.0;
/// ... or this near any way (m).
pub const NEAR_M: f64 = 2.0;
/// The seeker gives up after this long (s): "Come out, come out!".
pub const SEEK_S: f64 = 75.0;
/// A new mark only once it is this far from the old (m).
pub const REGOAL_M: f64 = 1.2;
/// Rounds of hide and seek before tag again.
pub const HIDE_ROUNDS: u8 = 2;

/// What they are playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Tag,
    HideAndSeek,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Tag => "tag",
            Kind::HideAndSeek => "hide_and_seek",
        }
    }
}

/// A game of children.
#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub key: u64,
    pub kind: Kind,
    pub kids: Vec<Entity>,
    /// The middle of the playing ground, the base for hide and seek.
    pub base: DVec3,
    /// "It": the chaser, or the seeker.
    pub it: Entity,
    /// When this game (or round) began.
    pub since: f64,
    /// Tag: it stands counting to three until then; whom it may not tag back yet.
    pub frozen_until: f64,
    pub no_back: Option<(Entity, f64)>,
    /// Tag: when it began chasing this one.
    pub chasing: Option<(Entity, f64)>,
    pub tags: u32,
    /// Hide and seek: each hider's place; the places looked at; found, in order.
    pub hiding: Vec<(Entity, DVec3)>,
    pub looked: Vec<DVec3>,
    pub found: Vec<Entity>,
    pub rounds: u8,
    /// The way the seeker faces while it counts.
    pub back_to: Vec3,
    pub called: bool,
    /// Where each is making for: kept until the new mark is [`REGOAL_M`] off it, so a path
    /// once set is walked rather than asked for again every step.
    pub goals: Vec<(Entity, DVec3)>,
}

impl Game {
    /// Hide and seek: still counting.
    pub fn counting(&self, now: f64) -> bool {
        self.kind == Kind::HideAndSeek && now < self.since + COUNT_S
    }
}

/// The children's games.
#[derive(Resource, Debug, Default, Clone)]
pub struct Plays {
    /// No games (films, tests that aren't about play).
    pub quiet: bool,
    pub games: Vec<Game>,
    next_key: u64,
}

impl Plays {
    pub fn of(&self, kid: Entity) -> Option<&Game> {
        self.games.iter().find(|g| g.kids.contains(&kid))
    }
}

/// Is this resident a child?
pub fn child(who: &Resident) -> bool {
    who.groups
        .iter()
        .any(|g| g.split(['.', '_', '-', ' ']).any(|p| p == "child"))
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn unit(h: u64) -> f64 {
    (h % 10_000) as f64 / 10_000.0
}

fn turn(v: DVec3, ang: f64) -> DVec3 {
    let (s, c) = ang.sin_cos();
    DVec3::new(v.x * c - v.z * s, 0.0, v.x * s + v.z * c)
}

/// Places to hide round `base`: the game's hiding places, then points round it the base can't
/// see.
fn hiding_places(
    base: DVec3,
    hides: &[(DVec3, String)],
    sight: &Sight,
    sheltered: &dyn Fn(DVec3) -> bool,
    key: u64,
) -> Vec<DVec3> {
    let eye = base + DVec3::Y * 1.3;
    let mut out: Vec<DVec3> = hides
        .iter()
        .map(|h| h.0)
        .filter(|&p| (HIDE_M[0]..=HIDE_M[1]).contains(&flat(p, base)))
        .collect();
    for ring in [9.0, 13.0, 17.0] {
        for k in 0..12 {
            let a = (k as f64 + unit(key ^ k) * 0.6) * std::f64::consts::TAU / 12.0;
            let p = base + DVec3::new(a.cos(), 0.0, a.sin()) * ring;
            if !sheltered(p + DVec3::Y)
                && !sight.clear(eye, p + DVec3::Y * 0.8, &[])
                && out.iter().all(|q| flat(*q, p) > 2.5)
            {
                out.push(p);
            }
        }
    }
    out
}

/// The children find each other and play; who is it, who is tagged, who is found.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_play(
    p: &mut Plays,
    residents: &Query<crate::days::ResidentItem, Without<crate::dead::Dead>>,
    free: &dyn Fn(Entity, &Resident, &crate::days::ResidentState) -> bool,
    hides: &[(DVec3, String)],
    sight: &Sight,
    sheltered: &dyn Fn(DVec3) -> bool,
    now: f64,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) {
    if p.quiet {
        p.games.clear();
        return;
    }
    // Who may play: children with free time, out of doors.
    let kids: Vec<(Entity, DVec3, Vec3, String)> = residents
        .iter()
        .filter(|i| {
            child(i.1)
                && !i.8
                && i.9.is_none_or(|n| !n.active)
                && i.10.is_none()
                && free(i.0, i.1, i.2)
                && !sheltered(i.3.translation + DVec3::Y)
        })
        .map(|i| {
            (
                i.0,
                i.3.translation,
                (i.3.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero(),
                i.1.id.clone(),
            )
        })
        .collect();
    let at = |e: Entity| kids.iter().find(|k| k.0 == e);
    // Called in: those no longer free leave; a game of one is over.
    for g in &mut p.games {
        g.kids.retain(|&k| at(k).is_some());
        g.hiding.retain(|h| g.kids.contains(&h.0));
        g.found.retain(|f| g.kids.contains(f));
    }
    p.games.retain(|g| g.kids.len() >= 2);
    // A new game for children about together, or one joins a game near it.
    for (e, pos, _, _) in &kids {
        if p.games.iter().any(|g| g.kids.contains(e)) {
            continue;
        }
        if let Some(g) = p
            .games
            .iter_mut()
            .find(|g| g.kids.len() < MOST && flat(g.base, *pos) <= GATHER_M)
        {
            g.kids.push(*e);
            continue;
        }
        let mates: Vec<Entity> = kids
            .iter()
            .filter(|k| {
                k.0 != *e
                    && flat(k.1, *pos) <= GATHER_M
                    && !p.games.iter().any(|g| g.kids.contains(&k.0))
            })
            .map(|k| k.0)
            .take(MOST - 1)
            .collect();
        if mates.is_empty() {
            continue;
        }
        let mut members = vec![*e];
        members.extend(mates);
        // The playing ground: between them, out of doors.
        let mid = members
            .iter()
            .filter_map(|m| at(*m))
            .fold(DVec3::ZERO, |s, k| s + k.1)
            / members.len() as f64;
        let base = if sheltered(mid + DVec3::Y) { *pos } else { mid };
        p.next_key += 1;
        let key = p.next_key;
        let it = members[(key as usize) % members.len()];
        events.push(StoryEvent {
            kind: "play".into(),
            actor: None,
            target: Some(it),
            item: Kind::Tag.name().into(),
            place: String::new(),
            amount: members.len() as f64,
        });
        p.games.push(Game {
            key,
            kind: Kind::Tag,
            kids: members,
            base,
            it,
            since: now,
            frozen_until: now + FREEZE_S,
            no_back: None,
            chasing: None,
            tags: 0,
            hiding: Vec::new(),
            looked: Vec::new(),
            found: Vec::new(),
            rounds: 0,
            back_to: Vec3::Z,
            called: false,
            goals: Vec::new(),
        });
    }
    for g in &mut p.games {
        if !g.kids.contains(&g.it) {
            g.it = g.kids[0];
            g.frozen_until = now + FREEZE_S;
        }
        let Some(&(_, itp, itf, _)) = at(g.it) else {
            continue;
        };
        match g.kind {
            Kind::Tag => {
                if now >= g.frozen_until {
                    let long = g.chasing.is_some_and(|c| now - c.1 > LONG_CHASE_S);
                    let reach = if long { TAG_LONG_M } else { TAG_M };
                    let caught = g
                        .kids
                        .iter()
                        .copied()
                        .filter(|&k| k != g.it)
                        .filter(|&k| g.no_back.is_none_or(|(b, t)| b != k || now - t > NO_BACK_S))
                        .filter_map(|k| at(k).map(|x| (k, flat(x.1, itp))))
                        .filter(|x| x.1 <= reach)
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    if let Some((k, _)) = caught {
                        barks.say_quietly(now, g.it, BarkLine::YoureIt, itp);
                        events.push(StoryEvent {
                            kind: "tagged".into(),
                            actor: Some(g.it),
                            target: Some(k),
                            item: Kind::Tag.name().into(),
                            place: String::new(),
                            amount: 0.0,
                        });
                        g.no_back = Some((g.it, now));
                        g.it = k;
                        g.frozen_until = now + FREEZE_S;
                        g.chasing = None;
                        g.tags += 1;
                    }
                }
                // Enough tag: hide and seek, the one who is it seeks first.
                if now - g.since > TAG_S && now >= g.frozen_until {
                    start_hide(g, now, hides, sight, sheltered, events);
                }
            }
            Kind::HideAndSeek => {
                if g.counting(now) {
                    continue;
                }
                if !g.called && now - g.since < COUNT_S + 0.2 {
                    g.called = true;
                    barks.say_quietly(now, g.it, BarkLine::ReadyOrNot, itp);
                }
                // Whom it sees is found.
                let eye = itp + DVec3::Y * 1.2;
                let mut newly = Vec::new();
                for &(h, _) in &g.hiding {
                    if g.found.contains(&h) {
                        continue;
                    }
                    let Some(&(_, hp, _, _)) = at(h) else {
                        continue;
                    };
                    let d = flat(hp, itp);
                    let ahead = (hp - itp)
                        .as_vec3()
                        .with_y(0.0)
                        .normalize_or_zero()
                        .dot(itf)
                        > 0.3;
                    if d <= NEAR_M
                        || (d <= SEE_M
                            && ahead
                            && sight.clear(eye, hp + DVec3::Y * 0.6, &[g.it, h]))
                    {
                        newly.push(h);
                    }
                }
                for h in newly {
                    barks.say_quietly(now, g.it, BarkLine::FoundYou, itp);
                    events.push(StoryEvent {
                        kind: "found_you".into(),
                        actor: Some(g.it),
                        target: Some(h),
                        item: Kind::HideAndSeek.name().into(),
                        place: String::new(),
                        amount: 0.0,
                    });
                    g.found.push(h);
                }
                let all = g.hiding.iter().all(|h| g.found.contains(&h.0));
                let up = now - g.since > COUNT_S + SEEK_S;
                if all || up {
                    if up && !all {
                        barks.say_quietly(now, g.it, BarkLine::ComeOut, itp);
                    }
                    let next = g.found.first().copied().unwrap_or(g.it);
                    if g.rounds >= HIDE_ROUNDS {
                        // Back to tag.
                        g.kind = Kind::Tag;
                        g.it = next;
                        g.since = now;
                        g.frozen_until = now + FREEZE_S;
                        g.chasing = None;
                        g.no_back = None;
                        g.hiding.clear();
                        g.found.clear();
                        g.looked.clear();
                        g.rounds = 0;
                    } else {
                        g.it = next;
                        start_hide(g, now, hides, sight, sheltered, events);
                    }
                }
            }
        }
    }
}

fn start_hide(
    g: &mut Game,
    now: f64,
    hides: &[(DVec3, String)],
    sight: &Sight,
    sheltered: &dyn Fn(DVec3) -> bool,
    events: &mut Vec<StoryEvent>,
) {
    g.kind = Kind::HideAndSeek;
    g.since = now;
    g.rounds += 1;
    g.called = false;
    g.found.clear();
    g.looked.clear();
    let places = hiding_places(g.base, hides, sight, sheltered, g.key ^ u64::from(g.rounds));
    g.hiding = g
        .kids
        .iter()
        .copied()
        .filter(|&k| k != g.it)
        .enumerate()
        .map(|(n, k)| {
            let at = places
                .get((n * 3 + g.rounds as usize) % places.len().max(1))
                .copied()
                .unwrap_or(g.base + DVec3::new(HIDE_M[1], 0.0, 0.0));
            (k, at)
        })
        .collect();
    let a = unit(g.key.wrapping_mul(31) ^ u64::from(g.rounds)) * std::f64::consts::TAU;
    g.back_to = Vec3::new(a.cos() as f32, 0.0, a.sin() as f32);
    events.push(StoryEvent {
        kind: "play".into(),
        actor: None,
        target: Some(g.it),
        item: Kind::HideAndSeek.name().into(),
        place: String::new(),
        amount: g.kids.len() as f64,
    });
}

/// What a child at play does now.
pub(crate) fn play_want(
    p: &mut Plays,
    a: &Around,
    bodies: &Query<&Transform>,
    id: &str,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let g = p.games.iter_mut().find(|g| g.kids.contains(&a.me))?;
    let now = a.now;
    let pos_of = |e: Entity| bodies.get(e).ok().map(|t| t.translation);
    let h = crate::errands::mix((id, "play"));
    let mut want = Want {
        activity: Activity::Play,
        ..Default::default()
    };
    let counting = g.counting(now) && g.it == a.me;
    if let Some(an) = anim {
        let c = if counting { 1.0 } else { 0.0 };
        if an.values.get("count").copied().unwrap_or(0.0) != c {
            an.set("count", c);
        }
    }
    let itp = pos_of(g.it)?;
    match g.kind {
        Kind::Tag if g.it == a.me => {
            if now < g.frozen_until {
                want.at = Some(a.pos);
                return Some(want);
            }
            // After the nearest it may tag.
            let quarry = g
                .kids
                .iter()
                .copied()
                .filter(|&k| k != a.me)
                .filter(|&k| g.no_back.is_none_or(|(b, t)| b != k || now - t > NO_BACK_S))
                .filter_map(|k| pos_of(k).map(|q| (k, q)))
                .min_by(|x, y| flat(x.1, a.pos).total_cmp(&flat(y.1, a.pos)));
            match quarry {
                Some((k, q)) => {
                    if g.chasing.is_none_or(|c| c.0 != k) {
                        g.chasing = Some((k, now));
                    }
                    // A little ahead of it, the way it runs.
                    let ahead = g
                        .goals
                        .iter()
                        .find(|x| x.0 == k)
                        .map_or(DVec3::ZERO, |x| (x.1 - q).with_y(0.0).normalize_or_zero());
                    want.at = Some(q + ahead * 1.0);
                    want.look = Some(q + DVec3::Y);
                    want.run = true;
                }
                None => want.at = Some(a.pos),
            }
        }
        Kind::Tag => {
            let d = flat(a.pos, itp);
            if d < FLEE_M && now >= g.frozen_until - 0.5 {
                // Away from it, each its own way, kept to the ground.
                let away = (a.pos - itp).with_y(0.0).normalize_or(DVec3::X);
                let side = if h & 1 == 0 { 1.0 } else { -1.0 };
                let mut dir = turn(away, side * (0.35 + 0.4 * unit(h >> 3)));
                let out = a.pos + dir * 3.5;
                if flat(out, g.base) > PLAY_R {
                    // At the edge: along it, away from it.
                    let r = (a.pos - g.base).with_y(0.0).normalize_or(DVec3::X);
                    let along = DVec3::new(-r.z, 0.0, r.x);
                    dir = if along.dot(away) >= 0.0 {
                        along
                    } else {
                        -along
                    };
                    dir = (dir - r * 0.4).normalize();
                }
                want.at = Some(a.pos + dir * 3.5);
                want.look = Some(itp + DVec3::Y);
                // Chased long, it tires (and so it gets caught).
                want.run = g.chasing.is_none_or(|(k, t)| k != a.me || now - t < TIRE_S);
            } else {
                // Out of reach: about its own place on the ground, watching it.
                let ang = unit(h >> 7) * std::f64::consts::TAU + now * 0.05 * (1.0 + unit(h >> 9));
                let r = PLAY_R * (0.45 + 0.4 * unit(h >> 11));
                let spot = g.base + DVec3::new(ang.cos(), 0.0, ang.sin()) * r;
                want.at = Some(if flat(spot, a.pos) > 1.5 { spot } else { a.pos });
                want.look = Some(itp + DVec3::Y);
            }
        }
        Kind::HideAndSeek if g.it == a.me => {
            if counting {
                // Back turned at the base, counting.
                want.at = Some(g.base);
                want.facing = Some(g.back_to);
                want.look = Some(g.base + g.back_to.as_dvec3() * 3.0 + DVec3::Y * 1.2);
                return Some(want);
            }
            // Round the likely places, nearest first.
            for s in &g.hiding {
                if !g.looked.iter().any(|l| flat(*l, s.1) < 1.0) && flat(a.pos, s.1) < 1.6 {
                    g.looked.push(s.1);
                }
            }
            let next = g
                .hiding
                .iter()
                .filter(|s| {
                    !g.found.contains(&s.0) && !g.looked.iter().any(|l| flat(*l, s.1) < 1.0)
                })
                .map(|s| s.1)
                .min_by(|x, y| flat(*x, a.pos).total_cmp(&flat(*y, a.pos)));
            match next {
                Some(n) => {
                    want.at = Some(n);
                    want.look = Some(n + DVec3::Y * 0.8);
                }
                // Looked everywhere: about the base, looking round.
                None => {
                    g.looked.clear();
                    want.at = Some(g.base);
                }
            }
        }
        Kind::HideAndSeek => {
            if g.found.contains(&a.me) {
                // Found: back to the base, watching the seeker.
                let ang = unit(h >> 5) * std::f64::consts::TAU;
                let spot = g.base + DVec3::new(ang.cos(), 0.0, ang.sin()) * 1.8;
                want.at = Some(spot);
                want.look = Some(itp + DVec3::Y);
                want.run = flat(spot, a.pos) > 4.0;
            } else if let Some(&(_, place)) = g.hiding.iter().find(|s| s.0 == a.me) {
                want.at = Some(place);
                want.run = flat(place, a.pos) > 1.5;
                // Hidden: still, peeping toward the base.
                want.look = Some(g.base + DVec3::Y);
            }
        }
    }
    // A steady mark: the old one while the new is near it.
    if let Some(to) = want.at {
        match g.goals.iter_mut().find(|x| x.0 == a.me) {
            Some(x)
                if flat(x.1, to) < if g.it == a.me { 0.6 } else { REGOAL_M }
                    && flat(to, a.pos) > 0.3 =>
            {
                want.at = Some(x.1)
            }
            Some(x) => x.1 = to,
            None => g.goals.push((a.me, to)),
        }
    }
    Some(want)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_is_known_by_its_trade() {
        let mut kid = Resident::new("npc.k", Default::default());
        kid.groups.push("trade.child".into());
        assert!(child(&kid));
        let mut smith = Resident::new("npc.s", Default::default());
        smith.groups.push("trade.smith".into());
        assert!(!child(&smith));
    }

    #[test]
    fn turning_keeps_length() {
        let v = turn(DVec3::new(1.0, 0.0, 0.0), 0.7);
        assert!((v.length() - 1.0).abs() < 1e-9);
    }
}
