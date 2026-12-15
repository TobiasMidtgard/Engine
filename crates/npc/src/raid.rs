//! Wolves at the sheepfold: a pack raiding a fold at dawn, and the flock in it.
//!
//! A game puts a [`Raider`] on each wolf of a pack it sends (the Valley's opening sends one at
//! dawn); the pack then raids the [`Fold`] as wolves do in the shepherds' and wildlife
//! services' accounts (most raids are one or two wolves testing, a pack circles before it
//! goes in, a guard is drawn off, a sheep is killed with a throat bite and dragged some tens of
//! meters to cover, and a pack meeting real resistance leaves):
//!
//! 1. **Approach**: each wolf to its own place on a ring round the fold, low and slow.
//! 2. **Circle**: round the ring at a trot, all one way, spaced out, watching, until the pack
//!    has been round a while.
//! 3. **Strike**: with nobody guarding the fold, in for the sheep. With someone in it (the
//!    hand with a pitchfork), the first wolf feints at them (darts in, stops short snarling,
//!    backs off, again) while the others go in on the far side.
//! 4. A wolf that kills a sheep **drags** it out toward the woods (about 30 m past the wall).
//! 5. Anyone who corners a wolf gets the lunge: it drops low and keeps still for a moment (the
//!    tell the wiki's players learn to watch for), springs and bites, and backs off. A wolf
//!    that is struck backs off for a moment and comes on again.
//! 6. Two wolves hurt and the whole pack **breaks off** for the woods (dropping any sheep).
//!
//! Sheep in a fold ([`Folded`]) run from a threat to the far side of the fold, pressing in
//! toward the flock (the selfish herd: each heads for the middle once a threat is near), and
//! mill when hemmed in, rather than scatter as deer do.

use engine_core::prelude::*;

use crate::wildlife::AnimalState;

/// A fold or pen: its `Transform` is its middle (its yaw turns it), the box `half_extents`
/// (X/Z, meters) its inside. Sheep that are [`Folded`] to it stay in it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fold {
    pub half_extents: Vec2,
}

impl Default for Fold {
    fn default() -> Self {
        Self {
            half_extents: Vec2::new(8.0, 6.0),
        }
    }
}

/// A sheep (or any animal) kept in a fold.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Folded(pub Entity);

/// What a raiding wolf is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaidPhase {
    /// To its place on the ring.
    #[default]
    Approach,
    /// Round the ring.
    Circle,
    /// In for the sheep.
    Strike,
    /// Drawing off whoever guards the fold.
    Feint,
    /// Dragging a kill to the woods.
    Drag,
    /// Struck: backing off for a moment.
    BackOff,
    /// The pack broke off: away to the woods.
    Flee,
    /// Done (fed, or gone): an ordinary wolf again.
    Done,
}

impl RaidPhase {
    pub fn name(self) -> &'static str {
        match self {
            RaidPhase::Approach => "approach",
            RaidPhase::Circle => "circle",
            RaidPhase::Strike => "strike",
            RaidPhase::Feint => "feint",
            RaidPhase::Drag => "drag",
            RaidPhase::BackOff => "back off",
            RaidPhase::Flee => "flee",
            RaidPhase::Done => "done",
        }
    }
}

/// A wolf raiding a fold. Put it on each wolf of the pack (with their [`crate::Herd`]).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Raider {
    pub fold: Entity,
    /// Where the pack makes for with a kill or when it breaks off (the woods); `None`: away
    /// from the fold, from where the wolf came.
    pub woods: Option<DVec3>,
    pub phase: RaidPhase,
    /// When the phase started (its own clock).
    pub since: f64,
    /// Its place on the ring (radians) and where it came from.
    angle: Option<f32>,
    came_from: Option<DVec3>,
    /// When it came to its place on the ring.
    pub placed_at: Option<f64>,
    /// The sheep it kills and drags.
    pub prey: Option<Entity>,
    pub carcass: Option<Entity>,
    /// A lunge at a person: at whom, when it dropped low, and when it springs.
    lunge: Option<(Entity, f64)>,
    /// Feinting: in or out, and since when.
    feint_in: bool,
    feint_at: f64,
    feint_hold: Option<f64>,
    /// It is the one that draws the guard off.
    feinter: bool,
    /// Sheep killed, people bitten.
    pub kills: u32,
    pub bites: u32,
}

