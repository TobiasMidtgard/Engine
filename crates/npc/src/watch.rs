//! The night: the watch walks its rounds with a lantern and calls the hours, stops anyone
//! abroad after dark to ask who they are, and a noise in the night brings sleepers to the
//! door with a light.
//!
//! * **Rounds.** A guard whose watch block gives it two posts or more (its own or its group's,
//!   in the block's room) walks them in a ring, stops at each for [`PAUSE_S`] and looks about
//!   (left, ahead, right). On the hour, after dark, it calls it ([`BarkLine::Hour`]; story
//!   word `hour`, amount = the hour), as a town's bellman did ("Twelve o'clock, look well to
//!   your lock, your fire and your light").
//! * **Who goes there?** After dark ([`dark`]) a guard who notices someone who is not a
//!   villager (the player) out of doors within [`CHALLENGE_M`] walks up to them and asks
//!   ([`BarkLine::Challenge`]; `challenge`), the old law of watch and ward (the Statute of
//!   Winchester, 1285: strangers passing by night were to be stopped till morning). The game
//!   answers with a story word `answered` (actor = the one asked): `passed`, the guard goes
//!   back to its round. Walking off past [`GONE_M`] without a word: `evaded`. Silent for
//!   [`ANSWER_S`]: `unanswered`, it lets them be. One guard asks one person once in
//!   [`ASK_EVERY_S`]; one the town knows for a crime is the law's business, not asked. One in
//!   the watch's own coat ([`crate::disguise`]) it takes for a brother and lets by:
//!   `passed_as` (actor = them, target = the guard), once a night.
//! * **Roused.** A noise ([`NoiseEvent`]) heard at least [`QUIET_M`] off that is within
//!   [`ROUSE_M`] of a sleeper wakes it. It gets up, takes a light to its door, looks out toward
//!   the noise for [`LOOK_OUT_S`] ([`BarkLine::WhoThere`]; `roused`, place = its room), then
//!   goes back to bed. Awake, it sees a trespasser as anyone awake does ([`crate::law`]).
//! * **Lanterns.** After dark anyone out of doors on the move, on watch, at its door or
//!   asking carries a lantern: the `lantern` animation param and a small flickering light in
//!   its hand.
//!
//! Story words: actor = the one asked or what made the noise, target = the villager.

use engine_core::prelude::*;
use engine_render::{LampFlicker, PointLight};
use engine_world::animation::AnimationParams;
use engine_world::{Indoors, StoryEvent};

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Around, Phase, Resident, Want};
use crate::world_model::Sight;

/// Seconds a guard stops at each post of its round.
pub const PAUSE_S: f64 = 20.0;
/// A guard asks someone abroad after dark this near (meters).
pub const CHALLENGE_M: f64 = 14.0;
/// It waits this long (seconds) for an answer once it has asked.
pub const ANSWER_S: f64 = 12.0;
/// Walked off this far (meters) without answering: evaded.
pub const GONE_M: f64 = 16.0;
/// One guard asks one person once in this long (seconds).
pub const ASK_EVERY_S: f64 = 300.0;
/// A noise this near (meters, and within its own reach) wakes a sleeper.
pub const ROUSE_M: f64 = 20.0;
/// Noises heard less far than this (meters: a footstep, a cough) wake nobody.
pub const QUIET_M: f32 = 8.0;
/// A roused sleeper looks out this long (seconds), and is not roused again for
/// [`ROUSE_EVERY_S`].
pub const LOOK_OUT_S: f64 = 14.0;
pub const ROUSE_EVERY_S: f64 = 90.0;
/// It stands this far inside its door to look out (meters).
pub const DOOR_IN_M: f64 = 0.9;

/// After dark: from half past eight at night to five in the morning (game hours).
pub fn dark(hour: f64) -> bool {
    !(5.0..20.5).contains(&hour)
}

/// A guard's round: which post it is making for, and when it moves on from it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Round {
    pub post: usize,
    pub until: Option<f64>,
    /// The last hour it called.
    pub called: Option<u32>,
}

/// A guard asking someone abroad after dark who they are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Challenge {
    pub guard: Entity,
    pub who: Entity,
    pub since: f64,
    /// When it asked (it walks up first).
    pub asked: Option<f64>,
}

/// A sleeper woken by a noise, looking out of its door.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Roused {
    pub noise: DVec3,
    pub door: DVec3,
    pub since: f64,
    pub said: bool,
}

