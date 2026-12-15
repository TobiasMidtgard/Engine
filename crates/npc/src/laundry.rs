//! Wash day: the first morning of the week each household's homemaker carries the washing out
//! in a basket, washes it at the river's edge or the well (else in a tub before the door),
//! hangs it out on a line beside the house, and takes it in again in the afternoon, or in a
//! hurry when it rains. The town's washing hangs out all day.
//!
//! * **When.** On [`WASH_DAY`], dry, from [`FROM_H`] (each household a little later, up to
//!   [`STAGGER_H`]) until [`LAST_START_H`]: a household's homemaker (`trade.homemaker`) who is
//!   at home and calm starts. Once a household a wash day.
//! * **Where.** The household's own tub by its door ([`crate::street`]), else the nearest
//!   known water's edge ([`crate::waterside`]) or well within [`WATER_M`] of the door, else a
//!   tub set down before it. The washer kneels there and scrubs
//!   and beats the linen (param `wash`, trigger `beat`, story word `wash`) for a while
//!   ([`WASH_S`]).
//! * **The line.** Two posts and a line beside the house ([`LINE_OUT_M`] out from the wall, on
//!   whichever side of the door there is room). The washer walks along it and pegs out three to
//!   five pieces, sheets, shirts and cloths (trigger `hang`, story word `washing_out`), then
//!   goes back to its day. The basket is carried (param `basket`) whenever the washing is on
//!   the move.
//! * **In again.** From [`IN_H`] (give or take [`STAGGER_H`]), or at once when it rains (run,
//!   [`BarkLine::TheWashing`]), the washer takes it down piece by piece (trigger `take_in`,
//!   story word `washing_in`) and carries it in. Whatever is still out at [`CLEAR_H`] is
//!   gone.
//!
//! Monday was the washerwoman's day in the old week (Hartley, *Food in England*; Davidoff,
//! *Worlds Between*): the laundry beaten at the stream or the well with a battledore, or in a
//! tub with a dolly, and spread on hedges or lines to dry (Bruegel's and Avercamp's villages
//! hang it on lines and fences between the houses).

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The wash day: the first day of the week (0, the weekday of the game's first day).
pub const WASH_DAY: u8 = 0;
/// Washing starts from this hour, each household up to this much later (hours, a hash of the
/// household and the day) ...
pub const FROM_H: f64 = 7.5;
pub const STAGGER_H: f64 = 1.2;
/// ... and none starts after this.
pub const LAST_START_H: f64 = 11.0;
/// It comes in from this hour (give or take the stagger), and anything left out is gone at
/// this one.
pub const IN_H: f64 = 16.0;
pub const CLEAR_H: f64 = 21.0;
/// Water or a well this near the door is used (meters); else a tub.
pub const WATER_M: f64 = 70.0;
/// Washing takes this long (s, between).
pub const WASH_S: [f64; 2] = [90.0, 150.0];
/// A beat of the battledore every this often (s, between).
pub const BEAT_S: [f64; 2] = [2.2, 4.2];
/// At its place within this (meters).
pub const THERE_M: f64 = 0.8;
/// A piece takes this long to peg out, and to take down (s).
pub const HANG_S: f64 = 2.6;
pub const TAKE_S: f64 = 1.8;
/// The line: this far out from the wall, starting this far to the side of the door, this long
/// (meters); its posts this high, the line this high.
pub const LINE_OUT_M: f64 = 2.6;
pub const LINE_FROM_M: f64 = 1.8;
pub const LINE_LEN_M: f64 = 4.2;
pub const POST_Y: f64 = 1.9;
pub const LINE_Y: f64 = 1.82;
/// The tub before the door: this far out and to the other side (meters).
pub const TUB_OUT_M: f64 = 1.7;
pub const TUB_SIDE_M: f64 = 1.5;
/// Pegging out, the washer stands this far from the line, toward the house (meters).
pub const REACH_M: f64 = 0.45;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// A resident as wash day sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Homefolk {
    pub who: Entity,
    pub pos: DVec3,
    pub id: String,
    /// Its household ("household.miller"), else its home ("home:mill").
    pub house: String,
    pub home: String,
    pub homemaker: bool,
    /// At home now (its day keeps it there) and not caught up in anything.
    pub at_home: bool,
}

