//! The bear in its den (the Valley's side quest "Wolves at the Woodline": what drove the pack
//! down from the hills). A [`Denned`] bear sleeps on its bed in the den and defends it as
//! brown bears do in the bear-safety research (Herrero; Parks Canada): woken by a noise or by
//! someone near the den's mouth, it stands up to see and smell (gathering what is there, not
//! threatening), then warns, huffing, popping its jaws and slapping the ground; someone who
//! backs away is let go, and it goes back to bed; someone who comes on, or runs, gets a bluff
//! charge that stops a few meters short and veers off; come on again after that, run, or
//! strike it, and the charge is real: a blow or two, and as soon as the person is down or keeps
//! still it leaves them and goes back to its den (a defensive attack is short).

use engine_core::prelude::*;
use engine_world::locomotion::LocomotionMode;

use crate::raid::Order;
use crate::wildlife::AnimalState;

/// How a denned bear feels about what is near.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DenMood {
    /// On its bed.
    #[default]
    Asleep,
    /// Up on its hind legs, finding out what woke it.
    Roused,
    /// Huffing, jaw-popping, slapping the ground.
    Warning,
    /// A charge meant to stop short.
    Bluff,
    /// A charge meant to land.
    Charge,
    /// Back to bed.
    Return,
}

impl DenMood {
    pub fn name(self) -> &'static str {
        match self {
            DenMood::Asleep => "asleep",
            DenMood::Roused => "roused",
            DenMood::Warning => "warning",
            DenMood::Bluff => "bluff",
            DenMood::Charge => "charge",
            DenMood::Return => "return",
        }
    }
}

/// A bear living in a den: where it sleeps and where the den opens. Put it on a bear.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Denned {
    pub bed: DVec3,
    pub mouth: DVec3,
    pub mood: DenMood,
    /// When the mood started (its own clock).
    pub since: f64,
    /// Who it is warning or charging.
    pub intruder: Option<Entity>,
    /// Bluffs made at the intruder, blows landed.
    pub bluffs: u32,
    pub blows: u32,
    /// When it last huffed, and how often (every third, it slaps the ground).
    last_huff: f64,
    huffs: u32,
    /// Where the bluff veers to.
    veer: Option<DVec3>,
    /// The intruder kept still near it since (a person playing dead).
    still_since: Option<f64>,
    next_blow: f64,
    /// Where it was last tick, and when (for its speed).
    last: Option<(DVec3, f64)>,
    veered_at: f64,
}

impl Denned {
    pub fn new(bed: DVec3, mouth: DVec3) -> Self {
        Self {
            bed,
            mouth,
            mood: DenMood::Asleep,
            since: f64::MIN,
            intruder: None,
            bluffs: 0,
            blows: 0,
            last_huff: f64::MIN,
            huffs: 0,
            veer: None,
            still_since: None,
            next_blow: 0.0,
            last: None,
            veered_at: 0.0,
        }
    }

    /// Into a new frame (`WorldShift`).
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        self.bed = s.point(self.bed);
        self.mouth = s.point(self.mouth);
        self.veer = self.veer.map(|p| s.point(p));
        self.last = self.last.map(|(p, t)| (s.point(p), t));
    }

    fn set(&mut self, mood: DenMood, now: f64) {
        if self.mood != mood {
            self.mood = mood;
            self.since = now;
            self.veer = None;
        }
    }
}

/// Someone near the den: who, where, how they move.
#[derive(Debug, Clone, Copy)]
pub struct Intruder {
    pub entity: Entity,
    pub pos: DVec3,
    pub mode: LocomotionMode,
}

