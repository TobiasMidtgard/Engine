//! The town finds its dead. Someone killed in the village lies where they fell, and the
//! villagers find them, cry out, gather round, fetch the watch to view the body, and keen over
//! it; the household mourns at home after.
//!
//! * **Lying still.** A resident who dies ([`Died`]) drops out of its day at once: no more
//!   walking, its spot given up ([`Dead`] marks it; a revived one gets up and goes on).
//! * **Found.** The first villager who sees a body (in front, in the clear, within
//!   [`FIND_M`], less far in the dark) is its finder: it cries out ("Murder!" when someone
//!   killed them, else "Help! Over here!") and kneels by it. Caught by the body (the killer
//!   within [`RED_HANDED_M`] and seen) the finder raises the hue and cry on them.
//! * **The cry.** Heard within [`CRY_M`]: the household of the dead comes running and kneels
//!   by them; the watch comes to view the body; the priest comes to pray over it; the old and
//!   the children stand back ([`BACK_M`]); everyone else gathers in a ring round it
//!   ([`RING_M`]), aghast. The medieval first finder had to raise the hue and fetch the
//!   neighbours, and nobody was to move the body until the coroner had viewed it (the
//!   coroner's view, *super visum corporis*; Statute *De Officio Coronatoris*, 1276;
//!   Hunnisett, *The Medieval Coroner*, 1961).
//! * **Drawn by the crowd.** A passer-by who sees the gathering stops with a chance that
//!   grows with how many stand there already (Milgram, Bickman and Berkowitz 1969: 4% stop
//!   for one looker, 40% for fifteen): [`drawn_chance`].
//! * **The watch.** No guard in earshot: after [`FETCH_AFTER_S`] one of the crowd runs to
//!   fetch the nearest guard. The guard tells them to stand back, kneels and views the body
//!   ([`VIEW_S`]), then asks who did it: anyone there who saw it names the killer, and the
//!   hue is raised on them for murder. Then it keeps the body until the game takes it away
//!   (or [`KEEP_S`]).
//! * **After.** The crowd drifts off over [`LINGER_S`] after the view (or [`UNVIEWED_S`]
//!   with no watch); the household keeps vigil ([`VIGIL_S`]), and word is brought to those of
//!   it who were not there. Then they mourn at home for [`MOURN_H`] game hours: no work, no
//!   talk, sitting by the hearth.
//!
//! Story words ([`StoryEvent`], actor = the dead, item = how they died: `murder`, `beast`,
//! `dead`): `found_dead` (target the finder), `report_dead` (target the guard fetched),
//! `viewed` (target the guard), `mourn` (target the mourner, place = the dead's id). A death
//! that turns a known assault into murder says `murder` (actor = the killer, target = the
//! dead); naming the killer at the view says `named` (actor = the killer, target = the guard,
//! place = the witness's id). The game decides when the body is taken away (despawned).

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{Died, Indoors, StoryEvent};

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Around, Resident, Want};
use crate::law::{Crime, Crimes, Told};
use crate::word::{Known, Word};
use crate::world_model::Sight;

/// A body is seen this far (meters; in front, in the clear; less in the dark).
pub const FIND_M: f64 = 18.0;
/// The finder's cry is heard this far (meters), this long after (seconds).
pub const CRY_M: f64 = 35.0;
pub const HEAR_S: f64 = 0.8;
/// The finder cries out again this often (seconds), for this long or until the watch comes.
pub const CRY_EVERY_S: f64 = 6.0;
pub const CRY_FOR_S: f64 = 30.0;
/// A passer-by sees the gathering from this far (meters).
pub const DRAWN_M: f64 = 25.0;
/// The household, the finder and the watch kneel this far from the body (meters): close
/// enough that the hand of the animation module's `mourn` kneel (laid 0.52 m before the
/// knees) rests on it.
pub const KNEEL_M: f64 = 0.55;
/// The priest kneels to pray this far off (meters).
pub const PRIEST_M: f64 = 1.2;
/// The watch stands over the body this far off once it has viewed it (meters).
pub const KEEP_M: f64 = 1.7;
/// The crowd's ring round the body (meters), and where the frail stand back (meters).
pub const RING_M: [f64; 2] = [2.2, 3.6];
pub const BACK_M: [f64; 2] = [6.0, 9.0];
/// No guard has come this long after the finding (seconds): one runs for the watch.
pub const FETCH_AFTER_S: f64 = 3.0;
/// The watch views the body this long (seconds).
pub const VIEW_S: f64 = 8.0;
/// The crowd drifts off this long after the view (seconds, each its own time).
pub const LINGER_S: [f64; 2] = [30.0, 120.0];
/// With no watch to view it, the crowd drifts off this long after the finding (seconds).
pub const UNVIEWED_S: f64 = 240.0;
/// The household and the priest keep vigil this long (seconds).
pub const VIGIL_S: f64 = 600.0;
/// The watch keeps the body this long after viewing it (seconds).
pub const KEEP_S: f64 = 300.0;
/// The household mourns at home this many game hours.
pub const MOURN_H: f64 = 24.0;
/// The killer this near the body when it is found (meters), and seen: caught red-handed.
pub const RED_HANDED_M: f64 = 10.0;
/// Word is brought to the household this long after the finding, if the watch has not
/// viewed the body yet (seconds), from this far (meters).
pub const WORD_S: f64 = 60.0;
pub const KIN_M: f64 = 250.0;
/// How often villagers look about for bodies (seconds).
pub const LOOK_S: f64 = 0.3;

