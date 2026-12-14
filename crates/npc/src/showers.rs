//! Caught in a shower. When the rain comes on, those out in the street do not walk home through
//! it: they run for the nearest doorway with a hand up over their heads and wait it out there,
//! pressed in under the lintel, two or three strangers to a door, passing remarks about it; when
//! it has passed they step out, hold a hand out to feel for drops, and go on with their day. If
//! it sets in they give up waiting and make a run for home.
//!
//! * **Caught.** As it starts to rain, everyone out of doors and free (not at anything that has
//!   its own way with the rain, not on watch) is caught ([`Showers::in_100`]), once a shower.
//!   Home this near ([`HOME_DASH_M`]), or nearer than any doorway, it runs straight home (param
//!   `cover_head`, run); else it runs for the nearest doorway within [`COVER_M`] with room in it
//!   ([`SLOTS`] to a door, [`SLOT_APART_M`] apart, in under the lintel [`IN_DOOR_M`]). Story
//!   word `rained_on` {actor, item: the house whose door, or `home`}.
//! * **Under the lintel.** There it shakes the water off (trigger `shake_off`), folds its arms
//!   against the damp (param `arms_folded`), faces out at the street, and now and then looks up
//!   at the sky ([`LOOK_S`]). Two or more at a door talk by turns ([`TURN_S`]):
//!   "Where did that come from?" ([`BarkLine::Downpour`], said quietly).
//! * **Passed over.** Dry for [`CLEAR_S`], each steps out a pace, holds a hand out palm up
//!   (trigger `feel_rain`) and looks up ([`STEP_OUT_S`]); one at a door says so
//!   ([`BarkLine::Clearing`]); story word `shower_over`. Then back to its day.
//! * **Set in.** Still raining after [`SET_IN_S`] (each its own), it makes a run for home with a
//!   hand over its head; story word `set_in`.
//!
//! Pedestrians walk faster in the rain and take covered ways when they can (Lam, Tam et al.,
//! Hong Kong Polytechnic, experimental and modelling studies of walking in rainfall), and in a
//! sudden shower a street empties into its doorways, arcades and awnings and fills again when
//! it passes, the commonest sight in any town in a wet climate. In the games: Red Dead
//! Redemption 2's townsfolk run hunched with a hand over their hats and wait under the porches,
//! and the cities of the Assassin's Creed series empty under awnings when it rains.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::chores::Yard;
use crate::days::{Activity, Around, Want};

/// A doorway this near (m) is run to; nearer home than any doorway, or home this near, it runs
/// home.
pub const COVER_M: f64 = 45.0;
pub const HOME_DASH_M: f64 = 10.0;
/// Home no more than this much farther (m) than the nearest doorway, it runs home instead.
pub const HOME_PREFER_M: f64 = 5.0;
/// This many to a doorway, this far apart along the wall (m), this far in under the lintel from
/// the door's ground point (m, toward the door).
pub const SLOTS: usize = 3;
pub const SLOT_APART_M: f64 = 0.55;
pub const IN_DOOR_M: f64 = -0.7;
/// Dry this long (s) and it has passed over.
pub const CLEAR_S: f64 = 20.0;
/// Still raining after this long under a door (s, between, each its own), it makes a run for it.
pub const SET_IN_S: [f64; 2] = [150.0, 330.0];
/// It looks up at the sky every so often (s, between), for this long (s).
pub const LOOK_S: [f64; 2] = [5.0, 11.0];
pub const LOOK_UP_S: f64 = 2.2;
/// Talk by turns at a doorway (s, between).
pub const TURN_S: [f64; 2] = [3.5, 7.0];
/// Stepping out: a pace out from the door (m), the hand held out this long (s).
pub const STEP_OUT_M: f64 = 1.0;
pub const STEP_OUT_S: f64 = 3.5;
/// At its place within this (m), or gives up getting there after this (s).
pub const THERE_M: f64 = 0.6;
pub const GOING_MOST_S: f64 = 60.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// A doorway out of the rain: a house's (`key` its room) or any door out of a building, its
/// ground point before the door and the way out of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Cover {
    pub key: String,
    pub door: DVec3,
    pub out: DVec3,
}