/// Where the washing is done.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Site {
    /// A tub before the door: where it stands.
    Tub(DVec3),
    /// The water's edge: where one kneels, and the way out over the water.
    Water(DVec3, Vec3),
    /// A well: where it is.
    Well(DVec3),
    /// The household's own tub (street furniture, drawn by the town): where one kneels at
    /// it, and the way it faces.
    Own(DVec3, DVec3),
}

impl Site {
    /// Where the washer kneels, and the way it faces.
    pub fn place(&self, door: DVec3) -> (DVec3, DVec3) {
        match *self {
            Site::Tub(at) => {
                // On the door side of the tub (the way one comes out to it), bent over it.
                let to = DVec3::new(at.x - door.x, 0.0, at.z - door.z).normalize_or(DVec3::Z);
                (at - to * 0.95, to)
            }
            Site::Water(at, out) => (at, out.as_dvec3()),
            Site::Own(at, face) => (at, face),
            Site::Well(at) => {
                // Round the well on the side toward home, in one of eight places, so washers
                // from neighbouring houses stand apart rather than in one another.
                let to = DVec3::new(door.x - at.x, 0.0, door.z - at.z).normalize_or(DVec3::Z);
                let step = std::f64::consts::TAU / 8.0;
                let a = (to.z.atan2(to.x) / step).round() * step;
                let to = DVec3::new(a.cos(), 0.0, a.sin());
                (at + to * 1.05, -to)
            }
        }
    }

    fn word(&self) -> &'static str {
        match self {
            Site::Tub(_) | Site::Own(..) => "tub",
            Site::Water(..) => "water",
            Site::Well(_) => "well",
        }
    }
}

/// Where a household does its washing: before its door, the way out of it, the site, and the
/// line's two ends (none if there is no room for one).
#[derive(Debug, Clone, PartialEq)]
pub struct Yard {
    pub door: DVec3,
    pub out: DVec3,
    pub site: Site,
    pub line: Option<[DVec3; 2]>,
}

impl Yard {
    /// The tub's place before a door (`door` on the ground before it, `out` the way out), on
    /// the side away from `side`.
    pub fn tub(door: DVec3, out: DVec3, side: DVec3) -> DVec3 {
        door + out * TUB_OUT_M - side * TUB_SIDE_M
    }

    /// A line's two ends beside a door, on `side`.
    pub fn line_on(door: DVec3, out: DVec3, side: DVec3) -> [DVec3; 2] {
        let a = door + out * LINE_OUT_M + side * LINE_FROM_M;
        [a, a + side * LINE_LEN_M]
    }
}

/// One piece of washing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    /// Where it hangs on the line (the line's height).
    pub at: DVec3,
    /// Width and drop (meters).
    pub size: [f32; 2],
    pub colour: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    Going,
    Washing { since: f64, beat: f64 },
    Hanging { since: Option<f64> },
    Out,
    TakingIn { since: Option<f64>, hurry: bool },
    Home,
}

/// One household's wash.
#[derive(Debug, Clone, PartialEq)]
pub struct Wash {
    pub house: String,
    pub washer: Entity,
    pub yard: Yard,
    pub pieces: Vec<Piece>,
    /// How many are on the line.
    pub hung: usize,
    stage: Stage,
    wash_s: f64,
    in_h: f64,
    /// What is shown: the tub, the posts and line, the pieces on the line, the basket.
    tub: Option<Entity>,
    line: Vec<Entity>,
    shown: Vec<Entity>,
    basket: Option<Entity>,
    /// The day it was begun.
    day: u64,
}

impl Wash {
    /// Washing (kneeling at the site).
    pub fn washing(&self) -> bool {
        matches!(self.stage, Stage::Washing { .. })
    }

    /// Out on the line, the washer gone back to its day.
    pub fn out(&self) -> bool {
        self.stage == Stage::Out
    }

    /// Being taken in (and whether in a hurry, for the rain).
    pub fn taking_in(&self) -> Option<bool> {
        match self.stage {
            Stage::TakingIn { hurry, .. } => Some(hurry),
            _ => None,
        }
    }

    /// The washer is at it (not while the washing is out).
    fn busy(&self) -> bool {
        self.stage != Stage::Out
    }

