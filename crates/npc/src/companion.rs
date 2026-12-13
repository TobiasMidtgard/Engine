//! Companions (G10): a fighter who travels with someone (the player, mostly), keeps out of
//! their way, keeps up, fights beside them, keeps still when they sneak, waits where told and,
//! pushed too far, leaves.
//!
//! Research: engine-design/rpg-gap-plan/npc-wave3-research.md (Skyrim's follow settings,
//! The Last of Us's Ellie, Uncharted 4's follow positions, Baldur's Gate 3's approval, God of
//! War's Atreus).
//!
//! - **Following.** It walks a slot behind the leader, a little to one side, out of the
//!   leader's way ([`FOLLOW_BACK`], [`FOLLOW_SIDE`]): the slot is picked again only once the
//!   leader has gone [`REPICK_M`] from where it was picked ([`REPICK_MOVING_M`] while it walks
//!   on), or turned to face it, so it doesn't dance about round someone shuffling. Near the slot it walks, further back it jogs, beyond [`SPRINT_M`] it runs flat
//!   out, never slower than the leader is going.
//! - **Never in the way.** Standing in front of a leader who comes on, it steps aside (a fresh
//!   slot behind).
//! - **Keeping up.** Lost more than [`WARP_M`] behind, and where the leader can't see it (behind
//!   them, or very far), or stuck for [`STUCK_S`] with no way through, it is put just behind
//!   the leader, as Ellie is: never in sight.
//! - **Fighting.** With a foe in sight its own mind fights (squads, tactics, its skills), on a
//!   leash: further than [`LEASH_M`] from the leader it comes back first.
//! - **Sneaking.** While the leader crouches and nothing is fighting yet, it crouches and walks,
//!   and foes don't see it until a fight starts (Ellie again: a companion must never give the
//!   player away).
//! - **Told what to do** ([`CompanionCommand`], `npc.companion`): follow, wait here (it fights
//!   from there; after [`WAIT_HOURS`] game hours it gives up and goes home), attack that one,
//!   dismiss. Each answers with a quiet bark ([`crate::bark::BarkLine`]), no noise.
//! - **Essential** (`npc.companion` `essential: true`; an RPG sets it below Hard, as
//!   Skyrim's followers): at 0 health it goes down but does not die (no `Died`; story event
//!   `companion_down`), and once no foe near it is fighting ([`ESSENTIAL_FIGHT_M`]) and it has
//!   lain [`ESSENTIAL_DOWN_S`], it gets up with [`ESSENTIAL_UP_HEALTH`] of its health
//!   (`companion_up`) and comes on again.
//! - **Approval** (`npc.approve`, −100..100): at [`WARN_AT`] and [`WARN_AT_2`] it warns
//!   (`StoryEvent` `companion_warns`), at [`LEAVE_AT`] it leaves (`companion_leaves`).

use engine_core::prelude::*;
use engine_world::{GameClock, LocomotionMode, LocomotionState, PersistentIds, StoryEvent};

use crate::agent::{Npc, NpcBrain, NpcOrder};
use crate::bark::{BarkLine, Barks};
use crate::errands::Whom;
use crate::faction::Faction;
use crate::nav::{NavAgent, PathStatus};
use crate::perception::NpcMemory;

/// An essential companion lies down at least this long (s, its own clock) ...
pub const ESSENTIAL_DOWN_S: f64 = 8.0;
/// ... and until no foe this near it is still fighting (m) ...
pub const ESSENTIAL_FIGHT_M: f64 = 30.0;
/// ... then gets up with this share of its health.
pub const ESSENTIAL_UP_HEALTH: f32 = 0.35;
/// The follow slot: this far behind the leader (m) ...
pub const FOLLOW_BACK: f64 = 2.2;
/// ... and this far to its side (m).
pub const FOLLOW_SIDE: f64 = 1.2;
/// The slot is picked again once the leader is this far from where it was picked (m).
pub const REPICK_M: f64 = 4.0;
/// ... or this far, while the leader is walking or running on (m).
pub const REPICK_MOVING_M: f64 = 1.0;
/// Within this of the slot it walks (m; Skyrim's 1.8 m).
pub const WALK_M: f64 = 1.8;
/// Beyond this it runs flat out (m; Skyrim's 7.1 m).
pub const SPRINT_M: f64 = 7.0;
/// Lost this far behind, it is brought up behind the leader where the leader can't see (m).
pub const WARP_M: f64 = 40.0;
/// Beyond this, the leader can't see it whichever way they face (m).
pub const OUT_OF_SIGHT_M: f64 = 90.0;
/// Stuck this long with no way to the leader and over [`STUCK_M`] off, it is brought up too.
pub const STUCK_S: f64 = 3.0;
pub const STUCK_M: f64 = 12.0;
/// In a fight it comes back to the leader first from beyond this (m).
pub const LEASH_M: f64 = 25.0;
/// Told to wait, it gives up and goes home after this many game hours (Skyrim's 72).
pub const WAIT_HOURS: f64 = 72.0;
/// Approval warnings and the parting (Baldur's Gate 3's thresholds).
pub const WARN_AT: i32 = -20;
pub const WARN_AT_2: i32 = -40;
pub const LEAVE_AT: i32 = -50;

