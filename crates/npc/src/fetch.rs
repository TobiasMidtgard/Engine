//! Fetching water: morning and evening each household sends one to the well with the pails,
//! they queue there and pass the time of day while one draws, and carry the water home.
//!
//! * **When and who.** In the morning ([`MORNING_H`]) and the evening ([`EVENING_H`]) each
//!   household fetches once, at a time of its own in the first part of the window (so the
//!   well is busy, not a trickle): the homemaker, else a child, else any grown one, of those
//!   at home and free. Dry weather only.
//! * **Where.** The nearest well (a [`UseSpot`] of kind `Other("well")`) within [`WATER_M`]
//!   of the house's door, else the nearest water's edge ([`crate::waterside`]).
//! * **At the well.** One draws at a time, standing at the well's lip ([`DRAW_M`]) and winding
//!   the bucket up ([`DRAW_S`]; param `draw`, trigger `wind`). The rest wait in a line behind
//!   ([`QUEUE_GAP_M`] apart, the line running out toward the first one's house), facing the
//!   well and turned to the one ahead to talk (bark `hail` on joining a line). As each is
//!   done the line steps up. At the water's edge each dips their own (param `dip`, [`DIP_S`]).
//! * **Home.** With the full pails (param `carry_water`) back to the door, set down there
//!   (trigger `set_down_pails`), and back to the day.
//!
//! Story events: `draw_water` as each fills (actor; place "well" or "water"; amount the
//! line behind them), `fetched_water` at the door.
//!
//! As in any village before piped water: water drawn at the well or the pump at first light
//! and at evening, carried home in pails or on a yoke, and the well the place the women of the
//! village met and talked while they waited.
//!
//! [`UseSpot`]: engine_world::UseSpot

use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The two fetches of the day (hours): each household starts in the first part.
pub const MORNING_H: [f64; 2] = [6.25, 8.25];
pub const EVENING_H: [f64; 2] = [17.25, 19.25];
/// Each household starts within this long (hours) of the window's opening.
pub const START_SPREAD_H: f64 = 0.6;
/// A well (or the water's edge) this near the door (meters).
pub const WATER_M: f64 = 50.0;
/// The one drawing stands this far from the well's middle; the line starts this far out and
/// goes back this far each.
pub const DRAW_M: f64 = 0.95;
pub const QUEUE_FROM_M: f64 = 2.1;
pub const QUEUE_GAP_M: f64 = 1.05;
/// In the line once this near the well (meters).
pub const JOIN_M: f64 = 7.0;
/// Winding up a bucket (s); dipping at the water's edge (s); setting down at the door (s).
pub const DRAW_S: f64 = 13.0;
pub const DIP_S: f64 = 6.0;
pub const SET_DOWN_S: f64 = 1.6;
/// There this near its place (meters).
pub const THERE_M: f64 = 0.7;
/// Gives up after this long (s): the way blocked, the line too long.
pub const MOST_S: f64 = 300.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// One of a household this step (from the day planner).
#[derive(Debug, Clone)]
pub struct Homebody {
    pub who: Entity,
    pub pos: DVec3,
    pub house: String,
    pub home: String,
    /// Keeps the house; a child.
    pub homemaker: bool,
    pub child: bool,
    /// At home, awake and free.
    pub at_home: bool,
    /// Calm (not taken up by something else).
    pub calm: bool,
}

/// Where the water is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    Well(DVec3),
    /// The water's edge and the way out over the water.
    Edge(DVec3, DVec3),
}