/// What the village does at night ([`crate::watch`]).
#[derive(Resource, Debug, Default, Clone)]
pub struct Night {
    pub rounds: Vec<(Entity, Round)>,
    pub challenges: Vec<Challenge>,
    /// Who asked whom when (for [`ASK_EVERY_S`]).
    pub(crate) asked: Vec<(Entity, Entity, f64)>,
    /// (guard, who): let by tonight as one of the watch (`passed_as`, once a night).
    pub(crate) passed: Vec<(Entity, Entity)>,
    pub roused: Vec<(Entity, Roused)>,
    pub(crate) woke: Vec<(Entity, f64)>,
    /// Lanterns carried: whose, and its light.
    pub lanterns: Vec<(Entity, Entity)>,
    /// This step's noises (where, how far heard, what made it) and answers (who answered).
    pub(crate) noises: Vec<(DVec3, f32, Option<Entity>)>,
    pub(crate) answered: Vec<Entity>,
    /// Nothing happens at night (films, tests).
    pub quiet: bool,
}

impl Night {
    /// Is it at its door, asking someone, or in a round's pause it shouldn't leave to talk?
    pub fn busy(&self, e: Entity) -> bool {
        self.roused.iter().any(|r| r.0 == e) || self.challenges.iter().any(|c| c.guard == e)
    }

    pub fn round_of(&self, e: Entity) -> Option<&Round> {
        self.rounds.iter().find(|r| r.0 == e).map(|r| &r.1)
    }
}

fn told(kind: &str, actor: Option<Entity>, who: Entity, place: &str, amount: f32) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor,
        target: Some(who),
        item: String::new(),
        place: place.to_string(),
        amount: amount.into(),
    }
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// Where one in room `room` stands to look out of it toward `toward`: just inside its door
/// nearest that way.
fn door_of(indoors: &Indoors, room: &str, me: DVec3, toward: DVec3) -> Option<DVec3> {
    let r = indoors.room(room)?;
    indoors
        .portals_of(room)
        .map(|p| {
            let n = p.normal.as_dvec3().with_y(0.0).normalize_or_zero();
            let a = p.center + n * DOOR_IN_M;
            let b = p.center - n * DOOR_IN_M;
            let inside = if r.contains(a) { a } else { b };
            DVec3::new(inside.x, me.y, inside.z)
        })
        .min_by(|a, b| {
            let score = |p: &DVec3| p.distance(toward) + 0.5 * p.distance(me);
            score(a).total_cmp(&score(b))
        })
}