/// What it was last told.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum CompanionCommand {
    /// With the leader.
    #[default]
    Follow,
    /// Wait here (it fights from here). `since`: game hours (or world seconds without a
    /// `GameClock`) it was told.
    Wait { at: DVec3, since: f64 },
    /// Go for this one, then follow again.
    Attack { target: Whom },
    /// Not travelling with anyone any more (dismissed, or it left).
    Gone,
}

/// On an [`Npc`] that travels with someone. Saved (the leader by `PersistentId`).
#[derive(Component, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Companion {
    pub leader: Whom,
    pub command: CompanionCommand,
    /// −100..100: what it thinks of the leader.
    pub approval: i32,
    /// Its own faction before it joined (given back when it goes).
    pub former: Option<Faction>,
    /// Which side of the leader it walks (+1 right, −1 left).
    pub side: f32,
    /// Goes down at 0 health and gets up after the fight instead of dying.
    pub essential: bool,
    #[serde(skip)]
    pub state: CompanionState,
}

impl Default for Companion {
    fn default() -> Self {
        Self {
            leader: Whom::default(),
            command: CompanionCommand::Follow,
            approval: 0,
            former: None,
            side: -1.0,
            essential: false,
            state: CompanionState::default(),
        }
    }
}

impl Companion {
    pub fn new(leader: Whom) -> Self {
        Self {
            leader,
            ..Default::default()
        }
    }

    /// Change approval by `delta`; what it says about it, if anything (`companion_warns` or
    /// `companion_leaves`).
    pub fn approve(&mut self, delta: i32) -> Option<&'static str> {
        let was = self.approval;
        self.approval = (self.approval + delta).clamp(-100, 100);
        let now = self.approval;
        if self.command == CompanionCommand::Gone {
            return None;
        }
        if now <= LEAVE_AT {
            self.command = CompanionCommand::Gone;
            return Some("companion_leaves");
        }
        let crossed = |at: i32| was > at && now <= at;
        (crossed(WARN_AT) || crossed(WARN_AT_2)).then_some("companion_warns")
    }

    /// Into a new frame (`WorldShift`).
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        if let CompanionCommand::Wait { at, .. } = &mut self.command {
            *at = s.point(*at);
        }
        let st = &mut self.state;
        st.slot = st.slot.map(|p| s.point(p));
        st.slot_for = s.point(st.slot_for);
        st.leader_at = st.leader_at.map(|p| s.point(p));
        st.warp = st.warp.map(|p| s.point(p));
    }
}

/// What it works out step to step (not saved).
#[derive(Debug, Clone, Default)]
pub struct CompanionState {
    /// Where it is making for behind the leader, and where the leader was when it was picked.
    pub slot: Option<DVec3>,
    pub slot_for: DVec3,
    /// The leader's way (flat, smoothed) and speed (m/s), and where it was last step.
    pub heading: Vec3,
    pub leader_speed: f32,
    pub leader_at: Option<DVec3>,
    /// Fighting on its own mind this step (a foe in sight).
    pub fighting: bool,
    /// Keeping still with a sneaking leader: foes don't see it until a fight starts.
    pub shadowing: bool,
    /// Brought up behind the leader: where (the revive pass, which moves NPCs, puts it there).
    pub warp: Option<DVec3>,
    /// Since when it has had no way to the leader (world seconds).
    pub stuck_since: Option<f64>,
    /// The command it last answered with a bark.
    pub answered: Option<CompanionCommand>,
    /// Down (an essential one, knocked out): told as it went down, to tell when it is up.
    pub down: bool,
}

/// The slot behind a leader at `leader` going `heading` (flat, unit), on `side`.
pub fn follow_slot(leader: DVec3, heading: Vec3, side: f32) -> DVec3 {
    let h = heading.as_dvec3();
    let right = DVec3::new(-h.z, 0.0, h.x);
    leader - h * FOLLOW_BACK + right * FOLLOW_SIDE * side as f64
}