    /// Carrying the basket.
    fn carrying(&self) -> bool {
        matches!(
            self.stage,
            Stage::Going | Stage::Hanging { .. } | Stage::TakingIn { .. } | Stage::Home
        )
    }

    /// Where the washer stands to reach piece `k`, facing the line.
    fn at_piece(&self, k: usize) -> (DVec3, DVec3) {
        let p = self.pieces[k].at;
        let toward = -self.yard.out;
        (
            DVec3::new(p.x, self.yard.door.y, p.z) + toward * REACH_M,
            self.yard.out,
        )
    }

    /// Where the washer goes now, the way it faces, and whether it runs.
    fn goal(&self) -> Option<(DVec3, DVec3, bool)> {
        match self.stage {
            Stage::Going | Stage::Washing { .. } => {
                let (at, face) = self.yard.site.place(self.yard.door);
                Some((at, face, false))
            }
            Stage::Hanging { .. } => {
                let (at, face) = self.at_piece(self.hung.min(self.pieces.len() - 1));
                Some((at, face, false))
            }
            Stage::TakingIn { hurry, .. } => {
                let (at, face) = self.at_piece(self.hung.saturating_sub(1));
                Some((at, face, hurry))
            }
            Stage::Home => Some((self.yard.door, -self.yard.out, false)),
            Stage::Out => None,
        }
    }
}

/// The town's washing.
#[derive(Resource, Debug, Default)]
pub struct Laundry {
    /// No wash day (tests and films that aren't about it).
    pub quiet: bool,
    washes: Vec<Wash>,
    /// Households washed on a day: (household, day).
    done: Vec<(String, u64)>,
    /// Lines this step: (speaker, at, line).
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    /// Whose poses to put down.
    left: Vec<Entity>,
    /// Props to take away.
    gone: Vec<Entity>,
}

impl Laundry {
    pub fn washes(&self) -> &[Wash] {
        &self.washes
    }

    /// `who`'s wash, while it is at it.
    pub fn of(&self, who: Entity) -> Option<&Wash> {
        self.washes.iter().find(|w| w.washer == who && w.busy())
    }

    /// At the washing (washing, pegging out, taking in, carrying it home).
    pub fn busy(&self, who: Entity) -> bool {
        self.of(who).is_some()
    }

    /// Is wash day on now (so the households should be looked at)?
    pub(crate) fn wash_day(&self, weekday: u64, hour: f64, dry: bool) -> bool {
        !self.quiet && dry && weekday == WASH_DAY as u64 && (FROM_H..LAST_START_H).contains(&hour)
    }

    /// The households whose washing starts now, and their washer (a homemaker at home).
    pub(crate) fn due(
        &self,
        folk: &[Homefolk],
        day: u64,
        weekday: u64,
        hour: f64,
        dry: bool,
    ) -> Vec<(String, Entity)> {
        let mut out: Vec<(String, Entity)> = Vec::new();
        if !self.wash_day(weekday, hour, dry) {
            return out;
        }
        for f in folk {
            if !f.homemaker
                || !f.at_home
                || f.house.is_empty()
                || out.iter().any(|o| o.0 == f.house)
                || self.done.iter().any(|d| d.0 == f.house && d.1 == day)
                || self.busy(f.who)
            {
                continue;
            }
            let start = FROM_H + STAGGER_H * between(mix((&f.house, day, "wash")), [0.0, 1.0]);
            if hour >= start {
                out.push((f.house.clone(), f.who));
            }
        }
        out
    }

