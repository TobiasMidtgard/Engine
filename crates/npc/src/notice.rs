//! Noticing takes a moment. A villager doesn't know someone is there the instant they come
//! into view: it makes them out over a moment or two, slower the further off, the darker it
//! is, the more they are at the edge of its eye, and the lower and stiller they keep. A sound
//! it can't place makes it look, then go and look. Sneaking works.
//!
//! * **The meter.** Each villager awake keeps how sure it is that someone is there (0 to 1):
//!   making the player out fills it ([`fill_rate`]: about [`QUICK_S`] right in front close by
//!   in good light, [`FAR_S`] at the far edge of sight, far slower in the dark, from the side
//!   of the eye, crouched or standing still), and it ebbs once they are out of sight. Behind
//!   it, it hears one walking upright a few meters off ([`STEPS_M`]) and turns; crouched
//!   steps it doesn't hear.
//!   As Splinter Cell: Blacklist's guards build a sighting over time while you stay in their
//!   cone, and Thief's guards climb through alert levels before they know you are there.
//! * **Hm?** At [`CURIOUS`], when it is slow to make them out, it stops and stares that way
//!   until it is sure ([`BarkLine::Huh`]; `curious`). One plainly in view close by is simply
//!   known.
//! * **Who's there?** Gone from sight at [`SEARCH`] or more, or on a noise it can't place (a footstep near, a stone
//!   thrown, a door), it goes to look where it saw or heard it, with a light after dark, and
//!   looks about there ([`BarkLine::WhoThere`]; `search`, place = the room). Nothing found in
//!   [`SEARCH_S`]: "Must have been the wind" ([`BarkLine::Nothing`]; `gave_up`), and it goes
//!   back to what it was doing, calmer a while ([`CALM_S`]).
//! * **There you are.** Full: it knows they are there (`noticed`). Only then does the rest of
//!   the town's law and manners see them: the household tells a trespasser to get out, the
//!   watch asks who goes there, the town knows a thief or a name, villagers greet.
//!
//! Story words: actor = the one made out (none for a noise nobody made), target = the
//! villager, item = `sight` or `noise`, place = the room it looks in.

use engine_core::prelude::*;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::{Indoors, StoryEvent};

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Around, Phase, Want};
use crate::world_model::Sight;

/// How often villagers look about for someone (seconds).
pub const LOOK_S: f64 = 0.2;
/// Farthest a villager makes someone out in good light (meters; less in the dark).
pub const SEE_M: f64 = 25.0;
/// Making someone out right in front at arm's length in good light (seconds), and at the far
/// edge of sight.
pub const QUICK_S: f64 = 0.35;
pub const FAR_S: f64 = 4.0;
/// In front: within this cosine of the way it faces (about 70 degrees either side); the edge
/// of the eye beyond, to [`EDGE_COS`] (about 100 degrees), fills at [`EDGE`] the rate.
pub const FRONT_COS: f32 = 0.34;
pub const EDGE_COS: f32 = -0.17;
pub const EDGE: f32 = 0.3;
/// This near (meters) one feels someone there whichever way it faces, at [`BEHIND`] the rate.
pub const NEAR_M: f64 = 2.5;
pub const BEHIND: f32 = 0.5;
/// Footsteps of one walking upright are heard this far behind (meters); running, further.
/// Crouched, they make none.
pub const STEPS_M: f64 = 6.0;
pub const RUN_STEPS_M: f64 = 11.0;
/// Crouched, standing still, running: the rate is scaled by these.
pub const CROUCHED: f32 = 0.4;
pub const STILL: f32 = 0.55;
pub const RUNNING: f32 = 1.6;
/// Stages of the meter: it looks, then goes to look.
pub const CURIOUS: f32 = 0.35;
pub const SEARCH: f32 = 0.7;
/// It only stops to look ("Hm?") when making them out would still take longer than this
/// (seconds); one plainly in view close by is simply known.
pub const SLOW_S: f32 = 0.8;
/// Out of sight this long (seconds), the meter ebbs at [`EBB`] a second.
pub const EBB_AFTER_S: f64 = 2.0;
pub const EBB: f32 = 0.15;
/// It stands and looks at most this long (seconds) before it goes back or goes to look.
pub const STARE_S: f64 = 4.0;
/// It looks about where it saw or heard something this long (seconds) after getting there,
/// and gives up after this long in all.
pub const SEARCH_S: f64 = 10.0;
pub const SEARCH_GIVE_UP_S: f64 = 30.0;
/// Stands this far short of the place it looks (meters), and looks about this far round it.
pub const LOOK_GAP_M: f64 = 0.8;
pub const LOOK_ROUND_M: f64 = 3.0;
/// After giving up it is calmer this long (seconds): a noise makes it look, not go.
pub const CALM_S: f64 = 25.0;
/// Once it knows someone is there, it keeps knowing while it sees them, and this long
/// (seconds) after.
pub const KNOW_S: f64 = 20.0;
/// A noise is heard within its own reach, but not past this (meters); a quieter one than
/// [`FAINT_M`] (a breath) not at all, and one heard from this near or louder than
/// [`LOUD_M`] sends it to look.
pub const HEAR_M: f64 = 30.0;
pub const FAINT_M: f32 = 1.5;
pub const LOUD_M: f32 = 6.0;