impl Raider {
    /// Into a new frame (`WorldShift`).
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        self.woods = self.woods.map(|p| s.point(p));
        self.came_from = self.came_from.map(|p| s.point(p));
    }

    pub fn new(fold: Entity) -> Self {
        Self {
            fold,
            woods: None,
            phase: RaidPhase::Approach,
            since: 0.0,
            angle: None,
            came_from: None,
            placed_at: None,
            prey: None,
            carcass: None,
            lunge: None,
            feint_in: false,
            feint_at: 0.0,
            feint_hold: None,
            feinter: false,
            kills: 0,
            bites: 0,
        }
    }

    pub fn toward(mut self, woods: DVec3) -> Self {
        self.woods = Some(woods);
        self
    }

    /// Frightened off (a spell's fear): the raid is given up, whatever it held let go.
    pub fn break_off(&mut self, now: f64) {
        if !matches!(self.phase, RaidPhase::Flee | RaidPhase::Done) {
            self.set(RaidPhase::Flee, now);
            self.carcass = None;
            self.lunge = None;
        }
    }

    fn set(&mut self, phase: RaidPhase, now: f64) {
        if self.phase != phase {
            self.phase = phase;
            self.since = now;
        }
    }

    /// Dropped low, about to spring at someone (0..1, for the body).
    pub fn crouching(&self, now: f64) -> bool {
        self.lunge.is_some_and(|(_, at)| now < at + LUNGE_TELL)
    }
}

/// The ring the pack circles on, meters out from the fold's wall.
pub const RING_OUT_M: f32 = 14.0;
/// Round the ring this long (s) once the pack is placed, before it strikes.
pub const CIRCLE_S: f64 = 14.0;
/// A guard counts if this near the fold (m past its wall).
pub const GUARD_NEAR_M: f32 = 6.0;
/// The feint: in to this far from the guard, out to this far (m), holding snarling this long.
pub const FEINT_IN_M: f64 = 3.5;
pub const FEINT_OUT_M: f64 = 9.0;
pub const FEINT_HOLD_S: f64 = 0.8;
pub const FEINT_WAIT_S: f64 = 1.6;
/// Someone this near a wolf (m) gets the lunge.
pub const CORNERED_M: f64 = 2.4;
/// The lunge: low and still this long (the tell), then the spring this long; the bite lands
/// within this reach (m); then it backs off this long.
pub const LUNGE_TELL: f64 = 0.6;
pub const LUNGE_SPRING: f64 = 0.4;
pub const LUNGE_REACH: f64 = 1.6;
pub const LUNGE_BACK_S: f64 = 1.4;
/// A wolf's bite on a person (the wiki's wolf: 8 to 10).
pub const BITE_ON_PEOPLE: f32 = 9.0;
/// A wolf bites a sheep from this near (m), once in this long (s).
pub const BITE_REACH: f64 = 1.3;
pub const BITE_GAP_S: f64 = 0.9;
/// A kill is dragged this far past the fold's wall (m), at this fraction of a run.
pub const DRAG_M: f64 = 30.0;
pub const DRAG_PACE: f32 = 0.3;
/// Struck, a wolf backs off this long (s).
pub const STRUCK_S: f64 = 1.8;
/// This many wolves hurt and the pack breaks off.
pub const BREAK_HURT: usize = 2;
/// Hurt: under this share of its health.
pub const HURT_BELOW: f32 = 0.95;
/// Broken off, a wolf is done this far from the fold (m).
pub const GONE_M: f64 = 60.0;

/// A fold as the raid sees it.
#[derive(Debug, Clone, Copy)]
pub struct FoldInfo {
    pub center: DVec3,
    pub yaw: f32,
    pub half: Vec2,
}

impl FoldInfo {
    /// About how far its wall is from its middle (m).
    pub fn radius(&self) -> f32 {
        self.half.length()
    }

    /// A point of the fold, in its own frame (X/Z), in the world.
    pub fn at(&self, local: Vec2) -> DVec3 {
        let r = Quat::from_rotation_y(self.yaw) * Vec3::new(local.x, 0.0, local.y);
        self.center + r.as_dvec3()
    }