/// The night's news before each villager's own step: sleepers a noise wakes, those the watch
/// asks who they are, and how those talks end.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_night(
    n: &mut Night,
    word: &crate::word::Word,
    crimes: &crate::law::Crimes,
    residents: &mut Query<crate::days::ResidentItem, Without<crate::dead::Dead>>,
    bodies: &Query<&Transform>,
    focus: &[Entity],
    indoors: Option<&Indoors>,
    sight: &Sight,
    hour: f64,
    knows: &dyn Fn(Entity, Entity) -> bool,
    passes: &dyn Fn(Entity, Entity) -> bool,
    now: f64,
    events: &mut Vec<StoryEvent>,
) {
    let noises = std::mem::take(&mut n.noises);
    let answered = std::mem::take(&mut n.answered);
    if n.quiet {
        return;
    }
    n.woke.retain(|w| now - w.1 < ROUSE_EVERY_S);
    n.asked.retain(|a| now - a.2 < ASK_EVERY_S);
    n.rounds.retain(|r| residents.contains(r.0));
    n.lanterns.retain(|l| residents.contains(l.0));
    // Woken by a noise.
    if !noises.is_empty() {
        let mut woken: Vec<(Entity, Roused, Option<Entity>, String)> = Vec::new();
        for item in residents.iter() {
            let (e, st, pos) = (item.0, item.2, item.3.translation);
            if st.activity != Activity::Sleep
                || st.phase != Phase::Using
                || n.woke.iter().any(|w| w.0 == e)
                || n.roused.iter().any(|r| r.0 == e)
            {
                continue;
            }
            let Some(&(at, _, source)) = noises.iter().find(|(at, r, s)| {
                *r >= QUIET_M && *s != Some(e) && at.distance(pos) <= ROUSE_M.min(*r as f64)
            }) else {
                continue;
            };
            let room = indoors
                .and_then(|i| i.room_at(pos))
                .map(|r| r.name.clone())
                .unwrap_or_default();
            let door = indoors
                .and_then(|i| door_of(i, &room, pos, at))
                .unwrap_or(pos);
            woken.push((
                e,
                Roused {
                    noise: at,
                    door,
                    since: now,
                    said: false,
                },
                source,
                room,
            ));
        }
        for (e, r, source, room) in woken {
            events.push(told("roused", source, e, &room, 0.0));
            n.woke.push((e, now));
            n.roused.push((e, r));
        }
    }
    n.roused
        .retain(|(e, r)| now - r.since <= LOOK_OUT_S && residents.contains(*e));
    // The watch asks who goes there.
    let mut ended: Vec<(usize, &'static str)> = Vec::new();
    for (k, c) in n.challenges.iter().enumerate() {
        let (Ok(g), Ok(w)) = (bodies.get(c.guard), bodies.get(c.who)) else {
            ended.push((k, ""));
            continue;
        };
        let d = flat(g.translation, w.translation);
        if answered.contains(&c.who) {
            ended.push((k, "passed"));
        } else if d > GONE_M {
            ended.push((k, "evaded"));
        } else if c.asked.is_some_and(|a| now - a > ANSWER_S) || now - c.since > ANSWER_S + 30.0 {
            ended.push((k, "unanswered"));
        }
    }
    for (k, how) in ended.into_iter().rev() {
        let c = n.challenges.remove(k);
        if how.is_empty() {
            continue;
        }
        events.push(told(how, Some(c.who), c.guard, "", 0.0));
    }
    if !dark(hour) || focus.is_empty() {
        n.passed.clear();
        return;
    }
    let guards: Vec<(Entity, DVec3, Vec3)> = residents
        .iter()
        .filter(|i| {
            crate::law::is_guard(i.1)
                && i.9.is_none_or(|b| !b.active)
                && !matches!(
                    i.2.activity,
                    Activity::Sleep | Activity::Inn | Activity::Eat
                )
                && i.2.phase != Phase::New
                && i.2.alarm.is_none()
                && i.2.hue.is_none()
                && i.2.fright.is_none()
                && i.10.is_none()
        })
        .map(|i| {
            (
                i.0,
                i.3.translation,
                (i.3.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero(),
            )
        })
        .collect();
    for &f in focus {
        if n.challenges.iter().any(|c| c.who == f) || word.count(f) > 0 {
            continue;
        }
        let Ok(ft) = bodies.get(f) else { continue };
        let at = ft.translation;
        if indoors.is_some_and(|i| i.sheltered(at)) {
            continue;
        }
        let asker = guards
            .iter()
            .filter(|(g, p, _)| {
                flat(*p, at) <= CHALLENGE_M
                    && !n.challenges.iter().any(|c| c.guard == *g)
                    && knows(*g, f)
                    && !n.asked.iter().any(|a| a.0 == *g && a.1 == f)
            })
            .filter(|(g, p, facing)| {
                crate::law::notices(
                    sight,
                    *p + DVec3::Y * 1.6,
                    *facing,
                    at + DVec3::Y * 1.2,
                    crimes.seen_far(f, CHALLENGE_M),
                    false,
                    &[*g, f],
                )
            })
            .min_by(|a, b| flat(a.1, at).total_cmp(&flat(b.1, at)));
        // One of the watch who takes them for one of its own lets them by (once a night).
        for &(g, p, facing) in &guards {
            if flat(p, at) <= CHALLENGE_M
                && passes(g, f)
                && !n.passed.contains(&(g, f))
                && crate::law::notices(
                    sight,
                    p + DVec3::Y * 1.6,
                    facing,
                    at + DVec3::Y * 1.2,
                    crimes.seen_far(f, CHALLENGE_M),
                    false,
                    &[g, f],
                )
            {
                n.passed.push((g, f));
                events.push(told("passed_as", Some(f), g, "", 0.0));
            }
        }
        if let Some(&(g, _, _)) = asker {
            n.asked.push((g, f, now));
            n.challenges.push(Challenge {
                guard: g,
                who: f,
                since: now,
                asked: None,
            });
        }
    }
}

/// A villager at its door or a guard asking someone: what it does this step.
pub(crate) fn night_want(
    n: &mut Night,
    a: &Around,
    bodies: &Query<&Transform>,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) -> Option<Want> {
    let me = a.me;
    if n.quiet {
        return None;
    }
    if let Some(c) = n.challenges.iter_mut().find(|c| c.guard == me) {
        let who = bodies.get(c.who).ok()?.translation;
        let d = flat(a.pos, who);
        if c.asked.is_none() && d <= crate::law::TALK_M + 0.5 {
            c.asked = Some(a.now);
            barks.say_quietly(a.now, me, BarkLine::Challenge, a.pos);
            let place = a
                .indoors
                .and_then(|i| i.room_at(who))
                .map(|r| r.name.clone())
                .unwrap_or_default();
            events.push(told("challenge", Some(c.who), me, &place, 0.0));
        }
        return Some(Want {
            activity: Activity::Challenge,
            at: Some(crate::errands::gap_point(a.pos, who, crate::law::TALK_M)),
            look: Some(who + DVec3::Y * 1.5),
            run: d > 9.0,
            ..Default::default()
        });
    }
    if let Some((_, r)) = n.roused.iter_mut().find(|r| r.0 == me) {
        if !r.said && flat(a.pos, r.door) < 1.0 {
            r.said = true;
            barks.say_quietly(a.now, me, BarkLine::WhoThere, a.pos);
        }
        return Some(Want {
            activity: Activity::Roused,
            at: Some(r.door),
            look: Some(r.noise + DVec3::Y * 1.0),
            ..Default::default()
        });
    }
    None
}

/// A guard on watch with two posts or more walks them in a ring (`posts`: where and which
/// way each faces); on the hour after dark it calls it. `None`: no round to walk.
#[allow(clippy::too_many_arguments)]
pub(crate) fn round_want(
    n: &mut Night,
    who: &Resident,
    a: &Around,
    day: &Want,
    posts: &[(DVec3, Vec3)],
    hour: f64,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) -> Option<Want> {
    let me = a.me;
    if posts.len() < 2 || n.quiet {
        n.rounds.retain(|r| r.0 != me);
        return None;
    }
    // A ring: round the middle of the posts.
    let mid = posts.iter().map(|p| p.0).sum::<DVec3>() / posts.len() as f64;
    let mut ring: Vec<(DVec3, Vec3)> = posts.to_vec();
    ring.sort_by(|p, q| {
        let ang = |v: DVec3| (v.z - mid.z).atan2(v.x - mid.x);
        ang(p.0).total_cmp(&ang(q.0))
    });
    let k = match n.rounds.iter().position(|r| r.0 == me) {
        Some(k) => k,
        None => {
            // Starts at the nearest.
            let first = (0..ring.len())
                .min_by(|&i, &j| flat(ring[i].0, a.pos).total_cmp(&flat(ring[j].0, a.pos)))
                .unwrap_or(0);
            n.rounds.push((
                me,
                Round {
                    post: first,
                    until: None,
                    called: None,
                },
            ));
            n.rounds.len() - 1
        }
    };
    let round = &mut n.rounds[k].1;
    round.post %= ring.len();
    let at = ring[round.post].0;
    let there = flat(a.pos, at) < 0.7;
    if there && round.until.is_none() {
        let jitter = (crate::errands::mix((&who.id, round.post)) % 1000) as f64 / 1000.0;
        round.until = Some(a.now + PAUSE_S * (0.8 + 0.4 * jitter));
    }
    if round.until.is_some_and(|u| a.now >= u) {
        round.post = (round.post + 1) % ring.len();
        round.until = None;
    }
    // On the hour, after dark, at a post.
    let h = hour.floor() as u32;
    if there && dark(hour) && round.called != Some(h) && hour - hour.floor() < 0.25 {
        round.called = Some(h);
        barks.say_quietly(a.now, me, BarkLine::Hour, a.pos);
        barks.detail(me, BarkLine::Hour, crate::bark::Words::Hour(h));
        events.push(told("hour", None, me, "", h as f32));
    }
    let (at, facing) = ring[round.post];
    // Looks about while it stands there: left, ahead, right.
    let look = round.until.map(|u| {
        let phase = ((u - a.now) / (PAUSE_S / 3.0)).floor() as i64 % 3;
        let turn = (phase as f32 - 1.0) * 0.9;
        let dir = Quat::from_rotation_y(turn) * facing;
        at + dir.as_dvec3() * 8.0 + DVec3::Y * 1.5
    });
    Some(Want {
        block: day.block,
        activity: Activity::Guard,
        at: Some(at),
        facing: Some(facing),
        look,
        ..Default::default()
    })
}

/// Lights or puts out `me`'s lantern.
pub(crate) fn lantern(
    n: &mut Night,
    commands: &mut Commands,
    me: Entity,
    id: &str,
    lit: bool,
    anim: Option<&mut AnimationParams>,
) {
    let lit = lit && !n.quiet;
    let has = n.lanterns.iter().position(|l| l.0 == me);
    match (lit, has) {
        (true, None) => {
            let light = commands
                .spawn((
                    Transform::from_translation(DVec3::new(0.28, 0.85, -0.25)),
                    PointLight {
                        color: [1.0, 0.62, 0.3],
                        intensity_lm: 220.0,
                        range: 9.0,
                        radius: 0.05,
                    },
                    LampFlicker {
                        seed: crate::errands::mix(id) as u32,
                        ..LampFlicker::candle()
                    },
                    ChildOf(me),
                ))
                .id();
            n.lanterns.push((me, light));
        }
        (false, Some(k)) => {
            let (_, light) = n.lanterns.remove(k);
            if let Ok(mut ec) = commands.get_entity(light) {
                ec.despawn();
            }
        }
        _ => {}
    }
    if let Some(an) = anim {
        let v = if lit { 1.0 } else { 0.0 };
        if an.values.get("lantern").copied().unwrap_or(0.0) != v {
            an.set("lantern", v);
        }
    }
}

/// Is `who` a villager on the watch (for the round's posts)?
pub(crate) fn owns(who: &Resident, owner: &str) -> bool {
    owner == who.id || (!owner.is_empty() && who.groups.iter().any(|g| g == owner))
}
