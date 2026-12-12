//! Disguises. The game puts the player in someone else's clothes (a guard's coat, a warden's
//! seal and cloak, a priest's habit, a hood) and says so with story words; the village then sees
//! the clothes before the face.
//!
//! * **Not known at a glance.** A villager who knows the player (for a thief, a killer, by name)
//!   only knows them again up close ([`face_m`], by how good the disguise is) after a look of
//!   [`FACE_S`]; until then word of them, what they think of them and the watch's "who goes
//!   there" pass them by as a stranger. Seen through once, that villager knows them again in it.
//! * **The real thing looks closer.** Those who wear what the disguise is (the watch for a
//!   guard's coat, the priest for a habit: [`wears_it`]) grow suspicious of a face they don't
//!   know within [`CLOSE_M`], quicker the nearer, and quicker still for odd ways (running,
//!   creeping crouched, standing in someone's home: [`ODD`]). Half sure, they ask "Do I know
//!   you?" ([`BarkLine::DoIKnowYou`]; `suspicious`); sure, "You're not one of us!"
//!   ([`BarkLine::NotOneOfUs`]; `unmasked`): seen through. Out of their sight it ebbs.
//! * **Blown.** A crime done in it gives it away to everyone (`disguise_blown`).
//!
//! As Hitman's enforcers, who alone see through the outfit they wear while others take it at
//! face value, The Outer Worlds' disguises, which hold only so long near the faction they
//! imitate, and Kingdom Come: Deliverance, where a guard's coat lets you pass but those who know
//! you see your face up close.
//!
//! Story words the game writes: `disguise` {actor: who, item: what it is (`guard`, `watch`,
//! `seal`, `priest`, `hood`, ...), amount: how good, 0 to 1}, `undisguise` {actor}; and from
//! the story's "Do I know you?" talk, actor = the disguised, target = the villager:
//! `talked_past` (a lie talked them round: its suspicion starts again) and `seen_through` (the
//! lie failed). Story words written here: actor = the disguised, target = the villager, item =
//! the disguise: `suspicious`, `unmasked` (also when one of those it imitates knows the face
//! up close), `disguise_blown` (target none).

use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::locomotion::{LocomotionMode, LocomotionState};

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Phase, Resident};

/// A villager who knows someone sees their face through a disguise this near (meters), for a
/// poor one; a good one ([`face_m`]) halves it.
pub const FACE_M: f64 = 3.0;
/// ... after looking this long (seconds).
pub const FACE_S: f64 = 1.5;
/// Those who wear the real thing grow suspicious this near (meters) ...
pub const CLOSE_M: f64 = 10.0;
/// ... at up to this much a second (of the whole), close by, for a poor disguise.
pub const SUSPECT_RATE: f32 = 0.45;
/// Odd ways (running, creeping, standing in a home) make it this much quicker.
pub const ODD: f32 = 2.5;
/// Out of sight, suspicion ebbs this much a second.
pub const EBB: f32 = 0.05;
/// Half sure: "Do I know you?", and it comes up to look ...
pub const ASK_AT: f32 = 0.5;
/// ... this near (meters).
pub const LOOK_M: f64 = 1.5;

/// What someone wears to pass as another.
#[derive(Debug, Clone, PartialEq)]
pub struct Disguise {
    /// What it is ("guard", "seal", "priest", "hood").
    pub what: String,
    /// How good (0 to 1).
    pub quality: f32,
}

/// The village's disguises: who wears what, who has seen through whom, and how suspicious
/// those who wear the real thing are.
#[derive(Resource, Debug, Default, Clone)]
pub struct Disguises {
    /// No suspicion grows (a film's "before").
    pub quiet: bool,
    pub on: Vec<(Entity, Disguise)>,
    /// (villager, disguised): seen through, for good.
    pub seen: Vec<(Entity, Entity)>,
    /// (villager, disguised, how long it has looked at the face up close, suspicion, asked).
    looks: Vec<(Entity, Entity, f64, f32, bool)>,
    /// Given away by a crime, to be told.
    pub(crate) blown: Vec<(Entity, String)>,
    /// (villager, disguised, where): half sure, it comes up for a closer look.
    close_in: Vec<(Entity, Entity, DVec3)>,
    last: f64,
}

impl Disguises {
    pub fn of(&self, who: Entity) -> Option<&Disguise> {
        self.on.iter().find(|d| d.0 == who).map(|d| &d.1)
    }

    /// Does `villager` see `who` for who they are (no disguise, or seen through)?
    pub fn known(&self, villager: Entity, who: Entity) -> bool {
        self.of(who).is_none() || self.seen.contains(&(villager, who))
    }

