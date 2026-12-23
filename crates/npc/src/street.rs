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
//!   `cook`, the ladle stirring, as at a hearth) for a while ([`COOK_S`]). A neighbour going by
//!   may say so ([`BarkLine::SmellsGood`]). Story words `cook_out` and `cooked`.
//! * **Supper out of doors.** The supper cooked, the household eats it out before the door: a
//!   trestle table set up a step out from the stand where there is room ([`TABLE_OUT_M`]),
//!   along the wall, a bench down each side, a bowl and a tankard at each place and the pot in
//!   the middle. The cook sits down to it first, and the rest of the household come out as
//!   they are home and free ([`GATHER_MOST_S`]; two at the least, else the cook eats in, four
//!   at the most) and sit across from each other (`sit`, then `at_table`: the
//!   forearms on the table), eat (trigger `eat`, a spoonful from the bowl, every
//!   [`BITE_S`]) and drink (`drink_seated`, every [`DRINK_EVERY`]th), talk by turns with
//!   their hands, and once in the meal the two at the head drink each other's health (both
//!   `toast_seated` at once, "Your health!"). After [`SUPPER_S`] (or at the rain) they get up
//!   and the table is taken in. Story words `supper_out` and `supper_done`.
//!
//! In the old towns the street was the household's yard: benches by the doors for sitting
//! out, tubs and pails on the step, and in the warm months suppers cooked on braziers and
//! portable stoves before the door (the street kitchens of Naples and of the canal towns;
//! Pieter de Hooch's courtyards; Bruegel's *Netherlandish Proverbs*, the benches and tubs before
//! every house). In the games: the villagers of Kingdom Come: Deliverance on their benches.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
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
/// The supper table as the animation lays it (its `TABLE_HEIGHT`, `TABLE_NEAR`,
/// `TABLE_DEPTH`, `BOWL_AT`, `TANKARD_AT`): its top this high (m), its near edge this far
/// before one sat at it (where it stands to sit), this deep; the bowl and the tankard at
/// these places in the sitter's frame (x right, -z ahead). And how long it is (m).
pub const TABLE_H: f64 = 0.74;
pub const TABLE_NEAR_M: f64 = 0.1;
pub const TABLE_DEPTH_M: f64 = 0.55;
pub const TABLE_LEN_M: f64 = 1.5;
pub const BOWL_AT: DVec3 = DVec3::new(0.0, TABLE_H, -0.14);
pub const TANKARD_AT: DVec3 = DVec3::new(0.25, TABLE_H, -0.1);
/// The places along the table from its middle (m), two to a side.
pub const PLACE_ALONG_M: f64 = 0.42;
/// The table's middle this far out before the stand's front (m), tried in turn, and this far
/// along the wall either way.
pub const TABLE_OUT_M: [f64; 3] = [1.6, 2.2, 2.8];
pub const TABLE_ALONG_M: [f64; 3] = [0.0, 1.4, -1.4];
/// The supper lasts this long (s, between); those not at the table by this long after it is
/// laid (s) stay in.
pub const SUPPER_S: [f64; 2] = [300.0, 480.0];
pub const GATHER_MOST_S: f64 = 90.0;
/// Seconds those sat at a supper table wait on after the last came out, for any more.
pub const WAIT_MORE_S: f64 = 8.0;
/// Each takes a spoonful this often (s, between), a drink every this many; the animation's
/// `EAT_SECS`, `DRINK_SEATED_SECS`, `TOAST_SEATED_SECS` (s).
pub const BITE_S: [f64; 2] = [6.0, 14.0];
pub const DRINK_EVERY: u32 = 3;
pub const EAT_SECS: f64 = 5.4;
pub const DRINK_SECS: f64 = 4.2;
pub const TOAST_SECS: f64 = 5.4;
/// The health is drunk this far into the meal.
pub const TOAST_AT: f64 = 0.3;
/// Sat down this long (s) before the forearms go on the table.
pub const SETTLE_S: f64 = 1.2;
/// Each talks this long at a turn (s, between).
pub const TALK_S: [f64; 2] = [2.5, 6.0];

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
    /// A ring of stones for an open fire on a green, a beach or a quay: lit of an evening and
    /// sat round on the ground ([`crate::cold`]).
    FirePit,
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

