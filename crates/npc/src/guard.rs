//! Guard dogs (the Burnt Mill's two, a farm's dog): a [`GuardDog`] keeps to its post, barks at
//! any stranger that moves within earshot (dogs bark at most intruders in the livestock-guarding
//! studies), and its barking is a loud noise its people hear, so a gang wakes to it. It goes
//! out toward the stranger, barking, and stands off a few meters away; when the stranger comes
//! close to its post, or its people are fighting, it runs in and bites; badly hurt, it runs.

use engine_core::prelude::*;
use engine_world::locomotion::LocomotionMode;

use crate::faction::Faction;
use crate::raid::Order;
use crate::wildlife::AnimalState;

/// A dog that guards a place for its people.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct GuardDog {
    pub post: DVec3,
    /// How far from its post it goes (m).
    pub leash: f32,
    /// Its people: strangers are everyone else who is not an animal.
    pub people: Faction,
    pub mood: DogMood,
    pub since: f64,
    pub stranger: Option<Entity>,
    last_bark: f64,
    pub barks: u32,
    pub bites: u32,
    next_bite: f64,
}

impl GuardDog {
    pub fn new(post: DVec3, people: Faction) -> Self {
        Self {
            post,
            leash: 25.0,
            people,
            mood: DogMood::Rest,
            since: 0.0,
            stranger: None,
            last_bark: f64::MIN,
            barks: 0,
            bites: 0,
            next_bite: 0.0,
        }
    }

    fn set(&mut self, mood: DogMood, now: f64) {
        if self.mood != mood {
            self.mood = mood;
            self.since = now;
        }
    }
}

/// A guard dog's mood.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DogMood {
    /// Lying at its post.
    #[default]
    Rest,
    /// Barking at a stranger.
    Bark,
    /// Going for them.
    Attack,
    /// Hurt: away.
    Flee,
}

/// Someone a guard dog may bark at: who, where, how they move, their side, and whether they
/// are fighting.
#[derive(Debug, Clone, Copy)]
pub struct Someone {
    pub entity: Entity,
    pub pos: DVec3,
    pub mode: LocomotionMode,
    pub faction: Faction,
    pub attacking: bool,
}

/// A stranger who moves this near (m) is barked at; one standing still only from nearer.
pub const BARK_M: f64 = 35.0;
pub const BARK_STILL_M: f64 = 15.0;
/// It barks once in this long (s); its bark carries this far (m).
pub const BARK_S: f64 = 0.9;
pub const BARK_HEARD_M: f32 = 70.0;
/// Barking, it stands off this far from the stranger (m).
pub const STAND_OFF_M: f64 = 6.0;
/// A stranger this near its post (m) is gone for.
pub const DEFEND_M: f64 = 7.0;
/// Its bite (m reach, points, seconds between).
pub const BITE_REACH: f64 = 1.3;
pub const BITE: f32 = 10.0;
pub const BITE_GAP_S: f64 = 1.2;
/// Hurt below this share of its health, it runs.
pub const FLEE_BELOW: f32 = 0.4;
/// Nobody about for this long (s) and it lies down at its post.
pub const SETTLE_S: f64 = 15.0;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// What a guard dog does this tick (`health`: its share of health left).
pub fn step(g: &mut GuardDog, pos: DVec3, now: f64, health: f32, near: &[Someone]) -> Order {
    let mut o = Order {
        pace: 1.0,
        ..Default::default()
    };
    let strangers = near.iter().filter(|s| s.faction != g.people);
    let fighting = near.iter().any(|s| s.faction == g.people && s.attacking);
    let pick = strangers
        .filter(|s| {
            let d = flat(s.pos, pos);
            let moving = !matches!(s.mode, LocomotionMode::Idle | LocomotionMode::Crouch);
            d < BARK_STILL_M || (moving && d < BARK_M) || Some(s.entity) == g.stranger
        })
        .min_by(|a, b| flat(a.pos, pos).total_cmp(&flat(b.pos, pos)))
        .copied();
    if health < FLEE_BELOW && g.mood != DogMood::Flee {
        g.set(DogMood::Flee, now);
    }
    match (g.mood, pick) {
        (DogMood::Flee, _) => {
            let from = pick.map_or(pos, |s| s.pos);
            let away = (pos - from).with_y(0.0).normalize_or_zero();
            o.to = Some(pos + away * 10.0);
            o.direct = true;
            o.sprint = true;
            o.state = Some(AnimalState::Flee);
            return o;
        }
        (_, None) => {
            g.stranger = None;
            if g.mood != DogMood::Rest && now - g.since > SETTLE_S {
                g.set(DogMood::Rest, now);
            }
            if flat(g.post, pos) > 1.0 {
                o.to = Some(g.post);
                o.pace = 0.3;
                o.state = Some(AnimalState::Wander);
            } else {
                o.state = Some(if g.mood == DogMood::Rest {
                    AnimalState::Rest
                } else {
                    AnimalState::Alert
                });
            }
            return o;
        }
        (_, Some(s)) => {
            g.stranger = Some(s.entity);
            let at_post = flat(s.pos, g.post) < DEFEND_M;
            if at_post || fighting || flat(s.pos, pos) < 2.0 {
                g.set(DogMood::Attack, now);
            } else if g.mood != DogMood::Attack {
                g.set(DogMood::Bark, now);
            }
            o.look = Some(s.pos);
            let d = flat(s.pos, pos);
            if g.mood == DogMood::Attack {
                o.state = Some(AnimalState::Chase);
                o.to = Some(s.pos);
                o.sprint = d > 4.0;
                o.direct = d < 6.0;
                if d <= BITE_REACH && now >= g.next_bite {
                    g.next_bite = now + BITE_GAP_S;
                    o.bite = Some((s.entity, BITE));
                    g.bites += 1;
                }
                // Too far off its post, it comes back barking.
                if flat(pos, g.post) > g.leash as f64 + 10.0 && !fighting {
                    g.set(DogMood::Bark, now);
                }
            } else {
                o.state = Some(AnimalState::Alert);
                // Out toward them, but no further than its leash, and standing off.
                let toward = (s.pos - pos).with_y(0.0);
                let len = toward.length();
                if len > STAND_OFF_M + 1.0 {
                    let goal = pos + toward / len * (len - STAND_OFF_M);
                    let off = goal - g.post;
                    let goal = if off.length() > g.leash as f64 {
                        g.post + off.normalize() * g.leash as f64
                    } else {
                        goal
                    };
                    o.to = Some(goal);
                    o.pace = 0.8;
                } else if len < STAND_OFF_M - 1.5 && len > 1e-3 {
                    // They come on: it gives ground toward its post, barking, keeping its
                    // distance (it goes for them once they are at its post, or on top of it).
                    let back = (g.post - s.pos).with_y(0.0).normalize_or_zero();
                    let away = if back == DVec3::ZERO {
                        -toward / len
                    } else {
                        back
                    };
                    o.to = Some(s.pos + away * STAND_OFF_M);
                    o.direct = true;
                    o.pace = 0.6;
                }
            }
            if now - g.last_bark >= BARK_S {
                g.last_bark = now;
                g.barks += 1;
                o.noise = Some(BARK_HEARD_M);
                o.trigger = Some("bark");
            }
        }
    }
    o
}