/// Unwary, a villager doesn't make out one more than this far above its eye (meters) and
/// steeper than [`ABOVE_SIN`] above level (about 35 degrees): on a roof, a balcony, a wall
/// top. Nobody looks up who isn't looking for someone ([`Wary::look_up`]).
pub const ABOVE_M: f64 = 3.0;
pub const ABOVE_SIN: f64 = 0.57;

/// A villager on its guard: the game marks one that found a body, gave up a search or rang
/// the alarm, till its watch ends. It makes people out `sight_mul` times as far, its eye
/// `cone_add_deg` wider either side (the front and the edge of it), and with `look_up` it
/// sees those above it too.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Wary {
    pub sight_mul: f32,
    pub cone_add_deg: f32,
    pub look_up: bool,
}

impl Default for Wary {
    fn default() -> Self {
        Self {
            sight_mul: 1.0,
            cone_add_deg: 0.0,
            look_up: false,
        }
    }
}

impl Wary {
    /// A cosine of the eye's edge widened by [`Self::cone_add_deg`].
    fn widen(&self, cos: f32) -> f32 {
        (cos.clamp(-1.0, 1.0).acos() + self.cone_add_deg.max(0.0).to_radians())
            .min(std::f32::consts::PI)
            .cos()
    }
}

/// How far along it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    Unaware,
    /// Stopped to look that way.
    Curious,
    /// Gone to look.
    Search,
    /// Knows someone is there.
    Noticed,
}

/// What one villager makes of something it half saw or heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Suspect {
    /// Who it is making out (the player), if anyone (a noise nobody made: none).
    pub who: Option<Entity>,
    /// How sure it is that someone is there, 0 to 1.
    pub level: f32,
    pub stage: Stage,
    /// Where it last saw or heard them, and when.
    pub cue: DVec3,
    pub cue_at: f64,
    /// When it last made them out (not a noise).
    pub seen: Option<f64>,
    /// When this stage began, and (searching) when it got to the place.
    pub since: f64,
    pub there: Option<f64>,
    /// Which way it looks about (searching), turned each few seconds.
    pub turn: u8,
    /// Calm (after giving up) until.
    pub calm_until: f64,
    /// It heard rather than saw.
    pub by_noise: bool,
}

impl Suspect {
    fn new(now: f64) -> Self {
        Suspect {
            who: None,
            level: 0.0,
            stage: Stage::Unaware,
            cue: DVec3::ZERO,
            cue_at: now,
            seen: None,
            since: now,
            there: None,
            turn: 0,
            calm_until: 0.0,
            by_noise: false,
        }
    }
}

/// What the village half sees and hears ([`crate::notice`]).
#[derive(Resource, Debug, Default, Clone)]
pub struct Notices {
    pub of: Vec<(Entity, Suspect)>,
    /// Where each one made out was last look, and when (for how fast they move).
    pub(crate) last: Vec<(Entity, DVec3, f64)>,
    /// This step's noises (where, how far heard, what made it).
    pub(crate) noises: Vec<(DVec3, f32, Option<Entity>)>,
    pub(crate) next_look: f64,
    /// Everyone notices everyone at once, as before (films, tests of other things).
    pub off: bool,
}

impl Notices {
    pub fn of(&self, e: Entity) -> Option<&Suspect> {
        self.of.iter().find(|s| s.0 == e).map(|s| &s.1)
    }

    /// Does `e` know `who` is there?
    pub fn knows(&self, e: Entity, who: Entity) -> bool {
        self.off
            || self
                .of(e)
                .is_some_and(|s| s.stage == Stage::Noticed && s.who == Some(who))
    }