    /// Does `villager` take `who` for one of its own ("guard" in a guard's coat to the watch)?
    pub fn passes_as(&self, villager: Entity, who: Entity, what: &[&str]) -> bool {
        self.of(who).is_some_and(|d| {
            what.contains(&d.what.as_str()) && !self.seen.contains(&(villager, who))
        })
    }

    /// Is `villager` coming up for a closer look at someone?
    pub(crate) fn closing_in(&self, villager: Entity) -> bool {
        self.close_in.iter().any(|c| c.0 == villager)
    }

    /// How suspicious `villager` is of `who` (0 to 1).
    pub fn suspicion(&self, villager: Entity, who: Entity) -> f32 {
        self.looks
            .iter()
            .find(|l| l.0 == villager && l.1 == who)
            .map_or(0.0, |l| l.3)
    }

    /// The game's story words: put on, taken off; a crime gives it away.
    pub(crate) fn hear(&mut self, ev: &StoryEvent) {
        let Some(who) = ev.actor else { return };
        match ev.kind.as_str() {
            "disguise" => {
                self.on.retain(|d| d.0 != who);
                self.seen.retain(|s| s.1 != who);
                self.looks.retain(|l| l.1 != who);
                self.on.push((
                    who,
                    Disguise {
                        what: ev.item.clone(),
                        quality: (ev.amount as f32).clamp(0.0, 1.0),
                    },
                ));
            }
            "undisguise" => self.off(who),
            // The story's talk: a lie talked the villager past it (its suspicion starts
            // again), or the lie failed (seen through).
            "talked_past" => {
                if let Some(v) = ev.target {
                    for l in self.looks.iter_mut().filter(|l| l.0 == v && l.1 == who) {
                        l.2 = 0.0;
                        l.3 = 0.0;
                        l.4 = false;
                    }
                    self.close_in.retain(|c| c.0 != v || c.1 != who);
                }
            }
            "seen_through" => {
                if let Some(v) = ev.target
                    && self.of(who).is_some()
                    && !self.seen.contains(&(v, who))
                {
                    self.seen.push((v, who));
                    self.looks.retain(|l| l.0 != v || l.1 != who);
                    self.close_in.retain(|c| c.0 != v || c.1 != who);
                }
            }
            _ => {}
        }
    }

    /// Seen doing a crime in it: everyone knows the clothes now.
    pub(crate) fn blow(&mut self, who: Entity) {
        if let Some(d) = self.of(who) {
            self.blown.push((who, d.what.clone()));
            self.off(who);
        }
    }

    fn off(&mut self, who: Entity) {
        self.on.retain(|d| d.0 != who);
        self.seen.retain(|s| s.1 != who);
        self.looks.retain(|l| l.1 != who);
    }
}

/// Half sure of someone in its coat, one of the watch comes up to look them in the face.
pub(crate) fn disguise_want(d: &Disguises, a: &crate::days::Around) -> Option<crate::days::Want> {
    let &(_, _, them) = d.close_in.iter().find(|c| c.0 == a.me)?;
    let d = DVec2::new(a.pos.x - them.x, a.pos.z - them.z).length();
    let goal = crate::errands::gap_point(a.pos, them, LOOK_M);
    Some(crate::days::Want {
        activity: Activity::Curious,
        at: Some(if d <= LOOK_M + 0.5 { a.pos } else { goal }),
        look: Some(them + DVec3::Y * 1.6),
        facing: Some((them - a.pos).as_vec3().with_y(0.0).normalize_or(a.facing)),
        ..Default::default()
    })
}

/// How near (meters) one who knows them sees a face through a disguise this good.
pub fn face_m(quality: f32) -> f64 {
    FACE_M * (1.0 - 0.5 * f64::from(quality.clamp(0.0, 1.0)))
}

/// Does this villager wear the real thing the disguise imitates (and so look closer)?
pub fn wears_it(who: &Resident, what: &str) -> bool {
    match what {
        "guard" | "watch" => crate::law::is_guard(who),
        // A hood imitates no one.
        "hood" | "" => false,
        w => who
            .groups
            .iter()
            .any(|g| g.split(['.', '_', '-', ' ']).any(|p| p == w)),
    }
}

