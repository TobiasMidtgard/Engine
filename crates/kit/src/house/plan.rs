//! Where the parts of a house go.
//!
//! [`plan`] is pure: from a house's width, height and depth, its flags, its seed and what the
//! houses of its look have in common ([`Traits`]) it says which part stands where, how far it
//! is stretched, what cuts it off, how it is tinted and whether its windows ever light. Two
//! seeds are two houses of one family: other widths of bays, other windows, a gable to the
//! street or along it, a floor that stands out over the one below, a dormer, a chimney more.
//! What the parts look like is the look's affair ([`super::look`]).

use std::f32::consts::FRAC_PI_2;

use engine_core::math::{Mat3, Quat, Vec3, Vec4};

use crate::KitPiece;
use crate::build::{Rng, Solid};
use crate::mats::Mat;

mod swap;

pub use swap::{Bay, Fill, Spot, Swap};

/// The house's left wall (−x, as one looks at its front) stands against a neighbour.
pub const PARTY_LEFT: u32 = 1;
/// So does its right wall.
pub const PARTY_RIGHT: u32 = 2;
/// Shop fronts on the ground floor.
pub const SHOP: u32 = 4;
/// Balconies on the front.
pub const BALCONY: u32 = 8;
/// It stands on a corner: its right side (+x) is a front too.
pub const CORNER: u32 = 16;
/// The roof slopes to all four sides.
pub const HIPPED: u32 = 32;
/// A flat roof behind a parapet.
pub const FLAT: u32 = 64;

/// The width of a bay and the height of a storey the parts are made for, meters. Both stretch
/// to fit.
pub const BAY: f32 = 2.0;
pub const STOREY: f32 = 3.0;

/// A part a look's file can hold: its name there without the letter of its variant (`wall`
/// for `wall_a` and `wall_b`), and its size: across, up, and out from the wall.
pub struct Part {
    pub name: &'static str,
    pub size: [f32; 3],
    /// It stands about its own middle; the rest have a flat back at the wall's face.
    pub round: bool,
}

const fn part(name: &'static str, size: [f32; 3], round: bool) -> Part {
    Part { name, size, round }
}

/// Every part. A look without one of them stands without it, or takes another
/// ([`super::look::STAND_IN`]).
pub const PARTS: [Part; 25] = [
    part("wall", [2.0, 3.0, 0.15], false),
    part("window", [2.0, 3.0, 0.35], false),
    part("window_low", [2.0, 3.0, 0.35], false),
    part("window_attic", [2.0, 3.0, 0.35], false),
    part("door", [2.0, 3.0, 0.3], false),
    part("shop", [4.0, 3.0, 0.5], false),
    part("balcony", [2.0, 1.2, 1.0], false),
    part("post", [0.35, 3.0, 0.35], true),
    part("band", [2.0, 0.35, 0.3], false),
    part("foot", [2.0, 0.6, 0.15], false),
    part("bracket", [0.25, 0.7, 0.5], false),
    part("eaves", [2.0, 0.5, 0.6], false),
    // (A meter of rafters' ends: a house leans them to the slope of its roof.)
    part("rafters", [2.0, 0.2, 1.0], false),
    part("downpipe", [0.2, 3.0, 0.2], false),
    part("roof", [2.0, 2.0, 0.1], false),
    part("ridge", [2.0, 0.3, 0.4], true),
    part("verge", [2.0, 0.35, 0.2], false),
    part("dormer", [1.6, 2.0, 2.0], false),
    part("chimney", [0.9, 2.2, 0.9], true),
    part("awning", [2.0, 0.8, 1.2], false),
    part("sign", [0.9, 1.0, 1.0], false),
    part("lamp", [0.4, 0.8, 0.6], false),
    part("planter", [1.2, 0.5, 0.35], false),
    part("hoist", [0.4, 1.2, 1.6], false),
    // A square meter of plain covering for what one hardly sees: soffits, a floor's underside.
    part("boards", [1.0, 1.0, 0.0], false),
];

pub fn find(name: &str) -> Option<&'static Part> {
    PARTS.iter().find(|p| p.name == name)
}

/// What the houses of one look have in common.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Traits {
    /// How far each floor stands out over the one below at the front, meters, and how many
    /// houses in a hundred do that.
    pub jetty: f32,
    pub jettied: u32,
    /// How broad the posts between the bays are as a share of a corner post (0: none).
    pub joints: f32,
    /// The roof's steepness from and to, degrees; how many in a hundred are hipped, how many
    /// turn their gable to the street, and how many are flat behind a parapet.
    pub pitch: [f32; 2],
    pub hipped: u32,
    pub fronted: u32,
    pub flat: u32,
    /// How far the roof stands out over its walls, meters.
    pub overhang: f32,
    /// Bays in a hundred with a window: front, sides, back.
    pub windows: [u32; 3],
    /// How many of its look's kinds of wall (`wall_a` boards, `wall_c` plaster, ...) the ground
    /// floor may have, and the floors above it.
    pub skins: [u32; 2],
    /// The kinds of wall whose windows have flowers of their own, so none are set before them.
    pub flowered: &'static [u32],
    /// Slopes in a hundred with a dormer in a bay that has room for one.
    pub dormers: u32,
    /// How crooked they have grown (0: as built, 1: a leaning old quarter).
    pub crooked: f32,
    /// The tints a house's walls take, linear, on top of the part's own colour.
    pub tones: &'static [[f32; 3]],
    /// The same for what is painted another colour on some of them (the floors above).
    pub upper: &'static [[f32; 3]],
    /// How their roofs have aged, one of these to a house.
    pub roofs: &'static [Aged],
}

/// How a roof has aged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aged {
    /// What its covering's colour is multiplied by.
    pub tint: Vec3,
    /// How much of it is under moss, most along the eaves where it stays wet.
    pub moss: f32,
}

impl Default for Aged {
    fn default() -> Self {
        aged([1.0, 1.0, 1.0], 0.15)
    }
}

const fn aged(tint: [f32; 3], moss: f32) -> Aged {
    let tint = Vec3::new(tint[0], tint[1], tint[2]);
    Aged { tint, moss }
}