impl Cover {
    /// The doorways of a town: each household's way out, and every door out of a building
    /// (ground point [`crate::chores::DOOR_OUT_M`] out), one to a place.
    pub fn gather(
        yards: &HashMap<String, Option<Yard>>,
        doors: impl IntoIterator<Item = (String, DVec3, DVec3)>,
    ) -> Vec<Cover> {
        let mut v: Vec<Cover> = yards
            .iter()
            .filter_map(|(h, y)| {
                y.as_ref().map(|y| Cover {
                    key: h.clone(),
                    door: y.door,
                    out: y.out,
                })
            })
            .collect();
        v.sort_by(|a, b| a.key.cmp(&b.key));
        for (key, door, out) in doors {
            if v.iter().all(|c| flat(c.door, door) > 1.5) {
                v.push(Cover { key, door, out });
            }
        }
        v
    }

    /// The house this doorway belongs to (`key` up to a `#`).
    fn house(&self) -> &str {
        self.key.split('#').next().unwrap_or(&self.key)
    }
}

/// A resident as the shower sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Walker {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
    pub home: String,
    /// Out of doors (not under a roof).
    pub out: bool,
    /// Calm and not at anything that has its own way with the rain.
    pub free: bool,
    /// Not alarmed, frightened, mourning or the like.
    pub calm: bool,
}

/// Where one caught in it is in the shower.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    /// Running for the doorway (or home).
    Running,
    /// Under the lintel, since when.
    Under(f64),
    /// Stepped out after, since when.
    Out(f64),
}

/// One caught in the rain.
#[derive(Debug, Clone, PartialEq)]
pub struct Caught {
    pub who: Entity,
    pub id: String,
    pub home: String,
    /// The house whose doorway it shelters in; empty when it runs home.
    pub door: String,
    pub slot: usize,
    /// Where it stands (or runs to) and the way it faces there.
    pub at: DVec3,
    pub face: DVec3,
    pub stage: Stage,
    pub since: f64,
}

/// Where one caught in it goes and how.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    pub at: DVec3,
    pub face: Option<DVec3>,
    pub look: Option<DVec3>,
    pub run: bool,
    pub cover_head: bool,
    pub arms_folded: bool,
    pub talking: bool,
}

/// Showers in the street: who is caught, where they shelter.
#[derive(Resource, Debug, Default)]
pub struct Showers {
    /// No one is caught (they walk home in it, as before).
    pub quiet: bool,
    /// Of those out when it comes on, this many in a hundred are caught (the rest walk on).
    pub in_100: Option<u64>,
    pub caught: Vec<Caught>,
    /// Lines to say (said quietly), triggers to fire.
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    /// The town's doorways ([`Cover::gather`]), and the count of portals and yards they were
    /// gathered from.
    pub covers: Vec<Cover>,
    pub seen: (usize, usize),
    /// Caught already this shower.
    done: Vec<Entity>,
    left: Vec<Entity>,
    shower: u64,
    wet_since: Option<f64>,
    dry_since: Option<f64>,
    /// The talker at each doorway, until when.
    turns: HashMap<String, (Entity, f64)>,
    /// Looking up at the sky until, next look at.
    looks: HashMap<Entity, (f64, f64)>,
    at: HashMap<Entity, DVec3>,
}

impl Showers {
    pub fn of(&self, who: Entity) -> Option<&Caught> {
        self.caught.iter().find(|c| c.who == who)
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.of(who).is_some()
    }

    /// Raining since (game clock), while this shower lasts.
    pub fn raining_since(&self) -> Option<f64> {
        self.wet_since.filter(|_| self.dry_since.is_none())
    }