    /// A household starts its wash in `yard`.
    pub(crate) fn begin(&mut self, house: &str, washer: Entity, yard: Yard, day: u64) {
        self.done.push((house.to_string(), day));
        let h = mix((house, day));
        let n = 3 + (h % 3) as usize;
        let pieces = match yard.line {
            Some([a, b]) => {
                let gap = flat(a, b) / n as f64;
                (0..n)
                    .map(|k| {
                        let t = (k as f64 + 0.5) / n as f64;
                        let hk = mix((house, day, k));
                        // A sheet, a shirt, a smock, a cloth.
                        let sizes = [[1.15, 0.95], [0.55, 0.72], [0.62, 0.95], [0.48, 0.45]];
                        let s = sizes[(hk % 4) as usize];
                        let colours = [
                            0xeee9dc, 0xe2dac4, 0xf2efe6, 0x8ca0b8, 0xb05a44, 0xcaa65a, 0xd9cfb2,
                        ];
                        Piece {
                            at: a.lerp(b, t) + DVec3::Y * LINE_Y,
                            size: [(s[0] as f64).min(gap * 0.88) as f32, s[1]],
                            colour: colours[((hk >> 8) % colours.len() as u64) as usize],
                        }
                    })
                    .collect()
            }
            None => Vec::new(),
        };
        self.washes.push(Wash {
            house: house.to_string(),
            washer,
            yard,
            pieces,
            hung: 0,
            stage: Stage::Going,
            wash_s: between(h >> 4, WASH_S),
            in_h: IN_H + STAGGER_H * (between(h >> 12, [0.0, 1.0]) - 0.5),
            tub: None,
            line: Vec::new(),
            shown: Vec::new(),
            basket: None,
            day,
        });
    }

    /// The step: to the site, washing, pegging out, out, in again.
    pub(crate) fn tend(
        &mut self,
        folk: &[Homefolk],
        now: f64,
        day: u64,
        hour: f64,
        dry: bool,
        events: &mut Vec<StoryEvent>,
    ) {
        self.said.clear();
        self.triggers.clear();
        let pos = |e: Entity| folk.iter().find(|f| f.who == e).map(|f| f.pos);
        let mut ended = Vec::new();
        for (i, w) in self.washes.iter_mut().enumerate() {
            let at_goal = || {
                let (g, ..) = w.goal()?;
                pos(w.washer).filter(|p| flat(*p, g) < THERE_M)
            };
            let here = at_goal().is_some();
            let wpos = pos(w.washer);
            // Night (or a later day: the clock waited past it), or the washer gone: whatever
            // is left is gone.
            if hour >= CLEAR_H || day != w.day || self.quiet || wpos.is_none() {
                ended.push(i);
                continue;
            }
            match w.stage {
                Stage::Going => {
                    if !dry {
                        w.stage = Stage::Home;
                    } else if here {
                        w.stage = Stage::Washing {
                            since: now,
                            beat: now + 1.0,
                        };
                    }
                }
                Stage::Washing { since, beat } => {
                    if !dry {
                        w.stage = Stage::Home;
                    } else if now - since >= w.wash_s {
                        w.stage = if w.pieces.is_empty() {
                            Stage::Home
                        } else {
                            Stage::Hanging { since: None }
                        };
                    } else if now >= beat {
                        self.triggers.push((w.washer, "beat"));
                        events.push(StoryEvent {
                            kind: "wash".into(),
                            actor: Some(w.washer),
                            place: w.yard.site.word().into(),
                            amount: 1.0,
                            ..Default::default()
                        });
                        let next = between(mix((&w.house, (now * 10.0) as i64)), BEAT_S);
                        w.stage = Stage::Washing {
                            since,
                            beat: now + next,
                        };
                    }
                }
                Stage::Hanging { since } => {
                    if !dry {
                        w.stage = Stage::TakingIn {
                            since: None,
                            hurry: true,
                        };
                        continue;
                    }
                    match (here, since) {
                        (true, None) => w.stage = Stage::Hanging { since: Some(now) },
                        (_, Some(s)) if now - s >= HANG_S => {
                            self.triggers.push((w.washer, "hang"));
                            w.hung += 1;
                            if w.hung >= w.pieces.len() {
                                w.stage = Stage::Out;
                                self.left.push(w.washer);
                                events.push(StoryEvent {
                                    kind: "washing_out".into(),
                                    actor: Some(w.washer),
                                    place: w.house.clone(),
                                    amount: w.hung as f64,
                                    ..Default::default()
                                });
                            } else {
                                w.stage = Stage::Hanging { since: None };
                            }
                        }
                        _ => {}
                    }
                }
                Stage::Out => {
                    let rain = !dry;
                    if rain || hour >= w.in_h {
                        w.stage = Stage::TakingIn {
                            since: None,
                            hurry: rain,
                        };
                        if rain && let Some(p) = wpos {
                            self.said.push((w.washer, p, BarkLine::TheWashing));
                        }
                    }
                }
                Stage::TakingIn { since, hurry } => {
                    if w.hung == 0 {
                        w.stage = Stage::Home;
                        events.push(StoryEvent {
                            kind: "washing_in".into(),
                            actor: Some(w.washer),
                            place: w.house.clone(),
                            item: if hurry { "rain".into() } else { String::new() },
                            amount: w.pieces.len() as f64,
                            ..Default::default()
                        });
                        continue;
                    }
                    match (here, since) {
                        (true, None) => {
                            w.stage = Stage::TakingIn {
                                since: Some(now),
                                hurry,
                            }
                        }
                        (_, Some(s)) if now - s >= TAKE_S => {
                            self.triggers.push((w.washer, "take_in"));
                            w.hung -= 1;
                            w.stage = Stage::TakingIn { since: None, hurry };
                        }
                        _ => {}
                    }
                }
                Stage::Home => {
                    if here {
                        ended.push(i);
                    }
                }
            }
        }
        for &i in ended.iter().rev() {
            let w = self.washes.remove(i);
            if w.busy() {
                self.left.push(w.washer);
            }
            self.gone.extend(w.tub);
            self.gone.extend(w.line);
            self.gone.extend(w.shown);
            self.gone.extend(w.basket);
        }
    }