    /// The world point in the fold's frame (X/Z).
    pub fn local(&self, p: DVec3) -> Vec2 {
        let d = Quat::from_rotation_y(-self.yaw) * (p - self.center).as_vec3();
        Vec2::new(d.x, d.z)
    }

    pub fn inside(&self, p: DVec3, margin: f32) -> bool {
        let l = self.local(p).abs();
        l.x <= self.half.x + margin && l.y <= self.half.y + margin
    }

    /// The point on the ring at `angle`.
    pub fn ring(&self, angle: f32) -> DVec3 {
        let r = (self.radius() + RING_OUT_M) as f64;
        self.center + DVec3::new(angle.cos() as f64 * r, 0.0, angle.sin() as f64 * r)
    }
}

/// A raiding wolf as its pack sees it.
#[derive(Debug, Clone, Copy)]
pub struct Member {
    pub entity: Entity,
    pub phase: RaidPhase,
    pub placed_at: Option<f64>,
    pub hurt: f32,
    pub dead: bool,
    pub prey: Option<Entity>,
    pub carcass: Option<Entity>,
}

/// Someone guarding the fold (a person: not prey, not a predator).
#[derive(Debug, Clone, Copy)]
pub struct Guard {
    pub entity: Entity,
    pub pos: DVec3,
}

/// A sheep of the fold.
#[derive(Debug, Clone, Copy)]
pub struct Sheep {
    pub entity: Entity,
    pub pos: DVec3,
    pub dead: bool,
}

/// What a raiding wolf (or a denned bear, or a guard dog) does this tick.
#[derive(Debug, Clone, Copy, Default)]
pub struct Order {
    /// Where to (by the grid), and how fast (fraction of a run; sprint over 1).
    pub to: Option<DVec3>,
    pub pace: f32,
    pub sprint: bool,
    /// Straight at it, not by the grid (close in, the spring of a lunge).
    pub direct: bool,
    pub look: Option<DVec3>,
    pub crouch: bool,
    /// Bite this one now, for this much (0: the species' bite).
    pub bite: Option<(Entity, f32)>,
    /// Snarling (the feint's stand-off, the lunge's tell).
    pub snarl: bool,
    /// Where the carcass it drags goes this tick (its mouth).
    pub drag: Option<(Entity, DVec3)>,
    pub state: Option<AnimalState>,
    /// Broken off and gone: it makes this its home now and rests, not hungry for a while.
    pub settle: Option<DVec3>,
    /// Up on its hind legs (a bear).
    pub stand: bool,
    /// A sound others hear this far (m): a huff, a bark.
    pub noise: Option<f32>,
    /// A one-off for the body ("huff", "ground_slap", "bark").
    pub trigger: Option<&'static str>,
    /// Bites no oftener than this (s; 0: whenever it says).
    pub bite_gap: f64,
}