/// A resident who has died: out of its day (it lies where it fell).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Dead {
    pub since: f64,
}

/// How someone died.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Killed by someone.
    Murder,
    /// Killed by a beast.
    Beast,
    /// Anything else (a fall, a fire, nobody knows).
    Other,
}

impl Cause {
    pub fn name(self) -> &'static str {
        match self {
            Cause::Murder => "murder",
            Cause::Beast => "beast",
            Cause::Other => "dead",
        }
    }
}

/// One of the dead, lying where they fell.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub who: Entity,
    /// The resident's id (empty for a stranger).
    pub id: String,
    pub households: Vec<String>,
    pub killer: Option<Entity>,
    pub cause: Cause,
    pub at: DVec3,
    pub place: String,
    pub died: f64,
    /// Fixed for this body (choices made about it hash it).
    pub key: u64,
    /// Who found it, and when.
    pub found: Option<(Entity, f64)>,
    /// The cries raised over it (where, when).
    pub cries: Vec<(DVec3, f64)>,
    /// The guard coming to view it, and the one sent to fetch them.
    pub guard: Option<Entity>,
    pub fetcher: Option<Entity>,
    pub viewed: Option<f64>,
    /// Taken away (despawned) or got up again.
    pub gone: Option<f64>,
}

/// What a villager is doing at a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyRole {
    /// Found it: cries out and kneels by it.
    Finder,
    /// Of its household: kneels by it and keens.
    Kin,
    /// Stands in the ring, aghast.
    Gawk,
    /// Old or a child: stands back.
    Back,
    /// Runs to fetch this guard.
    Fetch(Entity),
    /// The watch: views the body and keeps it.
    View,
    /// The priest: prays over it.
    Priest,
}

/// A villager at a body (in its [`ResidentState`](crate::days::ResidentState); not saved).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtBody {
    pub body: Entity,
    pub role: BodyRole,
    pub since: f64,
    /// When it got there.
    pub arrived: Option<f64>,
    /// Where it stands (for the body where it was then).
    pub goal: Option<(DVec3, DVec3)>,
    /// Said its word (the fetcher told the guard; the guard told them to stand back).
    pub said: bool,
}

/// A villager in mourning (in its [`ResidentState`](crate::days::ResidentState); not saved).
#[derive(Debug, Clone, PartialEq)]
pub struct Mourning {
    /// The dead's id.
    pub dead: String,
    /// Until this game hour (days × 24 + hour).
    pub until_h: f64,
}

/// The village's dead.
#[derive(Resource, Debug, Default, Clone)]
pub struct Deaths {
    pub bodies: Vec<Body>,
    /// Those who have been to a body, or passed it by, and won't come again (who, body).
    pub(crate) done: Vec<(Entity, Entity)>,
    pub(crate) next_look: f64,
    /// Nobody minds the dead (films, tests).
    pub quiet: bool,
}

impl Deaths {
    pub fn body(&self, who: Entity) -> Option<&Body> {
        self.bodies.iter().find(|b| b.who == who)
    }
}