    /// How sure `e` is that `who` is there, 0 to 1 (for a meter the game shows).
    pub fn level(&self, e: Entity, who: Entity) -> f32 {
        self.of(e)
            .filter(|s| s.who == Some(who))
            .map_or(0.0, |s| s.level)
    }

    /// Stopped to look, or gone to look.
    pub fn busy(&self, e: Entity) -> bool {
        self.of(e)
            .is_some_and(|s| matches!(s.stage, Stage::Curious | Stage::Search))
    }
}

/// How far off (meters) one's footsteps are heard behind a villager: standing or crouched,
/// not at all; walking [`STEPS_M`]; running [`RUN_STEPS_M`].
pub fn steps_m(speed: f32) -> f64 {
    if speed < 0.3 {
        0.0
    } else if speed > 4.0 {
        RUN_STEPS_M
    } else {
        STEPS_M
    }
}

/// How fast (of the whole meter, a second) one at `d` meters makes someone out who could be
/// seen `far` off in this light: [`QUICK_S`] close by to [`FAR_S`] at the edge.
pub fn fill_rate(d: f64, far: f64) -> f32 {
    if far <= 0.0 || d > far {
        return 0.0;
    }
    let u = (d / far).clamp(0.0, 1.0);
    (1.0 / (QUICK_S + (FAR_S - QUICK_S) * u.powf(1.4))) as f32
}

fn told(kind: &str, s: &Suspect, me: Entity, place: &str) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor: s.who,
        target: Some(me),
        item: if s.by_noise { "noise" } else { "sight" }.into(),
        place: place.to_string(),
        amount: f64::from(s.level),
    }
}

fn room(indoors: Option<&Indoors>, at: DVec3) -> String {
    indoors
        .and_then(|i| i.room_at(at))
        .map(|r| r.name.clone())
        .unwrap_or_default()
}

