//! The street's furniture, used and walked round: the benches by the doors, the wash tubs,
//! the cook stands, the net racks, the timber stacks and eel pots a town's builder sets about
//! its lanes (each a [`PlanPiece`] in [`crate::populace::TownPlan::pieces`]).
//!
//! * **Round them.** Each piece stands as an obstacle the townsfolk walk round (a bench only
//!   its back part, so that one sat on it is clear of it).
//! * **A household's.** A bench, a tub or a cook stand within [`HOME_M`] of a house's door is
//!   that household's ([`Piece::home`]).
//! * **The bench.** Of a fine evening ([`crate::evening`]) those who sit out sit on their
//!   bench, side by side ([`Piece::seats`]), and a neighbour coming over sits on it with them,
//!   with no stool to carry; more than it seats bring stools as before.
//! * **The tub.** On wash day ([`crate::laundry`]) the household washes in its own tub, kneeling
//!   at its front ([`Piece::wash_place`]).
//! * **The cook stand.** On a dry, mild day ([`COOK_IN_100`]), from its hour ([`COOK_H`], home from
//!   the day's work, before supper) one of the household who is at home and free (the one who
//!   keeps house first) cooks the supper out of doors: at the stand's front over the pot (param
//!   `cook`, the ladle stirring, as at a hearth) for a while ([`COOK_S`]), then goes in to eat.
//!   A neighbour going by may say so ([`BarkLine::SmellsGood`]). Story words `cook_out` and
//!   `cooked`.
//!
//! In the old towns the street was the household's yard: benches by the doors for sitting
//! out, tubs and pails on the step, and in the warm months suppers cooked on braziers and
//! portable stoves before the door (the street kitchens of Naples and of the canal towns;
//! Pieter de Hooch's courtyards; Bruegel's *Netherlandish Proverbs*, the benches and tubs before
//! every house). In the games: the villagers of Kingdom Come: Deliverance on their benches.

use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::chores::Homebody;
use crate::days::{Activity, Around, Want};

/// A bench, tub or cook stand this near a house's door (flat meters) is the household's.
pub const HOME_M: f64 = 4.0;
/// A bench seats one for each this much of its length (m), up to [`SEATS_MOST`].
pub const SEAT_W_M: f64 = 0.55;
pub const SEATS_MOST: usize = 4;
/// One sitting stands this far before the seat's middle (m): the animation's `SEAT_BACK`.
pub const SEAT_BACK_M: f64 = 0.38;
/// A brazier's stand stands as an obstacle this far out from its middle (m).
pub const BRAZIER_POST_M: f64 = 0.12;
/// Of a bench's depth, this much at the back stands as an obstacle.
pub const BENCH_SOLID: f64 = 0.4;
/// The washer kneels at least this far from the tub's middle, and this far clear of its front
/// (m).
pub const KNEEL_LEAST_M: f64 = 0.95;
pub const KNEEL_CLEAR_M: f64 = 0.5;
/// The cook stands this far before the stand's front (m), the pot about the animation's
/// `POT` ahead of its hands.
pub const COOK_OUT_M: f64 = 0.42;
/// A household with a stand cooks out on this many dry days in a hundred, from an hour in
/// this span (h) and not later than this past it (h), for this long (s, between).
pub const COOK_IN_100: u64 = 70;
pub const COOK_H: [f64; 2] = [17.3, 17.8];
pub const LATE_H: f64 = 0.4;
pub const COOK_S: [f64; 2] = [240.0, 420.0];
/// At its place within this (m); held on it within this (m); gives up getting there after
/// this (s).
pub const THERE_M: f64 = 0.6;
pub const HOLD_M: f64 = 1.5;
pub const GOING_MOST_S: f64 = 60.0;
/// A neighbour this near (m) may remark on the cooking, this many in a hundred, once a day.
pub const REMARK_M: f64 = 6.0;
pub const REMARK_IN_100: u64 = 40;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * ((h % 10_000) as f64 / 10_000.0)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// What a piece of street furniture is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PieceKind {
    /// A bench against the wall by a door (a stoop): sat on.
    Bench,
    /// A wash tub before a door: washed in.
    WashTub,
    /// A cook stand (a brazier or stove with its pot): cooked at.
    CookStand,
    /// A rack of nets drying on a quay.
    NetRack,
    /// A stack of timber.
    TimberStack,
    /// Eel pots or baskets stacked by a door.
    EelPots,
    /// A fire basket on a stand in the street: lit on cold days, warmed at
    /// ([`crate::cold`]).
    Brazier,
    /// Anything else in the way.
    #[default]
    Other,
}