/// How hard to go for a slot `d` metres off with the leader going `leader_speed` (m/s): a share
/// of the run speed (`run`, m/s), over 1 meaning flat out.
pub fn pace(d: f64, leader_speed: f32, walk: f32, run: f32) -> f32 {
    let by_gap = if d > SPRINT_M {
        1.3
    } else if d > WALK_M + 0.3 {
        0.7
    } else {
        walk / run.max(0.1)
    };
    // Never slower than the leader, a little faster to close the gap.
    let keep_up = leader_speed / run.max(0.1) * if d > WALK_M { 1.2 } else { 1.0 };
    // Coarse steps, so the order (and the think it costs) changes only now and then.
    let p = by_gap.max(keep_up);
    (p * 10.0).ceil() / 10.0
}

/// The leader can't see a point `to` away (flat) from it when facing `heading`: behind them,
/// or too far.
pub fn unseen(to: DVec3, heading: Vec3) -> bool {
    let flat = DVec3::new(to.x, 0.0, to.z);
    let d = flat.length();
    d > OUT_OF_SIGHT_M || (d > 1e-3 && (flat / d).dot(heading.as_dvec3()) < -0.25)
}

type CompanionItem<'a> = (
    Entity,
    &'a Transform,
    &'a mut Companion,
    &'a mut Npc,
    &'a mut NpcBrain,
    &'a NpcMemory,
    &'a crate::agent::NpcClock,
    &'a crate::agent::NpcMotor,
    Option<&'a mut NavAgent>,
    Option<&'a mut Faction>,
    Has<crate::days::Resident>,
);

/// What a companion reads of its leader.
type LeaderItem = (
    &'static Transform,
    Option<&'static LocomotionState>,
    Option<&'static Faction>,
);

#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct CompanionWorld<'w, 's> {
    time: Res<'w, Time>,
    clock: Option<Res<'w, GameClock>>,
    ids: Option<Res<'w, PersistentIds>>,
    leaders: Query<'w, 's, LeaderItem, Without<Companion>>,
    vitals: Query<'w, 's, &'static crate::agent::NpcVitals>,
    foes: Query<'w, 's, &'static NpcBrain, Without<Companion>>,
    barks: ResMut<'w, Barks>,
    story: MessageWriter<'w, StoryEvent>,
}

fn give(brain: &mut NpcBrain, order: Option<NpcOrder>) {
    if brain.order != order {
        brain.order = order;
        brain.next_think = 0.0;
    }
}