/// One at a supper out of doors.
#[derive(Debug, Clone, PartialEq)]
pub struct Diner {
    pub who: Entity,
    pub id: String,
    /// Where it stands to sit, and the way it faces (the table).
    pub at: DVec3,
    pub face: DVec3,
    /// Sat since when.
    pub sat: Option<f64>,
    /// Its next spoonful; spoonfuls and drinks taken; at a spoonful, a drink or a toast till.
    next: f64,
    bites: u32,
    busy_until: f64,
}

/// Where a supper out of doors is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Meal {
    /// The table laid, the household coming out to it.
    Gathering { since: f64 },
    /// Eating, till then.
    Eating { since: f64, until: f64 },
}

/// What is drawn at a supper table's places: (diner, its tankard while on the table, its
/// bowl).
type Tankards = Vec<(Entity, Option<Entity>, Entity)>;

/// A household's supper out of doors.
#[derive(Debug, Clone, PartialEq)]
pub struct Supper {
    pub home: String,
    /// The table's middle on the ground, along its length, and out from the wall.
    pub table: DVec3,
    pub along: DVec3,
    pub out: DVec3,
    pub diners: Vec<Diner>,
    pub meal: Meal,
    pub toasted: bool,
    /// Who talks (an index into `diners`), and till when.
    pub talker: Option<usize>,
    talk_until: f64,
    turns: u64,
}

impl Supper {
    /// The `k`th place at a table (where one stands to sit, the way it faces): across from
    /// each other in pairs, the first two at the head end.
    pub fn place(table: DVec3, along: DVec3, out: DVec3, k: usize) -> (DVec3, DVec3) {
        let side = if k.is_multiple_of(2) { -1.0 } else { 1.0 };
        let a = if k < 2 { -PLACE_ALONG_M } else { PLACE_ALONG_M };
        let off = TABLE_DEPTH_M * 0.5 + TABLE_NEAR_M;
        (table + along * a + out * (side * off), out * -side)
    }

    pub fn diner(&self, who: Entity) -> Option<&Diner> {
        self.diners.iter().find(|d| d.who == who)
    }
}