/// The chance that a passer-by stops to look at a gathering of `n` (Milgram, Bickman and
/// Berkowitz 1969: 4% for one, about 40% for fifteen).
pub fn drawn_chance(n: usize) -> f64 {
    (0.04 + 0.026 * (n.max(1) - 1) as f64).min(0.6)
}

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn unit(h: u64) -> f64 {
    (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn households(r: &Resident) -> Vec<String> {
    let mut v: Vec<String> = r
        .groups
        .iter()
        .filter(|g| g.starts_with("household."))
        .cloned()
        .collect();
    if !r.home.is_empty() {
        v.push(format!("home:{}", r.home));
    }
    v
}

fn is_priest(r: &Resident) -> bool {
    r.groups.iter().any(|g| g == "trade.priest")
}

fn place_of(indoors: Option<&Indoors>, at: DVec3) -> String {
    indoors
        .and_then(|i| i.room_at(at))
        .map(|r| r.name.clone())
        .unwrap_or_default()
}

fn said(kind: &str, actor: Entity, target: Option<Entity>, item: &str, place: &str) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor: Some(actor),
        target,
        item: item.into(),
        place: place.to_string(),
        amount: 0.0,
    }
}

/// Off with the poses of the dead's crowd.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim {
        for p in ["pray", "mourn", "aghast"] {
            if an.values.get(p).copied().unwrap_or(0.0) != 0.0 {
                an.set(p, 0.0);
            }
        }
    }
}

/// The pose at a body: the priest kneels to pray (`pray`); the household, the finder and the
/// watch kneel over it with a hand laid on it, head bowed (`mourn`); the crowd is aghast.
fn pose(anim: Option<&mut AnimationParams>, kneel: Option<BodyRole>, aghast: bool) {
    if let Some(an) = anim {
        let pray = kneel == Some(BodyRole::Priest);
        let mourn = kneel.is_some() && !pray;
        for (p, on) in [("pray", pray), ("mourn", mourn), ("aghast", aghast)] {
            let v = if on { 1.0 } else { 0.0 };
            if an.values.get(p).copied().unwrap_or(0.0) != v {
                an.set(p, v);
            }
        }
    }
}

/// The deaths of this step: residents who died drop out of their day (their spots to give
/// up are returned, for the caller's commands), a killing that someone knows of becomes
/// murder, and each body is laid out for finding. First in the residents' law step.
#[allow(clippy::too_many_arguments)]
pub(crate) fn take_in(
    d: &mut Deaths,
    died: Vec<Died>,
    crimes: &mut Crimes,
    word: &mut Word,
    residents: &mut Query<crate::days::ResidentItem, Without<Dead>>,
    bodies: &Query<&Transform>,
    animals: &Query<(Entity, &Transform, &crate::wildlife::Animal)>,
    focus: &[Entity],
    indoors: Option<&Indoors>,
    now: f64,
    events: &mut Vec<StoryEvent>,
) -> Vec<(Entity, Option<Entity>)> {
    let mut freed = Vec::new();
    // Got up again since (their marker was taken off): back to their day.
    let fresh: Vec<Entity> = died.iter().map(|x| x.entity).collect();
    for mut item in residents.iter_mut() {
        if item.2.dead && !fresh.contains(&item.0) {
            item.2.dead = false;
        }
    }
    for x in died {
        let e = x.entity;
        if focus.contains(&e)
            || animals.contains(e)
            || d.bodies.iter().any(|b| b.who == e && b.gone.is_none())
        {
            continue;
        }
        let killer = x.killer.filter(|&k| k != e);
        let cause = match killer {
            Some(k) if animals.contains(k) => Cause::Beast,
            Some(_) => Cause::Murder,
            None => Cause::Other,
        };
        let (id, homes, resident) = match residents.get_mut(e) {
            Ok(mut item) => {
                let st = &mut *item.2;
                st.dead = true;
                // Held at a spot no more: it lies where it fell.
                st.hold = None;
                st.hue = None;
                st.fright = None;
                st.chat = None;
                st.at_body = None;
                st.mourning = None;
                freed.push((e, st.spot.take()));
                if let Some(an) = item.7.as_deref_mut() {
                    if !st.action.is_empty() && an.values.get(&st.action).copied() != Some(0.0) {
                        an.set(&st.action, 0.0);
                    }
                    crate::law::calm(Some(&mut *an));
                    crate::danger::calm(Some(&mut *an));
                    calm(Some(an));
                }
                *item.4 = engine_world::MoveIntent::default();
                item.5.clear();
                (item.1.id.clone(), households(item.1), true)
            }
            Err(_) => (String::new(), Vec::new(), false),
        };
        let at = bodies.get(e).map_or(x.point, |t| t.translation);
        let place = place_of(indoors, at);
        // A villager killed by a stranger: the assault known of is murder now.
        if let Some(k) = killer
            && cause == Cause::Murder
            && resident
            && residents.get(k).is_err()
        {
            for t in crimes.told.iter_mut().filter(|t| t.culprit == k) {
                if t.crime.rank() < Crime::Murder.rank() {
                    t.crime = Crime::Murder;
                }
            }
            let known = crimes.hue(k).is_some() || word.count(k) > 0;
            if let Some(h) = crimes.hue_mut(k) {
                h.crime = Crime::Murder;
            }
            for (_, kn) in word.known.iter_mut().filter(|(_, kn)| kn.culprit == k) {
                kn.crime = Crime::Murder;
            }
            if known {
                events.push(said("murder", k, Some(e), "murder", &place));
            }
        }
        let key = mix((&id, &place, x.point.x.to_bits(), x.point.z.to_bits()));
        d.bodies.retain(|b| b.who != e);
        d.bodies.push(Body {
            who: e,
            id,
            households: homes,
            killer,
            cause,
            at,
            place,
            died: now,
            key,
            found: None,
            cries: Vec::new(),
            guard: None,
            fetcher: None,
            viewed: None,
            gone: None,
        });
    }
    freed
}