impl Source {
    pub fn at(&self) -> DVec3 {
        match *self {
            Source::Well(p) | Source::Edge(p, _) => p,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Going,
    /// In the line (its place from the front, 0 drawing next).
    Waiting,
    Drawing {
        since: f64,
    },
    Carrying,
    Home {
        since: f64,
    },
}

/// One fetching water.
#[derive(Debug, Clone, PartialEq)]
pub struct Fetch {
    pub house: String,
    pub who: Entity,
    pub source: Source,
    /// Before the house's door, and the way out of it.
    pub door: DVec3,
    pub out: DVec3,
    pub stage: Stage,
    pub since: f64,
    /// When it joined the line (orders the line).
    pub joined: Option<f64>,
    /// Its place now: where, facing, looking at.
    pub place: DVec3,
    pub face: DVec3,
    pub look: DVec3,
}

impl Fetch {
    pub fn drawing(&self) -> bool {
        matches!(self.stage, Stage::Drawing { .. })
    }

    pub fn carrying(&self) -> bool {
        matches!(self.stage, Stage::Carrying | Stage::Home { .. })
    }
}

/// A well's line: which way it runs out.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    well: DVec3,
    out: DVec3,
}

/// The day's fetching of water.
#[derive(Resource, Debug, Default, Clone)]
pub struct Wells {
    /// No fetching (a test or a scene that needs the well still).
    pub quiet: bool,
    pub fetches: Vec<Fetch>,
    /// Households done: (house, day, 0 morning or 1 evening).
    fetched: Vec<(String, u64, usize)>,
    lines: Vec<Line>,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
}

/// The window open at `hour`, if any: 0 morning, 1 evening.
pub fn window(hour: f64) -> Option<usize> {
    [MORNING_H, EVENING_H]
        .iter()
        .position(|w| (w[0]..w[1]).contains(&hour))
}

impl Wells {
    pub fn of(&self, who: Entity) -> Option<&Fetch> {
        self.fetches.iter().find(|f| f.who == who)
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.of(who).is_some()
    }

    /// Those in the line at the well at `well` (and the one drawing), front first.
    pub fn line(&self, well: DVec3) -> Vec<&Fetch> {
        let mut l: Vec<&Fetch> = self
            .fetches
            .iter()
            .filter(|f| {
                matches!(f.source, Source::Well(w) if w.distance(well) < 0.05)
                    && matches!(f.stage, Stage::Waiting | Stage::Drawing { .. })
            })
            .collect();
        l.sort_by(|a, b| {
            b.drawing().cmp(&a.drawing()).then(
                a.joined
                    .unwrap_or(f64::MAX)
                    .total_cmp(&b.joined.unwrap_or(f64::MAX)),
            )
        });
        l
    }

    /// Who of which household is due to go now: (house, who).
    pub(crate) fn due(
        &self,
        folk: &[Homebody],
        day: u64,
        hour: f64,
        dry: bool,
    ) -> Vec<(String, Entity)> {
        let Some(part) = window(hour).filter(|_| dry && !self.quiet) else {
            return Vec::new();
        };
        let lo = [MORNING_H, EVENING_H][part][0];
        let mut houses: Vec<&str> = folk
            .iter()
            .filter(|f| !f.house.is_empty() && !f.home.is_empty())
            .map(|f| f.house.as_str())
            .collect();
        houses.sort_unstable();
        houses.dedup();
        let mut out = Vec::new();
        for house in houses {
            if self
                .fetched
                .iter()
                .any(|f| f.0 == house && f.1 == day && f.2 == part)
                || self.fetches.iter().any(|f| f.house == house)
            {
                continue;
            }
            let u = (mix((house, day, part, "water")) >> 11) as f64 / (1u64 << 53) as f64;
            if hour < lo + u * START_SPREAD_H {
                continue;
            }
            let home: Vec<&Homebody> = folk
                .iter()
                .filter(|f| f.house == house && f.at_home && f.calm)
                .collect();
            let pick = home
                .iter()
                .find(|f| f.homemaker)
                .or_else(|| home.iter().find(|f| f.child))
                .or_else(|| home.first());
            if let Some(f) = pick {
                out.push((house.to_string(), f.who));
            }
        }
        out
    }

    /// Sends `who` of `house` for water from `source`, from the door `door`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin(
        &mut self,
        house: &str,
        who: Entity,
        source: Source,
        door: DVec3,
        out: DVec3,
        day: u64,
        part: usize,
        now: f64,
    ) {
        self.fetched.push((house.to_string(), day, part));
        self.fetched.retain(|f| f.1 + 1 >= day);
        let at = source.at();
        self.fetches.push(Fetch {
            house: house.to_string(),
            who,
            source,
            door,
            out,
            stage: Stage::Going,
            since: now,
            joined: None,
            place: at,
            face: (at - door).with_y(0.0).normalize_or(DVec3::Z),
            look: at,
        });
    }

    /// A household that could not go (no water near, no way to the door) is let be for this
    /// window.
    pub(crate) fn pass(&mut self, house: &str, day: u64, part: usize) {
        self.fetched.push((house.to_string(), day, part));
    }