/// Leads every companion: picks its slot and pace, keeps it up, lets it fight, lets it sneak,
/// carries out its commands (in `NpcSet::Decide`, before the brains think).
pub(crate) fn lead_companions(mut w: CompanionWorld, mut q: Query<CompanionItem>) {
    let now = w.time.elapsed_secs_f64();
    let dt = w.time.delta_secs().max(1e-4);
    let hours = w.clock.as_ref().map(|c| c.total_hours());
    for (me, t, mut comp, mut npc, mut brain, memory, clock, motor, mut nav, faction, resident) in
        &mut q
    {
        let comp = &mut *comp;
        let pos = t.translation;
        // Knocked out and up again (an essential one: the story hears it).
        let downed = w.vitals.get(me).is_ok_and(|v| v.downed);
        if downed != comp.state.down && (comp.essential || !downed) {
            comp.state.down = downed;
            w.story.write(StoryEvent {
                kind: if downed {
                    "companion_down"
                } else {
                    "companion_up"
                }
                .into(),
                actor: Some(me),
                ..Default::default()
            });
        }
        // Answer a new command with a word (quietly: no noise).
        if comp.state.answered.as_ref() != Some(&comp.command) {
            let line = match comp.command {
                CompanionCommand::Follow if comp.state.answered.is_some() => {
                    Some(BarkLine::WithYou)
                }
                CompanionCommand::Follow => None,
                CompanionCommand::Wait { .. } => Some(BarkLine::WaitHere),
                CompanionCommand::Attack { .. } => Some(BarkLine::OnIt),
                CompanionCommand::Gone => Some(BarkLine::Parting),
            };
            if let Some(line) = line {
                w.barks.say_quietly(now, me, line, pos);
            }
            // Gone: one with a day of its own goes back to it.
            if comp.command == CompanionCommand::Gone && resident {
                npc.active = false;
            }
            comp.state.answered = Some(comp.command.clone());
        }
        if comp.command == CompanionCommand::Gone {
            if let (Some(f), Some(mut mine)) = (comp.former.take(), faction) {
                *mine = f;
            }
            comp.state = CompanionState {
                answered: comp.state.answered.take(),
                ..Default::default()
            };
            if matches!(brain.order, Some(NpcOrder::Escort { .. })) {
                give(&mut brain, None);
            }
            continue;
        }
        let Some(leader) = comp.leader.resolve(w.ids.as_deref()) else {
            continue;
        };
        let Ok((lt, loco, lf)) = w.leaders.get(leader) else {
            continue;
        };
        npc.active = true;
        // On the leader's side.
        if let (Some(lf), Some(mut mine)) = (lf, faction)
            && *mine != *lf
        {
            comp.former.get_or_insert(*mine);
            *mine = *lf;
        }
        let lp = lt.translation;
        // The leader's way and speed: what it reports, else how far it went since last step.
        let moved = comp.state.leader_at.map(|p| (lp - p) / dt as f64);
        comp.state.leader_at = Some(lp);
        let v = loco
            .map(|l| l.velocity.as_dvec3())
            .filter(|v| v.length_squared() > 0.01)
            .or(moved)
            .unwrap_or(DVec3::ZERO);
        let flat_v = DVec3::new(v.x, 0.0, v.z);
        let speed = flat_v.length() as f32;
        comp.state.leader_speed = speed;
        if comp.state.heading == Vec3::ZERO {
            let f = lt.forward();
            comp.state.heading = Vec3::new(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z);
        }
        if speed > 0.4 {
            let to = (flat_v / speed as f64).as_vec3();
            comp.state.heading = comp.state.heading.lerp(to, 0.25).normalize_or(to);
        }
        let heading = comp.state.heading;
        let sneaking = loco.is_some_and(|l| l.mode == LocomotionMode::Crouch);
        let to_leader = lp - pos;
        let gap = DVec2::new(to_leader.x, to_leader.z).length();
        // A foe in sight: its own mind fights, on a leash. While the leader sneaks it starts
        // nothing: only a foe already fighting (one that has seen them) counts.
        let mut seen = memory
            .known
            .iter()
            .filter(|k| k.awareness >= 0.8 && clock.now - k.last_seen < 6.0 && k.entity != leader);
        let foe = if sneaking {
            seen.any(|k| {
                w.foes
                    .get(k.entity)
                    .is_ok_and(|b| b.alert == crate::agent::AlertLevel::Combat)
            })
        } else {
            seen.next().is_some()
        };
        comp.state.fighting = foe;
        comp.state.shadowing = sneaking && !foe;
        match comp.command.clone() {
            CompanionCommand::Wait { at, since } => {
                let waited = match hours {
                    Some(h) => h - since,
                    None => (now - since) / 3600.0,
                };
                if waited >= WAIT_HOURS {
                    comp.command = CompanionCommand::Gone;
                    w.story.write(StoryEvent {
                        kind: "companion_leaves".into(),
                        actor: Some(me),
                        target: Some(leader),
                        item: "waited too long".into(),
                        ..Default::default()
                    });
                    continue;
                }
                give(&mut brain, Some(NpcOrder::Hold { at }));
                continue;
            }
            CompanionCommand::Attack { target } => {
                let live = target.resolve(w.ids.as_deref()).filter(|&e| {
                    e != me
                        && e != leader
                        && w.vitals
                            .get(e)
                            .map_or(w.leaders.get(e).is_ok(), |v| !v.downed)
                });
                if let Some(e) = live {
                    give(
                        &mut brain,
                        Some(NpcOrder::Attack {
                            target: e.to_bits(),
                        }),
                    );
                    continue;
                }
                // Down or gone: following again.
                comp.command = CompanionCommand::Follow;
                give(&mut brain, None);
            }
            CompanionCommand::Follow | CompanionCommand::Gone => {}
        }
        if matches!(brain.order, Some(NpcOrder::Attack { .. })) && !foe {
            give(&mut brain, None);
        }
        // Lost behind: brought up where the leader can't see.
        let stuck = nav
            .as_deref()
            .is_some_and(|n| matches!(n.status, Some(PathStatus::Partial | PathStatus::Failed)));
        if stuck && gap > STUCK_M {
            comp.state.stuck_since.get_or_insert(now);
        } else {
            comp.state.stuck_since = None;
        }
        let stuck_long = comp.state.stuck_since.is_some_and(|s| now - s > STUCK_S);
        if (gap > WARP_M || stuck_long) && unseen(pos - lp, heading) && !foe {
            let to = follow_slot(lp, heading, comp.side) - heading.as_dvec3() * 1.0;
            comp.state.warp = Some(DVec3::new(to.x, lp.y, to.z));
            comp.state.slot = None;
            comp.state.stuck_since = None;
            if let Some(n) = nav.as_deref_mut() {
                n.clear();
            }
            give(&mut brain, None);
            continue;
        }
        if foe && gap < LEASH_M {
            if matches!(brain.order, Some(NpcOrder::Escort { .. })) {
                give(&mut brain, None);
            }
            continue;
        }
        // Following: the slot, picked again only when it must be.
        let h = heading.as_dvec3();
        let ahead_of_leader = |p: DVec3| {
            let d = DVec3::new(p.x - lp.x, 0.0, p.z - lp.z);
            d.length() > 0.3 && d.normalize().dot(h) > 0.3
        };
        // Standing in the way of a leader who comes on: step aside, to the side it is on.
        let in_the_way = speed > 0.5 && gap < 3.0 && ahead_of_leader(pos);
        // A leader on the move is followed closely; one shuffling about isn't.
        let again = if speed > 0.8 {
            REPICK_MOVING_M
        } else {
            REPICK_M
        };
        let repick = match comp.state.slot {
            None => true,
            Some(s) => comp.state.slot_for.distance(lp) > again || ahead_of_leader(s) || in_the_way,
        };
        if repick {
            if in_the_way {
                let right = DVec3::new(-h.z, 0.0, h.x);
                comp.side = if (pos - lp).dot(right) >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
            }
            comp.state.slot = Some(follow_slot(lp, heading, comp.side));
            comp.state.slot_for = lp;
        }
        let slot = comp.state.slot.unwrap_or(lp);
        let d = DVec2::new(slot.x - pos.x, slot.z - pos.z).length();
        let mut p = pace(d, speed, motor.walk_speed, motor.run_speed);
        if comp.state.shadowing {
            // Sneaking: it walks (crouched, `companion_stance`) however far back it is.
            p = p.min(motor.walk_speed / motor.run_speed.max(0.1));
        }
        give(&mut brain, Some(NpcOrder::Escort { at: slot, pace: p }));
    }
}