/// A villager as the dead's crowd sees it.
struct Person {
    e: Entity,
    pos: DVec3,
    facing: Vec3,
    id: String,
    households: Vec<String>,
    frail: bool,
    guard: bool,
    priest: bool,
    asleep: bool,
    /// Busy with something more pressing (a fire, an errand, fright, the law, the night).
    busy: bool,
    at_body: Option<AtBody>,
    mourning: bool,
}

/// When one at a body leaves it (`None`: not yet known).
fn leave_at(role: BodyRole, b: &Body, id: &str) -> Option<f64> {
    let found = b.found.map(|f| f.1)?;
    let spread = LINGER_S[0] + (LINGER_S[1] - LINGER_S[0]) * unit(mix((id, b.key, "linger")));
    match role {
        BodyRole::Gawk | BodyRole::Back | BodyRole::Fetch(_) => {
            Some(b.viewed.unwrap_or(found + UNVIEWED_S) + spread)
        }
        BodyRole::Finder => Some(b.viewed.unwrap_or(found + UNVIEWED_S) + LINGER_S[1]),
        BodyRole::Kin | BodyRole::Priest => Some(b.viewed.unwrap_or(found) + VIGIL_S),
        BodyRole::View => b.viewed.map(|v| v + KEEP_S),
    }
}

