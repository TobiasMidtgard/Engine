//! Villagers run from danger: a wolf or a bear in the village, a fight breaking out. They get
//! indoors, home if home is near, and the grown fetch their children first; the watch stands
//! to; when it has been quiet a while they come out again.
//!
//! * **Seeing it.** A wolf or a bear ([`Animal`] of a dangerous [`Species`]), anyone fighting
//!   (an active NPC in combat) or a blow struck ([`AttackEvent`]) that a villager sees within
//!   [`SEE_M`] (in front, in the clear) or is within [`HEAR_M`] of frightens it. So does a
//!   neighbour's "Run!" ([`BarkLine::Run`]) within [`SHOUT_M`]: fear spreads the way the hue
//!   does. Within [`COWER_M`] it cowers a moment first (the `cower` param).
//! * **Where to.** Home, if its home is within [`HOME_M`]; else the nearest roofed room; else
//!   away from the danger. It runs there, gets in (doors open and shut behind it as on any
//!   day) and stays.
//! * **The children first.** A grown villager whose household has a child or one of the old
//!   out of doors within [`FETCH_M`] runs to them first, and takes them home: the child goes
//!   with them, a step behind. People in danger make for those they are attached to before
//!   they make for the door (Mawson's social attachment model of flight; Sime 1983), so a
//!   family leaves together.
//! * **The watch.** A guard with a body ([`Npc`]) stands to: its fighting mind takes over and
//!   deals with the beast or the brawlers; one without stays out and keeps watch from a
//!   distance ([`WATCH_M`]).
//! * **All clear.** When nothing dangerous has been near ([`NEAR_M`]) for [`QUIET_S`] it goes
//!   back to its day; the watch stands down.
//!
//! Story words ([`StoryEvent`]; actor = the danger, target = the villager, item = `beast`,
//! `fight`): `danger` (frightened), `fetch` (gone for a child, place = the child's id),
//! `sheltered` (got in), `all_clear`. Panic is rare in real emergencies (Quarantelli; Mawson
//! 2005): they run, but they help each other and keep to their own.

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{Indoors, StoryEvent};

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Around, Resident, ResidentState, Want};
use crate::wildlife::{Animal, Species};
use crate::world_model::Sight;
use crate::{Npc, NpcBrain};

/// Danger seen this far frightens a villager (meters; in front, in the clear).
pub const SEE_M: f64 = 30.0;
/// Danger this near frightens it however it faces (heard, glimpsed): meters.
pub const HEAR_M: f64 = 12.0;
/// A neighbour's "Run!" heard this far: meters.
pub const SHOUT_M: f64 = 25.0;
/// It cowers a moment first when danger is this near (meters) for this long (seconds).
pub const COWER_M: f64 = 3.0;
pub const COWER_S: f64 = 1.5;
/// It makes for home when home is within this (meters).
pub const HOME_M: f64 = 90.0;
/// A child of its household out of doors within this is fetched first (meters).
pub const FETCH_M: f64 = 40.0;
/// A fetched child walks this far behind (meters); it is taken in hand within this.
pub const HAND_M: f64 = 1.6;
/// A guard with no body to fight with watches from this far (meters).
pub const WATCH_M: f64 = 10.0;
/// Over when nothing dangerous has been this near (meters) for this long (seconds).
pub const NEAR_M: f64 = 45.0;
pub const QUIET_S: f64 = 30.0;
/// A blow struck is a danger this long (seconds).
pub const BLOW_S: f64 = 4.0;
/// How often villagers look about for danger (seconds).
pub const LOOK_S: f64 = 0.3;

/// What frightens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreatKind {
    Beast,
    Fight,
    /// One they know for a killer ([`crate::regard`]): only those who know it run.
    Killer,
}

impl ThreatKind {
    pub fn name(self) -> &'static str {
        match self {
            ThreatKind::Beast => "beast",
            ThreatKind::Fight => "fight",
            ThreatKind::Killer => "killer",
        }
    }
}

/// Something dangerous this step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Threat {
    pub e: Entity,
    pub at: DVec3,
    pub kind: ThreatKind,
}