/// Someone this near the den's mouth (m) wakes it.
pub const WAKE_M: f64 = 16.0;
/// Up on its hind legs this long (s).
pub const ROUSE_S: f64 = 2.5;
/// It warns anyone within this (m); someone further off than `CALM_M` is let go.
pub const WARN_M: f64 = 26.0;
pub const CALM_M: f64 = 32.0;
/// Someone who comes this near (m) while it warns gets a bluff charge (running: from further).
pub const BLUFF_M: f64 = 11.0;
pub const RUN_BLUFF_M: f64 = 20.0;
/// A bluff stops this short of them (m), then veers off.
pub const BLUFF_STOP_M: f64 = 4.0;
/// How hard it brakes (m/s²): a bluff starts stopping early enough to stop short.
pub const BRAKE: f64 = 8.0;
/// Stopped short, it stands this long (s) before it veers off.
pub const BLUFF_HOLD_S: f64 = 0.7;
/// After a bluff, someone who comes this near (m) gets the real charge.
pub const CHARGE_M: f64 = 8.0;
/// A huff every this long (s), heard this far (m).
pub const HUFF_S: f64 = 1.6;
pub const HUFF_HEARD_M: f32 = 40.0;
/// The charge's blow lands within this reach (m), for this much (a swipe and a bite).
pub const BLOW_REACH: f64 = 2.0;
pub const BLOW: f32 = 35.0;
/// Someone down or keeping still this long (s) near it, and it leaves them.
pub const STILL_S: f64 = 1.5;
/// A charge gives up after this long (s).
pub const CHARGE_S: f64 = 9.0;
/// Just back on its bed, it lets a far sound or sight go for this long (s) (someone near the
/// mouth still wakes it).
pub const DOZE_S: f64 = 20.0;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn keeps_still(mode: LocomotionMode) -> bool {
    matches!(mode, LocomotionMode::Idle | LocomotionMode::Crouch)
}