/// The villagers and the dead this step: who finds a body, who hears the cry and comes, who
/// is drawn by the crowd, the watch fetched and the body viewed, the crowd drifting off and
/// the household going home to mourn. After the danger, before each villager's own step.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_dead(
    d: &mut Deaths,
    crimes: &mut Crimes,
    word: &mut Word,
    night_busy: &dyn Fn(Entity) -> bool,
    up: &dyn Fn(Entity) -> bool,
    residents: &mut Query<crate::days::ResidentItem, Without<Dead>>,
    bodies: &Query<&Transform>,
    sight: &Sight,
    now: f64,
    hours: f64,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) {
    // Over with mourning.
    for mut item in residents.iter_mut() {
        if item.2.mourning.as_ref().is_some_and(|m| hours >= m.until_h) {
            item.2.mourning = None;
        }
    }
    if d.bodies.is_empty() {
        return;
    }
    // Taken away, or up again.
    for b in &mut d.bodies {
        if b.gone.is_some() {
            continue;
        }
        match bodies.get(b.who) {
            Ok(t) if !up(b.who) => b.at = t.translation,
            _ => b.gone = Some(now),
        }
    }
    let people: Vec<Person> = residents
        .iter()
        .filter(|item| !item.2.dead && item.9.is_none_or(|n| !n.active))
        .map(|item| {
            let st = item.2;
            Person {
                e: item.0,
                pos: item.3.translation,
                facing: (item.3.rotation * Vec3::NEG_Z)
                    .with_y(0.0)
                    .normalize_or_zero(),
                id: item.1.id.clone(),
                households: households(item.1),
                frail: crate::errands::frail(&item.1.groups),
                guard: crate::law::is_guard(item.1),
                priest: is_priest(item.1),
                asleep: st.activity == Activity::Sleep && st.phase == crate::days::Phase::Using,
                busy: item.10.is_some()
                    || st.alarm.is_some()
                    || st.fright.is_some()
                    || st.hue.is_some()
                    || night_busy(item.0),
                at_body: st.at_body,
                mourning: st.mourning.is_some(),
            }
        })
        .collect();
    let mut set: Vec<(Entity, Option<AtBody>)> = Vec::new();
    let mut mourn: Vec<(Entity, String)> = Vec::new();
    let kin_of = |p: &Person, b: &Body| {
        !b.households.is_empty() && p.households.iter().any(|h| b.households.contains(h))
    };
    // Leaving: the body gone, or their time there over. The household goes home to mourn.
    for p in &people {
        let Some(at) = p.at_body else { continue };
        let b = d.bodies.iter().find(|b| b.who == at.body);
        let over = match b {
            None => true,
            Some(b) => b.gone.is_some() || leave_at(at.role, b, &p.id).is_some_and(|t| now >= t),
        };
        if over {
            set.push((p.e, None));
            d.done.push((p.e, at.body));
            if let Some(b) = b
                && kin_of(p, b)
            {
                mourn.push((p.e, b.id.clone()));
            }
        }
    }
    let free = |p: &Person, b: &Body, d: &Deaths| {
        !p.busy && !p.asleep && p.at_body.is_none() && !d.done.contains(&(p.e, b.who))
    };
    let look = now >= d.next_look && !d.quiet;
    if look {
        d.next_look = now + LOOK_S;
    }
    let mut taken: Vec<Entity> = Vec::new();
    let give = |set: &mut Vec<(Entity, Option<AtBody>)>,
                taken: &mut Vec<Entity>,
                e: Entity,
                body: Entity,
                role: BodyRole| {
        taken.push(e);
        set.push((
            e,
            Some(AtBody {
                body,
                role,
                since: now,
                arrived: None,
                goal: None,
                said: false,
            }),
        ));
    };
    for bi in 0..d.bodies.len() {
        if d.bodies[bi].gone.is_some() || d.quiet {
            continue;
        }
        let b = d.bodies[bi].clone();
        let mark = b.at + DVec3::Y * 0.3;
        // Found: the first who sees it.
        if b.found.is_none() {
            if !look {
                continue;
            }
            let far = crimes.seen_far(b.who, FIND_M);
            let finder = people
                .iter()
                .filter(|p| free(p, &b, d) && !taken.contains(&p.e))
                .filter(|p| {
                    crate::law::notices(
                        sight,
                        p.pos + DVec3::Y * 1.6,
                        p.facing,
                        mark,
                        far,
                        false,
                        &[p.e, b.who],
                    )
                })
                .min_by(|x, y| flat(x.pos, b.at).total_cmp(&flat(y.pos, b.at)));
            let Some(f) = finder else { continue };
            let body = &mut d.bodies[bi];
            body.found = Some((f.e, now));
            body.cries.push((f.pos, now));
            // A child or one of the old cries out and stands back.
            let role = if f.frail {
                BodyRole::Back
            } else {
                BodyRole::Finder
            };
            give(&mut set, &mut taken, f.e, b.who, role);
            events.push(said(
                "found_dead",
                b.who,
                Some(f.e),
                b.cause.name(),
                &b.place,
            ));
            let line = if b.cause == Cause::Murder {
                BarkLine::Murder
            } else {
                BarkLine::FoundDead
            };
            barks.say_quietly(now, f.e, line, f.pos);
            // The killer still by the body, and seen: caught red-handed.
            if let Some(k) = b.killer
                && b.cause == Cause::Murder
                && let Ok(kt) = bodies.get(k)
                && flat(kt.translation, b.at) <= RED_HANDED_M
                && crate::law::notices(
                    sight,
                    f.pos + DVec3::Y * 1.6,
                    f.facing,
                    kt.translation + DVec3::Y,
                    crimes.seen_far(k, crate::law::WITNESS_M),
                    false,
                    &[f.e, k],
                )
                && crimes.hue(k).is_none()
            {
                crimes.told.push(Told {
                    culprit: k,
                    crime: Crime::Murder,
                    item: String::new(),
                    felt: Some(f.e),
                });
            }
            continue;
        }
        let found = b.found.map_or(now, |f| f.1);
        // The finder cries out again until the watch comes.
        if let Some((f, _)) = b.found
            && b.viewed.is_none()
            && now - found <= CRY_FOR_S
            && b.cries.last().is_some_and(|c| now - c.1 >= CRY_EVERY_S)
            && let Some(fp) = people
                .iter()
                .find(|p| p.e == f && p.at_body.is_some_and(|a| a.body == b.who))
        {
            d.bodies[bi].cries.push((fp.pos, now));
            let line = if b.cause == Cause::Murder {
                BarkLine::Murder
            } else {
                BarkLine::FoundDead
            };
            barks.say_quietly(now, f, line, fp.pos);
        }
        let at_it: Vec<&Person> = people
            .iter()
            .filter(|p| p.at_body.is_some_and(|a| a.body == b.who))
            .collect();
        let mut guard = b.guard.filter(|g| {
            at_it.iter().any(|p| p.e == *g) || set.iter().any(|s| s.0 == *g && s.1.is_some())
        });
        // The cry heard: who comes, and as what.
        let heard = |p: &Person| {
            b.cries
                .iter()
                .any(|c| now - c.1 >= HEAR_S && flat(c.0, p.pos) <= CRY_M)
        };
        for p in &people {
            if !free(p, &b, d) || taken.contains(&p.e) {
                continue;
            }
            let kin = kin_of(p, &b);
            // Word brought to the household, once viewed or a while after the finding.
            let told =
                kin && (b.viewed.is_some() || now - found >= WORD_S) && flat(p.pos, b.at) <= KIN_M;
            if !heard(p) && !told {
                continue;
            }
            let role = if kin {
                BodyRole::Kin
            } else if p.guard && guard.is_none() {
                guard = Some(p.e);
                BodyRole::View
            } else if p.priest {
                BodyRole::Priest
            } else if p.frail {
                BodyRole::Back
            } else {
                BodyRole::Gawk
            };
            give(&mut set, &mut taken, p.e, b.who, role);
        }
        // Kin who slept through it, or are kept by something else, mourn when word comes.
        if b.viewed.is_some() || now - found >= WORD_S {
            for p in &people {
                if kin_of(p, &b)
                    && p.at_body.is_none()
                    && !p.mourning
                    && !taken.contains(&p.e)
                    && (p.asleep || p.busy || d.done.contains(&(p.e, b.who)))
                    && !mourn.iter().any(|m| m.0 == p.e)
                {
                    mourn.push((p.e, b.id.clone()));
                }
            }
        }
        // Drawn by the crowd: the more there, the likelier one stops.
        if look {
            let n = at_it.len();
            for p in &people {
                if n == 0
                    || !free(p, &b, d)
                    || taken.contains(&p.e)
                    || flat(p.pos, b.at) > DRAWN_M
                    || !crate::law::notices(
                        sight,
                        p.pos + DVec3::Y * 1.6,
                        p.facing,
                        b.at + DVec3::Y,
                        DRAWN_M,
                        false,
                        &[p.e, b.who],
                    )
                {
                    continue;
                }
                if unit(mix((&p.id, b.key, "drawn"))) < drawn_chance(n) {
                    let role = if p.frail {
                        BodyRole::Back
                    } else {
                        BodyRole::Gawk
                    };
                    give(&mut set, &mut taken, p.e, b.who, role);
                } else {
                    d.done.push((p.e, b.who));
                }
            }
        }
        // No watch coming: one of the crowd runs for the nearest guard.
        if guard.is_none() && now - found >= FETCH_AFTER_S {
            let fetching = b.fetcher.filter(|f| {
                at_it.iter().any(|p| {
                    p.e == *f && matches!(p.at_body.map(|a| a.role), Some(BodyRole::Fetch(_)))
                })
            });
            if let Some(f) = fetching {
                // Told them: the guard takes it up.
                if let Some(at) = at_it.iter().find(|p| p.e == f).and_then(|p| p.at_body)
                    && let BodyRole::Fetch(g) = at.role
                    && at.said
                    && let Some(gp) = people.iter().find(|p| p.e == g)
                    && !gp.busy
                {
                    guard = Some(g);
                    set.retain(|s| s.0 != g);
                    give(&mut set, &mut taken, g, b.who, BodyRole::View);
                    set.push((
                        f,
                        Some(AtBody {
                            role: BodyRole::Gawk,
                            goal: None,
                            ..at
                        }),
                    ));
                    d.bodies[bi].fetcher = None;
                }
            } else {
                let watch = people
                    .iter()
                    .filter(|p| p.guard && !p.busy && p.at_body.is_none_or(|a| a.body != b.who))
                    .min_by(|x, y| flat(x.pos, b.at).total_cmp(&flat(y.pos, b.at)));
                let runner = at_it
                    .iter()
                    .filter(|p| {
                        !p.frail
                            && !kin_of(p, &b)
                            && matches!(
                                p.at_body.map(|a| a.role),
                                Some(BodyRole::Gawk | BodyRole::Finder)
                            )
                    })
                    .min_by(|x, y| {
                        let w = watch.map_or(b.at, |w| w.pos);
                        flat(x.pos, w).total_cmp(&flat(y.pos, w))
                    });
                if let (Some(w), Some(r)) = (watch, runner)
                    && let Some(at) = r.at_body
                {
                    d.bodies[bi].fetcher = Some(r.e);
                    set.push((
                        r.e,
                        Some(AtBody {
                            role: BodyRole::Fetch(w.e),
                            goal: None,
                            said: false,
                            ..at
                        }),
                    ));
                }
            }
        }
        d.bodies[bi].guard = guard;
        // Viewed: the watch has knelt by it long enough. Who did it?
        if b.viewed.is_none()
            && let Some(g) = guard
            && let Some(gp) = at_it.iter().find(|p| p.e == g)
            && gp
                .at_body
                .and_then(|a| a.arrived)
                .is_some_and(|t| now - t >= VIEW_S)
        {
            d.bodies[bi].viewed = Some(now);
            events.push(said("viewed", b.who, Some(g), b.cause.name(), &b.place));
            if let Some(k) = b.killer
                && b.cause == Cause::Murder
                && crimes.hue(k).is_none()
                && bodies.get(k).is_ok()
            {
                let witness = at_it
                    .iter()
                    .filter(|p| flat(p.pos, b.at) <= RING_M[1] + 3.0)
                    .find(|p| word.knows(p.e, k).is_some_and(|kn| kn.firsthand));
                if let Some(w) = witness {
                    barks.say_quietly(now, w.e, BarkLine::SawIt, w.pos);
                    events.push(said("named", k, Some(g), "murder", &w.id));
                    word.learn(
                        g,
                        Known {
                            culprit: k,
                            crime: Crime::Murder,
                            firsthand: true,
                            since: now,
                        },
                    );
                    crimes.told.push(Told {
                        culprit: k,
                        crime: Crime::Murder,
                        item: String::new(),
                        felt: Some(g),
                    });
                } else {
                    barks.say_quietly(now, g, BarkLine::WhoDidThis, gp.pos);
                }
            }
        }
    }
    // Done with bodies taken away a while, that nobody stands at.
    d.bodies.retain(|b| {
        b.gone.is_none_or(|t| now - t < 2.0)
            || people
                .iter()
                .any(|p| p.at_body.is_some_and(|a| a.body == b.who))
    });
    d.done
        .retain(|(_, body)| d.bodies.iter().any(|b| b.who == *body));
    for (e, at) in set {
        if let Ok(mut item) = residents.get_mut(e) {
            if at.is_none() {
                calm(item.7.as_deref_mut());
            } else {
                item.2.chat = None;
            }
            item.2.at_body = at;
        }
    }
    for (e, dead) in mourn {
        if let Ok(mut item) = residents.get_mut(e)
            && item.2.mourning.as_ref().is_none_or(|m| m.dead != dead)
        {
            if let Some(b) = d.bodies.iter().find(|b| b.id == dead) {
                events.push(said("mourn", b.who, Some(e), b.cause.name(), &dead));
            }
            item.2.mourning = Some(Mourning {
                dead,
                until_h: hours + MOURN_H,
            });
        }
    }
}