/// A piece of furniture as the town's builder places it: the middle of its foot on the
/// ground or deck, turned `yaw` about +Y (local +Z its front, the way one using it faces it
/// from; its back toward the wall), `half` its half width (local X) and half depth (local Z),
/// `tall` its height (m).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlanPiece {
    pub kind: PieceKind,
    pub at: DVec3,
    pub yaw: f32,
    pub half: DVec2,
    pub tall: f64,
}

/// A piece in the town, and the household whose it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub kind: PieceKind,
    pub at: DVec3,
    pub yaw: f32,
    pub half: DVec2,
    pub tall: f64,
    /// The home room it stands by (a bench, a tub or a cook stand by a house's door).
    pub home: Option<String>,
}

impl Piece {
    pub fn new(p: &PlanPiece, home: Option<String>) -> Self {
        Self {
            kind: p.kind,
            at: p.at,
            yaw: p.yaw,
            half: p.half,
            tall: p.tall,
            home,
        }
    }

    /// Its front: the way out of it toward one using it.
    pub fn front(&self) -> DVec3 {
        let y = f64::from(self.yaw);
        DVec3::new(y.sin(), 0.0, y.cos())
    }

    /// Its local +X.
    pub fn side(&self) -> DVec3 {
        let y = f64::from(self.yaw);
        DVec3::new(y.cos(), 0.0, -y.sin())
    }

    /// A point `x` along it and `z` out before its middle.
    pub fn local(&self, x: f64, z: f64) -> DVec3 {
        self.at + self.side() * x + self.front() * z
    }

    /// Where those who sit on a bench stand to sit (the seat's middle [`SEAT_BACK_M`] behind),
    /// and the way they face; from one end to the other.
    pub fn seats(&self) -> Vec<(DVec3, DVec3)> {
        if self.kind != PieceKind::Bench {
            return Vec::new();
        }
        let len = self.half.x * 2.0;
        let n = ((len / SEAT_W_M).floor() as usize).clamp(1, SEATS_MOST);
        (0..n)
            .map(|k| {
                let x = -self.half.x + len * (k as f64 + 0.5) / n as f64;
                (self.local(x, SEAT_BACK_M), self.front())
            })
            .collect()
    }

    /// Where one washing at a tub kneels, and the way it faces (the tub).
    pub fn wash_place(&self) -> (DVec3, DVec3) {
        let out = (self.half.y + KNEEL_CLEAR_M).max(KNEEL_LEAST_M);
        (self.local(0.0, out), -self.front())
    }

    /// Where one cooking at a stand stands, and the way it faces (the pot).
    pub fn cook_place(&self) -> (DVec3, DVec3) {
        (self.local(0.0, self.half.y + COOK_OUT_M), -self.front())
    }

    /// The part that stands in the way: its middle and half extents (local axes), meters.
    pub fn solid(&self) -> (DVec3, Vec3) {
        // A brazier stands on a slim stand: only its post is in the way (those warming
        // themselves stand close in under the basket's rim).
        if self.kind == PieceKind::Brazier {
            let tall = self.tall.max(0.1);
            let post = BRAZIER_POST_M.min(self.half.x).min(self.half.y) as f32;
            return (
                self.at + DVec3::Y * (tall * 0.5),
                Vec3::new(post, tall as f32 * 0.5, post),
            );
        }
        let deep = if self.kind == PieceKind::Bench {
            self.half.y * BENCH_SOLID
        } else {
            self.half.y
        };
        let z = -self.half.y + deep;
        let tall = self.tall.max(0.1);
        (
            self.local(0.0, z) + DVec3::Y * (tall * 0.5),
            Vec3::new(self.half.x as f32, tall as f32 * 0.5, deep as f32),
        )
    }
}

/// The town's street furniture.
#[derive(Resource, Debug, Default)]
pub struct Street {
    pub pieces: Vec<Piece>,
    /// Bumped whenever a piece is added (what uses them may cache by it).
    pub version: u64,
}