    /// One step of the fetching: to the water, the line, drawing, home.
    pub(crate) fn tend(
        &mut self,
        folk: &[Homebody],
        now: f64,
        dry: bool,
        events: &mut Vec<StoryEvent>,
    ) {
        self.said.clear();
        self.triggers.clear();
        let pos = |e: Entity| folk.iter().find(|f| f.who == e).map(|f| f.pos);
        let calm = |e: Entity| folk.iter().any(|f| f.who == e && f.calm);
        // Gone, taken up by something else, given up, or caught in the rain: back to the day.
        let mut ended: Vec<usize> = Vec::new();
        for (k, f) in self.fetches.iter().enumerate() {
            if pos(f.who).is_none() || !calm(f.who) || now - f.since > MOST_S || !dry {
                ended.push(k);
            }
        }
        for k in ended.into_iter().rev() {
            let f = self.fetches.remove(k);
            self.left.push(f.who);
        }
        // Each well's line runs out toward the first in it's house.
        self.lines.retain(|l| {
            self.fetches
                .iter()
                .any(|f| matches!(f.source, Source::Well(w) if w.distance(l.well) < 0.05))
        });
        for k in 0..self.fetches.len() {
            let f = &self.fetches[k];
            let Some(p) = pos(f.who) else {
                continue;
            };
            match (f.stage, f.source) {
                (Stage::Going, Source::Well(w)) if flat(p, w) < JOIN_M => {
                    if !self.lines.iter().any(|l| l.well.distance(w) < 0.05) {
                        let out = (f.door - w).with_y(0.0).normalize_or(DVec3::Z);
                        self.lines.push(Line { well: w, out });
                    }
                    let ahead = self.line(w).len();
                    let f = &mut self.fetches[k];
                    f.stage = Stage::Waiting;
                    f.joined = Some(now);
                    if ahead > 0 {
                        self.said.push((f.who, p, BarkLine::Hail));
                    }
                }
                (Stage::Going, Source::Edge(e, _)) if flat(p, e) < THERE_M => {
                    let f = &mut self.fetches[k];
                    f.stage = Stage::Drawing { since: now };
                }
                (Stage::Drawing { since }, src) => {
                    let secs = if matches!(src, Source::Well(_)) {
                        DRAW_S
                    } else {
                        DIP_S
                    };
                    if now - since >= secs {
                        let behind = match src {
                            Source::Well(w) => self.line(w).len().saturating_sub(1),
                            Source::Edge(..) => 0,
                        };
                        let f = &mut self.fetches[k];
                        f.stage = Stage::Carrying;
                        events.push(StoryEvent {
                            kind: "draw_water".into(),
                            actor: Some(f.who),
                            place: if matches!(src, Source::Well(_)) {
                                "well".into()
                            } else {
                                "water".into()
                            },
                            amount: behind as f64,
                            ..Default::default()
                        });
                    }
                }
                (Stage::Carrying, _) if flat(p, f.door) < THERE_M => {
                    let f = &mut self.fetches[k];
                    f.stage = Stage::Home { since: now };
                    self.triggers.push((f.who, "set_down_pails"));
                }
                _ => {}
            }
        }
        // The line: the front one at the lip once there, the rest behind, all toward the well.
        let wells: Vec<Line> = self.lines.clone();
        for l in &wells {
            let line: Vec<Entity> = self.line(l.well).iter().map(|f| f.who).collect();
            for (n, who) in line.iter().enumerate() {
                let place = if n == 0 {
                    l.well + l.out * DRAW_M
                } else {
                    l.well + l.out * (QUEUE_FROM_M + QUEUE_GAP_M * (n - 1) as f64)
                };
                let ahead = if n == 0 {
                    None
                } else {
                    line.get(n - 1).copied()
                };
                let ahead_at = ahead.and_then(pos);
                let Some(f) = self.fetches.iter_mut().find(|f| f.who == *who) else {
                    continue;
                };
                f.place = DVec3::new(place.x, l.well.y, place.z);
                f.face = -l.out;
                f.look = match ahead_at {
                    // Turned to the one ahead, to talk.
                    Some(a) => a + DVec3::Y * 1.55,
                    None => l.well + DVec3::Y * 0.6,
                };
                if n == 0
                    && f.stage == Stage::Waiting
                    && pos(f.who).is_some_and(|p| flat(p, f.place) < THERE_M)
                {
                    f.stage = Stage::Drawing { since: now };
                    self.triggers.push((f.who, "wind"));
                }
            }
        }
        for f in &mut self.fetches {
            match (f.stage, f.source) {
                (Stage::Going, s) => {
                    f.place = match s {
                        Source::Well(w) => {
                            w + (f.door - w).with_y(0.0).normalize_or(DVec3::Z) * 3.0
                        }
                        Source::Edge(e, _) => e,
                    };
                    f.face = (s.at() - f.door).with_y(0.0).normalize_or(DVec3::Z);
                    f.look = s.at() + DVec3::Y * 0.8;
                }
                (Stage::Drawing { .. }, Source::Edge(e, out)) => {
                    f.place = e;
                    f.face = out;
                    f.look = e + out * 1.5;
                }
                (Stage::Carrying | Stage::Home { .. }, _) => {
                    f.place = f.door;
                    f.face = f.out;
                    f.look = f.door + f.out * 2.0 + DVec3::Y * 1.5;
                }
                _ => {}
            }
        }
        // Set down at the door: done.
        let done: Vec<usize> = self
            .fetches
            .iter()
            .enumerate()
            .filter(|(_, f)| matches!(f.stage, Stage::Home { since } if now - since >= SET_DOWN_S))
            .map(|(k, _)| k)
            .collect();
        for k in done.into_iter().rev() {
            let f = self.fetches.remove(k);
            events.push(StoryEvent {
                kind: "fetched_water".into(),
                actor: Some(f.who),
                item: f.house.clone(),
                ..Default::default()
            });
            self.left.push(f.who);
        }
    }