/// The town's suppers cooked out of doors.
#[derive(Resource, Debug, Default)]
pub struct Cookouts {
    /// Nobody cooks out.
    pub quiet: bool,
    /// The supper eaten indoors, as before suppers out (a film's before).
    pub eat_in: bool,
    /// Instead of [`COOK_IN_100`], and of each home's own hour; instead of [`COOK_S`] and
    /// [`SUPPER_S`].
    pub cook_in_100: Option<u64>,
    pub start_h: Option<f64>,
    pub cook_s: Option<f64>,
    pub supper_s: Option<f64>,
    pub jobs: Vec<Cookout>,
    pub suppers: Vec<Supper>,
    /// Animation triggers this step: (who, trigger).
    pub triggers: Vec<(Entity, &'static str)>,
    /// Drawn: each supper's table (by home), and the tankards on it (diner, tankard).
    drawn: Vec<(String, Entity, Tankards)>,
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

    /// The supper out of doors `who` is at.
    pub fn supper_of(&self, who: Entity) -> Option<&Supper> {
        self.suppers.iter().find(|s| s.diner(who).is_some())
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.of(who).is_some() || self.supper_of(who).is_some()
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
        clear: &mut dyn FnMut(DVec3) -> bool,
        events: &mut Vec<StoryEvent>,
    ) {
        self.now = now;
        self.triggers.clear();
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
        let mut cooked: Vec<(String, Entity)> = Vec::new();
        for (k, j) in self.jobs.iter_mut().enumerate() {
            let me = body(j.cook);
            let calm = me.is_some_and(|m| m.calm);
            match j.stage {
                Stage::Going { since } => {
                    let there = me.is_some_and(|m| flat(m.pos, j.at) < THERE_M);
                    if !calm || !fair || self.quiet || now - since > GOING_MOST_S {
                        gone.push(k);
                    } else if there {
                        let secs = self
                            .cook_s
                            .unwrap_or_else(|| between(mix((&j.home, day, "cooking")), COOK_S));
                        j.stage = Stage::Cooking { until: now + secs };
                    }
                }
                Stage::Cooking { until } => {
                    if !calm || self.quiet {
                        gone.push(k);
                    } else if now >= until || !fair {
                        events.push(said("cooked", j.cook, &j.home));
                        if fair {
                            cooked.push((j.home.clone(), j.cook));
                        }
                        gone.push(k);
                    }
                }
            }
        }
        for k in gone.into_iter().rev() {
            let j = self.jobs.remove(k);
            self.left.push(j.cook);
        }
        // The supper cooked: out to the table with it.
        for (home, cook) in cooked {
            if self.eat_in || self.quiet {
                continue;
            }
            let Some(stand) = street.of(&home, PieceKind::CookStand) else {
                continue;
            };
            let mut diners: Vec<&Homebody> = folk
                .iter()
                .filter(|f| f.home == home && f.calm && (f.free || f.who == cook))
                .filter(|f| self.supper_of(f.who).is_none())
                .collect();
            diners.sort_by_key(|f| (f.who != cook, mix((&f.id, &home, "place"))));
            diners.truncate(4);
            // (The cook sets the table and waits for the rest as they come home; one who
            // lives alone eats in.)
            let household = folk.iter().filter(|f| f.home == home && f.calm).count();
            if diners.is_empty() || household < 2 {
                continue;
            }
            let along = stand.side();
            let out = stand.front();
            let Some(table) = TABLE_OUT_M
                .iter()
                .flat_map(|&o| TABLE_ALONG_M.iter().map(move |&a| (o, a)))
                .map(|(o, a)| stand.at + out * (stand.half.y + o) + along * a)
                .find(|&t| {
                    // Room for the table, the benches and those sat on them.
                    let reach = TABLE_DEPTH_M * 0.5 + TABLE_NEAR_M + SEAT_BACK_M + 0.15;
                    let half = TABLE_LEN_M * 0.5;
                    [-half, 0.0, half].iter().all(|&x| {
                        [-reach, 0.0, reach].iter().all(|&z| {
                            let q = t + along * x + out * z;
                            !street.near(q, 0.1) && clear(q)
                        })
                    })
                })
            else {
                continue;
            };
            let diners: Vec<Diner> = diners
                .iter()
                .enumerate()
                .map(|(k, f)| {
                    let (at, face) = Supper::place(table, along, out, k);
                    Diner {
                        who: f.who,
                        id: f.id.clone(),
                        at,
                        face,
                        sat: None,
                        next: 0.0,
                        bites: 0,
                        busy_until: 0.0,
                    }
                })
                .collect();
            events.push(StoryEvent {
                kind: "supper_out".into(),
                actor: Some(cook),
                item: "supper".into(),
                place: home.clone(),
                amount: diners.len() as f64,
                ..Default::default()
            });
            self.suppers.push(Supper {
                home,
                table,
                along,
                out,
                diners,
                meal: Meal::Gathering { since: now },
                toasted: false,
                talker: None,
                talk_until: 0.0,
                turns: 0,
            });
        }
        self.tend_suppers(folk, day, fair, now, events);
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

    /// The suppers out of doors this step: sitting down, the meal, getting up.
    fn tend_suppers(
        &mut self,
        folk: &[Homebody],
        day: u64,
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        let body = |who: Entity| folk.iter().find(|f| f.who == who);
        let mut done: Vec<usize> = Vec::new();
        let (left, said, triggers) = (&mut self.left, &mut self.said, &mut self.triggers);
        let (quiet, supper_s) = (self.quiet, self.supper_s);
        // Those at any table (one sits at one table).
        let taken: Vec<Entity> = self
            .suppers
            .iter()
            .flat_map(|s| s.diners.iter().map(|d| d.who))
            .collect();
        for (k, s) in self.suppers.iter_mut().enumerate() {
            // Those called away or frightened leave the table.
            s.diners.retain(|d| {
                let stay = body(d.who).is_some_and(|f| f.calm);
                if !stay {
                    left.push(d.who);
                }
                stay
            });
            for d in &mut s.diners {
                if d.sat.is_none() && body(d.who).is_some_and(|f| flat(f.pos, d.at) < 0.35) {
                    d.sat = Some(now);
                }
            }
            let gathering = matches!(s.meal, Meal::Gathering { .. });
            if !fair || quiet || s.diners.is_empty() || (!gathering && s.diners.len() < 2) {
                done.push(k);
                continue;
            }
            match s.meal {
                Meal::Gathering { since } => {
                    // The rest of the household out to it as they come home and are free.
                    let coming: Vec<&Homebody> = folk
                        .iter()
                        .filter(|f| {
                            f.home == s.home && f.calm && f.free && s.diner(f.who).is_none()
                        })
                        .collect();
                    for f in coming {
                        if s.diners.len() >= 4 || taken.contains(&f.who) {
                            break;
                        }
                        let (at, face) = Supper::place(s.table, s.along, s.out, s.diners.len());
                        s.diners.push(Diner {
                            who: f.who,
                            id: f.id.clone(),
                            at,
                            face,
                            sat: None,
                            next: 0.0,
                            bites: 0,
                            busy_until: 0.0,
                        });
                    }
                    let home_folk = folk
                        .iter()
                        .filter(|f| f.home == s.home && f.calm)
                        .count()
                        .min(4);
                    // All sat: begun once the whole household is there, or none has come
                    // a while (those busy or not home yet sup later, indoors).
                    let last = s
                        .diners
                        .iter()
                        .filter_map(|d| d.sat)
                        .fold(f64::MIN, f64::max);
                    let all = s.diners.iter().all(|d| d.sat.is_some())
                        && (s.diners.len() >= home_folk || now - last > WAIT_MORE_S);
                    if all || now - since > GATHER_MOST_S {
                        // Those not come by now stay in.
                        s.diners.retain(|d| {
                            if d.sat.is_none() {
                                left.push(d.who);
                            }
                            d.sat.is_some()
                        });
                        let secs = supper_s
                            .unwrap_or_else(|| between(mix((&s.home, day, "supper")), SUPPER_S));
                        s.meal = Meal::Eating {
                            since: now,
                            until: now + secs,
                        };
                        for (n, d) in s.diners.iter_mut().enumerate() {
                            // The first spoonful once the forearms are on the table.
                            d.next = now + SETTLE_S + 1.0 + 1.5 * n as f64;
                        }
                    }
                }
                Meal::Eating { since, until } => {
                    if now >= until {
                        done.push(k);
                        continue;
                    }
                    // The health, once, the two at the head drinking to each other.
                    if !s.toasted
                        && now >= since + (until - since) * TOAST_AT
                        && s.diners.len() >= 2
                        && s.diners[..2].iter().all(|d| now >= d.busy_until)
                    {
                        s.toasted = true;
                        for d in &mut s.diners[..2] {
                            triggers.push((d.who, "toast_seated"));
                            d.busy_until = now + TOAST_SECS;
                            d.next = d.next.max(d.busy_until + 1.0);
                        }
                        let first = &s.diners[0];
                        said.push((first.who, first.at, BarkLine::Cheers));
                    }
                    // Spoonfuls and drinks, each at its own pace.
                    for (n, d) in s.diners.iter_mut().enumerate() {
                        if now < d.next || now < d.busy_until {
                            continue;
                        }
                        d.bites += 1;
                        let drink = d.bites.is_multiple_of(DRINK_EVERY);
                        triggers.push((d.who, if drink { "drink_seated" } else { "eat" }));
                        d.busy_until = now + if drink { DRINK_SECS } else { EAT_SECS };
                        let h = mix((&s.home, n, d.bites, day, "bite"));
                        d.next = d.busy_until + between(h, BITE_S);
                    }
                    // Talk by turns, one at a time, between mouthfuls.
                    if now >= s.talk_until {
                        s.turns += 1;
                        let h = mix((&s.home, s.turns, day, "talk"));
                        let n = s.diners.len() as u64;
                        s.talker = (h % 5 != 0).then_some(((h >> 8) % n) as usize);
                        s.talk_until = now + between(h >> 16, TALK_S);
                    }
                }
            }
        }
        for k in done.into_iter().rev() {
            let s = self.suppers.remove(k);
            if let Some(d) = s.diners.first() {
                events.push(StoryEvent {
                    kind: "supper_done".into(),
                    actor: Some(d.who),
                    item: "supper".into(),
                    place: s.home.clone(),
                    ..Default::default()
                });
            }
            self.left.extend(s.diners.iter().map(|d| d.who));
        }
    }

    /// Held at the pot once there, or on its place at the supper table (where, facing).
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        if let Some(d) = self.supper_of(who).and_then(|s| s.diner(who)) {
            return (flat(pos, d.at) < HOLD_M).then_some((d.at, d.face));
        }
        let j = self.of(who)?;
        (flat(pos, j.at) < HOLD_M).then_some((j.at, j.face))
    }

    /// The supper tables: the trestle table, the benches, the pot, and at each place a bowl
    /// and a tankard (the tankard taken away while it is in the hand: `in_hand`).
    pub(crate) fn show(&mut self, commands: &mut Commands, in_hand: &dyn Fn(Entity) -> bool) {
        let wood = StandardMaterial::hex(0x7a5a3a).with_roughness(0.85);
        let dark = StandardMaterial::hex(0x5a4028).with_roughness(0.9);
        let crock = StandardMaterial::hex(0x9a6a48).with_roughness(0.7);
        let pewter = StandardMaterial::hex(0x8c8f92)
            .with_roughness(0.45)
            .with_metallic(0.6);
        let iron = StandardMaterial::hex(0x2c2a28).with_roughness(0.6);
        let laid: Vec<&Supper> = self.suppers.iter().collect();
        self.drawn.retain(|(home, root, mugs)| {
            let keep = laid.iter().any(|s| &s.home == home);
            if !keep {
                for (_, m, _) in mugs {
                    if let Some(m) = m
                        && let Ok(mut ec) = commands.get_entity(*m)
                    {
                        ec.despawn();
                    }
                }
                if let Ok(mut ec) = commands.get_entity(*root) {
                    ec.despawn();
                }
            }
            keep
        });
        let boxed = |commands: &mut Commands,
                     parent: Entity,
                     at: DVec3,
                     half: Vec3,
                     m: StandardMaterial| {
            commands.spawn((
                Transform::from_translation(at),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: (half * 2.0).to_array(),
                    },
                    m,
                ),
                ChildOf(parent),
            ));
        };
        for s in &laid {
            let yaw = (s.out.x as f32).atan2(s.out.z as f32);
            if !self.drawn.iter().any(|d| d.0 == s.home) {
                let root = commands
                    .spawn((
                        Name::new("supper table"),
                        Transform {
                            translation: s.table,
                            rotation: Quat::from_rotation_y(yaw),
                            ..Default::default()
                        },
                    ))
                    .id();
                // In the table's frame: x along it, z out from the wall.
                let (hl, hd) = (TABLE_LEN_M * 0.5, TABLE_DEPTH_M * 0.5);
                boxed(
                    commands,
                    root,
                    DVec3::new(0.0, TABLE_H - 0.02, 0.0),
                    Vec3::new(hl as f32, 0.02, hd as f32),
                    wood,
                );
                // Trestles at the ends, and the stretcher between.
                for x in [-hl + 0.18, hl - 0.18] {
                    boxed(
                        commands,
                        root,
                        DVec3::new(x, (TABLE_H - 0.04) * 0.5, 0.0),
                        Vec3::new(0.03, ((TABLE_H - 0.04) * 0.5) as f32, (hd - 0.06) as f32),
                        dark,
                    );
                }
                boxed(
                    commands,
                    root,
                    DVec3::new(0.0, 0.25, 0.0),
                    Vec3::new((hl - 0.2) as f32, 0.025, 0.025),
                    dark,
                );
                // A bench down each side, under the hips of those sat.
                let seat_h = 0.45;
                let off = hd + TABLE_NEAR_M + SEAT_BACK_M;
                for z in [-off, off] {
                    boxed(
                        commands,
                        root,
                        DVec3::new(0.0, seat_h - 0.025, z),
                        Vec3::new((hl - 0.05) as f32, 0.025, 0.15),
                        wood,
                    );
                    for x in [-hl + 0.2, hl - 0.2] {
                        boxed(
                            commands,
                            root,
                            DVec3::new(x, (seat_h - 0.05) * 0.5, z),
                            Vec3::new(0.025, ((seat_h - 0.05) * 0.5) as f32, 0.12),
                            dark,
                        );
                    }
                }
                // The pot from the stand at the far end, clear of the places.
                commands.spawn((
                    Transform::from_translation(DVec3::new(hl - 0.24, TABLE_H + 0.07, 0.0)),
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.11,
                            height: 0.14,
                            segments: 16,
                        },
                        iron,
                    ),
                    ChildOf(root),
                ));
                self.drawn.push((s.home.clone(), root, Vec::new()));
            }
            // The tankards: on the table, or in the hand.
            let Some(entry) = self.drawn.iter_mut().find(|d| d.0 == s.home) else {
                continue;
            };
            entry.2.retain(|(who, m, bowl)| {
                let keep = s.diner(*who).is_some();
                if !keep {
                    for e in m.iter().chain([bowl]) {
                        if let Ok(mut ec) = commands.get_entity(*e) {
                            ec.despawn();
                        }
                    }
                }
                keep
            });
            // A bowl at each place, laid as each sits down to it.
            for d in &s.diners {
                if entry.2.iter().any(|x| x.0 == d.who) {
                    continue;
                }
                let right = DVec3::new(-d.face.z, 0.0, d.face.x);
                let w = d.at + right * BOWL_AT.x - d.face * BOWL_AT.z;
                let rel = w - s.table;
                let bowl = commands
                    .spawn((
                        Transform::from_translation(DVec3::new(
                            rel.dot(s.along),
                            BOWL_AT.y + 0.03,
                            rel.dot(s.out),
                        )),
                        MeshRenderer::new(
                            Shape::Cylinder {
                                radius: 0.075,
                                height: 0.06,
                                segments: 14,
                            },
                            crock,
                        ),
                        ChildOf(entry.1),
                    ))
                    .id();
                entry.2.push((d.who, None, bowl));
            }
            for (who, mug, _) in &mut entry.2 {
                let Some(d) = s.diner(*who) else {
                    continue;
                };
                let held = in_hand(*who);
                match (held, *mug) {
                    (true, Some(m)) => {
                        if let Ok(mut ec) = commands.get_entity(m) {
                            ec.despawn();
                        }
                        *mug = None;
                    }
                    (false, None) => {
                        let right = DVec3::new(-d.face.z, 0.0, d.face.x);
                        let w = d.at + right * TANKARD_AT.x - d.face * TANKARD_AT.z;
                        let id = commands
                            .spawn((
                                Name::new("tankard"),
                                Transform::from_translation(DVec3::new(
                                    w.x,
                                    s.table.y + TANKARD_AT.y + 0.065,
                                    w.z,
                                )),
                                MeshRenderer::new(
                                    Shape::Cylinder {
                                        radius: 0.045,
                                        height: 0.13,
                                        segments: 12,
                                    },
                                    pewter,
                                ),
                            ))
                            .id();
                        *mug = Some(id);
                    }
                    _ => {}
                }
            }
        }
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