impl Street {
    pub fn add(&mut self, p: Piece) {
        self.pieces.push(p);
        self.version += 1;
    }

    /// `home`'s piece of `kind`, if it has one.
    pub fn of(&self, home: &str, kind: PieceKind) -> Option<&Piece> {
        self.pieces
            .iter()
            .find(|p| p.kind == kind && p.home.as_deref() == Some(home))
    }

    /// Whether a piece stands within `clear` of `p` (flat meters from its footprint).
    pub fn near(&self, p: DVec3, clear: f64) -> bool {
        self.pieces.iter().any(|piece| {
            let d = p - piece.at;
            let x = d.dot(piece.side()).abs() - piece.half.x;
            let z = d.dot(piece.front()).abs() - piece.half.y;
            x.max(0.0).hypot(z.max(0.0)) < clear && (d.y).abs() < 2.0
        })
    }

    /// Each household's bench seats.
    pub fn bench_seats(&self) -> std::collections::HashMap<String, Vec<(DVec3, DVec3)>> {
        self.pieces
            .iter()
            .filter(|p| p.kind == PieceKind::Bench)
            .filter_map(|p| Some((p.home.clone()?, p.seats())))
            .collect()
    }
}

/// The household a piece belongs to: the nearest door within [`HOME_M`], for a bench, a tub
/// or a cook stand. `doors` the homes' rooms and their doors.
pub fn home_of(p: &PlanPiece, doors: &[(String, DVec3)]) -> Option<String> {
    if !matches!(
        p.kind,
        PieceKind::Bench | PieceKind::WashTub | PieceKind::CookStand
    ) {
        return None;
    }
    doors
        .iter()
        .map(|(room, d)| (room, flat(*d, p.at)))
        .filter(|(_, d)| *d <= HOME_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(room, _)| room.clone())
}

/// Where a cook is with the supper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    /// Out to the stand.
    Going { since: f64 },
    /// At the pot until then.
    Cooking { until: f64 },
}

/// A supper cooked out of doors.
#[derive(Debug, Clone, PartialEq)]
pub struct Cookout {
    pub home: String,
    pub cook: Entity,
    pub stage: Stage,
    /// The cook's place and the way it faces.
    pub at: DVec3,
    pub face: DVec3,
}

/// The town's suppers cooked out of doors.
#[derive(Resource, Debug, Default)]
pub struct Cookouts {
    /// Nobody cooks out.
    pub quiet: bool,
    /// Instead of [`COOK_IN_100`], and of each home's own hour.
    pub cook_in_100: Option<u64>,
    pub start_h: Option<f64>,
    pub jobs: Vec<Cookout>,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    left: Vec<Entity>,
    begun: Vec<String>,
    remarked: Vec<(Entity, String)>,
    day: u64,
    now: f64,
}

impl Cookouts {
    pub fn of(&self, who: Entity) -> Option<&Cookout> {
        self.jobs.iter().find(|j| j.cook == who)
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.of(who).is_some()
    }

    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    pub fn start_hour(home: &str, day: u64) -> f64 {
        between(mix((home, day, "cook out at")), COOK_H)
    }