/// What a denned bear does this tick. `heard`: a noise woke it; `struck`: someone hurt it.
pub fn step(
    d: &mut Denned,
    pos: DVec3,
    now: f64,
    heard: bool,
    struck: Option<Entity>,
    near: &[Intruder],
) -> Order {
    let mut o = Order {
        pace: 1.0,
        ..Default::default()
    };
    let speed = match d.last {
        Some((p, t)) if now - t > 1e-4 => flat(pos, p) / (now - t),
        _ => 0.0,
    };
    d.last = Some((pos, now));
    let nearest = near
        .iter()
        .min_by(|a, b| flat(a.pos, pos).total_cmp(&flat(b.pos, pos)))
        .copied();
    let who = d
        .intruder
        .and_then(|e| near.iter().find(|i| i.entity == e).copied())
        .or(nearest);
    // Struck: the charge, at whoever did it.
    if let Some(by) = struck
        && d.mood != DenMood::Charge
    {
        d.intruder = Some(by);
        d.set(DenMood::Charge, now);
    }
    let dist = who.map_or(f64::MAX, |w| flat(w.pos, pos));
    // Standing their ground or down: not coming on.
    let still = who.is_some_and(|w| keeps_still(w.mode));
    let running = who.is_some_and(|w| {
        matches!(
            w.mode,
            LocomotionMode::Run | LocomotionMode::Sprint | LocomotionMode::Dash
        )
    });
    match d.mood {
        DenMood::Asleep => {
            o.state = Some(AnimalState::Rest);
            if flat(d.bed, pos) > 0.6 {
                o.to = Some(d.bed);
                o.pace = 0.2;
                o.state = Some(AnimalState::Wander);
            }
            let at_mouth = nearest.is_some_and(|n| flat(n.pos, d.mouth) < WAKE_M);
            if (heard && now - d.since > DOZE_S) || at_mouth {
                d.intruder = nearest.map(|n| n.entity);
                d.set(DenMood::Roused, now);
            }
        }
        DenMood::Roused => {
            // Up on its hind legs at the mouth of the den, nose to the wind.
            o.stand = true;
            o.look = who.map(|w| w.pos);
            o.state = Some(AnimalState::Alert);
            if flat(d.mouth, pos) > 1.5 {
                o.to = Some(d.mouth);
                o.pace = 0.3;
                o.stand = false;
            }
            if now - d.since >= ROUSE_S {
                d.set(
                    if dist < WARN_M {
                        DenMood::Warning
                    } else {
                        DenMood::Return
                    },
                    now,
                );
            }
        }
        DenMood::Warning => {
            o.look = who.map(|w| w.pos);
            o.state = Some(AnimalState::Alert);
            if now - d.last_huff >= HUFF_S {
                d.last_huff = now;
                o.noise = Some(HUFF_HEARD_M);
                // Huffs and pops its jaws, and now and then slaps the ground.
                d.huffs += 1;
                o.trigger = Some(if d.huffs.is_multiple_of(3) {
                    "ground_slap"
                } else {
                    "huff"
                });
            }
            if who.is_none() || dist > CALM_M {
                d.intruder = None;
                d.set(DenMood::Return, now);
            } else if (d.bluffs > 0 && dist < CHARGE_M && !still) || (d.bluffs > 1 && running) {
                d.set(DenMood::Charge, now);
            } else if (dist < BLUFF_M && (d.bluffs == 0 || !still))
                || (running && dist < RUN_BLUFF_M)
            {
                d.bluffs += 1;
                d.set(DenMood::Bluff, now);
            }
        }
        DenMood::Bluff => {
            let Some(w) = who else {
                d.set(DenMood::Return, now);
                return o;
            };
            o.state = Some(AnimalState::Charge);
            if let Some(v) = d.veer {
                // Stopped short (standing a moment, huffing), then off to the side, back toward
                // its den, and it warns again.
                o.look = Some(w.pos);
                if now - d.veered_at >= BLUFF_HOLD_S {
                    o.to = Some(v);
                    o.direct = true;
                    o.pace = 0.5;
                }
                if flat(v, pos) < 1.0 || now - d.veered_at > 5.0 {
                    d.set(DenMood::Warning, now);
                }
            } else {
                o.to = Some(w.pos);
                o.direct = true;
                o.sprint = true;
                o.look = Some(w.pos);
                let braking = speed * speed / (2.0 * BRAKE);
                if dist <= BLUFF_STOP_M + 0.5 + braking || now - d.since > 4.0 {
                    // Stops short and veers off to the side, back toward the den.
                    let to = (w.pos - pos).with_y(0.0).normalize_or_zero();
                    let side = DVec3::new(-to.z, 0.0, to.x);
                    let back = (d.mouth - pos).with_y(0.0).normalize_or_zero();
                    d.veer = Some(pos + side * 4.0 + back * 5.0);
                    d.veered_at = now;
                    o.to = None;
                    o.sprint = false;
                    o.noise = Some(HUFF_HEARD_M);
                    o.trigger = Some("huff");
                }
            }
        }
        DenMood::Charge => {
            let Some(w) = who else {
                d.set(DenMood::Return, now);
                return o;
            };
            o.state = Some(AnimalState::Charge);
            o.to = Some(w.pos);
            o.direct = true;
            o.sprint = true;
            o.look = Some(w.pos);
            if dist <= BLOW_REACH {
                if now >= d.next_blow {
                    d.next_blow = now + 1.1;
                    o.bite = Some((w.entity, BLOW));
                    d.blows += 1;
                }
                o.sprint = false;
                o.to = None;
            }
            // Down or keeping still close by (or the threat beaten off): it leaves them.
            if dist < 4.0 && still {
                d.still_since.get_or_insert(now);
            } else {
                d.still_since = None;
            }
            let left_be = d.blows > 0 && d.still_since.is_some_and(|s| now - s >= STILL_S);
            if left_be || now - d.since > CHARGE_S || dist > CALM_M {
                d.intruder = None;
                d.still_since = None;
                d.set(DenMood::Return, now);
            }
        }
        DenMood::Return => {
            o.to = Some(d.bed);
            o.pace = 0.25;
            o.state = Some(AnimalState::Wander);
            if flat(d.bed, pos) < 0.8 {
                d.bluffs = 0;
                d.blows = 0;
                d.set(DenMood::Asleep, now);
            } else if nearest.is_some_and(|n| flat(n.pos, pos) < BLUFF_M && !keeps_still(n.mode))
                && now - d.since > 3.0
            {
                // Followed back to its den: it turns on them.
                d.intruder = nearest.map(|n| n.entity);
                d.set(DenMood::Warning, now);
            }
        }
    }
    o
}