    /// Those done with fetching (their poses put away).
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }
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

/// Off with the fetching poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(
        anim,
        &[("draw", false), ("dip", false), ("carry_water", false)],
    );
}

/// One fetching water: to the well and its place in the line, drawing, carrying home.
pub(crate) fn fetch_want(
    w: &Wells,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let f = w.of(a.me)?;
    let well = matches!(f.source, Source::Well(_));
    poses(
        anim,
        &[
            ("draw", f.drawing() && well),
            ("dip", f.drawing() && !well),
            ("carry_water", f.carrying()),
        ],
    );
    Some(Want {
        activity: Activity::Fetch,
        at: Some(f.place),
        facing: Some(f.face.as_vec3()),
        look: Some(f.look),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(n: u32, house: &str, homemaker: bool, child: bool) -> Homebody {
        Homebody {
            who: Entity::from_raw_u32(n).unwrap(),
            pos: DVec3::ZERO,
            house: house.into(),
            home: format!("{house}.home"),
            homemaker,
            child,
            at_home: true,
            calm: true,
        }
    }

    #[test]
    fn each_house_sends_one_morning_and_evening_the_homemaker_first() {
        let folk = vec![
            body(1, "household.a", false, false),
            body(2, "household.a", true, false),
            body(3, "household.b", false, true),
            body(4, "household.b", false, false),
        ];
        let mut w = Wells::default();
        assert!(w.due(&folk, 3, 12.0, true).is_empty(), "not at noon");
        assert!(w.due(&folk, 3, 7.9, false).is_empty(), "not in the rain");
        let late = MORNING_H[0] + START_SPREAD_H + 0.01;
        let due = w.due(&folk, 3, late, true);
        assert_eq!(due.len(), 2, "{due:?}");
        let who: Vec<u32> = due.iter().map(|d| d.1.index_u32()).collect();
        assert!(who.contains(&2), "the homemaker of a");
        assert!(who.contains(&3), "the child of b, with no homemaker");
        for (h, e) in due {
            w.begin(
                &h,
                e,
                Source::Well(DVec3::ZERO),
                DVec3::X * 20.0,
                DVec3::X,
                3,
                0,
                0.0,
            );
        }
        assert!(w.due(&folk, 3, late, true).is_empty(), "once a morning");
        w.fetches.clear();
        assert!(w.due(&folk, 3, late, true).is_empty(), "even when back");
        assert_eq!(
            w.due(&folk, 3, EVENING_H[0] + START_SPREAD_H, true).len(),
            2,
            "and the evening"
        );
    }
}