/// Where one at a body stands, from the way it came (fixed once, while the body lies there).
fn stand_point(b: DVec3, me: DVec3, id: &str, role: BodyRole) -> DVec3 {
    let h = mix((id, "body"));
    let from = DVec3::new(me.x - b.x, 0.0, me.z - b.z);
    let base = if from.length() > 0.3 {
        from.z.atan2(from.x)
    } else {
        unit(h) * std::f64::consts::TAU
    };
    let turn = unit(h >> 16) - 0.5;
    let (r, a) = match role {
        BodyRole::Gawk => (
            RING_M[0] + (RING_M[1] - RING_M[0]) * unit(h >> 32),
            base + turn * 1.2,
        ),
        BodyRole::Back => (
            BACK_M[0] + (BACK_M[1] - BACK_M[0]) * unit(h >> 32),
            base + turn * 0.6,
        ),
        BodyRole::Priest => (PRIEST_M, base + turn * 0.4),
        _ => (KNEEL_M, base + turn * 0.5),
    };
    b + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
}

/// What a villager at a body does this step; `None`: it has no body to be at.
#[allow(clippy::too_many_arguments)]
pub(crate) fn body_want(
    at: &mut AtBody,
    deaths: &Deaths,
    who: &Resident,
    a: &Around,
    guard_at: Option<DVec3>,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let b = deaths.body(at.body).filter(|b| b.gone.is_none())?;
    let now = a.now;
    let mut want = Want {
        activity: Activity::Gather,
        look: Some(b.at),
        ..Default::default()
    };
    if let BodyRole::Fetch(g) = at.role {
        let gp = guard_at?;
        if at.said {
            want.at = Some(a.pos);
            want.look = Some(gp);
        } else {
            want.at = Some(crate::errands::gap_point(a.pos, gp, crate::law::TALK_M));
            want.look = Some(gp);
            want.run = true;
            if flat(a.pos, gp) <= crate::law::TALK_M + 0.5 {
                at.said = true;
                barks.say_quietly(now, a.me, BarkLine::FetchGuard, a.pos);
                events.push(said(
                    "report_dead",
                    b.who,
                    Some(g),
                    b.cause.name(),
                    &b.place,
                ));
            }
        }
        pose(anim, None, false);
        return Some(want);
    }
    // Where it stands, while the body lies there.
    let goal = match at.goal {
        Some((g, for_at)) if for_at.distance(b.at) < 1.0 => g,
        _ => {
            let g = stand_point(b.at, a.pos, &who.id, at.role);
            at.goal = Some((g, b.at));
            g
        }
    };
    // Those who kneel over it walk in till they stop within reach (walkers stop short of
    // where they aim).
    let close = matches!(at.role, BodyRole::Kin | BodyRole::Finder | BodyRole::View);
    let aim = if close {
        let r = (KNEEL_M - crate::days::ARRIVE_M * 0.8).max(0.1) / KNEEL_M;
        b.at + (goal - b.at) * r
    } else {
        goal
    };
    let there = if close {
        flat(a.pos, b.at) <= KNEEL_M + 0.25
    } else {
        flat(a.pos, goal) < 0.6
    };
    if there && at.arrived.is_none() {
        at.arrived = Some(now);
        match at.role {
            BodyRole::Kin => barks.say_quietly(now, a.me, BarkLine::Keen, a.pos),
            BodyRole::View => barks.say_quietly(now, a.me, BarkLine::StandBack, a.pos),
            _ => {}
        }
    }
    // The watch, once it has viewed it, stands over it.
    let viewed = at.role == BodyRole::View && b.viewed.is_some();
    want.at = Some(if viewed {
        crate::errands::gap_point(goal + (goal - b.at), b.at, KEEP_M)
    } else if there {
        a.pos
    } else {
        aim
    });
    let far = flat(a.pos, goal);
    want.run = match at.role {
        BodyRole::Kin | BodyRole::View | BodyRole::Finder => far > 2.0,
        _ => far > 15.0,
    };
    let to = (b.at - a.pos).as_vec3().with_y(0.0).normalize_or_zero();
    if to != Vec3::ZERO {
        want.facing = Some(to);
    }
    // The finder and the watch kneel until the body is viewed; the household and the priest
    // keep their vigil on their knees.
    let kneel = (there
        && match at.role {
            BodyRole::Kin | BodyRole::Priest => true,
            BodyRole::Finder | BodyRole::View => !viewed,
            _ => false,
        })
    .then_some(at.role);
    let aghast = matches!(at.role, BodyRole::Gawk | BodyRole::Back) && far < 4.0;
    pose(anim, kneel, aghast);
    Some(want)
}