const PLAIN_ROOFS: [Aged; 3] = [
    aged([1.0, 1.0, 1.0], 0.15),
    aged([0.84, 0.82, 0.8], 0.3),
    aged([1.12, 1.06, 0.98], 0.05),
];

/// Mostly slates, from pale to nearly black, as the city's picture has them; among them a
/// roof of brown shingles, a mossy one, and one so old that nobody can say.
const OAK_ROOFS: [Aged; 8] = [
    aged([1.0, 1.0, 1.0], 0.2),
    aged([0.42, 0.43, 0.47], 0.2),
    aged([0.72, 0.76, 0.84], 0.35),
    aged([1.35, 1.34, 1.3], 0.05),
    aged([0.55, 0.54, 0.55], 0.4),
    aged([1.3, 0.92, 0.6], 0.15),
    aged([0.68, 0.7, 0.58], 0.8),
    aged([0.85, 0.67, 0.52], 0.5),
];

impl Default for Traits {
    fn default() -> Self {
        Self {
            jetty: 0.0,
            jettied: 0,
            joints: 0.0,
            pitch: [28.0, 34.0],
            hipped: 20,
            fronted: 20,
            flat: 0,
            overhang: 0.45,
            windows: [80, 45, 55],
            skins: [8, 8],
            flowered: &[],
            dormers: 0,
            crooked: 0.15,
            tones: &[[1.0, 1.0, 1.0], [0.88, 0.87, 0.86], [1.06, 1.0, 0.92]],
            upper: &[],
            roofs: &PLAIN_ROOFS,
        }
    }
}

/// The traits of the looks there are; any other name is a plain stone town's.
pub fn traits(look: &str) -> Traits {
    match look {
        // Vantress: tarred and weathered oak, floors that stand out over the lane, steep
        // slates, nothing plumb.
        "oak" => Traits {
            jetty: 0.32,
            jettied: 70,
            joints: 0.62,
            pitch: [44.0, 57.0],
            hipped: 14,
            fronted: 62,
            overhang: 0.5,
            windows: [78, 38, 46],
            skins: [2, 3],
            dormers: 42,
            crooked: 1.0,
            tones: &[
                [1.0, 1.0, 1.0],
                [0.74, 0.7, 0.67],
                [0.9, 0.78, 0.68],
                [0.62, 0.62, 0.64],
                [1.12, 1.06, 0.98],
                [0.72, 0.78, 0.72],
            ],
            upper: &[[0.95, 0.62, 0.5], [0.62, 0.74, 0.66], [1.25, 1.15, 0.98]],
            roofs: &OAK_ROOFS,
            ..Traits::default()
        },
        // Orath: pale stone on a dry hill, small windows, low tiled roofs and as many flat ones
        // to sit on in the evening.
        "orath" => Traits {
            pitch: [16.0, 24.0],
            hipped: 26,
            fronted: 26,
            flat: 38,
            overhang: 0.3,
            windows: [62, 30, 38],
            skins: [2, 2],
            flowered: &[0],
            crooked: 0.25,
            tones: &[
                [1.0, 1.0, 1.0],
                [0.86, 0.83, 0.8],
                [1.08, 1.0, 0.9],
                [1.05, 0.93, 0.8],
                [0.94, 0.95, 0.97],
            ],
            ..Traits::default()
        },
        // The arena city: white marble below and white plaster above, red tiles, all of it plumb.
        "arena" => Traits {
            pitch: [20.0, 28.0],
            hipped: 35,
            fronted: 10,
            flat: 15,
            overhang: 0.35,
            windows: [80, 30, 40],
            skins: [2, 2],
            flowered: &[1],
            crooked: 0.0,
            tones: &[
                [1.0, 1.0, 1.0],
                [0.95, 0.94, 0.92],
                [1.04, 1.0, 0.95],
                [0.93, 0.95, 0.97],
            ],
            ..Traits::default()
        },
        _ => Traits::default(),
    }
}

/// One part of a house, in its place.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub part: &'static str,
    /// Which of its variants: any number, a look has as many as it has.
    pub variant: u32,
    /// Which kind of wall it is a piece of, for what has a wall in it: a floor is all of one.
    pub skin: u32,
    /// Its own right, up and out, stretched, in the house's frame.
    pub axes: Mat3,
    pub at: Vec3,
    /// Planes that cut it off: what has `dot(xyz, p) > w` is not there.
    pub cuts: Vec<Vec4>,
    pub tint: Vec3,
    /// Which of the house's lamps lights its windows: 0 none, 1 the early one, 2 the late one.
    pub lamp: u8,
    /// The bay of a wall it fills or hangs in.
    pub of: Option<Spot>,
}

/// A house laid out.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub parts: Vec<Placed>,
    /// The bays of its walls, those against a neighbour left out.
    pub bays: Vec<Bay>,
    pub solids: Vec<Solid>,
    /// The mouths of its chimneys.
    pub flues: Vec<Vec3>,
    /// The shape of its roof; `None` for a flat one.
    pub roof: Option<Roof>,
    /// How far it leans at the height of its eaves (x, z), and how far its ridge sags, meters.
    pub lean: [f32; 2],
    pub sag: f32,
    /// The height of its eaves and its ridge, and half its width and depth.
    pub eaves: f32,
    pub ridge: f32,
    pub half: [f32; 2],
    pub aged: Aged,
}

impl Plan {
    /// How high its roof is over (`x`, `z`), chimneys and dormers left out; `None` beside it.
    pub fn roof_at(&self, x: f32, z: f32) -> Option<f32> {
        let Some(r) = self.roof else {
            let inside = x.abs() <= self.half[0] && z.abs() <= self.half[1];
            return inside.then_some(self.eaves);
        };
        let (across, along) = if r.a == 0 { (z, x) } else { (x, z) };
        if across.abs() > r.half + r.over || along.abs() > r.run + r.past {
            return None;
        }
        let mut off = across.abs();
        if r.hipped {
            off = off.max(along.abs() - (r.run - r.half));
        }
        Some(self.eaves + (r.half - off) * r.pitch.tan() + LIFT / r.pitch.cos())
    }
}