/// The village looks at the disguised: those who know them see the face up close, those who
/// wear the real thing grow suspicious. `noticed`: does the villager know they are there.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_disguise(
    d: &mut Disguises,
    residents: &mut Query<crate::days::ResidentItem, Without<crate::dead::Dead>>,
    bodies: &Query<&Transform>,
    moves: &dyn Fn(Entity) -> Option<LocomotionState>,
    noticed: &dyn Fn(Entity, Entity) -> bool,
    in_a_home: &dyn Fn(DVec3) -> bool,
    now: f64,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) {
    let dt = (now - d.last).clamp(0.0, 0.25);
    d.last = now;
    for (who, what) in std::mem::take(&mut d.blown) {
        events.push(StoryEvent {
            kind: "disguise_blown".into(),
            actor: Some(who),
            target: None,
            item: what,
            place: String::new(),
            amount: 0.0,
        });
    }
    if d.on.is_empty() {
        return;
    }
    d.close_in.clear();
    let on = d.on.clone();
    let mut live: Vec<(Entity, Entity)> = Vec::new();
    for (f, dis) in &on {
        let Ok(ft) = bodies.get(*f) else { continue };
        let at = ft.translation;
        let odd = moves(*f).is_some_and(|l| {
            l.mode == LocomotionMode::Crouch
                || matches!(l.mode, LocomotionMode::Run | LocomotionMode::Sprint)
        }) || in_a_home(at);
        for item in residents.iter() {
            let (me, res, st) = (item.0, item.1, item.2);
            if st.dead
                || (st.activity == Activity::Sleep && st.phase == Phase::Using)
                || d.seen.contains(&(me, *f))
                || !noticed(me, *f)
            {
                continue;
            }
            let dist =
                DVec2::new(item.3.translation.x - at.x, item.3.translation.z - at.z).length();
            let enforcer = wears_it(res, &dis.what);
            if dist > CLOSE_M.max(face_m(dis.quality)) {
                continue;
            }
            live.push((me, *f));
            let k = match d.looks.iter().position(|l| l.0 == me && l.1 == *f) {
                Some(k) => k,
                None => {
                    d.looks.push((me, *f, 0.0, 0.0, false));
                    d.looks.len() - 1
                }
            };
            let l = &mut d.looks[k];
            // Up close, a face it knows: it knows them.
            if dist <= face_m(dis.quality) {
                l.2 += dt;
            } else {
                l.2 = 0.0;
            }
            let mut through = l.2 >= FACE_S;
            let told = |kind: &str| StoryEvent {
                kind: kind.into(),
                actor: Some(*f),
                target: Some(me),
                item: dis.what.clone(),
                place: String::new(),
                amount: 0.0,
            };
            // One of those it imitates knows its own up close: seen through, quietly (the
            // story hears it). (Anyone else seeing the face only knows it if it knew it.)
            if through && enforcer && !d.quiet {
                events.push(told("unmasked"));
            }
            // One who wears the real thing looks closer.
            if enforcer && !d.quiet && !through {
                let near = (1.0 - dist / CLOSE_M).clamp(0.0, 1.0) as f32;
                let rate = SUSPECT_RATE * near * (1.25 - dis.quality) * if odd { ODD } else { 1.0 };
                l.3 = (l.3 + rate * dt as f32).min(1.0);
                if l.3 >= ASK_AT && !l.4 {
                    l.4 = true;
                    barks.say_quietly(now, me, BarkLine::DoIKnowYou, item.3.translation);
                    events.push(told("suspicious"));
                }
                if l.3 >= 1.0 {
                    barks.say_quietly(now, me, BarkLine::NotOneOfUs, item.3.translation);
                    events.push(told("unmasked"));
                    through = true;
                }
            }
            if through {
                d.seen.push((me, *f));
            } else if l.4 {
                d.close_in.push((me, *f, at));
            }
        }
    }
    // Out of their sight, it ebbs.
    let dtf = dt as f32;
    d.looks.retain_mut(|l| {
        if live.contains(&(l.0, l.1)) || d.seen.contains(&(l.0, l.1)) {
            return !d.seen.contains(&(l.0, l.1));
        }
        l.2 = 0.0;
        l.3 = (l.3 - EBB * dtf).max(0.0);
        l.3 > 0.0 || l.4
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_disguise_needs_a_closer_look() {
        assert!(face_m(1.0) < face_m(0.0));
        assert_eq!(face_m(0.0), FACE_M);
    }

    #[test]
    fn the_watch_wears_a_guards_coat_and_the_priest_a_habit() {
        let mut watch = Resident::new("npc.w", Default::default());
        watch.groups.push("town.watch".into());
        assert!(wears_it(&watch, "guard"));
        assert!(!wears_it(&watch, "priest"));
        let mut priest = Resident::new("npc.p", Default::default());
        priest.groups.push("trade.priest".into());
        assert!(wears_it(&priest, "priest"));
        assert!(!wears_it(&priest, "hood"));
    }
}