    /// One step: begin, go on with and end each household's cooking.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Homebody],
        street: &Street,
        day: u64,
        hour: f64,
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.now = now;
        if self.day != day {
            self.day = day;
            self.begun.clear();
            self.remarked.clear();
        }
        let said = |kind: &str, who: Entity, home: &str| StoryEvent {
            kind: kind.into(),
            actor: Some(who),
            item: "supper".into(),
            place: home.into(),
            ..Default::default()
        };
        let odds = self.cook_in_100.unwrap_or(COOK_IN_100);
        if !self.quiet && fair {
            for p in street
                .pieces
                .iter()
                .filter(|p| p.kind == PieceKind::CookStand)
            {
                let Some(home) = &p.home else {
                    continue;
                };
                let start = self.start_h.unwrap_or_else(|| Self::start_hour(home, day));
                if self.begun.contains(home)
                    || hour < start
                    || hour > start + LATE_H
                    || mix((home, day, "cook out")) % 100 >= odds
                {
                    continue;
                }
                let mut free: Vec<&Homebody> = folk
                    .iter()
                    .filter(|f| &f.home == home && f.free && f.calm && !f.child)
                    .collect();
                free.sort_by_key(|f| (!f.homemaker, mix((&f.id, home))));
                let Some(f) = free.first() else {
                    continue;
                };
                let (at, face) = p.cook_place();
                self.begun.push(home.clone());
                self.jobs.push(Cookout {
                    home: home.clone(),
                    cook: f.who,
                    stage: Stage::Going { since: now },
                    at,
                    face,
                });
                events.push(said("cook_out", f.who, home));
            }
        }
        let body = |who: Entity| folk.iter().find(|f| f.who == who);
        let mut gone = Vec::new();
        for (k, j) in self.jobs.iter_mut().enumerate() {
            let me = body(j.cook);
            let calm = me.is_some_and(|m| m.calm);
            match j.stage {
                Stage::Going { since } => {
                    let there = me.is_some_and(|m| flat(m.pos, j.at) < THERE_M);
                    if !calm || !fair || self.quiet || now - since > GOING_MOST_S {
                        gone.push(k);
                    } else if there {
                        let secs = between(mix((&j.home, day, "cooking")), COOK_S);
                        j.stage = Stage::Cooking { until: now + secs };
                    }
                }
                Stage::Cooking { until } => {
                    if !calm || self.quiet {
                        gone.push(k);
                    } else if now >= until || !fair {
                        events.push(said("cooked", j.cook, &j.home));
                        gone.push(k);
                    }
                }
            }
        }
        for k in gone.into_iter().rev() {
            let j = self.jobs.remove(k);
            self.left.push(j.cook);
        }
        // Neighbours going by say so.
        let cooking: Vec<(String, DVec3, Entity)> = self
            .jobs
            .iter()
            .filter(|j| matches!(j.stage, Stage::Cooking { .. }))
            .map(|j| (j.home.clone(), j.at, j.cook))
            .collect();
        for (home, at, cook) in cooking {
            for f in folk {
                if f.home == home
                    || f.who == cook
                    || !f.calm
                    || flat(f.pos, at) > REMARK_M
                    || self.remarked.iter().any(|r| r.0 == f.who && r.1 == home)
                {
                    continue;
                }
                self.remarked.push((f.who, home.clone()));
                if mix((&f.id, &home, day, "smells")) % 100 < REMARK_IN_100 {
                    self.said.push((f.who, f.pos, BarkLine::SmellsGood));
                }
            }
        }
    }

    /// Held at the pot once there (where, facing).
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        let j = self.of(who)?;
        (flat(pos, j.at) < HOLD_M).then_some((j.at, j.face))
    }
}

fn poses(anim: Option<&mut AnimationParams>, cook: bool) {
    let Some(an) = anim else {
        return;
    };
    let v = if cook { 1.0 } else { 0.0 };
    if an.get("cook") != v {
        an.set("cook", v);
    }
}

/// Off with the cook's ladle.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(anim, false);
}