/// A villager's fright (in its [`ResidentState`]; not saved).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fright {
    pub from: Entity,
    pub kind: ThreatKind,
    /// Where it last knew the danger to be, and when anything dangerous was last near.
    pub at: DVec3,
    pub near: f64,
    pub since: f64,
    pub cower_until: f64,
    /// Where it runs to (in a room: `inside` names it).
    pub goal: Option<DVec3>,
    pub inside: bool,
    pub sheltered: bool,
    /// The child it has gone to fetch, and whether it has them in hand.
    pub fetch: Option<Entity>,
    pub in_hand: bool,
    /// The grown one taking it home.
    pub follow: Option<Entity>,
    /// A guard standing to (its body fights), or keeping watch.
    pub guard: bool,
}

/// What the village knows of the dangers about it.
#[derive(Resource, Debug, Default, Clone)]
pub struct Dangers {
    /// This step's dangers.
    pub threats: Vec<Threat>,
    /// Blows struck lately (where, by whom, when).
    pub(crate) blows: Vec<(DVec3, Entity, f64)>,
    /// "Run!" shouts lately (where, the danger, its kind, when).
    pub(crate) shouts: Vec<(DVec3, Entity, ThreatKind, DVec3, f64)>,
    /// Guards to stand to (true) or down (false) next step, and those standing to.
    pub(crate) arm: Vec<(Entity, bool)>,
    pub armed: Vec<Entity>,
    pub(crate) next_look: f64,
    /// Nobody minds danger (films, tests).
    pub quiet: bool,
}

/// Dangerous to people.
pub fn dangerous(s: Species) -> bool {
    matches!(s, Species::Wolf | Species::Bear)
}

/// A villager as the danger sees it.
struct Person {
    e: Entity,
    pos: DVec3,
    facing: Vec3,
    id: String,
    households: Vec<String>,
    frail: bool,
    guard: bool,
    outside: bool,
    fright: Option<Fright>,
}

fn household_of(r: &Resident) -> Vec<String> {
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

fn said(kind: &str, from: Entity, who: Entity, k: ThreatKind, place: &str) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor: Some(from),
        target: Some(who),
        item: k.name().into(),
        place: place.to_string(),
        amount: 0.0,
    }
}

/// A place on the floor of room `name` for `id` (each its own, so a household that runs in
/// together doesn't stand in one heap in the middle).
fn room_floor(indoors: &Indoors, name: &str, id: &str) -> Option<DVec3> {
    let r = indoors.room(name)?;
    let b = r.boxes.first()?;
    let h = crate::errands::mix((id, name));
    let u = ((h & 0xffff) as f64 / 65535.0 - 0.5) * 1.1;
    let v = (((h >> 16) & 0xffff) as f64 / 65535.0 - 0.5) * 1.1;
    let half = b.half_extents.as_dvec3();
    let local = b.center.as_dvec3() + DVec3::new(u * half.x, -half.y, v * half.z);
    Some(r.to_local.inverse().transform_point3(local))
}

/// Where one at `me` frightened by danger at `from` runs to, and whether that is indoors.
fn refuge(
    indoors: Option<&Indoors>,
    id: &str,
    home: &str,
    me: DVec3,
    from: DVec3,
) -> (DVec3, bool) {
    if let Some(ind) = indoors {
        if !home.is_empty()
            && let Some(h) = room_floor(ind, home, id)
            && h.distance(me) <= HOME_M
        {
            return (h, true);
        }
        // The nearest roofed room, not past the danger.
        let best = ind
            .rooms
            .iter()
            .filter(|r| r.indoor)
            .filter_map(|r| room_floor(ind, &r.name, id))
            .filter(|c| c.distance(from) > 6.0)
            .min_by(|a, b| a.distance(me).total_cmp(&b.distance(me)));
        if let Some(c) = best {
            return (c, true);
        }
    }
    (crate::errands::flee_point(from, me), false)
}