    /// The tubs, lines, washing and baskets shown as the washes want them.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        for e in self.gone.drain(..) {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        }
        let wood = StandardMaterial::hex(0x6a5034).with_roughness(0.8);
        let cord = StandardMaterial::hex(0xcfc4a4).with_roughness(0.9);
        let wicker = StandardMaterial::hex(0xa8864e).with_roughness(0.85);
        let tub_wood = StandardMaterial::hex(0x7a5a38).with_roughness(0.75);
        let despawn = |commands: &mut Commands, e: Entity| {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        };
        for w in &mut self.washes {
            // The tub, while washing in it.
            let tub_wanted = matches!(w.yard.site, Site::Tub(_))
                && matches!(w.stage, Stage::Going | Stage::Washing { .. });
            match (tub_wanted, w.tub, w.yard.site) {
                (true, None, Site::Tub(at)) => {
                    w.tub = Some(
                        commands
                            .spawn((
                                Transform::from_translation(at + DVec3::Y * 0.21),
                                MeshRenderer::new(
                                    Shape::Cylinder {
                                        radius: 0.42,
                                        height: 0.42,
                                        segments: 16,
                                    },
                                    tub_wood,
                                ),
                            ))
                            .id(),
                    );
                }
                (false, Some(e), _) => {
                    despawn(commands, e);
                    w.tub = None;
                }
                _ => {}
            }
            // The posts and the line, once the washing is to go out.
            let line_wanted = !matches!(w.stage, Stage::Going | Stage::Washing { .. });
            if let (true, true, Some([a, b])) = (line_wanted, w.line.is_empty(), w.yard.line) {
                for p in [a, b] {
                    w.line.push(
                        commands
                            .spawn((
                                Transform::from_translation(p + DVec3::Y * POST_Y * 0.5),
                                MeshRenderer::new(
                                    Shape::Cuboid {
                                        size: [0.08, POST_Y as f32, 0.08],
                                    },
                                    wood,
                                ),
                            ))
                            .id(),
                    );
                }
                let d = b - a;
                let yaw = (-d.x as f32).atan2(-d.z as f32);
                w.line.push(
                    commands
                        .spawn((
                            Transform {
                                translation: a.lerp(b, 0.5) + DVec3::Y * LINE_Y,
                                rotation: Quat::from_rotation_y(yaw),
                                ..Default::default()
                            },
                            MeshRenderer::new(
                                Shape::Cuboid {
                                    size: [0.018, 0.018, flat(a, b) as f32],
                                },
                                cord,
                            ),
                        ))
                        .id(),
                );
            }
            // The pieces on the line.
            while w.shown.len() > w.hung {
                if let Some(e) = w.shown.pop() {
                    despawn(commands, e);
                }
            }
            if let Some([a, b]) = w.yard.line {
                let d = b - a;
                let yaw = (d.z as f32).atan2(-d.x as f32);
                while w.shown.len() < w.hung {
                    let p = w.pieces[w.shown.len()];
                    let cloth = StandardMaterial::hex(p.colour).with_roughness(0.95);
                    w.shown.push(
                        commands
                            .spawn((
                                Transform {
                                    translation: p.at - DVec3::Y * (p.size[1] as f64 * 0.5 + 0.01),
                                    rotation: Quat::from_rotation_y(yaw),
                                    ..Default::default()
                                },
                                MeshRenderer::new(
                                    Shape::Cuboid {
                                        size: [p.size[0], p.size[1], 0.014],
                                    },
                                    cloth,
                                ),
                            ))
                            .id(),
                    );
                }
            }
            // The basket on the washer's hip while the washing is on the move.
            match (w.carrying(), w.basket) {
                (true, None) => {
                    let b = commands
                        .spawn((
                            Transform::from_translation(DVec3::new(0.3, 0.95, 0.1)),
                            MeshRenderer::new(
                                Shape::Cuboid {
                                    size: [0.5, 0.26, 0.36],
                                },
                                wicker,
                            ),
                            ChildOf(w.washer),
                        ))
                        .id();
                    // The linen heaped in it.
                    commands.spawn((
                        Transform::from_translation(DVec3::Y * 0.14),
                        MeshRenderer::new(
                            Shape::Cuboid {
                                size: [0.44, 0.06, 0.3],
                            },
                            StandardMaterial::hex(0xe8e2d0).with_roughness(0.95),
                        ),
                        ChildOf(b),
                    ));
                    w.basket = Some(b);
                }
                (false, Some(e)) => {
                    despawn(commands, e);
                    w.basket = None;
                }
                _ => {}
            }
        }
    }

    /// Those whose poses to put down.
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }
}