/// What one cooking out wants this step.
pub(crate) fn cookout_want(
    c: &Cookouts,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let j = c.of(a.me)?;
    let cooking = matches!(j.stage, Stage::Cooking { .. }) && flat(a.pos, j.at) < THERE_M;
    poses(anim, cooking);
    let pot = j.at + j.face * 0.44 + DVec3::Y * 0.9;
    Some(Want {
        activity: Activity::Chore,
        at: Some(j.at),
        facing: matches!(j.stage, Stage::Cooking { .. }).then(|| j.face.as_vec3()),
        look: Some(pot),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn piece(kind: PieceKind, at: DVec3, home: &str) -> Piece {
        Piece {
            kind,
            at,
            yaw: 0.0,
            half: DVec2::new(0.8, 0.22),
            tall: 0.45,
            home: Some(home.into()),
        }
    }

    #[test]
    fn a_bench_seats_its_length_and_its_solid_part_leaves_the_sitters_clear() {
        let b = piece(PieceKind::Bench, DVec3::new(2.0, 0.0, 1.0), "t.h");
        let seats = b.seats();
        assert_eq!(seats.len(), 2, "1.6 m seats two");
        for (at, face) in &seats {
            assert!(
                (face.z - 1.0).abs() < 1e-9,
                "facing out from the wall: {face}"
            );
            assert!((at.z - (1.0 + SEAT_BACK_M)).abs() < 1e-9, "{at}");
        }
        assert!(flat(seats[0].0, seats[1].0) >= SEAT_W_M);
        let (mid, half) = b.solid();
        let front = mid.z + f64::from(half.z);
        assert!(
            seats[0].0.z - front > 0.39,
            "a body's width clear of the solid part"
        );
        // Turned: the seats turn with it.
        let turned = Piece {
            yaw: std::f32::consts::FRAC_PI_2,
            ..b.clone()
        };
        assert!((turned.seats()[0].1.x - 1.0).abs() < 1e-6);
        let tub = piece(PieceKind::WashTub, DVec3::ZERO, "t.h");
        assert!(tub.wash_place().0.z >= KNEEL_LEAST_M - 1e-9);
        assert!(tub.seats().is_empty());
    }

    #[test]
    fn pieces_by_a_door_are_that_households() {
        let doors = vec![
            ("t.a".to_string(), DVec3::new(0.0, 0.0, 0.0)),
            ("t.b".to_string(), DVec3::new(6.0, 0.0, 0.0)),
        ];
        let at = |x: f64, kind| PlanPiece {
            kind,
            at: DVec3::new(x, 0.0, 0.5),
            ..Default::default()
        };
        assert_eq!(
            home_of(&at(1.0, PieceKind::Bench), &doors),
            Some("t.a".into())
        );
        assert_eq!(
            home_of(&at(4.5, PieceKind::WashTub), &doors),
            Some("t.b".into())
        );
        assert_eq!(home_of(&at(20.0, PieceKind::Bench), &doors), None);
        assert_eq!(home_of(&at(1.0, PieceKind::NetRack), &doors), None);
    }

    #[test]
    fn on_a_dry_evening_the_supper_is_cooked_at_the_stand_then_taken_in() {
        let mut street = Street::default();
        street.add(piece(
            PieceKind::CookStand,
            DVec3::new(0.0, 0.0, 2.0),
            "t.h",
        ));
        let mut c = Cookouts {
            cook_in_100: Some(100),
            start_h: Some(17.4),
            ..Default::default()
        };
        let mut cook = Homebody {
            who: e(1),
            id: "p1".into(),
            pos: DVec3::new(0.0, 0.0, 0.0),
            home: "t.h".into(),
            homemaker: true,
            child: false,
            free: true,
            calm: true,
        };
        let mut passer = Homebody {
            who: e(2),
            id: "p2".into(),
            pos: DVec3::new(8.0, 0.0, 3.0),
            home: "t.other".into(),
            homemaker: false,
            child: false,
            free: true,
            calm: true,
        };
        let mut ev = Vec::new();
        let (mut cooked_at, mut was_cooking) = (None, false);
        let dt = 1.0 / 30.0;
        for k in 0..(30 * 600) {
            let now = k as f64 * dt;
            let hour = 17.35 + now / 3600.0;
            c.tend(
                &[cook.clone(), passer.clone()],
                &street,
                1,
                hour,
                true,
                now,
                &mut ev,
            );
            if let Some(j) = c.of(e(1)) {
                let d = j.at - cook.pos;
                cook.pos += d.clamp_length_max(1.4 * dt);
                if matches!(j.stage, Stage::Cooking { .. }) {
                    was_cooking = true;
                    cooked_at.get_or_insert(j.at);
                    passer.pos.x -= 1.0 * dt;
                }
            }
        }
        assert!(was_cooking, "cooked at the stand: {ev:?}");
        let at = cooked_at.unwrap();
        assert!(
            (at.z - (2.0 + 0.22 + COOK_OUT_M)).abs() < 1e-9,
            "before the stand: {at}"
        );
        let kinds: Vec<&str> = ev.iter().map(|e| e.kind.as_str()).collect();
        assert!(
            kinds.contains(&"cook_out") && kinds.contains(&"cooked"),
            "{kinds:?}"
        );
        assert!(!c.busy(e(1)), "in again to eat");
        assert!(c.let_go().contains(&e(1)));
        // Only once a day.
        assert_eq!(kinds.iter().filter(|k| **k == "cook_out").count(), 1);
        // Rain keeps them in.
        let mut wet = Cookouts {
            cook_in_100: Some(100),
            start_h: Some(17.4),
            ..Default::default()
        };
        wet.tend(&[cook.clone()], &street, 2, 17.45, false, 0.0, &mut ev);
        assert!(!wet.busy(e(1)));
    }
}
