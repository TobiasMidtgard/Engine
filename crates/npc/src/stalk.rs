//! Wolves on the road at night: a hungry pack hunting a lone traveller.
//!
//! A game puts a [`Stalker`] on each wolf of a pack it sends after someone (`npc.spawn_animal`
//! with `hunting`, or `npc.order {attack: id}` on a wolf): the travel game's waylaid trip, a
//! pack that has come down out of a hard winter. The pack then hunts them as the accounts of
//! wolves that took people describe it (Linnell et al., *The fear of wolves*, 2002: the
//! predatory attacks were by wolves that followed and tested, came at people from behind and
//! went for the limbs, and were driven off by people who stood and fought back), and as the
//! wolves of the open-world games players know do it (a ring that closes, one at a time
//! darting in from behind while another holds the eye):
//!
//! 1. **Shadow**: the pack keeps its distance, spread out across the road, low and quiet:
//!    trailing them when it came up from behind, holding the road ahead and giving ground
//!    when it was waiting in their way. For a while, or until they turn and face it.
//! 2. **Circle**: in close, a ring round them that moves as they move, all going one way,
//!    snarling.
//! 3. **Rush**: by turns, the wolf most behind them sprints in; at a couple of meters it drops
//!    low and keeps still for a moment (the tell the wiki's players learn: [`LUNGE_TELL`]),
//!    springs and bites ([`raid::BITE_ON_PEOPLE`]), and backs off to the ring. While it goes
//!    in, the wolf in front of them **feints**: in close and snarling, holding their eye.
//! 4. A wolf that is **struck**, or swung at from close, backs off for a moment and comes on
//!    again.
//! 5. **Breaks off** for the woods when two wolves are hurt (or the last one is struck), when
//!    help comes (two more people within [`CROWD_M`] of them), or when they are gone (dead,
//!    or out of reach). It then lies up there, an ordinary wolf again.

use engine_core::prelude::*;

use crate::raid::{self, Order};
use crate::wildlife::AnimalState;

/// What a stalking wolf is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StalkPhase {
    /// Trailing them, well back.
    #[default]
    Shadow,
    /// The ring round them.
    Circle,
    /// In at them (its turn).
    Rush,
    /// Bitten, missed, struck or swung at: out to the ring again.
    BackOff,
    /// The pack broke off: away to the woods.
    Flee,
    /// Done: lying up a while where it went, then an ordinary wolf again.
    Done,
}

impl StalkPhase {
    pub fn name(self) -> &'static str {
        match self {
            StalkPhase::Shadow => "shadow",
            StalkPhase::Circle => "circle",
            StalkPhase::Rush => "rush",
            StalkPhase::BackOff => "back off",
            StalkPhase::Flee => "flee",
            StalkPhase::Done => "done",
        }
    }
}

/// A wolf hunting someone. Put it on each wolf of the pack (with their [`crate::Herd`]).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Stalker {
    /// Whom it hunts.
    pub prey: Entity,
    /// Where it makes for when the pack breaks off; `None`: away from them, back the way it
    /// came.
    pub woods: Option<DVec3>,
    pub phase: StalkPhase,
    /// When the phase started (its own clock).
    pub since: f64,
    came_from: Option<DVec3>,
    /// When it first had them in reach (the shadowing runs from then).
    pub sighted_at: Option<f64>,
    /// When it last went in (the pack takes turns).
    pub rushed_at: Option<f64>,
    /// A lunge: when it dropped low.
    lunge: Option<f64>,
    /// Bites that landed, rushes made.
    pub bites: u32,
    pub rushes: u32,
    /// Why the pack broke off ("hurt", "help", "gone"), once it has.
    pub broke_off: Option<&'static str>,
}

impl Stalker {
    pub fn new(prey: Entity) -> Self {
        Self {
            prey,
            woods: None,
            phase: StalkPhase::Shadow,
            since: 0.0,
            came_from: None,
            sighted_at: None,
            rushed_at: None,
            lunge: None,
            bites: 0,
            rushes: 0,
            broke_off: None,
        }
    }

    pub fn toward(mut self, woods: DVec3) -> Self {
        self.woods = Some(woods);
        self
    }