/// Off with the cook's ladle; up from the supper table.
pub(crate) fn calm(mut anim: Option<&mut AnimationParams>) {
    poses(anim.as_deref_mut(), false);
    seated(anim.as_deref_mut(), false, false);
    crate::chat::hands(anim, 0.0, 0);
}

/// Sat (`sit`), and the forearms on the table (`at_table`); set only when they change.
fn seated(anim: Option<&mut AnimationParams>, sit: bool, table: bool) {
    let Some(an) = anim else {
        return;
    };
    for (n, on) in [("sit", sit), ("at_table", table)] {
        let v = if on { 1.0 } else { 0.0 };
        if an.get(n) != v {
            an.set(n, v);
        }
    }
}

/// What one cooking out wants this step.
pub(crate) fn cookout_want(
    c: &Cookouts,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    if let Some(s) = c.supper_of(a.me) {
        let k = s.diners.iter().position(|d| d.who == a.me)?;
        let d = &s.diners[k];
        let sat = d.sat.is_some_and(|t| a.now - t >= 0.25);
        let table = d.sat.is_some_and(|t| a.now - t >= SETTLE_S);
        let mut anim = anim;
        poses(anim.as_deref_mut(), false);
        seated(anim.as_deref_mut(), sat, table);
        // Its hands while it talks (not with a spoon or a tankard in them).
        let talking =
            matches!(s.meal, Meal::Eating { .. }) && s.talker == Some(k) && a.now >= d.busy_until;
        let kind = (mix((&s.home, s.turns)) % 5) as u8;
        crate::chat::hands(anim, if talking { 0.7 } else { 0.0 }, kind);
        let talker = s
            .talker
            .and_then(|t| s.diners.get(t))
            .filter(|t| t.who != a.me);
        let across = s.diners.get(k ^ 1).filter(|o| o.who != a.me);
        let look = talker
            .or(across)
            .map(|o| o.at + DVec3::Y * 1.15)
            .unwrap_or(s.table + DVec3::Y * TABLE_H);
        return Some(Want {
            activity: Activity::Chore,
            at: Some(d.at),
            facing: Some(d.face.as_vec3()),
            look: Some(look),
            ..Default::default()
        });
    }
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
    fn a_household_lays_a_table_clear_of_the_stand_and_sits_across_it() {
        let mut street = Street::default();
        street.add(piece(
            PieceKind::CookStand,
            DVec3::new(0.0, 0.0, 2.0),
            "t.h",
        ));
        let body = |n: u32, x: f64| Homebody {
            who: e(n),
            id: format!("p{n}"),
            pos: DVec3::new(x, 0.0, 0.0),
            home: "t.h".into(),
            homemaker: n == 1,
            child: false,
            free: true,
            calm: true,
        };
        for eat_in in [false, true] {
            let mut c = Cookouts {
                cook_in_100: Some(100),
                start_h: Some(17.4),
                cook_s: Some(10.0),
                eat_in,
                ..Default::default()
            };
            let mut folk = vec![body(1, 0.0), body(2, 1.0), body(3, -1.0)];
            let mut ev = Vec::new();
            let mut laid = None;
            let dt = 1.0 / 30.0;
            for k in 0..(30 * 120) {
                let now = k as f64 * dt;
                c.tend(
                    &folk,
                    &street,
                    1,
                    17.398 + now / 3600.0,
                    true,
                    now,
                    // The stand's own ground taken.
                    &mut |q| flat(q, DVec3::new(0.0, 0.0, 2.0)) > 1.0,
                    &mut ev,
                );
                for f in &mut folk {
                    let to = c
                        .supper_of(f.who)
                        .and_then(|s| s.diner(f.who))
                        .map(|d| d.at)
                        .or(c.of(f.who).map(|j| j.at));
                    if let Some(to) = to {
                        f.pos += (to - f.pos).clamp_length_max(1.4 * dt);
                    }
                }
                laid = laid.or(c.suppers.first().cloned());
            }
            if eat_in {
                assert!(laid.is_none(), "eat_in: in to eat as before");
                continue;
            }
            let s = laid.expect("no table laid");
            assert_eq!(s.diners.len(), 3);
            assert!(flat(s.table, DVec3::new(0.0, 0.0, 2.0)) > 1.0);
            // Two sides of the table, each facing across it.
            let side = |d: &Diner| (d.at - s.table).dot(s.out).signum();
            assert_ne!(side(&s.diners[0]), side(&s.diners[1]));
            for d in &s.diners {
                assert!(d.face.dot(s.table - d.at) > 0.0);
            }
            let kinds: Vec<&str> = ev.iter().map(|e| e.kind.as_str()).collect();
            assert!(kinds.contains(&"supper_out"), "{kinds:?}");
        }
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
                &mut |_| true,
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
        wet.tend(
            &[cook.clone()],
            &street,
            2,
            17.45,
            false,
            0.0,
            &mut |_| true,
            &mut ev,
        );
        assert!(!wet.busy(e(1)));
    }
}