/// What `r`, a raiding wolf at `pos` (its own clock `now`), does this tick: `None` when the
/// raid is over for it and it is an ordinary wolf again.
#[allow(clippy::too_many_arguments)]
pub fn step(
    r: &mut Raider,
    me: Entity,
    pos: DVec3,
    forward: Vec3,
    now: f64,
    struck: bool,
    fold: &FoldInfo,
    pack: &[Member],
    sheep: &[Sheep],
    guards: &[Guard],
) -> Option<Order> {
    if r.phase == RaidPhase::Done {
        return None;
    }
    if r.came_from.is_none() {
        r.came_from = Some(pos);
        r.since = now;
    }
    let woods = r.woods.unwrap_or_else(|| {
        let from = r.came_from.unwrap_or(pos);
        let d = DVec3::new(from.x - fold.center.x, 0.0, from.z - fold.center.z);
        let d = if d.length() > 1.0 {
            d.normalize()
        } else {
            DVec3::X
        };
        fold.center + d * (fold.radius() as f64 + 80.0)
    });
    let living: Vec<&Member> = pack.iter().filter(|m| !m.dead).collect();
    let slot = living.iter().position(|m| m.entity == me).unwrap_or(0);
    let n = living.len().max(1);
    let hurt = pack
        .iter()
        .filter(|m| m.dead || 1.0 - m.hurt < HURT_BELOW)
        .count();
    let mut o = Order {
        pace: 1.0,
        bite_gap: BITE_GAP_S,
        ..Default::default()
    };
    // ---------------------------------------------------------------- the pack breaks off
    if r.phase != RaidPhase::Flee && (hurt >= BREAK_HURT.min(n) || (n == 1 && struck)) {
        r.set(RaidPhase::Flee, now);
        r.carcass = None;
        r.lunge = None;
    }
    if r.phase == RaidPhase::Flee {
        if flat(pos, fold.center) > GONE_M {
            // Gone to the woods: it lies up there, fed or not, and leaves the fold be.
            r.set(RaidPhase::Done, now);
            o.settle = Some(woods);
            o.state = Some(AnimalState::Rest);
            return Some(o);
        }
        o.to = Some(woods);
        o.sprint = true;
        o.state = Some(AnimalState::Flee);
        return Some(o);
    }
    // ---------------------------------------------------------------- struck: back off
    let nearest_guard = guards
        .iter()
        .min_by(|a, b| flat(a.pos, pos).total_cmp(&flat(b.pos, pos)))
        .copied();
    if struck && r.phase != RaidPhase::Drag {
        r.set(RaidPhase::BackOff, now);
        r.lunge = None;
    }
    if r.phase == RaidPhase::BackOff {
        if now - r.since >= STRUCK_S {
            let back = if r.feinter {
                RaidPhase::Feint
            } else {
                RaidPhase::Strike
            };
            r.set(back, now);
        } else {
            let from = nearest_guard.map_or(fold.center, |g| g.pos);
            o.to = Some(away(pos, from, 6.0));
            o.direct = true;
            o.look = Some(from);
            o.state = Some(AnimalState::Flee);
            return Some(o);
        }
    }
    // ---------------------------------------------------------------- a lunge under way
    if let Some((whom, at)) = r.lunge {
        let target = guards.iter().find(|g| g.entity == whom).map(|g| g.pos);
        let t = now - at;
        match target {
            Some(tp) if t < LUNGE_TELL => {
                // The tell: low, still, eyes on them.
                o.crouch = true;
                o.snarl = true;
                o.look = Some(tp);
                o.state = Some(AnimalState::Chase);
                return Some(o);
            }
            Some(tp) if t < LUNGE_TELL + LUNGE_SPRING => {
                o.to = Some(tp);
                o.direct = true;
                o.sprint = true;
                o.look = Some(tp);
                o.state = Some(AnimalState::Chase);
                if flat(tp, pos) <= LUNGE_REACH {
                    o.bite = Some((whom, BITE_ON_PEOPLE));
                    r.bites += 1;
                    r.lunge = None;
                    r.set(RaidPhase::BackOff, now - (STRUCK_S - LUNGE_BACK_S));
                }
                return Some(o);
            }
            _ => {
                // Missed (they stepped aside) or they are gone: back off and come again.
                r.lunge = None;
                r.set(RaidPhase::BackOff, now - (STRUCK_S - LUNGE_BACK_S));
                return Some(o);
            }
        }
    }
    // ---------------------------------------------------------------- cornered: the lunge
    // (The feinter means to stop short of them: only one who closes on it gets the lunge.)
    if let Some(g) = nearest_guard
        && flat(g.pos, pos)
            < if r.phase == RaidPhase::Feint {
                FEINT_IN_M - 1.5
            } else {
                CORNERED_M
            }
        && matches!(
            r.phase,
            RaidPhase::Strike | RaidPhase::Feint | RaidPhase::Circle
        )
    {
        r.lunge = Some((g.entity, now));
        o.crouch = true;
        o.look = Some(g.pos);
        return Some(o);
    }
    let radius = fold.radius();
    let guarded = guards.iter().find(|g| fold.inside(g.pos, GUARD_NEAR_M));
    match r.phase {
        // ------------------------------------------------------------ to its place
        RaidPhase::Approach => {
            let angle = *r.angle.get_or_insert_with(|| {
                let from = r.came_from.unwrap_or(pos);
                let base = ((from.z - fold.center.z) as f32).atan2((from.x - fold.center.x) as f32);
                base + (slot as f32 - (n as f32 - 1.0) * 0.5) * 0.9
            });
            let spot = fold.ring(angle);
            o.to = Some(spot);
            o.pace = 0.45;
            o.crouch = true;
            o.look = Some(fold.center);
            o.state = Some(AnimalState::Stalk);
            let all_placed = living
                .iter()
                .all(|m| m.placed_at.is_some() || m.entity == me);
            if flat(spot, pos) < 3.0 {
                r.placed_at.get_or_insert(now);
                if all_placed {
                    r.set(RaidPhase::Circle, now);
                }
            } else if now - r.since > 40.0 {
                // Too long getting round: circle from where it is.
                r.placed_at.get_or_insert(now);
                r.set(RaidPhase::Circle, now);
            }
        }
        // ------------------------------------------------------------ round the ring
        RaidPhase::Circle => {
            // Spaced evenly round the ring, all going the same way.
            let first = living
                .iter()
                .filter_map(|m| m.placed_at)
                .fold(f64::MAX, f64::min)
                .min(r.since);
            let lap = (now - first) as f32 * 2.2 / (radius + RING_OUT_M);
            let base = r.angle.unwrap_or(0.0);
            let spot = fold.ring(base + lap + 0.6);
            o.to = Some(spot);
            o.pace = 0.55;
            o.look = Some(fold.center);
            o.state = Some(AnimalState::Stalk);
            if now - first >= CIRCLE_S {
                let feinter = guarded.is_some() && slot == 0;
                r.feinter = feinter;
                r.set(
                    if feinter {
                        RaidPhase::Feint
                    } else {
                        RaidPhase::Strike
                    },
                    now,
                );
            }
        }
        // ------------------------------------------------------------ drawing off the guard
        RaidPhase::Feint => {
            let Some(g) = guarded.or(nearest_guard.as_ref()).copied() else {
                r.set(RaidPhase::Strike, now);
                return Some(o);
            };
            let d = flat(g.pos, pos);
            let since = now - r.feint_at;
            o.look = Some(g.pos);
            if r.feint_in {
                if let Some(held) = r.feint_hold {
                    // Stopped short: it stands off snarling, then turns away.
                    o.snarl = true;
                    o.crouch = true;
                    if now - held > FEINT_HOLD_S {
                        r.feint_in = false;
                        r.feint_hold = None;
                        r.feint_at = now;
                    }
                } else if d <= FEINT_IN_M + 0.3 || since > 4.0 {
                    r.feint_hold = Some(now);
                } else {
                    o.to = Some(toward(g.pos, pos, FEINT_IN_M));
                    // A dash, easing off to stop short.
                    o.sprint = d > 8.0;
                    o.pace = ((d - FEINT_IN_M) as f32 / 3.0).clamp(0.35, 1.0);
                    o.direct = d < 12.0;
                }
            } else if d < FEINT_OUT_M {
                o.to = Some(away(pos, g.pos, FEINT_OUT_M - d + 1.0));
                o.direct = true;
            } else if since > FEINT_WAIT_S {
                r.feint_in = true;
                r.feint_at = now;
            }
            o.state = Some(AnimalState::Chase);
        }
        // ------------------------------------------------------------ in for the sheep
        RaidPhase::Strike => {
            // A kill of its own lying near: drag it off (unless a mate already has it).
            let taken: Vec<Entity> = pack
                .iter()
                .filter(|m| m.entity != me)
                .filter_map(|m| m.carcass)
                .collect();
            if let Some(dead) = sheep.iter().find(|s| {
                s.dead
                    && Some(s.entity) == r.prey
                    && flat(s.pos, pos) < 2.5
                    && !taken.contains(&s.entity)
            }) {
                r.carcass = Some(dead.entity);
                r.kills += 1;
                r.set(RaidPhase::Drag, now);
                o.drag = Some((dead.entity, mouth(pos, forward)));
                return Some(o);
            }
            // The sheep to go for: near it, and away from whoever guards the fold.
            let chased: Vec<Entity> = pack
                .iter()
                .filter(|m| m.entity != me)
                .filter_map(|m| m.prey)
                .collect();
            let pick = sheep
                .iter()
                .filter(|s| !s.dead || Some(s.entity) == r.prey)
                .min_by(|a, b| {
                    let score = |s: &Sheep| {
                        let mine = if Some(s.entity) == r.prey { -6.0 } else { 0.0 };
                        let other = if chased.contains(&s.entity) { 4.0 } else { 0.0 };
                        let guard = guarded.map_or(0.0, |g| (12.0 - flat(g.pos, s.pos)).max(0.0));
                        flat(s.pos, pos) + mine + other + guard
                    };
                    score(a).total_cmp(&score(b))
                })
                .copied();
            let Some(s) = pick else {
                // Nothing left: away.
                r.set(RaidPhase::Flee, now);
                return Some(o);
            };
            r.prey = Some(s.entity);
            let d = flat(s.pos, pos);
            o.to = Some(s.pos);
            o.sprint = true;
            o.direct = d < 4.0;
            o.look = Some(s.pos);
            o.state = Some(AnimalState::Chase);
            if d <= BITE_REACH && !s.dead {
                o.bite = Some((s.entity, 0.0));
            }
        }
        // ------------------------------------------------------------ dragging a kill off
        RaidPhase::Drag => {
            let Some(c) = r.carcass else {
                r.set(RaidPhase::Strike, now);
                return Some(o);
            };
            let out = DVec3::new(woods.x - fold.center.x, 0.0, woods.z - fold.center.z);
            let out = if out.length() > 1.0 {
                out.normalize()
            } else {
                DVec3::X
            };
            let to = fold.center + out * (radius as f64 + DRAG_M);
            if flat(to, pos) < 2.0 {
                // Far enough: it feeds there.
                r.set(RaidPhase::Done, now);
                o.state = Some(AnimalState::Feed);
                return Some(o);
            }
            o.to = Some(to);
            o.pace = DRAG_PACE;
            o.drag = Some((c, mouth(pos, forward)));
            o.state = Some(AnimalState::Chase);
        }
        RaidPhase::BackOff | RaidPhase::Flee | RaidPhase::Done => {}
    }
    Some(o)
}