/// One side of a floor: out of the house, to the right as one looks at it, how long it is and
/// its middle at the height 0.
#[derive(Clone, Copy)]
struct Side {
    out: Vec3,
    right: Vec3,
    len: f32,
    mid: Vec3,
}

fn spot(side: usize, floor: usize, bay: usize) -> Spot {
    Spot {
        side: side as u8,
        floor: floor as u8,
        bay: bay as u8,
    }
}

/// Lays a house out.
pub fn plan(p: &KitPiece, t: &Traits) -> Plan {
    let size = p.size();
    let floors = (size.y / STOREY).round().max(1.0) as usize;
    let rng = Rng::new(p.seed.wrapping_mul(2_654_435_761) ^ 0x40_a5e1);
    let chance = |n: u32| rng.next() % 100 < n;
    let party = [p.flags & PARTY_LEFT != 0, p.flags & PARTY_RIGHT != 0];
    let jetty = if floors > 1 && chance(t.jettied) {
        (t.jetty * rng.range(0.7, 1.2)).min(size.z * 0.06)
    } else {
        0.0
    };
    let tone = Vec3::from(t.tones[rng.pick(t.tones.len())]) * rng.range(0.92, 1.08);
    let upper = if t.upper.is_empty() || !chance(26) {
        tone
    } else {
        Vec3::from(t.upper[rng.pick(t.upper.len())]) * rng.range(0.92, 1.05)
    };
    // A floor has one kind of wall, and more often than not the one above has the same.
    let mut skin = rng.pick(t.skins[0].max(1) as usize) as u32;
    let mut skins = vec![skin];
    for _ in 0..floors {
        if chance(38) {
            skin = rng.pick(t.skins[1].max(1) as usize) as u32;
        }
        skins.push(skin);
    }
    let mut lay = Lay {
        t,
        skin: skins[0],
        skins,
        rng,
        out: Plan::default(),
        size,
        floors,
        storey: size.y / floors as f32,
        jetty,
        party,
        flags: p.flags,
        tone,
        upper,
        joined: Vec::new(),
        joined_front: Vec::new(),
        entries: Vec::new(),
        spot: None,
    };
    lay.walls();
    lay.roof();
    let crooked = t.crooked * if party[0] && party[1] { 0.35 } else { 1.0 };
    let r = &lay.rng;
    lay.out.lean = [
        r.s() * 0.02 * size.y * crooked,
        r.s() * 0.012 * size.y * crooked,
    ];
    lay.out.sag = r.f() * 0.22 * crooked;
    lay.out.eaves = size.y;
    lay.out.half = [size.x * 0.5, size.z * 0.5];
    // (Its own dice, so that nothing else about the house changes with it.)
    let dice = Rng::new(p.seed.wrapping_mul(40_503) ^ 0x0a6e_d001);
    lay.out.aged = t.roofs[dice.pick(t.roofs.len())];
    lay.out.aged.tint *= dice.range(0.9, 1.08);
    for swap in &p.swaps {
        lay.swap(swap);
    }
    lay.out
}

struct Lay<'a> {
    t: &'a Traits,
    rng: Rng,
    /// The kind of wall of every floor and of the gables, and the one being built.
    skins: Vec<u32>,
    skin: u32,
    out: Plan,
    size: Vec3,
    floors: usize,
    storey: f32,
    jetty: f32,
    party: [bool; 2],
    flags: u32,
    tone: Vec3,
    upper: Vec3,
    /// The joints between two bays that a shop's front goes over, on the wall being built and
    /// on the front (as `Bays` counts).
    joined: Vec<f32>,
    joined_front: Vec<f32>,
    /// The middles of the bays of the wall being built that one walks in at, meters.
    entries: Vec<f32>,
    /// The bay that is being filled.
    spot: Option<Spot>,
}

/// The bays of a wall: the middle of each and its width.
type Bays = Vec<(f32, f32)>;