    /// Into a new frame (`WorldShift`).
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        self.woods = self.woods.map(|p| s.point(p));
        self.came_from = self.came_from.map(|p| s.point(p));
    }

    fn set(&mut self, phase: StalkPhase, now: f64) {
        if self.phase != phase {
            self.phase = phase;
            self.since = now;
        }
    }

    /// Dropped low, about to spring (the tell).
    pub fn crouching(&self, now: f64) -> bool {
        self.lunge.is_some_and(|at| now < at + LUNGE_TELL)
    }
}

/// The pack trails them this far back (m), spread this far apart across their way.
pub const SHADOW_M: f64 = 26.0;
pub const SHADOW_SPREAD_M: f64 = 5.0;
/// It shadows them this long (s) from first having them in reach, unless they face it.
pub const SHADOW_S: f64 = 12.0;
/// Within this far (m) it has them in reach; further off it closes at a lope.
pub const REACH_M: f64 = 45.0;
/// They have turned on the pack: facing it (cosine) within this far (m).
pub const FACED_COS: f32 = 0.75;
pub const FACED_M: f64 = 30.0;
/// The ring round them (m), and how fast the wolves go round it (m/s).
pub const RING_M: f64 = 9.0;
pub const RING_MPS: f32 = 2.4;
/// The ring this long (s) before the first goes in, and this long between rushes.
pub const CIRCLE_S: f64 = 10.0;
pub const RUSH_GAP_S: f64 = 4.5;
/// The feinter comes in to this far (m) while another goes in.
pub const FEINT_M: f64 = 4.5;
/// A rush gives up after this long (s).
pub const RUSH_S: f64 = 5.0;
/// From this near (m) a rushing wolf drops into the lunge.
pub const LUNGE_FROM_M: f64 = 2.6;
/// The lunge's tell (s): the same as at the fold.
pub const LUNGE_TELL: f64 = raid::LUNGE_TELL;
/// Swung at from this near (m), it backs off.
pub const SWUNG_M: f64 = 3.5;
/// Out to the ring this long (s) after a lunge, a blow or a swing.
pub const BACK_S: f64 = 1.8;
/// Help: this many more people within this far of them (m), and the pack breaks off.
pub const CROWD: usize = 2;
pub const CROWD_M: f64 = 16.0;
/// Broken off, it is done this far from them (m), and lies up about this far off (when the
/// game names no woods).
pub const GONE_M: f64 = 70.0;
pub const LIE_UP_M: f64 = 130.0;
/// It lies up there this long (s) before it is an ordinary wolf again.
pub const LIE_S: f64 = 120.0;

/// A stalking wolf as its pack sees it.
#[derive(Debug, Clone, Copy)]
pub struct Member {
    pub entity: Entity,
    pub pos: DVec3,
    pub phase: StalkPhase,
    pub hurt: f32,
    pub dead: bool,
    /// How long since it last went in (s; each wolf runs on its own clock, so an age).
    pub rushed_ago: Option<f64>,
    pub broke_off: bool,
}

/// The one hunted, as the pack sees them.
#[derive(Debug, Clone, Copy)]
pub struct Quarry {
    pub pos: DVec3,
    /// Which way they face (flat).
    pub forward: Vec3,
    /// Swinging at something.
    pub attacking: bool,
}