/// Where a carcass hangs from a wolf's jaws (on the ground just ahead of it).
fn mouth(pos: DVec3, forward: Vec3) -> DVec3 {
    pos + (forward.with_y(0.0).normalize_or_zero() * 0.75).as_dvec3()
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
    pos + d * dist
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

/// Which way a sheep in its fold runs from `threat`: to the fold's far side from it, pressing
/// in toward the flock's middle, kept inside the walls.
pub fn fold_flight(pos: DVec3, threat: DVec3, fold: &FoldInfo, flock: Option<DVec3>) -> Vec3 {
    let l = fold.local(threat);
    let me = fold.local(pos);
    // The far corner from the threat (in the fold's frame), a little in from the walls.
    let corner = Vec2::new(
        if l.x > 0.0 { -1.0 } else { 1.0 } * (fold.half.x - 1.2).max(0.0),
        if l.y > 0.0 { -1.0 } else { 1.0 } * (fold.half.y - 1.2).max(0.0),
    );
    let mut want = corner - me;
    if let Some(c) = flock {
        let to_flock = fold.local(c) - me;
        want += to_flock * 0.6;
    }
    // Away from the threat when it is close.
    let off = me - l;
    if off.length() < 5.0 {
        want += off.normalize_or_zero() * 4.0;
    }
    let world = Quat::from_rotation_y(fold.yaw) * Vec3::new(want.x, 0.0, want.y);
    world.normalize_or_zero()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheep_run_to_the_far_corner_of_their_fold() {
        let fold = FoldInfo {
            center: DVec3::ZERO,
            yaw: 0.0,
            half: Vec2::new(8.0, 6.0),
        };
        let dir = fold_flight(DVec3::ZERO, DVec3::new(12.0, 0.0, 9.0), &fold, None);
        assert!(dir.x < -0.5 && dir.z < -0.3, "{dir}");
        assert!(fold.inside(DVec3::new(7.5, 0.0, 5.5), 0.0));
        assert!(!fold.inside(DVec3::new(9.0, 0.0, 0.0), 0.5));
        let p = fold.ring(0.0);
        assert!((p.x - (fold.radius() + RING_OUT_M) as f64).abs() < 1e-4);
    }
}