/// The village looks and listens: each villager awake fills its meter by what it makes out of
/// those in `focus` (`lit`: how far they can be made out for the light on them), and is
/// stirred by this step's noises; stages are told as they are reached.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_notice(
    n: &mut Notices,
    residents: &mut Query<crate::days::ResidentItem, Without<crate::dead::Dead>>,
    bodies: &Query<&Transform>,
    moves: &dyn Fn(Entity) -> Option<LocomotionState>,
    focus: &[Entity],
    seen_far: &dyn Fn(Entity, f64) -> f64,
    busy: &dyn Fn(Entity) -> bool,
    wary: &dyn Fn(Entity) -> Option<Wary>,
    indoors: Option<&Indoors>,
    sight: &Sight,
    now: f64,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) {
    n.of.retain(|(e, _)| residents.contains(*e));
    if n.off {
        n.of.clear();
        n.noises.clear();
        return;
    }
    if now < n.next_look {
        return;
    }
    let noises = std::mem::take(&mut n.noises);
    let dt = (now - (n.next_look - LOOK_S)).clamp(0.0, 1.0) as f32;
    n.next_look = now + LOOK_S;
    // How each one made out moves: crouched, still, running.
    let mut how: Vec<(Entity, DVec3, f32, bool)> = Vec::new();
    for &f in focus {
        let Ok(t) = bodies.get(f) else { continue };
        let at = t.translation;
        let loco = moves(f);
        let speed = match loco {
            Some(l) if l.velocity != Vec3::ZERO || l.mode != LocomotionMode::Idle => {
                l.velocity.with_y(0.0).length()
            }
            _ => match n.last.iter().find(|l| l.0 == f) {
                Some(&(_, p, t)) if now > t => (flat(at, p) / (now - t)) as f32,
                _ => 0.0,
            },
        };
        let low = loco.is_some_and(|l| l.mode == LocomotionMode::Crouch);
        how.push((f, at, speed, low));
    }
    n.last.clear();
    n.last.extend(how.iter().map(|h| (h.0, h.1, now)));
    let mut told_now: Vec<StoryEvent> = Vec::new();
    for item in residents.iter() {
        let me = item.0;
        let st = item.2;
        let asleep = st.activity == Activity::Sleep && st.phase == Phase::Using;
        if item.8 || item.9.is_some_and(|b| b.active) || asleep || st.dead {
            n.of.retain(|s| s.0 != me);
            continue;
        }
        let pos = item.3.translation;
        let facing = (item.3.rotation * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or_zero();
        let eye = pos + DVec3::Y * 1.6;
        // Something more pressing on its mind: it doesn't stop to look.
        let pressed = busy(me)
            || item.10.is_some()
            || st.hue.is_some()
            || st.fright.is_some()
            || st.alarm.is_some()
            || st.at_body.is_some();
        let k = match n.of.iter().position(|s| s.0 == me) {
            Some(k) => k,
            None => {
                n.of.push((me, Suspect::new(now)));
                n.of.len() - 1
            }
        };
        let s = &mut n.of[k].1;
        let guard = wary(me).unwrap_or_default();
        let (front_cos, edge_cos) = (guard.widen(FRONT_COS), guard.widen(EDGE_COS));
        let see_m = SEE_M * guard.sight_mul.max(0.0) as f64;
        // What it makes out.
        let mut best: Option<(Entity, DVec3, f32)> = None;
        for &(f, at, speed, low) in &how {
            if f == me {
                continue;
            }
            let chest = at + DVec3::Y * if low { 0.7 } else { 1.2 };
            let d = flat(pos, at);
            let far = seen_far(f, see_m);
            if d > far.max(NEAR_M).max(steps_m(speed)) {
                continue;
            }
            let up = chest.y - eye.y;
            if !guard.look_up && up > ABOVE_M && up > ABOVE_SIN * chest.distance(eye) {
                continue;
            }
            let to = (at - pos).as_vec3().with_y(0.0).normalize_or_zero();
            let cos = to.dot(facing);
            let mut rate = if cos >= front_cos {
                fill_rate(d, far)
            } else if cos >= edge_cos {
                fill_rate(d, far) * EDGE
            } else if d <= NEAR_M {
                fill_rate(d, far.max(NEAR_M)) * BEHIND
            } else if !low && d <= steps_m(speed) {
                // Footsteps behind it: it turns to see who walks there.
                fill_rate(d, far.max(d)) * BEHIND
            } else {
                0.0
            };
            if rate <= 0.0 || sight.visibility(eye, chest, &[me, f]) <= 0.3 {
                continue;
            }
            if low {
                rate *= CROUCHED;
            }
            if speed < 0.3 {
                rate *= STILL;
            } else if speed > 4.0 {
                rate *= RUNNING;
            }
            if best.is_none_or(|b| rate > b.2) {
                best = Some((f, at, rate));
            }
        }
        let was = s.stage;
        // (How long it still takes to make them out at this rate: a quick look needs no "Hm?".)
        let slow = best.is_none_or(|b| (1.0 - s.level) / b.2.max(1e-3) > SLOW_S);
        if let Some((f, at, rate)) = best {
            if s.who != Some(f) && s.stage != Stage::Noticed {
                s.who = Some(f);
            }
            s.level = (s.level + rate * dt).min(1.0);
            s.cue = at;
            s.cue_at = now;
            s.seen = Some(now);
            s.by_noise = false;
        } else {
            // A noise it can't place: not its own, not a neighbour's it can see making it.
            let heard = noises
                .iter()
                .filter(|(at, r, src)| {
                    *r >= FAINT_M
                        && *src != Some(me)
                        && src.is_none_or(|e| !residents.contains(e))
                        && at.distance(pos) <= f64::from(*r).min(HEAR_M)
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some(&(at, r, src)) = heard
                && s.stage != Stage::Noticed
            {
                let near = at.distance(pos) <= LOOK_ROUND_M * 2.0;
                let to = if now < s.calm_until {
                    CURIOUS
                } else if r >= LOUD_M || near {
                    SEARCH
                } else {
                    CURIOUS
                };
                s.level = s.level.max(to);
                s.cue = at;
                s.cue_at = now;
                s.by_noise = true;
                if src.is_some() {
                    s.who = src;
                } else if s.stage == Stage::Unaware {
                    s.who = None;
                }
                // (A new noise while searching: it looks there now.)
                if s.stage == Stage::Search {
                    s.there = None;
                }
            } else if now - s.cue_at > EBB_AFTER_S && s.stage != Stage::Search {
                s.level = (s.level - EBB * dt).max(0.0);
            }
        }
        // Stages.
        let place = |c: DVec3| room(indoors, c);
        let seen_now = s.seen == Some(now);
        if s.level >= 1.0 && seen_now {
            if s.stage != Stage::Noticed {
                s.stage = Stage::Noticed;
                s.since = now;
                told_now.push(told("noticed", s, me, &place(s.cue)));
            }
        } else if s.stage == Stage::Noticed {
            if s.seen.is_none_or(|t| now - t > KNOW_S) {
                s.stage = Stage::Unaware;
                s.level = 0.0;
                s.who = None;
            }
        } else if s.level >= SEARCH
            && s.stage != Stage::Search
            && !pressed
            && (!seen_now || s.by_noise)
        {
            // Half made out and then gone from sight, or a noise: it goes to look. (While it
            // still sees them it stands and stares until it is sure.)
            s.stage = Stage::Search;
            s.since = now;
            s.there = None;
            s.turn = 0;
            barks.say_quietly(now, me, BarkLine::WhoThere, pos);
            told_now.push(told("search", s, me, &place(s.cue)));
        } else if s.level >= CURIOUS && s.stage == Stage::Unaware && !pressed && slow {
            s.stage = Stage::Curious;
            s.since = now;
            barks.say_quietly(now, me, BarkLine::Huh, pos);
            told_now.push(told("curious", s, me, &place(s.cue)));
        } else if s.stage == Stage::Curious
            && (s.level < CURIOUS * 0.5
                || (now - s.since > STARE_S && now - s.cue_at > EBB_AFTER_S))
        {
            s.stage = Stage::Unaware;
            s.level = s.level.min(CURIOUS * 0.5);
        } else if s.stage == Stage::Search {
            let looked = s.there.is_some_and(|t| now - t > SEARCH_S);
            if looked || now - s.since > SEARCH_GIVE_UP_S {
                barks.say_quietly(now, me, BarkLine::Nothing, pos);
                told_now.push(told("gave_up", s, me, &place(s.cue)));
                s.stage = Stage::Unaware;
                s.level = 0.0;
                s.who = None;
                s.calm_until = now + CALM_S;
            }
        }
        // Something more pressing calls it off.
        if pressed && matches!(s.stage, Stage::Curious | Stage::Search) && was == s.stage {
            s.stage = Stage::Unaware;
            s.level = s.level.min(CURIOUS * 0.5);
        }
    }
    events.extend(told_now);
}

/// One that stopped to look, or went to look: what it does this step.
pub(crate) fn notice_want(n: &mut Notices, a: &Around) -> Option<Want> {
    let (_, s) = n.of.iter_mut().find(|s| s.0 == a.me)?;
    match s.stage {
        Stage::Curious => Some(Want {
            activity: Activity::Curious,
            at: Some(a.pos),
            look: Some(s.cue + DVec3::Y * 1.0),
            facing: Some((s.cue - a.pos).as_vec3().with_y(0.0).normalize_or(a.facing)),
            ..Default::default()
        }),
        Stage::Search => {
            let d = flat(a.pos, s.cue);
            let goal = crate::errands::gap_point(a.pos, s.cue, LOOK_GAP_M);
            // There: close, or as close as it gets (someone stands on the very spot).
            let stopped = a.standing && a.target.is_some_and(|t| flat(t, goal) < 0.5);
            if s.there.is_none() && (d <= LOOK_GAP_M + 0.4 || (stopped && d <= LOOK_GAP_M + 1.5)) {
                s.there = Some(a.now);
            }
            let look = match s.there {
                None => s.cue + DVec3::Y * 1.0,
                Some(t) => {
                    // Looks about: the place, then round it, a few seconds each way.
                    let k = ((a.now - t) / 2.5) as u32;
                    s.turn = k as u8;
                    let base = (s.cue - a.pos).as_vec3().with_y(0.0).normalize_or(a.facing);
                    let ang = [0.0f32, 1.1, -1.1, 2.4, -2.4][(k % 5) as usize];
                    let dir = Quat::from_rotation_y(ang) * base;
                    a.pos + dir.as_dvec3() * LOOK_ROUND_M + DVec3::Y * 1.2
                }
            };
            Some(Want {
                activity: Activity::Search,
                at: Some(if s.there.is_some() { a.pos } else { goal }),
                look: Some(look),
                ..Default::default()
            })
        }
        _ => None,
    }
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_and_in_good_light_is_quick_far_off_slow_and_past_sight_never() {
        assert!((1.0 / fill_rate(0.0, SEE_M) as f64 - QUICK_S).abs() < 1e-6);
        assert!((1.0 / fill_rate(SEE_M, SEE_M) as f64 - FAR_S).abs() < 1e-3);
        assert!(fill_rate(5.0, SEE_M) > fill_rate(15.0, SEE_M));
        // In the dark sight is shorter: the same distance takes longer.
        assert!(fill_rate(5.0, 8.0) < fill_rate(5.0, SEE_M));
        assert_eq!(fill_rate(9.0, 8.0), 0.0);
    }
}