/// After the brains: a companion keeping still with a sneaking leader crouches.
pub(crate) fn companion_stance(
    mut q: Query<(&Companion, &mut engine_world::MoveIntent), Without<crate::rest::Resting>>,
) {
    for (c, mut intent) in &mut q {
        if c.state.shadowing && !intent.crouch {
            intent.crouch = true;
            intent.sprint = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slot_is_behind_and_to_one_side() {
        let s = follow_slot(DVec3::ZERO, Vec3::NEG_Z, -1.0);
        assert!(s.z > 2.0, "behind: {s}");
        assert!(s.x < -1.0, "to the left of one facing -z: {s}");
        let s = follow_slot(DVec3::ZERO, Vec3::NEG_Z, 1.0);
        assert!(s.x > 1.0);
    }

    #[test]
    fn it_walks_near_runs_far_and_never_lags_the_leader() {
        let (walk, run) = (1.5, 4.0);
        assert!(pace(1.0, 0.0, walk, run) < 0.5);
        assert!((pace(4.0, 0.0, walk, run) - 0.7).abs() < 1e-6);
        assert!(pace(9.0, 0.0, walk, run) > 1.0, "flat out");
        assert!(pace(1.0, 3.6, walk, run) >= 0.9, "keeps up with a runner");
    }

    #[test]
    fn approval_warns_twice_then_it_leaves() {
        let mut c = Companion::default();
        assert_eq!(c.approve(-10), None);
        assert_eq!(c.approve(-15), Some("companion_warns"));
        assert_eq!(c.approve(-5), None);
        assert_eq!(c.approve(-10), Some("companion_warns"));
        assert_eq!(c.approve(-10), Some("companion_leaves"));
        assert_eq!(c.command, CompanionCommand::Gone);
        assert_eq!(c.approve(-10), None, "gone already");
        assert_eq!(c.approval, -60);
    }

    #[test]
    fn behind_or_far_is_out_of_the_leaders_sight() {
        assert!(unseen(DVec3::new(0.0, 0.0, 30.0), Vec3::NEG_Z));
        assert!(!unseen(DVec3::new(0.0, 0.0, -30.0), Vec3::NEG_Z));
        assert!(unseen(DVec3::new(0.0, 0.0, -120.0), Vec3::NEG_Z));
    }
}