/// Sets the named poses on or off (only those that change).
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

/// Off with every wash-day pose.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(
        anim,
        &[("wash", false), ("basket", false), ("laundry", false)],
    );
}

/// At the washing: going to the site, washing, pegging out, taking in, home with it.
pub(crate) fn laundry_want(
    l: &Laundry,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let w = l.of(a.me)?;
    let (at, face, run) = w.goal()?;
    poses(
        anim,
        &[
            ("wash", w.washing()),
            ("basket", w.carrying()),
            ("laundry", w.carrying()),
        ],
    );
    Some(Want {
        activity: Activity::Laundry,
        at: Some(at),
        facing: Some(face.normalize_or_zero().as_vec3()),
        look: Some(at + face * 1.5 + DVec3::Y * 0.6),
        run,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folk(id: &str, n: u32, house: &str, homemaker: bool) -> Homefolk {
        Homefolk {
            who: Entity::from_raw_u32(n).unwrap(),
            pos: DVec3::ZERO,
            id: id.into(),
            house: house.into(),
            home: String::new(),
            homemaker,
            at_home: true,
        }
    }

    #[test]
    fn each_household_washes_once_on_wash_day_by_its_homemaker() {
        let town = vec![
            folk("npc.a", 1, "household.a", true),
            folk("npc.b", 2, "household.a", true),
            folk("npc.c", 3, "household.c", false),
        ];
        let mut l = Laundry::default();
        let wd = WASH_DAY as u64;
        assert!(
            l.due(&town, 7, wd + 1, 9.0, true).is_empty(),
            "not another day"
        );
        assert!(
            l.due(&town, 7, wd, 9.0, false).is_empty(),
            "not in the rain"
        );
        assert!(
            l.due(&town, 7, wd, 11.5, true).is_empty(),
            "not late in the day"
        );
        let due = l.due(&town, 7, wd, LAST_START_H - 0.01, true);
        assert_eq!(
            due.len(),
            1,
            "one washer for the household, none without one"
        );
        let yard = Yard {
            door: DVec3::ZERO,
            out: DVec3::Z,
            site: Site::Tub(DVec3::new(-1.5, 0.0, 1.7)),
            line: Some(Yard::line_on(DVec3::ZERO, DVec3::Z, DVec3::X)),
        };
        l.begin(&due[0].0, due[0].1, yard, 7);
        assert!(
            l.due(&town, 7, wd, LAST_START_H - 0.01, true).is_empty(),
            "once a wash day"
        );
        let w = &l.washes()[0];
        assert!((3..=5).contains(&w.pieces.len()));
        for p in &w.pieces {
            assert!((p.at.y - LINE_Y).abs() < 1e-9);
        }
    }
}