    /// Those let go this step (back to their day).
    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// Has the shower passed over (dry long enough)?
    fn passed(&self, now: f64) -> bool {
        self.dry_since.is_some_and(|d| now - d >= CLEAR_S)
    }

    /// A doorway's place `slot`: in under the lintel, along the wall.
    fn place(yard: &Cover, slot: usize) -> DVec3 {
        let right = DVec3::new(-yard.out.z, 0.0, yard.out.x);
        let side = match slot {
            0 => 0.0,
            1 => 1.0,
            _ => -1.0,
        };
        yard.door + yard.out * IN_DOOR_M + right * side * SLOT_APART_M
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Walker],
        covers: &[Cover],
        yards: &HashMap<String, Option<Yard>>,
        raining: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        // The weather: a new shower when it comes on after it had passed.
        if raining {
            if self.wet_since.is_none() {
                self.wet_since = Some(now);
                self.shower += 1;
                self.done.clear();
            }
            self.dry_since = None;
        } else if self.wet_since.is_some() {
            self.dry_since.get_or_insert(now);
            if self.passed(now) && self.caught.is_empty() {
                self.wet_since = None;
                self.dry_since = None;
            }
        }
        let find = |who: Entity| folk.iter().find(|f| f.who == who);
        let said = |kind: &str, who: Entity, item: &str| StoryEvent {
            kind: kind.into(),
            actor: Some(who),
            item: item.into(),
            ..Default::default()
        };
        // Caught: as it comes on, those out in it run for cover.
        if raining && !self.quiet {
            let odds = self.in_100.unwrap_or(100);
            for f in folk {
                if !f.free
                    || !f.out
                    || self.busy(f.who)
                    || self.done.contains(&f.who)
                    || mix((&f.id, self.shower, "shower")) % 100 >= odds
                {
                    continue;
                }
                self.done.push(f.who);
                let home = home_door(covers, yards, &f.home);
                let home_m = home.as_ref().map_or(f64::MAX, |y| flat(f.pos, y.door));
                // The nearest doorway with room in it (not its own).
                let used =
                    |h: &str, k: usize| self.caught.iter().any(|c| c.door == h && c.slot == k);
                let cover = covers
                    .iter()
                    .filter(|c| f.home.is_empty() || !c.house().starts_with(f.home.as_str()))
                    .filter_map(|c| {
                        let k = (0..SLOTS).find(|&k| !used(&c.key, k))?;
                        let d = flat(f.pos, c.door);
                        (d < COVER_M).then(|| (d, c.key.clone(), k, Self::place(c, k), c.out))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let to_home = home.filter(|_| {
                    home_m < HOME_DASH_M
                        || cover.as_ref().is_none_or(|c| home_m <= c.0 + HOME_PREFER_M)
                });
                let c = if let Some(y) = to_home {
                    Caught {
                        who: f.who,
                        id: f.id.clone(),
                        home: f.home.clone(),
                        door: String::new(),
                        slot: 0,
                        at: y.door,
                        face: -y.out,
                        stage: Stage::Running,
                        since: now,
                    }
                } else if let Some((_, h, slot, at, out)) = cover {
                    Caught {
                        who: f.who,
                        id: f.id.clone(),
                        home: f.home.clone(),
                        door: h,
                        slot,
                        at,
                        face: out,
                        stage: Stage::Running,
                        since: now,
                    }
                } else {
                    continue;
                };
                let item = if c.door.is_empty() {
                    "home".to_string()
                } else {
                    c.door.clone()
                };
                events.push(said("rained_on", f.who, &item));
                self.caught.push(c);
            }
        }
        // Each caught: running, under the lintel, stepped out.
        let passed = self.passed(now);
        let mut gone = Vec::new();
        let mut spoke: Vec<String> = Vec::new();
        for k in 0..self.caught.len() {
            let c = self.caught[k].clone();
            let Some(f) = find(c.who) else {
                gone.push(k);
                continue;
            };
            self.at.insert(c.who, f.pos);
            if !f.calm {
                gone.push(k);
                continue;
            }
            match c.stage {
                Stage::Running => {
                    if flat(f.pos, c.at) < THERE_M {
                        if c.door.is_empty() {
                            // Home: in it goes, out of the wet.
                            events.push(said("home_dry", c.who, &c.home));
                            gone.push(k);
                        } else {
                            self.caught[k].stage = Stage::Under(now);
                            self.triggers.push((c.who, "shake_off"));
                            let next = now + between(mix((&c.id, self.shower, "look")), LOOK_S);
                            self.looks.insert(c.who, (0.0, next));
                            // The first in at a doorway with others there says something.
                            let others = self.caught.iter().any(|o| {
                                o.who != c.who && o.door == c.door && o.stage != Stage::Running
                            });
                            if others && !spoke.contains(&c.door) {
                                spoke.push(c.door.clone());
                                self.said.push((c.who, f.pos, BarkLine::Downpour));
                            }
                        }
                    } else if now - c.since > GOING_MOST_S {
                        gone.push(k);
                    }
                }
                Stage::Under(since) => {
                    if passed {
                        // Passed over: a pace out, a hand out for the drops.
                        let out = c.face;
                        self.caught[k].at = c.at + out * STEP_OUT_M;
                        self.caught[k].stage = Stage::Out(now);
                        self.triggers.push((c.who, "feel_rain"));
                        if !spoke.contains(&c.door) {
                            spoke.push(c.door.clone());
                            self.said.push((c.who, f.pos, BarkLine::Clearing));
                        }
                        events.push(said("shower_over", c.who, &c.door));
                    } else if self.dry_since.is_none()
                        && now - since > between(mix((&c.id, self.shower, "set_in")), SET_IN_S)
                    {
                        // Set in: a run for home.
                        if let Some(y) = home_door(covers, yards, &c.home) {
                            let me = &mut self.caught[k];
                            me.door.clear();
                            me.at = y.door;
                            me.face = -y.out;
                            me.stage = Stage::Running;
                            me.since = now;
                            events.push(said("set_in", c.who, &c.home));
                        }
                    }
                }
                Stage::Out(since) => {
                    if now - since > STEP_OUT_S {
                        gone.push(k);
                    }
                }
            }
        }
        gone.sort_unstable();
        gone.dedup();
        for k in gone.into_iter().rev() {
            let c = self.caught.remove(k);
            self.looks.remove(&c.who);
            self.at.remove(&c.who);
            self.left.push(c.who);
        }
        // Looking up at the sky now and then.
        for c in &self.caught {
            if let Stage::Under(_) = c.stage
                && let Some(l) = self.looks.get_mut(&c.who)
                && now >= l.1
            {
                l.0 = now + LOOK_UP_S;
                l.1 = now + between(mix((&c.id, self.shower, l.1.to_bits())), LOOK_S);
            }
        }
        // Talk by turns at each doorway with two or more under it.
        let mut doors_now: Vec<&str> = self
            .caught
            .iter()
            .filter(|c| matches!(c.stage, Stage::Under(_)))
            .map(|c| c.door.as_str())
            .collect();
        doors_now.sort_unstable();
        doors_now.dedup();
        let mut turns = HashMap::new();
        for d in doors_now {
            let under: Vec<&Caught> = self
                .caught
                .iter()
                .filter(|c| c.door == d && matches!(c.stage, Stage::Under(_)))
                .collect();
            if under.len() < 2 {
                continue;
            }
            let (mut who, mut until) = self.turns.get(d).copied().unwrap_or((under[0].who, 0.0));
            if now >= until || !under.iter().any(|c| c.who == who) {
                let k = under.iter().position(|c| c.who == who).map_or(0, |k| k + 1);
                let next = under[k % under.len()];
                who = next.who;
                until = now + between(mix((d, self.shower, until.to_bits())), TURN_S);
                // Now and then a remark about it, out loud.
                if mix((d, self.shower, until.to_bits(), "say")) % 3 == 0
                    && let Some(p) = self.at.get(&who)
                {
                    self.said.push((who, *p, BarkLine::Downpour));
                }
            }
            turns.insert(d.to_string(), (who, until));
        }
        self.turns = turns;
    }

    /// Where `who` goes and how, if caught.
    pub fn goal_of(&self, who: Entity, now: f64) -> Option<Goal> {
        let c = self.of(who)?;
        let sky = c.at + c.face * 3.0 + DVec3::Y * 5.0;
        Some(match c.stage {
            Stage::Running => Goal {
                at: c.at,
                face: None,
                look: None,
                run: true,
                cover_head: true,
                arms_folded: false,
                talking: false,
            },
            Stage::Under(_) => {
                let talking = self.turns.get(&c.door).is_some_and(|t| t.0 == who);
                let looking = self.looks.get(&who).is_some_and(|l| now < l.0);
                // Looking at the one talking, else out at the street, else up at the sky.
                let talker = self
                    .turns
                    .get(&c.door)
                    .filter(|t| t.0 != who)
                    .and_then(|t| self.at.get(&t.0))
                    .map(|p| *p + DVec3::Y * 1.6);
                let look = if looking {
                    Some(sky)
                } else {
                    talker.or(Some(c.at + c.face * 6.0 + DVec3::Y * 1.5))
                };
                Goal {
                    at: c.at,
                    face: Some(c.face),
                    look,
                    run: false,
                    cover_head: false,
                    arms_folded: !talking,
                    talking,
                }
            }
            Stage::Out(_) => Goal {
                at: c.at,
                face: Some(c.face),
                look: Some(sky),
                run: false,
                cover_head: false,
                arms_folded: false,
                talking: false,
            },
        })
    }
}

/// The door of `home`: its yard, else a doorway of the house.
fn home_door(covers: &[Cover], yards: &HashMap<String, Option<Yard>>, home: &str) -> Option<Cover> {
    if home.is_empty() {
        return None;
    }
    yards
        .get(home)
        .and_then(|y| y.as_ref())
        .map(|y| Cover {
            key: home.to_string(),
            door: y.door,
            out: y.out,
        })
        .or_else(|| covers.iter().find(|c| c.house().starts_with(home)).cloned())
}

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

/// Off with the shower's poses (the hand over the head, the folded arms, the talking hands).
pub(crate) fn calm(mut anim: Option<&mut AnimationParams>) {
    poses(
        anim.as_deref_mut(),
        &[("cover_head", false), ("arms_folded", false)],
    );
    crate::chat::hands(anim, 0.0, 0);
}

/// What one caught in the rain wants this step.
pub(crate) fn shower_want(
    s: &Showers,
    a: &Around,
    mut anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let g = s.goal_of(a.me, a.now)?;
    poses(
        anim.as_deref_mut(),
        &[("cover_head", g.cover_head), ("arms_folded", g.arms_folded)],
    );
    crate::chat::hands(anim, if g.talking { 0.7 } else { 0.0 }, 1);
    Some(Want {
        activity: Activity::Shower,
        at: Some(g.at),
        facing: g.face.map(|f| f.as_vec3()),
        look: g.look,
        run: g.run,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yard(x: f64) -> Option<Yard> {
        Some(Yard {
            door: DVec3::new(x, 0.0, 0.0),
            out: DVec3::Z,
            pile: None,
        })
    }

    fn walker(k: u32, x: f64, z: f64, home: &str) -> Walker {
        Walker {
            who: Entity::from_raw_u32(k + 1).unwrap(),
            id: format!("npc.w{k}"),
            pos: DVec3::new(x, 0.0, z),
            home: home.into(),
            out: true,
            free: true,
            calm: true,
        }
    }

    #[test]
    fn caught_in_a_shower_they_run_for_doors_and_step_out_after() {
        let yards: HashMap<String, Option<Yard>> = [
            ("house_a".to_string(), yard(0.0)),
            ("house_b".to_string(), yard(10.0)),
            ("house_c".to_string(), yard(80.0)),
        ]
        .into_iter()
        .collect();
        let mut s = Showers::default();
        // Four far from home in the street before house_a and house_b, one near its own door.
        let mut folk = vec![
            walker(0, 1.0, 6.0, "house_c"),
            walker(1, 2.0, 7.0, "house_c"),
            walker(2, 9.0, 6.0, "house_c"),
            walker(3, 4.0, 8.0, "house_c"),
            walker(4, 79.0, 5.0, "house_c"),
        ];
        let covers = Cover::gather(&yards, []);
        let mut ev = Vec::new();
        s.tend(&folk, &covers, &yards, true, 0.0, &mut ev);
        assert_eq!(s.caught.len(), 5);
        assert!(
            s.of(folk[4].who).unwrap().door.is_empty(),
            "near home: home"
        );
        let doors: Vec<&str> = s.caught[..4].iter().map(|c| c.door.as_str()).collect();
        assert!(doors.iter().all(|d| *d == "house_a" || *d == "house_b"));
        // Walk them all there.
        for f in folk.iter_mut() {
            f.pos = s.of(f.who).unwrap().at;
        }
        s.tend(&folk, &covers, &yards, true, 1.0, &mut ev);
        assert_eq!(s.let_go(), vec![folk[4].who], "home and in");
        assert!(
            s.caught.iter().all(|c| matches!(c.stage, Stage::Under(_))),
            "{:?}",
            s.caught
        );
        assert!(!s.triggers.is_empty());
        // Talk under the door; arms folded on the rest.
        for t in 2..20 {
            s.tend(&folk, &covers, &yards, true, t as f64, &mut ev);
        }
        assert!(!s.turns.is_empty(), "they talk");
        // Not caught twice.
        s.tend(&folk, &covers, &yards, true, 21.0, &mut ev);
        assert_eq!(s.caught.len(), 4);
        // It stops; they wait to be sure, then step out and go.
        s.tend(&folk, &covers, &yards, false, 30.0, &mut ev);
        assert!(s.caught.iter().all(|c| matches!(c.stage, Stage::Under(_))));
        s.tend(&folk, &covers, &yards, false, 30.0 + CLEAR_S, &mut ev);
        assert!(s.caught.iter().all(|c| matches!(c.stage, Stage::Out(_))));
        assert!(s.said.iter().any(|l| l.2 == BarkLine::Clearing));
        s.tend(&folk, &covers, &yards, false, 35.0 + CLEAR_S, &mut ev);
        assert!(s.caught.is_empty());
        assert_eq!(s.let_go().len(), 4);
        assert!(ev.iter().any(|e| e.kind == "shower_over"));
    }

    #[test]
    fn when_it_sets_in_they_run_home() {
        let yards: HashMap<String, Option<Yard>> = [
            ("house_a".to_string(), yard(0.0)),
            ("house_c".to_string(), yard(60.0)),
        ]
        .into_iter()
        .collect();
        let mut s = Showers::default();
        let mut folk = vec![walker(0, 1.0, 6.0, "house_c")];
        let covers = Cover::gather(&yards, []);
        let mut ev = Vec::new();
        s.tend(&folk, &covers, &yards, true, 0.0, &mut ev);
        folk[0].pos = s.caught[0].at;
        s.tend(&folk, &covers, &yards, true, 1.0, &mut ev);
        s.tend(&folk, &covers, &yards, true, 2.0 + SET_IN_S[1], &mut ev);
        let c = &s.caught[0];
        assert!(c.door.is_empty() && c.stage == Stage::Running);
        assert!(s.goal_of(c.who, 0.0).unwrap().cover_head);
        assert!(ev.iter().any(|e| e.kind == "set_in"));
    }
}