impl Lay<'_> {
    fn chance(&self, n: u32) -> bool {
        self.rng.next() % 100 < n
    }

    fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    /// The side `k` (front, right, back, left) of floor `f`.
    fn side(&self, k: usize, f: usize) -> Side {
        let (w, d) = (self.size.x, self.size.z);
        let back = self.jetty * (self.floors - 1 - f.min(self.floors - 1)) as f32;
        let deep = d - back;
        match k {
            0 => Side {
                out: Vec3::Z,
                right: Vec3::X,
                len: w,
                mid: Vec3::Z * (d * 0.5 - back),
            },
            1 => Side {
                out: Vec3::X,
                right: Vec3::NEG_Z,
                len: deep,
                mid: Vec3::new(w * 0.5, 0.0, -back * 0.5),
            },
            2 => Side {
                out: Vec3::NEG_Z,
                right: Vec3::NEG_X,
                len: w,
                mid: Vec3::Z * (-d * 0.5),
            },
            _ => Side {
                out: Vec3::NEG_X,
                right: Vec3::Z,
                len: deep,
                mid: Vec3::new(-w * 0.5, 0.0, -back * 0.5),
            },
        }
    }

    /// Whether side `k` stands against a neighbour.
    fn shared(&self, k: usize) -> bool {
        (k == 3 && self.party[0]) || (k == 1 && self.party[1])
    }

    /// Whether side `k` looks at a street.
    fn street(&self, k: usize) -> bool {
        k == 0 || (k == 1 && self.has(CORNER))
    }

    /// Puts `part` against a side: its middle `x` along it, `y` up, `w` across and `h` high,
    /// `off` meters out from the wall's face.
    fn on(&mut self, s: &Side, part: &'static str, at: [f32; 3], w: f32, h: f32) -> &mut Placed {
        let own = find(part).map_or([1.0; 3], |p| p.size);
        let [x, y, off] = at;
        let axes = Mat3::from_cols(s.right * (w / own[0]), Vec3::Y * (h / own[1]), s.out);
        let place = s.mid + s.right * x + Vec3::Y * y + s.out * off;
        self.put(part, axes, place)
    }

    fn put(&mut self, part: &'static str, axes: Mat3, at: Vec3) -> &mut Placed {
        let shade = self.rng.range(0.9, 1.08);
        let variant = self.rng.next() >> 4;
        self.out.parts.push(Placed {
            part,
            variant,
            skin: self.skin,
            axes,
            at,
            cuts: Vec::new(),
            tint: self.tone * shade,
            lamp: 0,
            of: self.spot,
        });
        let last = self.out.parts.len() - 1;
        &mut self.out.parts[last]
    }

    /// Turns the last part put down left to right, as often as not.
    fn maybe_mirrored(&mut self) {
        if self.chance(50)
            && let Some(p) = self.out.parts.last_mut()
        {
            p.axes.x_axis = -p.axes.x_axis;
        }
    }

    /// Lays the last part put down, a piece of bare wall, so that it is neither like the ones
    /// beside it nor their mirror image, which would show that it is one piece over and over:
    /// `k` counts along the wall and up it, every other piece stands on its head, and any may
    /// be turned left to right.
    fn unlike(&mut self, k: usize) {
        let mirrored = self.chance(50);
        let Some(p) = self.out.parts.last_mut() else {
            return;
        };
        if mirrored {
            p.axes.x_axis = -p.axes.x_axis;
        }
        if k % 2 == 1 {
            let high = find(p.part).map_or(1.0, |part| part.size[1]);
            p.at += p.axes.y_axis * high;
            p.axes.y_axis = -p.axes.y_axis;
        }
    }

    /// Splits a wall into bays, no two quite as wide as each other.
    fn bays(&self, len: f32) -> Bays {
        let n = (len / BAY).round().max(1.0) as usize;
        let shares: Vec<f32> = (0..n).map(|_| 1.0 + self.rng.s() * 0.09).collect();
        let all: f32 = shares.iter().sum();
        let mut from = -0.5;
        shares
            .iter()
            .map(|s| {
                let w = s / all;
                from += w;
                (from - w * 0.5, w)
            })
            .collect()
    }

    /// The parts put down from here on belong to bay `b` of the wall being built.
    fn in_bay(&mut self, b: usize) {
        if let Some(spot) = &mut self.spot {
            spot.bay = b as u8;
        }
    }

    /// Which lamp a window has: most rooms are lit in the evening, some late, some never.
    fn lamp(&self) -> u8 {
        match self.rng.next() % 100 {
            0..36 => 1,
            36..56 => 2,
            _ => 0,
        }
    }

    // ------------------------------------------------------------------------ the walls

    fn walls(&mut self) {
        let bays: Vec<Bays> = (0..4)
            .map(|k| self.bays(self.side(k, self.floors - 1).len))
            .collect();
        for (k, bays) in bays.iter().enumerate() {
            let n = bays.len();
            let share = self.t.windows[[0, 1, 2, 1][k]];
            let share = if self.street(k) {
                self.t.windows[0]
            } else {
                share
            };
            // The windows of a front stand over each other, mostly.
            let mut open: Vec<bool> = (0..n).map(|_| self.chance(share)).collect();
            if self.street(k) && !open.iter().any(|o| *o) {
                open[n / 2] = true;
            }
            let door = if n > 2 && self.chance(55) {
                [0, n - 1][self.rng.pick(2)]
            } else {
                self.rng.pick(n)
            };
            let balcony = (self.has(BALCONY) && self.street(k)).then(|| self.rng.pick(n));
            for f in 0..self.floors {
                self.skin = self.skins[f];
                if self.shared(k) {
                    // (Its neighbour hides most of it, but may be lower, or less deep.)
                    self.plain(k, f, bays);
                    continue;
                }
                let s = self.side(k, f);
                self.joined.clear();
                self.entries.clear();
                for (b, (x, w)) in bays.iter().enumerate() {
                    self.out.bays.push(Bay {
                        spot: spot(k, f, b),
                        low: s.mid
                            + s.right * ((x - w * 0.5) * s.len)
                            + Vec3::Y * (f as f32 * self.storey),
                        across: s.right * (w * s.len),
                        high: self.storey,
                        out: s.out,
                        kind: self.skin,
                    });
                }
                self.spot = Some(spot(k, f, 0));
                if f == 0 && self.street(k) {
                    self.ground(&s, bays, &open, if k == 0 { Some(door) } else { None });
                } else {
                    self.floor(&s, f, bays, &open, balcony.filter(|_| f == 1));
                }
                self.trim(k, f, bays);
                self.spot = None;
                if (k, f) == (0, 0) {
                    self.joined_front = self.joined.clone();
                }
            }
        }
        self.corners();
        for f in 0..self.floors {
            let (front, back) = (self.side(0, f), self.side(2, f));
            let deep = (front.mid.z - back.mid.z) * 0.5;
            let half = Vec3::new(self.size.x * 0.5, self.storey * 0.5, deep);
            let y = (f as f32 + 0.5) * self.storey;
            self.solid(
                half,
                Vec3::new(0.0, y, back.mid.z + deep),
                Quat::IDENTITY,
                Mat::Planks,
            );
        }
    }

    fn solid(&mut self, half: Vec3, center: Vec3, rot: Quat, mat: Mat) {
        self.out.solids.push(Solid {
            center,
            rot,
            half,
            mat,
        });
    }

    /// The colour of floor `f`.
    fn dress(&mut self, f: usize) {
        if f > 0
            && let Some(p) = self.out.parts.last_mut()
        {
            let shade = p.tint / self.tone.max(Vec3::splat(1e-3));
            p.tint = self.upper * shade;
        }
    }

    fn plain(&mut self, k: usize, f: usize, bays: &Bays) {
        let s = self.side(k, f);
        for (b, &(x, w)) in bays.iter().enumerate() {
            let y = f as f32 * self.storey;
            self.on(&s, "wall", [x * s.len, y, 0.0], w * s.len, self.storey);
            self.unlike(b + f);
            self.dress(f);
        }
    }

    /// The ground floor of a front: the door, shop fronts, windows low enough to look in at.
    fn ground(&mut self, s: &Side, bays: &Bays, open: &[bool], door: Option<usize>) {
        let n = bays.len();
        let mut b = 0;
        while b < n {
            self.in_bay(b);
            let (x, w) = (bays[b].0 * s.len, bays[b].1 * s.len);
            let two = b + 1 < n && door != Some(b) && door != Some(b + 1);
            if self.has(SHOP) && two {
                self.joined.push(bays[b].0 + bays[b].1 * 0.5);
                let (x1, w1) = (bays[b + 1].0 * s.len, bays[b + 1].1 * s.len);
                self.entries.extend([x, x1]);
                let mid = (x - w * 0.5 + x1 + w1 * 0.5) * 0.5;
                self.on(s, "shop", [mid, 0.0, 0.0], w + w1, self.storey)
                    .lamp = 1;
                if self.jetty < 0.05 && self.chance(70) {
                    for (x, w) in [(x, w), (x1, w1)] {
                        let y = self.storey * 0.76;
                        self.on(s, "awning", [x, y, 0.12], w, 0.8);
                    }
                }
                if self.chance(65) {
                    let edge = if self.chance(50) {
                        x - w * 0.5
                    } else {
                        x1 + w1 * 0.5
                    };
                    self.on(s, "sign", [edge, self.storey * 0.7, 0.1], 0.9, 1.0);
                }
                b += 2;
                continue;
            }
            if door == Some(b) {
                self.entries.push(x);
                let lamp = self.lamp();
                self.on(s, "door", [x, 0.0, 0.0], w, self.storey).lamp = lamp;
                self.maybe_mirrored();
                if self.chance(60) {
                    let beside = if x > 0.0 { -1.0 } else { 1.0 };
                    let at = [x + beside * w * 0.5, 2.05, 0.1];
                    self.on(s, "lamp", at, 0.4, 0.8).lamp = 1;
                }
            } else if open[b] {
                let lamp = self.lamp();
                self.on(s, "window_low", [x, 0.0, 0.0], w, self.storey).lamp = lamp;
                self.maybe_mirrored();
            } else {
                self.on(s, "wall", [x, 0.0, 0.0], w, self.storey);
                self.unlike(b);
            }
            b += 1;
        }
    }

    /// A floor of windows and plain wall.
    fn floor(&mut self, s: &Side, f: usize, bays: &Bays, open: &[bool], balcony: Option<usize>) {
        let y = f as f32 * self.storey;
        for (b, &(x, w)) in bays.iter().enumerate() {
            self.in_bay(b);
            let (x, w) = (x * s.len, w * s.len);
            // One in eight breaks the row.
            let window = open[b] != self.chance(12) || balcony == Some(b);
            if !window {
                self.on(s, "wall", [x, y, 0.0], w, self.storey);
                self.unlike(b + f);
                self.dress(f);
                continue;
            }
            let lamp = self.lamp();
            self.on(s, "window", [x, y, 0.0], w, self.storey).lamp = lamp;
            self.maybe_mirrored();
            self.dress(f);
            if balcony == Some(b) {
                self.on(s, "balcony", [x, y + 0.1, 0.05], w * 1.05, 1.2);
            } else if s.out == Vec3::Z && self.chance(24) && !self.t.flowered.contains(&self.skin) {
                self.on(s, "planter", [x, y + 0.62, 0.12], 1.2, 0.5);
            }
        }
    }

    /// What covers the joints of floor `f`: posts between the bays, the beam under it or the
    /// foot of the house, brackets and boards under a floor that stands out.
    fn trim(&mut self, k: usize, f: usize, bays: &Bays) {
        let s = self.side(k, f);
        let y = f as f32 * self.storey;
        for (b, &(x, w)) in bays.iter().enumerate() {
            self.in_bay(b);
            let (x, w) = (x * s.len, w * s.len);
            if f == 0 && self.entries.iter().any(|e| (e - x).abs() < 0.05) {
                // A stone step before a door or a shop, where the house's foot would bar it.
                let step = self.on(&s, "foot", [x, -0.02, 0.0], w * 0.96, 0.17);
                step.axes.z_axis *= 3.6;
            } else if f == 0 {
                self.on(&s, "foot", [x, 0.0, 0.0], w, 0.6);
            } else {
                self.on(&s, "band", [x, y - 0.2, 0.0], w, 0.35);
            }
            self.maybe_mirrored();
        }
        self.spot = None;
        if self.t.joints > 0.0 {
            for (x, w) in bays.iter().skip(1) {
                if self.over_a_shop(x - w * 0.5, false) {
                    continue;
                }
                let x = (x - w * 0.5) * s.len;
                self.post(
                    s.mid + s.right * x + Vec3::Y * y - s.out * 0.06,
                    self.t.joints,
                );
            }
        }
        if k == 0 && f > 0 && self.jetty > 0.05 {
            let below = self.side(0, f - 1);
            let n = (s.len / 2.0).round().max(1.0);
            for i in 0..n as usize {
                let x = ((i as f32 + 0.5) / n - 0.5) * s.len;
                let at = Vec3::new(x, y - 0.12, below.mid.z);
                self.boards(at, Vec3::X, Vec3::Z, s.len / n, self.jetty + 0.04);
            }
            for b in 0..=bays.len() {
                let edge = if b < bays.len() {
                    bays[b].0 - bays[b].1 * 0.5
                } else {
                    0.5
                };
                if f == 1 && self.over_a_shop(edge, true) {
                    continue;
                }
                let x = edge * (s.len - 0.3);
                let out = (self.jetty / 0.5).clamp(0.4, 1.1);
                let part = self.on(&below, "bracket", [x, y - 0.86, 0.0], 0.25, 0.7);
                part.axes.z_axis *= out;
            }
        }
    }

    /// Whether the joint `edge` lies in the middle of a shop's front, on the wall being built
    /// or on the ground floor of the house's front.
    fn over_a_shop(&self, edge: f32, front: bool) -> bool {
        let joined = if front {
            &self.joined_front
        } else {
            &self.joined
        };
        joined.iter().any(|j| (j - edge).abs() < 1e-3)
    }

    /// A post with its foot at `at`, as broad as a share of a corner's.
    fn post(&mut self, at: Vec3, share: f32) {
        let turn = Mat3::from_rotation_y(self.rng.pick(4) as f32 * FRAC_PI_2);
        let axes = turn * Mat3::from_diagonal(Vec3::new(share, self.storey / STOREY, share));
        self.put("post", axes, at);
    }

    fn corners(&mut self) {
        for f in 0..self.floors {
            for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                if self.shared(a) && self.shared(b) {
                    continue;
                }
                let (s, o) = (self.side(a, f), self.side(b, f));
                let at = s.mid + s.right * (s.len * 0.5) - (s.out + o.out) * 0.1;
                self.post(at.with_y(f as f32 * self.storey), 1.0);
            }
        }
    }

    /// A plain sheet `w` along `right` and `d` along `up`, from the middle of its lower edge.
    fn boards(&mut self, at: Vec3, right: Vec3, up: Vec3, w: f32, d: f32) {
        let axes = Mat3::from_cols(right * w, up * d, right.cross(up));
        self.put("boards", axes, at).tint *= 0.55;
    }

    // ------------------------------------------------------------------------- the roof

    fn roof(&mut self) {
        let flat = self.t.flat > 0 && self.chance(self.t.flat);
        if (flat && !self.has(HIPPED)) || self.has(FLAT) {
            self.flat();
            return;
        }
        let (w, d) = (self.size.x, self.size.z);
        let party = self.party[0] || self.party[1];
        // A gable to the street where the house is narrow, along it in a row of broad ones.
        let mut fronted = self.chance(self.t.fronted);
        if w > d * 1.25 {
            fronted = false;
        } else if d > w * 1.6 && !(self.party[0] && self.party[1] && w > 9.0) {
            fronted = true;
        }
        let hipped = !party && (self.has(HIPPED) || self.chance(self.t.hipped));
        let pitch = self
            .rng
            .range(self.t.pitch[0], self.t.pitch[1])
            .to_radians();
        // The two slopes face the sides `a` and `a + 2`.
        let a = usize::from(fronted);
        let half = if fronted { w } else { d } * 0.5;
        let run = if fronted { d } else { w } * 0.5;
        let r = Roof {
            a,
            half,
            run,
            pitch,
            hipped: hipped && run >= half,
            over: self.over(a).max(self.over(a + 2)),
            past: self.past(a + 1).max(self.past((a + 3) % 4)),
        };
        self.out.roof = Some(r);
        self.out.ridge = self.size.y + half * pitch.tan();
        for k in [a, a + 2] {
            self.slope(k, &r);
        }
        for k in [a + 1, (a + 3) % 4] {
            if r.hipped {
                self.slope(k, &r);
            } else {
                self.gable(k, &r);
            }
        }
        self.crown(a, &r);
        self.chimneys(a, &r);
    }

    /// How far the roof stands out past the wall `k`, at its gable.
    fn past(&self, k: usize) -> f32 {
        if self.shared(k) { 0.0 } else { 0.32 }
    }

    /// How far the roof stands out past the wall `k` over its eaves.
    fn over(&self, k: usize) -> f32 {
        if self.shared(k) { 0.0 } else { self.t.overhang }
    }

    /// One slope of the roof, over side `k`: rows of covering from the eaves to the ridge, the
    /// gutter along its foot, dormers.
    fn slope(&mut self, k: usize, r: &Roof) {
        let s = self.side(k, self.floors - 1);
        let (sin, cos) = r.pitch.sin_cos();
        // (A hip's end is as long as the house is deep, and as steep as the rest.)
        let run = if k % 2 == r.a % 2 { r.run } else { r.half };
        let (l, t) = ((k + 3) % 4, (k + 1) % 4);
        let over = self.over(k);
        let (left, right) = if r.hipped {
            (run + over, run + over)
        } else {
            (run + self.past(l), run + self.past(t))
        };
        let up = Vec3::Y * sin - s.out * cos;
        let normal = Vec3::Y * cos + s.out * sin;
        let drop = over * r.pitch.tan();
        let foot = s.mid + s.out * over + Vec3::Y * (self.size.y - drop + LIFT / cos);
        let long = (r.half + over) / cos;
        let rows = (long / 2.0).round().max(1.0);
        let cols = ((left + right) / 2.0).round().max(1.0);
        let (w, h) = ((left + right) / cols, long / rows);
        // Where it meets the next slope it is as far from its own eaves as from that one's.
        let mut cuts = Vec::new();
        if r.hipped {
            for (e, reach) in [(-1.0f32, left), (1.0, right)] {
                let side = s.right * e;
                let n = side - s.out;
                cuts.push(n.extend(n.dot(foot + side * reach) + 0.02));
            }
        }
        for i in 0..cols as usize {
            for j in 0..rows as usize {
                let x = -left + w * (i as f32 + 0.5);
                let y = h * j as f32;
                let axes = Mat3::from_cols(s.right * (w / 2.0), up * (h / 2.0), normal);
                let shade = self.rng.range(0.86, 1.1);
                let p = self.put("roof", axes, foot + s.right * x + up * y);
                p.tint = Vec3::splat(shade);
                p.cuts.clone_from(&cuts);
                self.maybe_mirrored();
            }
        }
        // It can be run on: a slab as thick as its rafters.
        let mid = foot + up * long * 0.5 + s.right * (right - left) * 0.5 - normal * 0.1;
        let rot = Quat::from_mat3(&Mat3::from_cols(s.right, up, normal));
        let wide = (left + right) * 0.5 - if r.hipped { r.half * 0.5 } else { 0.0 };
        let half = Vec3::new(wide, long * 0.5, 0.12);
        self.solid(half, mid, rot, Mat::Shingle);
        if self.shared(k) {
            return;
        }
        // Under the eaves, and the gutter along them.
        let n = run.round().max(1.0);
        for i in 0..n as usize {
            let w = run * 2.0 / n;
            let x = -run + w * (i as f32 + 0.5);
            let p = self.on(&s, "eaves", [x, self.size.y - drop - 0.32, 0.0], w, 0.5);
            p.axes.z_axis *= (over + 0.12) / 0.6;
            let p = self.on(&s, "rafters", [x, self.size.y - 0.18, 0.0], w, 0.2);
            p.axes.z_axis = s.out * over - Vec3::Y * drop;
            let at = s.mid + s.right * x + Vec3::Y * (self.size.y + 0.02);
            let down = s.out * cos - Vec3::Y * sin;
            self.boards(at, s.right, down, w, over / cos);
        }
        self.downpipes(k, drop);
        // Rooms under the roof look out where there is one deep enough.
        if r.half * r.pitch.tan() > 2.6 && self.street(k) {
            let room = run * 2.0 - if r.hipped { r.half } else { 0.0 };
            let n = (room / 3.4).floor().max(1.0);
            for i in 0..n as usize {
                if !self.chance(self.t.dormers) {
                    continue;
                }
                let x = ((i as f32 + 0.5) / n - 0.5) * room;
                let inset = 0.35;
                let y = self.size.y + inset * r.pitch.tan() + 0.05;
                let lamp = self.lamp();
                let p = self.on(&s, "dormer", [x, y, -inset], 1.6, 2.0);
                p.lamp = lamp;
                // As deep as it takes to come out of the slope.
                p.axes.z_axis *= (2.1 / r.pitch.tan() / 2.0).clamp(0.75, 1.7);
            }
        }
    }

    /// A pipe down the end of a wall, sometimes down both.
    fn downpipes(&mut self, k: usize, drop: f32) {
        for e in [-1.0f32, 1.0] {
            let next = if e < 0.0 { (k + 3) % 4 } else { (k + 1) % 4 };
            if self.shared(next) && self.chance(50) {
                continue;
            }
            for f in 0..self.floors {
                let s = self.side(k, f);
                let top = if f + 1 == self.floors {
                    drop + 0.3
                } else {
                    0.0
                };
                let at = [e * (s.len * 0.5 - 0.34), f as f32 * self.storey, 0.06];
                self.on(&s, "downpipe", at, 0.2, self.storey - top);
            }
            if self.chance(60) {
                break;
            }
        }
    }

    /// The wall under a gable: rows of wall cut off by the slopes, a window where one fits,
    /// boards along the edges of the roof.
    fn gable(&mut self, k: usize, r: &Roof) {
        let s = self.side(k, self.floors - 1);
        let (sin, cos) = r.pitch.sin_cos();
        let bays = self.bays(s.len);
        let rise = r.half * r.pitch.tan();
        let cuts: Vec<Vec4> = [-1.0f32, 1.0]
            .into_iter()
            .map(|e| {
                let n = s.right * e * sin + Vec3::Y * cos;
                let top = s.mid + s.right * e * r.half + Vec3::Y * (self.size.y + 0.03);
                n.extend(n.dot(top))
            })
            .collect();
        let rows = (rise / self.storey).ceil().max(1.0) as usize;
        self.skin = self.skins[self.floors];
        for row in 0..rows {
            let y = self.size.y + row as f32 * self.storey;
            for &(x, w) in &bays {
                let (x, w) = (x * s.len, w * s.len);
                let inner = (x.abs() - w * 0.5).max(0.0);
                let under = |x: f32| (r.half - x) * r.pitch.tan() - row as f32 * self.storey;
                if under(inner) < 0.05 {
                    continue;
                }
                // (A window up here is two meters and a half to its lintel.)
                let fits = under(x.abs() + w * 0.32) > 2.5 && !self.shared(k);
                let lamp = self.lamp();
                let part = if fits && self.chance(80) {
                    "window_attic"
                } else {
                    "wall"
                };
                let p = self.on(&s, part, [x, y, 0.0], w, self.storey);
                p.lamp = if part == "wall" { 0 } else { lamp };
                p.cuts.clone_from(&cuts);
                self.dress(self.floors);
            }
            if row == 0 && !self.shared(k) {
                for &(x, w) in &bays {
                    let p = self.on(&s, "band", [x * s.len, y - 0.2, 0.0], w * s.len, 0.35);
                    p.cuts.clone_from(&cuts);
                }
            }
        }
        if self.shared(k) {
            return;
        }
        // The boards along the roof's two edges, and what is under its overhang.
        let past = self.past(k);
        for e in [-1.0f32, 1.0] {
            let over = self.over(if e < 0.0 { (k + 3) % 4 } else { (k + 1) % 4 });
            let long = (r.half + over) / cos;
            let n = (long / 2.0).round().max(1.0);
            let normal = s.right * e * sin + Vec3::Y * cos;
            let along = normal.cross(s.out);
            let foot = s.mid
                + s.right * e * (r.half + over)
                + Vec3::Y * (self.size.y - over * r.pitch.tan());
            let up = -s.right * e * cos + Vec3::Y * sin;
            for i in 0..n as usize {
                let w = long / n;
                let at = foot + up * w * (i as f32 + 0.5) + s.out * past;
                let axes = Mat3::from_cols(along * (w / 2.0), normal, s.out * 0.5);
                self.put("verge", axes, at - normal * 0.12);
                let right = along;
                let under = Mat3::from_cols(right * w, s.out * past, right.cross(s.out));
                self.put("boards", under, at - s.out * past + normal * 0.02)
                    .tint *= 0.5;
            }
        }
        if s.out == Vec3::Z && rise > 3.0 && self.chance(30) {
            let y = self.size.y + rise - 1.9;
            self.on(&s, "hoist", [0.0, y, 0.0], 0.4, 1.2);
        }
    }

    /// The caps along the ridge and down the hips.
    fn crown(&mut self, a: usize, r: &Roof) {
        let s = self.side(a, self.floors - 1);
        let mid = Vec3::Y * (self.out.ridge + LIFT / r.pitch.cos());
        let along = s.right;
        let (from, to) = if r.hipped {
            let end = r.run - r.half.min(r.run);
            (-end, end)
        } else {
            (
                -r.run - self.past((a + 3) % 4),
                r.run + self.past((a + 1) % 4),
            )
        };
        self.caps(mid + along * from, mid + along * to);
        if !r.hipped {
            return;
        }
        let rise = r.half.min(r.run);
        for (u, v) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let top = mid + along * (r.run - rise) * u;
            let over = self.t.overhang;
            let foot = along * (r.run + over) * u
                + s.out * (r.half + over) * v
                + Vec3::Y * (self.size.y - over * r.pitch.tan() + LIFT / r.pitch.cos());
            self.caps(foot, top);
        }
    }

    /// Ridge tiles from `a` to `b`.
    fn caps(&mut self, a: Vec3, b: Vec3) {
        let long = a.distance(b);
        if long < 0.3 {
            return;
        }
        let x = (b - a) / long;
        let y = (Vec3::Y - x * x.y).normalize_or(Vec3::Y);
        let n = (long / 2.0).round().max(1.0);
        for i in 0..n as usize {
            let at = a + x * long * (i as f32 + 0.5) / n;
            let axes = Mat3::from_cols(x * (long / n / 2.0), y, x.cross(y));
            let shade = self.rng.range(0.85, 1.05);
            self.put("ridge", axes, at - y * 0.14).tint = Vec3::splat(shade);
        }
    }

    fn chimneys(&mut self, a: usize, r: &Roof) {
        let s = self.side(a, self.floors - 1);
        let n = 1 + usize::from(r.run > 4.5 && self.chance(55));
        for i in 0..n {
            let side = if i == 0 { 1.0 } else { -1.0 };
            let end = if r.hipped {
                (r.run - r.half).max(0.0) * 0.8
            } else {
                r.run * self.rng.range(0.35, 0.78)
            };
            let off = self.rng.range(0.5, 0.9) * if self.chance(50) { 1.0 } else { -1.0 };
            let at = s.right * end * side + s.out * off;
            let low = self.out.ridge - (off.abs() + 0.55) * r.pitch.tan();
            // As high as the fire next door asks for.
            let high = (self.out.ridge + self.rng.range(0.6, 1.15) - low).max(1.2);
            let turn = Mat3::from_rotation_y(self.rng.pick(4) as f32 * FRAC_PI_2);
            let axes = turn * Mat3::from_diagonal(Vec3::new(1.0, high / 2.2, 1.0));
            let shade = self.rng.range(0.85, 1.1);
            self.put("chimney", axes, at + Vec3::Y * low).tint = Vec3::splat(shade);
            self.out.flues.push(at + Vec3::Y * (low + high + 0.1));
            let half = Vec3::new(0.42, high * 0.5, 0.42);
            let mid = at + Vec3::Y * (low + high * 0.5);
            self.solid(half, mid, Quat::IDENTITY, Mat::Brick);
        }
    }

    /// A flat roof: its floor, the walls carried on up round it with a coping on them, and what
    /// people keep up there.
    fn flat(&mut self) {
        let (w, d) = (self.size.x, self.size.z);
        self.out.ridge = self.size.y;
        let (n, m) = ((w / 2.0).round().max(1.0), (d / 2.0).round().max(1.0));
        for i in 0..n as usize {
            for j in 0..m as usize {
                let at = Vec3::new(
                    ((i as f32 + 0.5) / n - 0.5) * w,
                    self.size.y,
                    0.5 * d - d * j as f32 / m,
                );
                let axes = Mat3::from_cols(Vec3::X * (w / n), Vec3::NEG_Z * (d / m), Vec3::Y);
                self.put("boards", axes, at).tint *= 0.85;
            }
        }
        let top = self.size.y + PARAPET;
        for k in 0..4 {
            let s = self.side(k, self.floors - 1);
            let inner = Side {
                out: -s.out,
                right: -s.right,
                mid: s.mid - s.out * THICK,
                ..s
            };
            let n = (s.len / 2.0).round().max(1.0);
            for i in 0..n as usize {
                let x = ((i as f32 + 0.5) / n - 0.5) * s.len;
                for side in [&s, &inner] {
                    if side.out == s.out && self.shared(k) {
                        continue;
                    }
                    let wall = self.on(side, "wall", [x, self.size.y, 0.0], s.len / n, 3.0);
                    wall.cuts.push(Vec3::Y.extend(top - 0.02));
                    self.unlike(i);
                    self.on(side, "band", [x, top - 0.16, 0.0], s.len / n, 0.2);
                }
                let across = s.right * (s.len / n);
                let axes =
                    Mat3::from_cols(across, -s.out * THICK, across.cross(-s.out).normalize());
                let at = s.mid + s.right * x + Vec3::Y * top;
                self.put("boards", axes, at);
            }
            let mid = s.mid + Vec3::Y * (self.size.y + PARAPET * 0.5) - s.out * (THICK * 0.5);
            let half =
                s.right.abs() * s.len * 0.5 + Vec3::Y * PARAPET * 0.5 + s.out.abs() * (THICK * 0.5);
            self.solid(half, mid, Quat::IDENTITY, Mat::Ashlar);
            if self.chance(45) {
                let x = self.rng.range(-0.5, 0.5) * (s.len - 2.0).max(0.0);
                let at = [x, self.size.y + self.rng.range(0.0, 0.02), 0.02];
                self.on(&inner, "planter", at, 1.2, 0.5);
            }
        }
        if self.chance(60) {
            // In a corner at the back, where the hearth below is.
            let x = (w * 0.5 - 0.75) * if self.chance(50) { 1.0 } else { -1.0 };
            let at = Vec3::new(x, self.size.y, 0.75 - d * 0.5);
            let high = self.rng.range(1.7, 2.3);
            self.put(
                "chimney",
                Mat3::from_diagonal(Vec3::new(1.0, high / 2.2, 1.0)),
                at,
            );
            self.out.flues.push(at + Vec3::Y * (high + 0.1));
            let half = Vec3::new(0.42, high * 0.5, 0.42);
            self.solid(half, at + Vec3::Y * half.y, Quat::IDENTITY, Mat::Brick);
        }
    }
}

/// How high the walls stand over a flat roof and how thick they are there, meters.
const PARAPET: f32 = 0.85;
const THICK: f32 = 0.28;

/// How high the roof's covering lies over its rafters, meters.
const LIFT: f32 = 0.14;

/// The slopes of a house's roof.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Roof {
    /// The side one of its two long slopes faces: 0 the front, 1 the right.
    pub a: usize,
    /// From the ridge's line out to the eaves' wall, and half the ridge's own way.
    pub half: f32,
    pub run: f32,
    pub pitch: f32,
    pub hipped: bool,
    /// How far it stands out over its eaves and past its gables.
    pub over: f32,
    pub past: f32,
}