/// This step's dangers, and who is frightened by them: after the law and the talk, before
/// each villager's own step.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sense_danger(
    d: &mut Dangers,
    residents: &mut Query<crate::days::ResidentItem, Without<crate::dead::Dead>>,
    animals: &Query<(Entity, &Transform, &Animal)>,
    fighters: &Query<(Entity, &Transform, &Npc, &NpcBrain), Without<Animal>>,
    blows: &[(Entity, DVec3)],
    arrests: &[(Entity, Entity)],
    afraid: &[(Entity, Entity)],
    feared: &[(Entity, DVec3)],
    indoors: Option<&Indoors>,
    sight: &Sight,
    now: f64,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) {
    // The watch at grips with one who resisted is the law's, not a brawl to run from.
    let held = |e: Entity| arrests.iter().any(|&(g, c)| g == e || c == e);
    for &(e, at) in blows {
        if !held(e) && !d.armed.contains(&e) {
            d.blows.push((at, e, now));
        }
    }
    d.blows.retain(|b| now - b.2 <= BLOW_S);
    d.shouts.retain(|s| now - s.4 <= 1.5);
    d.threats.clear();
    if d.quiet {
        return;
    }
    for (e, t, a) in animals.iter() {
        if dangerous(a.species) {
            d.threats.push(Threat {
                e,
                at: t.translation,
                kind: ThreatKind::Beast,
            });
        }
    }
    for (e, t, npc, brain) in fighters.iter() {
        if npc.active
            && brain.alert == crate::AlertLevel::Combat
            && !d.armed.contains(&e)
            && !held(e)
        {
            d.threats.push(Threat {
                e,
                at: t.translation,
                kind: ThreatKind::Fight,
            });
        }
    }
    for &(e, at) in feared {
        if !d.threats.iter().any(|t| t.e == e) {
            d.threats.push(Threat {
                e,
                at,
                kind: ThreatKind::Killer,
            });
        }
    }
    for &(at, e, _) in &d.blows {
        if !d.threats.iter().any(|t| t.e == e) {
            d.threats.push(Threat {
                e,
                at,
                kind: ThreatKind::Fight,
            });
        }
    }
    let any_fright = residents.iter().any(|i| i.2.fright.is_some());
    if d.threats.is_empty() && !any_fright && d.armed.is_empty() {
        return;
    }
    let people: Vec<Person> = residents
        .iter()
        .map(|item| Person {
            e: item.0,
            pos: item.3.translation,
            facing: (item.3.rotation * Vec3::NEG_Z)
                .with_y(0.0)
                .normalize_or_zero(),
            id: item.1.id.clone(),
            households: household_of(item.1),
            frail: crate::errands::frail(&item.1.groups),
            guard: crate::law::is_guard(item.1),
            outside: indoors.is_none_or(|i| !i.sheltered(item.3.translation)),
            fright: item.2.fright,
        })
        .collect();
    let look = now >= d.next_look;
    if look {
        d.next_look = now + LOOK_S;
    }
    // The nearest danger to each, and whether it frightens them.
    let mut start: Vec<(Entity, Fright)> = Vec::new();
    let mut near_now: Vec<(Entity, DVec3)> = Vec::new();
    // A killer frightens those who know them for one (and those they shout to), never the
    // watch.
    let minds = |p: &Person, t: &Threat| {
        t.kind != ThreatKind::Killer || (!p.guard && afraid.contains(&(p.e, t.e)))
    };
    for p in &people {
        let nearest = d
            .threats
            .iter()
            .filter(|t| t.e != p.e && (t.kind != ThreatKind::Killer || !p.guard))
            .min_by(|a, b| a.at.distance(p.pos).total_cmp(&b.at.distance(p.pos)));
        if let Some(t) = nearest
            && t.at.distance(p.pos) <= NEAR_M
        {
            near_now.push((p.e, t.at));
        }
        if p.fright.is_some() || !look {
            continue;
        }
        let eye = p.pos + DVec3::Y * 1.6;
        let seen = d
            .threats
            .iter()
            .filter(|t| t.e != p.e && minds(p, t))
            .find(|t| {
                let flat = DVec2::new(t.at.x - p.pos.x, t.at.z - p.pos.z).length();
                flat <= HEAR_M
                    || (p.outside || flat < 8.0)
                        && crate::law::notices(
                            sight,
                            eye,
                            p.facing,
                            t.at + DVec3::Y * 0.6,
                            SEE_M,
                            false,
                            &[p.e, t.e],
                        )
            });
        let heard = d.shouts.iter().find(|s| {
            s.0.distance(p.pos) <= SHOUT_M
                && now - s.4 >= 0.3
                && !(p.guard && s.2 == ThreatKind::Killer)
        });
        let (from, kind, at) = match (seen, heard) {
            (Some(t), _) => (t.e, t.kind, t.at),
            (None, Some(s)) => (s.1, s.2, s.3),
            _ => continue,
        };
        let flat = DVec2::new(at.x - p.pos.x, at.z - p.pos.z).length();
        start.push((
            p.e,
            Fright {
                from,
                kind,
                at,
                near: now,
                since: now,
                cower_until: if flat <= COWER_M && !p.guard {
                    now + COWER_S
                } else {
                    now
                },
                goal: None,
                inside: false,
                sheltered: false,
                fetch: None,
                in_hand: false,
                follow: None,
                guard: p.guard,
            },
        ));
    }
    // The grown go for their household's children out of doors first.
    let mut fetching: Vec<Entity> = people
        .iter()
        .filter_map(|p| p.fright.and_then(|f| f.fetch))
        .collect();
    for (e, f) in &mut start {
        let Some(p) = people.iter().find(|p| p.e == *e) else {
            continue;
        };
        if p.frail || p.guard {
            continue;
        }
        let child = people
            .iter()
            .filter(|c| {
                c.frail
                    && c.outside
                    && c.e != p.e
                    && !fetching.contains(&c.e)
                    && c.households.iter().any(|h| p.households.contains(h))
                    && c.pos.distance(p.pos) <= FETCH_M
            })
            .min_by(|a, b| a.pos.distance(p.pos).total_cmp(&b.pos.distance(p.pos)));
        if let Some(c) = child {
            f.fetch = Some(c.e);
            fetching.push(c.e);
            events.push(said("fetch", f.from, p.e, f.kind, &c.id));
        }
    }
    for (e, f) in start {
        let Ok(mut item) = residents.get_mut(e) else {
            continue;
        };
        let pos = item.3.translation;
        events.push(said("danger", f.from, e, f.kind, ""));
        if !f.guard {
            barks.say_quietly(now, e, BarkLine::Run, pos);
            d.shouts.push((pos, f.from, f.kind, f.at, now));
        } else if item.9.is_some() && !d.armed.contains(&e) {
            d.arm.push((e, true));
        }
        item.2.fright = Some(f);
        item.2.chat = None;
    }
    // Danger near: frights go on. A child fetched follows. Quiet a while: over.
    for (e, at) in &near_now {
        if let Ok(mut item) = residents.get_mut(*e)
            && let Some(f) = &mut item.2.fright
        {
            f.near = now;
            f.at = *at;
        }
    }
    let takers: Vec<(Entity, Entity, bool)> = residents
        .iter()
        .filter_map(|i| {
            let f = i.2.fright?;
            Some((i.0, f.fetch?, f.in_hand))
        })
        .collect();
    for (parent, child, in_hand) in takers {
        if let Ok(mut item) = residents.get_mut(child) {
            let from = residents_fright_from(parent, &people);
            let f = item.2.fright.get_or_insert(Fright {
                from: from.unwrap_or(parent),
                kind: ThreatKind::Beast,
                at: DVec3::ZERO,
                near: now,
                since: now,
                cower_until: now,
                goal: None,
                inside: false,
                sheltered: false,
                fetch: None,
                in_hand: false,
                follow: None,
                guard: false,
            });
            if in_hand {
                f.follow = Some(parent);
            }
            f.near = f.near.max(now - 1.0);
        }
    }
    let mut over: Vec<Entity> = Vec::new();
    for mut item in residents.iter_mut() {
        let Some(f) = item.2.fright else { continue };
        if now - f.near > QUIET_S {
            item.2.fright = None;
            events.push(said("all_clear", f.from, item.0, f.kind, ""));
            calm(item.7.as_deref_mut());
            if f.guard {
                over.push(item.0);
            }
        }
    }
    for g in over {
        if d.armed.contains(&g) {
            d.arm.push((g, false));
        }
    }
}