/// What `s`, a stalking wolf at `pos` (its own clock `now`), does this tick: `None` when the
/// hunt is over for it. `quarry` is `None` when the one it hunts is gone; `others` how many
/// more people are within [`CROWD_M`] of them.
#[allow(clippy::too_many_arguments)]
pub fn step(
    s: &mut Stalker,
    me: Entity,
    pos: DVec3,
    now: f64,
    struck: bool,
    quarry: Option<Quarry>,
    others: usize,
    pack: &[Member],
) -> Option<Order> {
    if s.phase == StalkPhase::Done {
        // Lying up for a while where it went (not straight back the way it fled), then an
        // ordinary wolf again.
        let woods = s.woods?;
        if now - s.since >= LIE_S {
            return None;
        }
        let left = flat(woods, pos);
        let mut o = Order {
            pace: 0.45,
            ..Default::default()
        };
        if left > 4.0 {
            o.to = Some(if left > 25.0 {
                pos + (DVec3::new(woods.x - pos.x, 0.0, woods.z - pos.z) / left) * 25.0
            } else {
                woods
            });
            o.state = Some(AnimalState::Wander);
        } else {
            o.state = Some(AnimalState::Rest);
        }
        return Some(o);
    }
    if s.came_from.is_none() {
        s.came_from = Some(pos);
        s.since = now;
    }
    let living: Vec<&Member> = pack.iter().filter(|m| !m.dead).collect();
    let n = living.len().max(1);
    let slot = living.iter().position(|m| m.entity == me).unwrap_or(0);
    let hurt = pack
        .iter()
        .filter(|m| m.dead || 1.0 - m.hurt < raid::HURT_BELOW)
        .count();
    let mut o = Order {
        pace: 1.0,
        ..Default::default()
    };
    // ---------------------------------------------------------------- the pack breaks off
    if s.phase != StalkPhase::Flee {
        let why = if hurt >= raid::BREAK_HURT.min(n) || (n == 1 && struck) {
            Some("hurt")
        } else if quarry.is_none() {
            Some("gone")
        } else if others >= CROWD {
            Some("help")
        } else {
            // One of the pack has: all go.
            pack.iter().any(|m| m.broke_off).then_some("hurt")
        };
        if let Some(why) = why {
            s.broke_off = Some(why);
            s.lunge = None;
            s.set(StalkPhase::Flee, now);
        }
    }
    let from = quarry.map(|q| q.pos).or(s.came_from).unwrap_or(pos);
    if s.phase == StalkPhase::Flee {
        // Somewhere well off, away from them, fixed once it breaks off: it lies up there.
        let woods = *s.woods.get_or_insert_with(|| {
            // Each to its own place, a few meters apart across the way it goes.
            let out = away(pos, from, LIE_UP_M - flat(pos, from));
            let d = DVec3::new(out.x - from.x, 0.0, out.z - from.z).normalize_or(DVec3::X);
            let across = (slot as f64 - (n as f64 - 1.0) * 0.5) * 3.0;
            out + DVec3::new(-d.z, 0.0, d.x) * across
        });
        if flat(pos, from) > GONE_M || flat(pos, woods) < 3.0 {
            s.set(StalkPhase::Done, now);
            o.settle = Some(woods);
            o.state = Some(AnimalState::Rest);
            return Some(o);
        }
        // A stretch at a time (the woods may lie past the ground it knows the way over).
        let left = flat(woods, pos);
        o.to = Some(if left > 25.0 {
            pos + (DVec3::new(woods.x - pos.x, 0.0, woods.z - pos.z) / left) * 25.0
        } else {
            woods
        });
        o.sprint = true;
        o.state = Some(AnimalState::Flee);
        return Some(o);
    }
    let q = quarry?;
    let d = flat(q.pos, pos);
    // ---------------------------------------------------------------- struck or swung at
    if (struck || (q.attacking && d < SWUNG_M))
        && matches!(
            s.phase,
            StalkPhase::Circle | StalkPhase::Rush | StalkPhase::Shadow
        )
    {
        s.lunge = None;
        s.set(StalkPhase::BackOff, now);
    }
    if s.phase == StalkPhase::BackOff {
        if now - s.since >= BACK_S && d > RING_M * 0.6 {
            s.set(StalkPhase::Circle, now);
        } else {
            o.to = Some(away(pos, q.pos, (RING_M + 1.5 - d).max(2.0)));
            o.direct = true;
            o.look = Some(q.pos);
            o.snarl = d < RING_M;
            o.state = Some(AnimalState::Flee);
            return Some(o);
        }
    }
    let fwd = q.forward.with_y(0.0).normalize_or_zero().as_dvec3();
    match s.phase {
        // ------------------------------------------------------------ trailing them
        StalkPhase::Shadow => {
            if d < REACH_M {
                s.sighted_at.get_or_insert(now);
            }
            // On the pack's own side of them: trailing them when it came up from behind,
            // holding the road ahead and giving ground when it was waiting in their way.
            let centre = living.iter().map(|m| m.pos).sum::<DVec3>() / n as f64;
            let out = DVec3::new(centre.x - q.pos.x, 0.0, centre.z - q.pos.z);
            let out = if out.length() > 1.0 {
                out.normalize()
            } else {
                -fwd
            };
            let across_dir = DVec3::new(-out.z, 0.0, out.x);
            let across = (slot as f64 - (n as f64 - 1.0) * 0.5) * SHADOW_SPREAD_M;
            let spot = q.pos + out * SHADOW_M + across_dir * across;
            let gap = flat(spot, pos);
            o.to = Some(spot);
            // A lope to catch up, low and slow once there.
            o.pace = if d > REACH_M {
                0.8
            } else {
                (0.25 + gap as f32 / 12.0).clamp(0.25, 0.8)
            };
            o.crouch = d < REACH_M;
            o.look = Some(q.pos);
            o.state = Some(AnimalState::Stalk);
            let to_me = DVec3::new(pos.x - q.pos.x, 0.0, pos.z - q.pos.z).normalize_or_zero();
            let faced = (fwd.dot(to_me) as f32) > FACED_COS && d < FACED_M;
            let long = s.sighted_at.is_some_and(|at| now - at >= SHADOW_S);
            // All at once: the pack goes in together once any of it does.
            let others_in = living
                .iter()
                .any(|m| m.entity != me && m.phase != StalkPhase::Shadow);
            if faced || long || others_in {
                s.set(StalkPhase::Circle, now);
            }
        }
        // ------------------------------------------------------------ the ring
        StalkPhase::Circle => {
            // Each its own place round the ring, all going one way.
            let base = std::f64::consts::TAU * slot as f64 / n as f64;
            let lap = (now - s.since) * RING_MPS as f64 / RING_M;
            // Round the ring to its place, never across the middle past them.
            let want = base + lap;
            let cur = (pos.z - q.pos.z).atan2(pos.x - q.pos.x);
            let tau = std::f64::consts::TAU;
            let diff = (want - cur + std::f64::consts::PI).rem_euclid(tau) - std::f64::consts::PI;
            let a = cur + diff.clamp(-0.8, 0.8);
            let spot = q.pos + DVec3::new(a.cos(), 0.0, a.sin()) * RING_M;
            o.to = Some(spot);
            o.direct = flat(spot, pos) < 6.0;
            o.pace = 0.6;
            o.look = Some(q.pos);
            o.state = Some(AnimalState::Stalk);
            o.snarl = d < RING_M + 2.0;
            // Whose turn: none in now, the last rush long enough ago, and this one the most
            // behind them of those that have waited longest.
            let in_now = living.iter().any(|m| m.phase == StalkPhase::Rush);
            let last_ago = living
                .iter()
                .filter_map(|m| m.rushed_ago)
                .fold(f64::MAX, f64::min);
            let ringed = now - s.since >= CIRCLE_S || s.rushes > 0;
            if !in_now && ringed && last_ago >= RUSH_GAP_S && d < RING_M + 4.0 {
                let behind = |p: DVec3| {
                    let to = DVec3::new(p.x - q.pos.x, 0.0, p.z - q.pos.z).normalize_or_zero();
                    -fwd.dot(to)
                };
                let pick = living
                    .iter()
                    .filter(|m| matches!(m.phase, StalkPhase::Circle))
                    .max_by(|a, b| {
                        let score = |m: &Member| behind(m.pos) - m.rushed_ago.map_or(0.0, |_| 0.3);
                        score(a).total_cmp(&score(b)).then(b.entity.cmp(&a.entity))
                    })
                    .map(|m| m.entity);
                if pick == Some(me) {
                    s.rushed_at = Some(now);
                    s.rushes += 1;
                    s.set(StalkPhase::Rush, now);
                    o.trigger = Some("rush");
                }
            } else if in_now {
                // The feint: the one most in front of them comes in close, snarling.
                let front = living
                    .iter()
                    .filter(|m| m.phase == StalkPhase::Circle)
                    .max_by(|a, b| {
                        let ahead = |m: &Member| {
                            let to = DVec3::new(m.pos.x - q.pos.x, 0.0, m.pos.z - q.pos.z)
                                .normalize_or_zero();
                            fwd.dot(to)
                        };
                        ahead(a).total_cmp(&ahead(b)).then(b.entity.cmp(&a.entity))
                    })
                    .map(|m| m.entity);
                if front == Some(me) {
                    o.to = Some(toward(q.pos, pos, FEINT_M));
                    o.direct = d < 12.0;
                    o.pace = 0.9;
                    o.crouch = true;
                    o.snarl = true;
                    o.state = Some(AnimalState::Chase);
                }
            }
        }
        // ------------------------------------------------------------ in at them
        StalkPhase::Rush => {
            o.look = Some(q.pos);
            o.state = Some(AnimalState::Chase);
            if let Some(at) = s.lunge {
                let t = now - at;
                if t < LUNGE_TELL {
                    // The tell: low, still, eyes on them.
                    o.crouch = true;
                    o.snarl = true;
                } else if t < LUNGE_TELL + raid::LUNGE_SPRING {
                    o.to = Some(q.pos);
                    o.direct = true;
                    o.sprint = true;
                    if d <= raid::LUNGE_REACH {
                        o.bite = Some((s.prey, raid::BITE_ON_PEOPLE));
                        s.bites += 1;
                        s.lunge = None;
                        s.set(StalkPhase::BackOff, now);
                    }
                } else {
                    // They stepped aside: out again.
                    s.lunge = None;
                    s.set(StalkPhase::BackOff, now);
                }
            } else if d <= LUNGE_FROM_M {
                s.lunge = Some(now);
                o.crouch = true;
                o.snarl = true;
            } else if now - s.since > RUSH_S {
                s.set(StalkPhase::BackOff, now);
            } else {
                o.to = Some(q.pos);
                o.direct = d < 10.0;
                o.sprint = true;
            }
        }
        StalkPhase::BackOff | StalkPhase::Flee | StalkPhase::Done => {}
    }
    Some(o)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// `dist` meters further from `from` than `pos`, on the line through them.
fn away(pos: DVec3, from: DVec3, dist: f64) -> DVec3 {
    let d = DVec3::new(pos.x - from.x, 0.0, pos.z - from.z);
    let d = if d.length() > 0.1 {
        d.normalize()
    } else {
        DVec3::X
    };
    pos + d * dist.max(0.0)
}

/// The point `gap` meters short of `target`, coming from `pos`.
fn toward(target: DVec3, pos: DVec3, gap: f64) -> DVec3 {
    let d = DVec3::new(pos.x - target.x, 0.0, pos.z - target.z);
    let d = if d.length() > 0.1 {
        d.normalize()
    } else {
        DVec3::X
    };
    target + d * gap
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(e: Entity, pos: DVec3, phase: StalkPhase) -> Member {
        Member {
            entity: e,
            pos,
            phase,
            hurt: 0.0,
            dead: false,
            rushed_ago: None,
            broke_off: false,
        }
    }

    #[test]
    fn the_wolf_behind_them_goes_in_first_and_the_one_in_front_feints() {
        let a = Entity::from_raw_u32(1).unwrap();
        let b = Entity::from_raw_u32(2).unwrap();
        // They walk north (-Z): `a` is behind them (south), `b` ahead.
        let q = Quarry {
            pos: DVec3::ZERO,
            forward: Vec3::NEG_Z,
            attacking: false,
        };
        let pa = DVec3::new(0.0, 0.0, 9.0);
        let pb = DVec3::new(0.0, 0.0, -9.0);
        let mut sa = Stalker::new(Entity::PLACEHOLDER);
        let mut sb = Stalker::new(Entity::PLACEHOLDER);
        for s in [&mut sa, &mut sb] {
            s.came_from = Some(DVec3::new(0.0, 0.0, 40.0));
            s.set(StalkPhase::Circle, 0.0);
        }
        let pack = [
            member(a, pa, StalkPhase::Circle),
            member(b, pb, StalkPhase::Circle),
        ];
        step(&mut sb, b, pb, CIRCLE_S + 0.1, false, Some(q), 0, &pack);
        assert_eq!(sb.phase, StalkPhase::Circle, "not its turn");
        step(&mut sa, a, pa, CIRCLE_S + 0.1, false, Some(q), 0, &pack);
        assert_eq!(sa.phase, StalkPhase::Rush, "the one behind goes in");
        let pack = [
            member(a, pa, StalkPhase::Rush),
            member(b, pb, StalkPhase::Circle),
        ];
        let o = step(&mut sb, b, pb, CIRCLE_S + 0.2, false, Some(q), 0, &pack).unwrap();
        assert!(o.snarl && o.crouch, "the front one feints");
        // Help comes: the pack breaks off.
        step(&mut sb, b, pb, CIRCLE_S + 0.3, false, Some(q), 2, &pack);
        assert_eq!(sb.phase, StalkPhase::Flee);
        assert_eq!(sb.broke_off, Some("help"));
    }
}