fn residents_fright_from(e: Entity, people: &[Person]) -> Option<Entity> {
    people
        .iter()
        .find(|p| p.e == e)
        .and_then(|p| p.fright.map(|f| f.from))
}

/// Off with fright's pose.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim {
        for p in ["cower", "afraid"] {
            if an.values.get(p).copied().unwrap_or(0.0) != 0.0 {
                an.set(p, 0.0);
            }
        }
    }
}

/// The watch stands to or down: a guard's body's fighting mind takes over while there is
/// danger (it fights what its faction fights), and lets go after. Before the residents' day.
pub(crate) fn stand_to(
    mut d: ResMut<Dangers>,
    mut guards: Query<(&mut Npc, &mut NpcBrain), With<ResidentState>>,
) {
    if d.arm.is_empty() {
        return;
    }
    for (e, on) in std::mem::take(&mut d.arm) {
        let Ok((mut npc, mut brain)) = guards.get_mut(e) else {
            continue;
        };
        npc.active = on;
        brain.next_think = 0.0;
        if on {
            if !d.armed.contains(&e) {
                d.armed.push(e);
            }
        } else {
            d.armed.retain(|&g| g != e);
        }
    }
}

/// What a frightened villager does this step; `None`: not frightened.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fright_want(
    f: &mut Fright,
    who: &Resident,
    a: &Around,
    bodies: &Query<&Transform>,
    events: &mut Vec<StoryEvent>,
    anim: Option<&mut AnimationParams>,
) -> Want {
    let now = a.now;
    let place = a
        .indoors
        .and_then(|i| i.room_at(a.pos))
        .map(|r| r.name.clone())
        .unwrap_or_default();
    let cowering = now < f.cower_until;
    let flat = |p: DVec3| DVec2::new(p.x - a.pos.x, p.z - a.pos.z).length();
    let mut want = Want {
        activity: Activity::Hide,
        look: Some(f.at),
        ..Default::default()
    };
    if cowering {
        want.at = Some(a.pos);
    } else if f.guard {
        // Out, keeping watch on it from a distance (a guard with a body fights instead).
        let goal = crate::errands::gap_point(a.pos, f.at, WATCH_M);
        if f.goal.is_none_or(|g| g.distance(goal) > 2.0) {
            f.goal = Some(goal);
        }
        want.at = f.goal;
        want.run = flat(f.at) > WATCH_M + 6.0;
    } else if let Some(parent) = f.follow
        && let Ok(pt) = bodies.get(parent)
        && !f.sheltered
    {
        // A step behind the one taking it home.
        let p = pt.translation;
        want.at = Some(crate::errands::gap_point(a.pos, p, HAND_M * 0.7));
        want.look = Some(p);
        want.run = flat(p) > HAND_M + 0.6;
        if a.indoors.is_some_and(|i| i.sheltered(a.pos)) && flat(p) < 3.0 {
            f.sheltered = true;
            f.goal = Some(a.pos);
            events.push(said("sheltered", f.from, a.me, f.kind, &place));
        }
    } else if let Some(child) = f.fetch.filter(|_| !f.in_hand)
        && let Ok(ct) = bodies.get(child)
    {
        let c = ct.translation;
        want.at = Some(crate::errands::gap_point(a.pos, c, 0.9));
        want.look = Some(c);
        want.run = true;
        if flat(c) <= HAND_M {
            f.in_hand = true;
        }
    } else {
        if f.goal.is_none() {
            let (g, inside) = refuge(a.indoors, &who.id, &who.home, a.pos, f.at);
            f.goal = Some(g);
            f.inside = inside;
        }
        want.at = f.goal;
        // There, or in out of its way near enough (a chair or a bed in the way).
        let indoors_now = f.inside && a.indoors.is_some_and(|i| i.sheltered(a.pos));
        let there = f
            .goal
            .is_some_and(|g| flat(g) < 1.2 || (indoors_now && flat(g) < 2.5));
        want.run = !there;
        if there && !f.sheltered {
            f.sheltered = true;
            events.push(said("sheltered", f.from, a.me, f.kind, &place));
        }
        if f.sheltered {
            // In: facing the way it came in, listening.
            want.run = false;
        }
    }
    let (cower, afraid) = (
        if cowering { 1.0 } else { 0.0 },
        if f.sheltered || f.guard { 0.0 } else { 1.0 },
    );
    if let Some(an) = anim {
        for (p, v) in [("cower", cower), ("afraid", afraid)] {
            if an.values.get(p).copied().unwrap_or(0.0) != v {
                an.set(p, v);
            }
        }
    }
    want
}
