//! `--script vantress`: the middle of Vantress, built in layers for people who cross a city
//! by hand, foot and rope.
//!
//! Nine blocks of nine 12 m rafts: Knot Square in the middle (the Concourse of Laurels, the
//! Central Market, the Gilded Ledger) and eight blocks round it, each a ring of houses that
//! face out over the canals and close a courtyard raft (a floating garden, a chain yard or a
//! mast). Rafts in a block sit a 1.4 m seam apart; blocks are a 7.4 m canal apart, inside a
//! running leap (8 m, crates/movement).
//!
//! The layers, bottom to top:
//! 0. the water: skiffs, anchor posts, and mooring piles to hop a canal on;
//! 1. the decks: gangways over the seams, rope bridges over the canals;
//! 2. the gallery street one floor up: a gallery on every house with a ladder from the deck,
//!    balance planks from gallery to gallery along a block, rope bridges from gallery to
//!    gallery over the canals at the bridgebacks;
//! 3. the roofs, two to six storeys: ridges to run along, terraces on the bridgebacks with a
//!    scaffold up from the deck, tightropes and clotheslines between neighbours, lantern
//!    strings and zip lines over the canals, cargo nets down the tall backs;
//! 4. the high lines: masts in four courtyards and the bell-pylon, zip lines from their tops
//!    down to the terraces.
//!
//! Every lot is stamped from a blueprint the way a player would in the Build tool; what goes
//! between lots is placed from each lot's own measurements, so it lands where the pieces are.
//!
//! `VANTRESS_BLOCKS=2` or `3` builds the greater city: past a ring of wide boat channels the
//! wards lie as on the city's map (north is upstream): Argent Heights north, Rainworks
//! north-east, Fossil Reach east, Reedwalk Yards south-east, the Lowwater Chainyards south
//! with their harbour basin, the Lantern Ward west. Each ward has its own mix of houses,
//! heights, roofs and courtyards, and the outer edge is ragged. Shots 352 on show it
//! (`VANTRESS_FROM=352` skips the ones before).

use std::f64::consts::{FRAC_PI_2, PI};
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::pieces::layers;
use engine_kit::{Cover, KitPiece, Style};

use crate::editor::Editor;
use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, kit, lake, part, stamp, stamp_varied, viewport_only};

/// A 12 m raft and a 1.4 m seam.
pub(crate) const PITCH: f64 = 13.4;
/// Extra water between blocks: rafts 7.4 m apart across a canal.
const CANAL: f64 = 6.0;
/// Extra water in the wide channels round the middle blocks, kept open for boats: rafts
/// 15.4 m apart, past a running leap, so they are crossed by bridge, pile, zip line or a
/// skiff moored halfway.
const WIDE: f64 = 8.0;
/// The decks' height over the water.
pub(crate) const DECK: f64 = 0.6;
const L: Style = Style::Lacquer;
pub(crate) const LEVEL: f64 = 3.0;
/// A mast's height and where its crow's nest floor is.
const MAST: f64 = 22.0;
pub(crate) const NEST: f64 = MAST - 2.4;

fn block_of(i: i32) -> i32 {
    (i + 31).div_euclid(3) - 10
}

fn in_block(i: i32) -> i32 {
    (i + 31).rem_euclid(3) - 1
}

/// Where raft column (or row) `i` is, meters from the middle of the Concourse.
fn coord(i: i32) -> f64 {
    let b = block_of(i);
    let wide = if b.abs() >= 2 {
        b.signum() as f64 * WIDE
    } else {
        0.0
    };
    i as f64 * PITCH + b as f64 * CANAL + wide
}

pub(crate) fn hash(i: i32, j: i32, salt: u32) -> u32 {
    let mut h = (i as u32).wrapping_mul(0x9E37_79B1)
        ^ (j as u32).wrapping_mul(0x85EB_CA77)
        ^ salt.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    House,
    Shop,
    Bridgeback,
    Garden,
    Yard,
    Mast,
    /// A bare raft (the Concourse).
    Open,
    /// A bare raft the market is set out on.
    Market,
    /// A Rainworks court of cisterns and rain jars.
    Cisterns,
}

/// The part of the city a block belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ward {
    /// Knot Square and the eight blocks round it, inside the wide channels.
    Knot,
    Argent,
    Rainworks,
    Fossil,
    Lantern,
    Chainyards,
    Reedwalk,
}

/// The ward of block (`bi`, `bj`), by its bearing from Knot Square (north is -z).
fn ward(bi: i32, bj: i32) -> Ward {
    if bi.abs() <= 1 && bj.abs() <= 1 {
        return Ward::Knot;
    }
    // Sixteenths of a turn clockwise from north.
    let turn = (bi as f64).atan2(-bj as f64) / std::f64::consts::TAU;
    match (turn * 16.0).round() as i32 {
        -2..=1 => Ward::Argent,
        2..=3 => Ward::Rainworks,
        4..=5 => Ward::Fossil,
        6..=7 => Ward::Reedwalk,
        -5..=-3 => Ward::Lantern,
        _ => Ward::Chainyards,
    }
}

/// What a ward builds on its rafts.
struct Recipe {
    /// Chances in a hundred of a raft house, a shopstack and a bridgeback on a block's corner
    /// raft; the rest are `open`.
    house: u32,
    shop: u32,
    back: u32,
    open: Kind,
    /// The block's courtyard raft.
    court: Kind,
    /// Chance in a hundred that the middle of a block's side is a bridgeback, not a shopstack.
    tall: u32,
    /// Storeys over (or under) the usual.
    lift: i32,
    covers: [Cover; 5],
}

fn recipe(ward: Ward, bi: i32, bj: i32) -> Recipe {
    use Cover::*;
    let r = |house, shop, back, open, court, tall, lift, covers| Recipe {
        house,
        shop,
        back,
        open,
        court,
        tall,
        lift,
        covers,
    };
    match ward {
        // Shopstacks round the square, taller toward Argent Heights in the north, lower
        // toward the Chainyards; masts in the diagonal blocks, the chain yard south.
        Ward::Knot => {
            let court = if bi != 0 && bj != 0 {
                Kind::Mast
            } else if bj > 0 {
                Kind::Yard
            } else {
                Kind::Garden
            };
            let covers = [Clay, Slate, Copper, Copper, Copper];
            r(58, 18, 14, Kind::Garden, court, 45, -bj.signum(), covers)
        }
        // The wealthy upstream quarter: tall, under copper, gardens in the courts.
        Ward::Argent => {
            let covers = [Copper, Copper, Copper, Copper, Slate];
            r(15, 35, 45, Kind::Garden, Kind::Garden, 60, 1, covers)
        }
        // Rainjar courts between middling houses under slate.
        Ward::Rainworks => {
            let covers = [Slate, Slate, Copper, Copper, Clay];
            r(35, 30, 15, Kind::Cisterns, Kind::Cisterns, 35, 0, covers)
        }
        // Divers' masts over workshops.
        Ward::Fossil => {
            let covers = [Slate, Slate, Slate, Copper, Shingle];
            r(30, 35, 25, Kind::Yard, Kind::Mast, 45, 0, covers)
        }
        // Tenements and nightlife: bridgebacks under clay, a mast strung with lanterns in
        // every court.
        Ward::Lantern => {
            let covers = [Clay, Clay, Copper, Copper, Slate];
            r(20, 25, 50, Kind::Garden, Kind::Mast, 65, 0, covers)
        }
        // Docks and heavy work: low bunkhouses and a crane in every other yard.
        Ward::Chainyards => {
            let covers = [Slate, Shingle, Shingle, Slate, Clay];
            r(35, 12, 18, Kind::Yard, Kind::Yard, 30, -1, covers)
        }
        // Eel pens and gardens under thatch.
        Ward::Reedwalk => {
            let covers = [Thatch, Thatch, Shingle, Shingle, Clay];
            r(45, 15, 5, Kind::Garden, Kind::Garden, 15, -1, covers)
        }
    }
}

/// Open water where a block or a raft would be in the greater city: its four corners, the
/// harbour basin in the south and one outer raft in four along the rim.
fn water(blocks: i32, i: i32, j: i32) -> bool {
    if blocks < 2 {
        return false;
    }
    let (bi, bj) = (block_of(i), block_of(j));
    if (bi.abs() == blocks && bj.abs() == blocks) || (bi == 0 && bj == blocks) {
        return true;
    }
    let rim_i = bi.abs() == blocks && in_block(i) == bi.signum() && in_block(j) != 0;
    let rim_j = bj.abs() == blocks && in_block(j) == bj.signum() && in_block(i) != 0;
    (rim_i || rim_j) && hash(i, j, 3).is_multiple_of(4)
}

/// One raft and what stands on it. Its frame is its blueprint's: the origin at the raft's
/// back left corner on the deck, the house against the back edge, the front toward +z.
#[derive(Debug, Clone, Copy)]
struct Lot {
    i: i32,
    j: i32,
    /// The middle of its deck.
    c: DVec3,
    /// Quarter turns: 0 faces +z (south), 1 +x (east), 2 north, 3 west.
    turns: u8,
    kind: Kind,
    ward: Ward,
    /// Cells wide (4 m) and storeys.
    w: i32,
    n: i32,
    cover: Cover,
}

impl Lot {
    fn rot(&self) -> DQuat {
        DQuat::from_rotation_y(self.turns as f64 * FRAC_PI_2)
    }

    /// A point of the lot's frame in the world.
    fn at(&self, p: DVec3) -> DVec3 {
        self.c + self.rot() * (p - DVec3::new(6.0, 0.0, 6.0))
    }

    /// A world point in the lot's frame.
    fn local(&self, p: DVec3) -> DVec3 {
        self.rot().inverse() * (p - self.c) + DVec3::new(6.0, 0.0, 6.0)
    }

    /// The world yaw of a piece turned `yaw` in the frame.
    fn yaw(&self, yaw: f64) -> f64 {
        self.turns as f64 * FRAC_PI_2 + yaw
    }

    /// The way its front looks.
    fn front(&self) -> DVec3 {
        self.rot() * DVec3::Z
    }

    fn built(&self) -> bool {
        matches!(self.kind, Kind::House | Kind::Shop | Kind::Bridgeback)
    }

    fn fw(&self) -> f64 {
        self.w as f64 * 4.0
    }

    fn x0(&self) -> f64 {
        (12.0 - self.fw()) * 0.5
    }

    /// The wall tops' height over the deck.
    fn top(&self) -> f64 {
        self.n as f64 * LEVEL
    }

    /// The house's walls in the world: (x min, x max, z min, z max).
    fn rect(&self) -> (f64, f64, f64, f64) {
        let a = self.at(DVec3::new(self.x0(), 0.0, 0.0));
        let b = self.at(DVec3::new(self.x0() + self.fw(), 0.0, 8.0));
        (a.x.min(b.x), a.x.max(b.x), a.z.min(b.z), a.z.max(b.z))
    }

    /// Has a gallery along its front on storey `level`.
    fn gallery(&self, level: i32) -> bool {
        level < self.n
            && match self.kind {
                Kind::House => level == 1,
                Kind::Shop => level == 1 || level == 3,
                Kind::Bridgeback => level >= 1,
                _ => false,
            }
    }

    /// Where the deck is taken, in the frame: (x min, x max, z min, z max).
    fn taken(&self) -> Vec<[f64; 4]> {
        let lanterns = [[0.2, 0.9, 11.1, 11.8], [11.1, 11.8, 11.1, 11.8]];
        let (x0, x1) = (self.x0(), self.x0() + self.fw());
        let mut out = match self.kind {
            Kind::House => vec![
                [x0, x1, -1.0, 8.0],
                [x1 + 0.3, x1 + 1.1, -0.2, 1.0],
                [7.2, 10.4, 9.4, 12.0],
                [x0 - 1.6, x0 - 0.4, 5.0, 7.0],
            ],
            Kind::Shop => vec![
                [x0, x1, -1.0, 8.0],
                [11.2, 12.0, 8.0, 9.0],
                [1.7, 4.9, 9.4, 12.0],
                [7.3, 10.5, 9.4, 12.0],
                [0.3, 2.0, 9.5, 10.6],
            ],
            Kind::Bridgeback => vec![
                [x0, x1, -1.0, 8.0],
                [0.0, 4.0, 8.0, 9.6],
                [7.2, 10.4, 9.4, 12.0],
                [0.3, 2.0, 9.5, 10.6],
            ],
            Kind::Garden => vec![
                [2.0, 10.0, 2.0, 10.0],
                [0.1, 2.5, 0.1, 2.5],
                [10.0, 11.8, 0.4, 2.0],
                [5.2, 6.8, 10.9, 11.5],
                [10.5, 11.3, 10.5, 11.3],
            ],
            Kind::Yard => vec![
                [1.7, 3.5, 1.7, 3.5],
                [8.4, 10.9, 1.5, 4.3],
                [1.0, 3.0, 10.1, 11.1],
                [7.0, 10.2, 8.2, 10.2],
                [4.8, 5.6, 9.5, 10.3],
            ],
            Kind::Mast => vec![
                [0.3, 5.1, -1.0, 4.3],
                [6.8, 8.4, 6.4, 8.0],
                [9.3, 11.1, 0.9, 2.1],
                [0.8, 1.6, 10.2, 11.0],
            ],
            Kind::Cisterns => vec![[2.5, 9.5, 2.8, 9.0], [5.1, 6.9, 9.6, 10.4]],
            Kind::Market => vec![[1.0, 11.0, 2.8, 9.8]],
            Kind::Open => vec![[2.2, 9.8, 2.2, 9.8]],
        };
        if self.kind != Kind::Open && self.kind != Kind::Market {
            out.extend(lanterns);
        }
        // What `dress` sets down.
        match (self.ward, self.kind) {
            (Ward::Reedwalk, Kind::Garden) => out.push([2.6, 4.9, 10.5, 11.7]),
            (Ward::Chainyards, Kind::Yard) => out.push([3.8, 7.4, 4.4, 8.2]),
            _ => {}
        }
        out
    }

    /// The deck at world point `p` is on the raft and clear `margin` round it.
    fn free(&self, p: DVec3, margin: f64) -> bool {
        let q = self.local(p);
        if q.x < -0.2 || q.x > 12.2 || q.z < -0.2 || q.z > 12.2 {
            return false;
        }
        !self.taken().iter().any(|r| {
            q.x > r[0] - margin && q.x < r[1] + margin && q.z > r[2] - margin && q.z < r[3] + margin
        })
    }
}

/// Every lot of `blocks` rings of blocks round Knot Square.
fn lots(blocks: i32) -> Vec<Lot> {
    let r = 1 + 3 * blocks;
    let mut out = Vec::new();
    for j in -r..=r {
        for i in -r..=r {
            if water(blocks, i, j) {
                continue;
            }
            let (bi, bj, ri, rj) = (block_of(i), block_of(j), in_block(i), in_block(j));
            let h = hash(i, j, 1);
            let ward = ward(bi, bj);
            let mut lot = Lot {
                i,
                j,
                c: DVec3::new(coord(i), DECK, coord(j)),
                turns: 0,
                kind: Kind::Open,
                ward,
                w: 0,
                n: 0,
                cover: Cover::Copper,
            };
            let recipe = recipe(ward, bi, bj);
            if bi == 0 && bj == 0 {
                // Knot Square: the Gilded Ledger north of the Concourse with a house and a
                // shopstack beside it, the Ward Captain west, the Hall of Seals east, the
                // Drunken Sailor south-west opening on the Central Market's two rafts.
                (lot.kind, lot.w, lot.n, lot.turns, lot.cover) = match (ri, rj) {
                    (-1, -1) => (Kind::House, 2, 4, 0, Cover::Copper),
                    (0, -1) => (Kind::Bridgeback, 3, 5, 0, Cover::Copper),
                    (1, -1) => (Kind::Shop, 3, 3, 0, Cover::Copper),
                    (-1, 0) => (Kind::House, 2, 3, 1, Cover::Copper),
                    (1, 0) => (Kind::House, 2, 3, 3, Cover::Slate),
                    (-1, 1) => (Kind::Shop, 3, 3, 1, Cover::Clay),
                    (0, 0) => (Kind::Open, 0, 0, 0, Cover::Copper),
                    _ => (Kind::Market, 0, 0, 0, Cover::Copper),
                };
            } else if ri == 0 && rj == 0 {
                lot.kind = recipe.court;
            } else {
                // The ring of a block faces out over its canals.
                let z_face = match rj {
                    1 => Some(0u8),
                    -1 => Some(2),
                    _ => None,
                };
                let x_face = match ri {
                    1 => Some(1u8),
                    -1 => Some(3),
                    _ => None,
                };
                lot.turns = match (z_face, x_face) {
                    (Some(z), Some(x)) => {
                        if h & 1 == 0 {
                            z
                        } else {
                            x
                        }
                    }
                    (Some(z), None) => z,
                    (None, Some(x)) => x,
                    _ => 0,
                };
                let roll = (h >> 4) % 100;
                // The middle of a block's side carries the bridges: always a full-width house.
                lot.kind = if ri == 0 || rj == 0 {
                    if roll < 100 - recipe.tall {
                        Kind::Shop
                    } else {
                        Kind::Bridgeback
                    }
                } else if roll < recipe.house {
                    Kind::House
                } else if roll < recipe.house + recipe.shop {
                    Kind::Shop
                } else if roll < recipe.house + recipe.shop + recipe.back {
                    Kind::Bridgeback
                } else {
                    recipe.open
                };
                let lift = recipe.lift;
                let pick = ((h >> 12) % 3) as i32;
                // Round the square a house never drops under the usual two to four storeys.
                let house_lift = if ward == Ward::Knot {
                    lift.max(0)
                } else {
                    lift
                };
                lot.n = match lot.kind {
                    Kind::House => (2 + pick + house_lift).clamp(2, 5),
                    Kind::Shop => (3 + pick.min(1) + lift).clamp(3, 5),
                    Kind::Bridgeback => (5 + lift).clamp(4, 6),
                    _ => 0,
                };
                lot.w = if lot.kind == Kind::House { 2 } else { 3 };
                lot.cover = recipe.covers[((h >> 20) % 5) as usize];
            }
            out.push(lot);
        }
    }
    out
}

/// Take the rail off the front gallery's bay round frame x `x` on storey `level`.
pub(crate) fn open_rail(world: &mut World, root: Option<Entity>, level: i32, x: f64) {
    let Some(children) = root.and_then(|r| world.get::<Children>(r)) else {
        return;
    };
    let children: Vec<Entity> = children.iter().collect();
    let y = level as f64 * LEVEL;
    let mut best: Option<(f64, Entity)> = None;
    for c in children {
        let (Some(t), Some(p)) = (world.get::<Transform>(c), world.get::<KitPiece>(c)) else {
            continue;
        };
        let at = t.translation;
        if p.piece == "gallery" && (at.y - y).abs() < 0.05 && (at.z - 8.0).abs() < 0.05 {
            let d = (at.x - x).abs();
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, c));
            }
        }
    }
    if let Some((_, c)) = best
        && let Some(mut p) = world.get_mut::<KitPiece>(c)
    {
        p.flags |= layers::NO_RAIL;
    }
}

/// A rope line from `a` to `b` (a tightrope, clothesline, lantern string or zip line).
pub(crate) fn rope_line(world: &mut World, a: DVec3, b: DVec3, sag: f32, kind: u32, seed: u32) {
    let d = b - a;
    let len = (d.x * d.x + d.z * d.z).sqrt();
    if len < 0.5 {
        return;
    }
    let mid = DVec3::new((a.x + b.x) * 0.5, a.y, (a.z + b.z) * 0.5);
    let mut line = KitPiece::new("line", L).flags(kind).seed(seed);
    line.size = [len as f32, sag, d.y as f32];
    kit(world, line, mid, (-d.z).atan2(d.x));
}

/// Everything between two neighbouring lots: `a` is west (or north) of `b`.
fn join(
    world: &mut World,
    a: &Lot,
    b: &Lot,
    roots: (Option<Entity>, Option<Entity>),
    along_x: bool,
) {
    let v = DVec3::new;
    let (axis, side) = if along_x {
        (DVec3::X, DVec3::Z)
    } else {
        (DVec3::Z, DVec3::X)
    };
    let yaw = if along_x { 0.0 } else { FRAC_PI_2 };
    let canal = if along_x {
        block_of(a.i) != block_of(b.i)
    } else {
        block_of(a.j) != block_of(b.j)
    };
    let mid = (a.c + b.c) * 0.5;
    let gap = (b.c - a.c).dot(axis) - 12.0;
    let wide = gap > 10.0;
    let h = hash(a.i * 3 + b.i, a.j * 3 + b.j, 7);
    // Where along the seam both decks are clear for a landing `reach` wide.
    let landing = |reach: f64, margin: f64| {
        [0.0, 2.0, -2.0, 4.0, -4.0, 5.0, -5.0, 3.0, -3.0, 1.0, -1.0]
            .into_iter()
            .find(|off| {
                let p = mid + side * *off;
                [0.4, reach].into_iter().all(|d| {
                    a.free(p - axis * (gap * 0.5 + d), margin)
                        && b.free(p + axis * (gap * 0.5 + d), margin)
                })
            })
    };
    // Layer 1, the decks.
    let r = if along_x {
        in_block(a.j)
    } else {
        in_block(a.i)
    };
    if !canal {
        if let Some(off) = landing(1.0, 0.9) {
            kit(
                world,
                KitPiece::new("gangway", L).sized([3.2, 0.0, 1.5]),
                mid + side * off,
                yaw,
            );
        }
    } else if r == 0 || (r < 0 && !wide) {
        if let Some(off) = landing(1.3, 0.85) {
            let sag = if wide { 0.8 } else { 0.45 };
            let bridge = KitPiece::new("rope_bridge", L).sized([(gap + 0.5) as f32, sag, 1.3]);
            kit(world, bridge, mid + side * off, yaw);
        }
    } else if wide && r < 0 {
        // A skiff moored halfway: a running leap on to it and another off.
        let off = if h & 1 == 0 { 2.5 } else { -2.5 };
        let at = mid + side * off;
        let skiff = KitPiece::new("skiff", L).seed(h % 7);
        kit(world, skiff, v(at.x, 0.0, at.z), yaw + FRAC_PI_2);
    } else if wide {
        // Layer 0: five piles in a staggered row, each hop under 2.6 m.
        let off = if h & 1 == 0 { 3.0 } else { -3.0 };
        for k in -2i32..=2 {
            let d = k as f64 * gap / 6.0;
            let at = mid + side * (off + (k.rem_euclid(2) as f64 - 0.5) * 0.7) + axis * d;
            kit(
                world,
                KitPiece::new("pile", L).seed(h.wrapping_add(k as u32)),
                v(at.x, 0.0, at.z),
                0.0,
            );
        }
    } else {
        // Layer 0: two piles to hop the canal on, each hop under 2.6 m.
        let off = if h & 1 == 0 { 3.0 } else { -3.0 };
        for (k, d) in [-1.25, 1.25].into_iter().enumerate() {
            let at = mid + side * (off + d * 0.3) + axis * d;
            kit(
                world,
                KitPiece::new("pile", L).seed(h.wrapping_add(k as u32)),
                v(at.x, 0.0, at.z),
                0.0,
            );
        }
    }
    // Layer 2, gallery to gallery.
    let (fa, fb) = (a.front(), b.front());
    if canal && r == 0 && fa.dot(axis) > 0.9 && fb.dot(axis) < -0.9 {
        // Face to face over a canal: rope bridges from gallery to gallery, landing before
        // each house's door.
        // A wide channel gets one high bridge, clear of the boats' poles.
        let levels = if wide { [3, 1] } else { [1, 3] };
        for level in levels {
            if a.gallery(level) && b.gallery(level) {
                let span = gap + 2.0 * (4.0 - 1.3) + 0.3;
                let sag = if wide { 1.1 } else { 0.7 };
                let bridge = KitPiece::new("rope_bridge", L).sized([span as f32, sag, 1.2]);
                kit(world, bridge, mid + DVec3::Y * (level as f64 * LEVEL), yaw);
                open_rail(world, roots.0, level, 6.0);
                open_rail(world, roots.1, level, 6.0);
                if wide {
                    break;
                }
            }
        }
    }
    if !canal && a.turns == b.turns && fa.dot(axis).abs() < 0.1 && a.built() && b.built() {
        // Side by side along a block's face: a balance plank from one gallery's end to the
        // next, on every storey both have one.
        let (left, right) = if a.local(b.c).x > 6.0 { (a, b) } else { (b, a) };
        let end = |lot: &Lot, right_end: bool| match (lot.kind, right_end) {
            (Kind::House, true) => 11.4,
            (Kind::House, false) => 0.6,
            (Kind::Shop, true) => 11.4,
            (Kind::Bridgeback, true) => 12.0,
            _ => 0.0,
        };
        for level in 1..6 {
            if left.gallery(level) && right.gallery(level) {
                let (x0, x1) = (end(left, true), PITCH + end(right, false));
                let plank = KitPiece::new("catwalk", L)
                    .sized([(x1 - x0 + 0.3) as f32, 0.0, 0.45])
                    .seed(h);
                let at = left.at(v((x0 + x1) * 0.5, level as f64 * LEVEL, 8.0 + 0.95));
                kit(world, plank, at, left.yaw(0.0));
            }
        }
    }
    // Layer 3, roof to roof.
    if a.built() && b.built() {
        let (ra, rb) = (a.rect(), b.rect());
        let (a1, b0, lo, hi) = if along_x {
            (ra.1, rb.0, ra.2.max(rb.2), ra.3.min(rb.3))
        } else {
            (ra.3, rb.2, ra.0.max(rb.0), ra.1.min(rb.1))
        };
        let reach = b0 - a1;
        if hi - lo >= 3.0 && reach >= 2.5 {
            let s = lo + (hi - lo) * (0.3 + 0.4 * ((h >> 8) % 100) as f64 / 100.0);
            let eave = |lot: &Lot| {
                DECK + lot.top()
                    + if lot.kind == Kind::Bridgeback {
                        1.3
                    } else {
                        0.15
                    }
            };
            let (pa, pb) = if along_x {
                (v(a1, eave(a), s), v(b0, eave(b), s))
            } else {
                (v(s, eave(a), a1), v(s, eave(b), b0))
            };
            let rise = (pb.y - pa.y).abs();
            let roll = (h >> 16) % 100;
            if reach <= 8.5 && rise <= 3.5 {
                let kind = if roll < 50 {
                    layers::TIGHTROPE
                } else {
                    layers::CLOTHESLINE
                };
                let sag = if kind == layers::TIGHTROPE {
                    0.12
                } else {
                    0.35
                };
                rope_line(world, pa, pb, sag, kind, h);
            } else if reach > 8.5 && rise >= 5.5 {
                rope_line(world, pa, pb, 0.5, layers::ZIPLINE, h);
            } else if reach > 8.5 && roll < 70 {
                rope_line(world, pa, pb, 1.1, layers::LANTERNS, h);
            }
        }
    }
}

/// The Concourse of Laurels and the Central Market, on Knot Square's open rafts: the middle
/// of the Concourse's deck and of each market raft's.
pub(crate) fn knot_square(world: &mut World, concourse: Option<DVec3>, markets: &[DVec3]) {
    let v = DVec3::new;
    if let Some(mid) = concourse {
        let plinth = KitPiece::new("plinth", L).sized([1.8, 1.9, 1.8]);
        let top = plinth.size().y as f64;
        kit(world, plinth, mid, 0.0);
        part(world, "statue", mid + v(0.0, top, 0.0), 0.0, 1.0);
        for k in 0..4 {
            let a = k as f64 * FRAC_PI_2;
            let (s, co) = a.sin_cos();
            kit(
                world,
                KitPiece::new("bench", Style::Timber),
                mid + v(s * 3.6, 0.0, co * 3.6),
                a,
            );
            kit(
                world,
                KitPiece::new("lantern", L),
                mid + v((s + co) * 2.6, 0.0, (co - s) * 2.6),
                a,
            );
        }
    }
    for (n, &m) in markets.iter().enumerate() {
        for k in 0..3 {
            let x = -3.6 + k as f64 * 3.6;
            let seed = (n * 3 + k) as u32;
            kit(
                world,
                KitPiece::new("stall", Style::Timber).seed(seed),
                m + v(x, 0.0, -2.2),
                0.0,
            );
            kit(
                world,
                KitPiece::new("awning", L).seed(seed + 1),
                m + v(x, 0.0, 2.6),
                PI,
            );
        }
        // Goods from the split parts: an empty crate and a heap of lotus roots in it, a
        // basket and its fish, a basket and its eels.
        let goods = m + v(-4.6, 0.0, 0.25);
        for (k, (holder, heap, lift, scale)) in [
            ("crate_empty", "lotus_roots", 0.17, 0.8f32),
            ("basket", "fish", 0.25, 0.9),
            ("basket", "eels", 0.26, 0.95),
            ("crate_empty", "", 0.0, 1.0),
            ("basket", "", 0.0, 1.0),
            ("crate_empty", "lotus_roots", 0.17, 0.8),
            ("basket", "fish", 0.25, 0.9),
        ]
        .into_iter()
        .enumerate()
        {
            let at = goods + v(k as f64 * 1.35, 0.0, ((k * 7) % 3) as f64 * 0.18);
            let yaw = (k as f64 * 1.9).sin() * 0.5;
            part(world, holder, at, yaw, 1.0);
            if !heap.is_empty() {
                part(world, heap, at + v(0.0, lift, 0.0), yaw + 0.4, scale);
            }
        }
        // Rice by the sack (one open with its scoop), casks standing in a cluster, and a
        // planter box of soil at the raft's edge.
        let rice = m + v(4.7, 0.0, -4.8);
        for (k, (name, dx, dz)) in [
            ("rice_sack", 0.0, 0.0),
            ("rice_sack", 0.62, 0.12),
            ("rice_sack", 0.3, -0.55),
            ("rice_sack_open", 0.95, -0.5),
        ]
        .into_iter()
        .enumerate()
        {
            part(
                world,
                name,
                rice + v(dx, 0.0, dz),
                k as f64 * 1.3 - 0.4,
                1.0,
            );
        }
        let casks = m + v(-5.0, 0.0, 4.8);
        for (k, (dx, dz)) in [(0.0, 0.0), (0.86, 0.1), (0.4, -0.8)]
            .into_iter()
            .enumerate()
        {
            part(world, "cask", casks + v(dx, 0.0, dz), k as f64 * 2.1, 1.0);
        }
        part(world, "planter_box", m + v(4.6, 0.0, 5.1), 0.0, 1.0);
        // A handcart of greens come in from the gardens, a rain jar by the awnings and a
        // chain winch at the canal edge for hoisting goods off the skiffs.
        let cart = m + v(-1.4, 0.0, 5.0);
        let turn = 0.35 + n as f64 * 2.4;
        part(world, "handcart", cart, turn, 1.0);
        let (s, c) = turn.sin_cos();
        // The bed is 0.7 m up and runs from 0.5 m behind the axle's middle to 1 m ahead.
        for (along, yaw) in [(-0.05, 0.3), (0.58, 1.9)] {
            let at = cart + v(c * along, 0.69, -s * along);
            part(world, "greens", at, turn + yaw, 1.0);
        }
        part(world, "rain_jar", m + v(1.9, 0.0, 5.2), n as f64 * 1.1, 1.0);
        part(world, "chain_winch", m + v(-5.1, 0.0, -5.0), FRAC_PI_2, 1.0);
    }
}

/// What each ward sets down on its own rafts.
fn dress(world: &mut World, lots: &[Lot]) {
    let v = DVec3::new;
    for lot in lots {
        let h = hash(lot.i, lot.j, 11);
        let turn = |k: u32| ((h >> (k * 3)) % 64) as f64 * 0.1;
        match (lot.ward, lot.kind) {
            // Rainworks: rain jars at the cisterns' feet.
            (_, Kind::Cisterns) => {
                for (k, (x, z)) in [(3.2, 6.7), (3.4, 8.3), (8.8, 6.7), (8.6, 8.3)]
                    .into_iter()
                    .enumerate()
                {
                    part(world, "rain_jar", lot.at(v(x, 0.0, z)), turn(k as u32), 1.0);
                }
            }
            // The Chainyards: a chain winch and casks under every crane.
            (Ward::Chainyards, Kind::Yard) => {
                part(
                    world,
                    "chain_winch",
                    lot.at(v(5.2, 0.0, 6.9)),
                    lot.yaw(turn(0)),
                    1.0,
                );
                for (k, (x, z)) in [(6.4, 5.0), (7.0, 5.7), (5.6, 5.3)].into_iter().enumerate() {
                    part(world, "cask", lot.at(v(x, 0.0, z)), turn(k as u32 + 1), 1.0);
                }
            }
            // Reedwalk Yards: the day's eels and fish by the garden bench.
            (Ward::Reedwalk, Kind::Garden) => {
                for (k, (heap, x)) in [("eels", 3.1), ("fish", 3.75), ("", 4.4)]
                    .into_iter()
                    .enumerate()
                {
                    let at = lot.at(v(x, 0.0, 11.1 - (k % 2) as f64 * 0.12));
                    part(world, "basket", at, turn(k as u32), 1.0);
                    if !heap.is_empty() {
                        part(
                            world,
                            heap,
                            at + v(0.0, 0.25, 0.0),
                            turn(k as u32) + 0.4,
                            0.9,
                        );
                    }
                }
            }
            // The Lantern Ward: lantern strings from under each mast's nest to the roofs
            // round its court.
            (Ward::Lantern, Kind::Mast) => {
                let from = lot.at(v(7.6, NEST - 1.2, 7.2));
                let ring = lots
                    .iter()
                    .filter(|l| l.built() && (l.i - lot.i).abs() <= 1 && (l.j - lot.j).abs() <= 1);
                for (k, l) in ring.enumerate() {
                    // The point of its eave nearest the mast.
                    let (x0, x1, z0, z1) = l.rect();
                    let rail = if l.kind == Kind::Bridgeback {
                        1.3
                    } else {
                        0.15
                    };
                    let to = v(
                        from.x.clamp(x0, x1),
                        DECK + l.top() + rail,
                        from.z.clamp(z0, z1),
                    );
                    if from.y - to.y >= 1.0 {
                        rope_line(
                            world,
                            from,
                            to,
                            0.9,
                            layers::LANTERNS,
                            h.wrapping_add(k as u32),
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

/// Zip lines from a high point down to the nearest terraces.
fn zip_lines(world: &mut World, lots: &[Lot], from: DVec3, most: usize, seed: u32) {
    let mut ends: Vec<(f64, DVec3)> = lots
        .iter()
        .filter(|l| l.kind == Kind::Bridgeback)
        .map(|l| l.at(DVec3::new(6.0, l.top() + 1.3, 7.9)))
        .map(|p| (((p.x - from.x).powi(2) + (p.z - from.z).powi(2)).sqrt(), p))
        .filter(|(d, p)| (12.0..=40.0).contains(d) && from.y - p.y >= 2.5)
        .collect();
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (k, (d, end)) in ends.into_iter().take(most).enumerate() {
        // Start at the rail on the side the line leaves by.
        let out = DVec3::new(end.x - from.x, 0.0, end.z - from.z) / d;
        rope_line(
            world,
            from + out * 0.95,
            end,
            0.6,
            layers::ZIPLINE,
            seed + k as u32,
        );
    }
}

fn build(world: &mut World, editor: &mut Editor, blocks: i32) {
    let v = DVec3::new;
    let lots = lots(blocks);
    let mut roots = Vec::with_capacity(lots.len());
    for lot in &lots {
        let (key, size): (&'static str, [i32; 3]) = match lot.kind {
            Kind::House => ("raft_house", [lot.w, 2, lot.n]),
            Kind::Shop => ("shopstack", [lot.w, 2, lot.n]),
            Kind::Bridgeback => ("bridgeback", [lot.w, 2, lot.n]),
            Kind::Garden => ("garden_raft", [3, 3, 0]),
            Kind::Yard => ("yard_raft", [3, 3, 0]),
            Kind::Mast => ("mast_raft", [3, 3, 0]),
            Kind::Cisterns => ("cistern_raft", [3, 3, 0]),
            Kind::Open | Kind::Market => ("raft", [3, 3, 0]),
        };
        roots.push(stamp(
            world,
            editor,
            key,
            size,
            L,
            Some(lot.cover),
            lot.c,
            lot.turns,
        ));
    }
    let find = |i: i32, j: i32| lots.iter().position(|l| l.i == i && l.j == j);
    for (ia, a) in lots.iter().enumerate() {
        for (di, dj) in [(1, 0), (0, 1)] {
            if let Some(ib) = find(a.i + di, a.j + dj) {
                join(world, a, &lots[ib], (roots[ia], roots[ib]), di == 1);
            }
        }
    }
    let middle = |i: i32, j: i32| find(i, j).map(|k| lots[k].c);
    let markets: Vec<DVec3> = [(0, 1), (1, 1)]
        .into_iter()
        .filter_map(|(i, j)| middle(i, j))
        .collect();
    knot_square(world, middle(0, 0), &markets);
    dress(world, &lots);
    // Layer 4: zip lines from every mast's nest and from the bell-pylon.
    for (k, m) in lots.iter().filter(|l| l.kind == Kind::Mast).enumerate() {
        let nest = m.at(v(7.6, NEST + 1.05, 7.2));
        zip_lines(world, &lots, nest, 3, 40 + k as u32 * 5);
    }
    // The canal crossings round Knot Square: the bell-pylon north-east, anchor posts at the
    // other three, skiffs moored along the canals.
    let mc = (coord(1) + coord(2)) * 0.5;
    if blocks > 0 {
        let pylon = v(mc, -0.6, -mc);
        let tower = KitPiece::new("tower", Style::Castle).sized([4.4, 18.6, 0.0]);
        kit(world, tower, pylon, 0.0);
        part(
            world,
            "bell",
            pylon + v(0.0, 17.0, 0.0),
            std::f64::consts::FRAC_PI_4,
            1.0,
        );
        zip_lines(world, &lots, pylon + v(0.0, 19.2, 0.0), 2, 90);
    }
    for (k, (x, z)) in [(-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        kit(
            world,
            KitPiece::new("anchor", L).seed(k as u32),
            v(x * mc, 0.0, z * mc),
            0.0,
        );
    }
    for (k, (x, z, yaw)) in [
        (-mc + 1.4, 9.0, FRAC_PI_2 + 0.1),
        (mc + 1.3, 15.0, FRAC_PI_2 - 0.2),
        (8.0, mc - 1.2, 0.15),
        (-9.0, -mc + 1.0, -0.1),
        (mc - 1.2, -40.0, FRAC_PI_2),
        (-40.0, mc + 1.0, 0.05),
        (-mc - 1.0, -38.0, FRAC_PI_2 + 0.05),
        (36.0, -mc - 1.1, -0.08),
    ]
    .into_iter()
    .enumerate()
    {
        kit(
            world,
            KitPiece::new("skiff", L).seed(k as u32 * 2),
            v(x, 0.0, z),
            yaw,
        );
    }
    if blocks >= 2 {
        // The harbour basin, where the southmost block would be: skiffs at the quays and an
        // anchor post in the middle.
        let basin = v(coord(0), 0.0, coord(3 * blocks));
        kit(world, KitPiece::new("anchor", L).seed(7), basin, 0.0);
        for (k, (x, z, yaw)) in [
            (-17.5, -9.0, FRAC_PI_2 + 0.06),
            (-17.3, 4.5, FRAC_PI_2 - 0.1),
            (17.6, -4.0, FRAC_PI_2 + 0.12),
            (17.4, 10.0, FRAC_PI_2),
            (-6.0, -17.6, 0.08),
            (7.5, -17.4, -0.1),
            (3.0, 6.0, 0.7),
        ]
        .into_iter()
        .enumerate()
        {
            kit(
                world,
                KitPiece::new("skiff", L).seed(k as u32 + 20),
                basin + v(x, 0.0, z),
                yaw,
            );
        }
    }
}

/// `--script vantress_rafts`: twelve stamps of the three raft blueprints, each in its own
/// variant, to see that no two come out alike.
pub fn rafts(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let wait = std::env::var("VANTRESS_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "vantress".into();
            editor.grid = false;
            editor.icons = false;
            lake(world, v(0.0, 0.0, 0.0), 0.0);
            let rows: [(&'static str, Style, Cover, i32); 3] = [
                ("bridgeback", Style::Lacquer, Cover::Copper, 5),
                ("shopstack", Style::Timber, Cover::Slate, 4),
                ("raft_house", Style::Timber, Cover::Shingle, 3),
            ];
            for (j, (key, style, cover, n)) in rows.into_iter().enumerate() {
                for i in 0..4 {
                    let at = v(
                        (i as f64 - 1.5) * PITCH,
                        DECK,
                        (j as f64 - 1.0) * (PITCH + 4.0),
                    );
                    let size = [3, 2, n - (i % 2)];
                    let variant = 1 + (j as u32 * 4 + i as u32);
                    stamp_varied(world, editor, key, size, style, Some(cover), at, 0, variant);
                }
            }
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 15.5))),
        Step::Camera(v(16.0, 24.0, 54.0), v(0.0, 4.0, 0.0)),
        Step::Wait(wait),
        Step::Shot("370_twelve_stamps_no_two_alike"),
        Step::Camera(v(-24.0, 6.0, 36.0), v(-8.0, 4.0, 12.0)),
        Step::Wait(wait),
        Step::Shot("371_raft_houses_close"),
        Step::Camera(v(22.0, 9.0, 12.0), v(4.0, 6.0, -14.0)),
        Step::Wait(wait),
        Step::Shot("372_bridgebacks_close"),
    ];
    ShotScript::new(dir, steps)
}

/// The middle of Vantress in layers (`VANTRESS_BLOCKS=0` builds Knot Square's block alone).
pub fn vantress(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let blocks = std::env::var("VANTRESS_BLOCKS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let wait = std::env::var("VANTRESS_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let from: u32 = std::env::var("VANTRESS_FROM")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mc = (coord(1) + coord(2)) * 0.5;
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "vantress".into();
            editor.grid = false;
            editor.icons = false;
            lake(world, v(0.0, 0.0, 0.0), 0.0);
            build(world, editor, blocks);
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 17.2))),
    ];
    // Shots numbered under `VANTRESS_FROM` are left out.
    let shot = |steps: &mut Vec<Step>, eye: DVec3, look: DVec3, frames: u32, name: &'static str| {
        if name[..3].parse::<u32>().is_ok_and(|n| n >= from) {
            steps.push(Step::Camera(eye, look));
            steps.push(Step::Wait(frames));
            steps.push(Step::Shot(name));
        }
    };
    // The whole of it, then down through the layers.
    let s = &mut steps;
    shot(
        s,
        v(74.0, 52.0, 88.0),
        v(0.0, 4.0, 2.0),
        wait * 3,
        "340_vantress_in_layers_aerial",
    );
    shot(
        s,
        v(40.0, 30.0, 47.0),
        v(0.0, 3.0, -2.0),
        wait,
        "341_knot_square_aerial",
    );
    shot(
        s,
        v(mc + 0.4, 23.0, 26.0),
        v(mc - 2.0, 6.0, -30.0),
        wait,
        "342_roofs_and_lines_over_the_east_canal",
    );
    shot(
        s,
        v(mc + 1.6, 4.9, 30.0),
        v(mc - 0.6, 5.2, -20.0),
        wait,
        "343_gallery_street_and_high_bridges",
    );
    shot(
        s,
        v(mc + 0.8, 1.1, 34.0),
        v(mc - 0.3, 5.0, -14.0),
        wait,
        "344_east_canal_from_a_skiff",
    );
    shot(
        s,
        v(5.6, 2.3, 21.5),
        v(-1.5, 5.0, -4.0),
        wait,
        "345_central_market_and_the_gilded_ledger",
    );
    s.push(Step::Do(Box::new(|world, _| hold_hour(world, 18.9))));
    shot(
        s,
        v(40.0, 30.0, 47.0),
        v(0.0, 3.0, -2.0),
        wait,
        "346_knot_square_at_dusk",
    );
    shot(
        s,
        v(-mc - 1.0, 1.2, -34.0),
        v(-mc + 0.5, 6.0, 20.0),
        wait,
        "347_west_canal_at_dusk",
    );
    if blocks >= 2 {
        // The greater city, ward by ward. `at` is a block's middle.
        let at = |bi: i32, bj: i32| v(coord(bi * 3), 0.0, coord(bj * 3));
        let wc = (coord(4) + coord(5)) * 0.5;
        let far = coord(3 * blocks + 1) + 6.0;
        s.push(Step::Do(Box::new(|world, _| hold_hour(world, 17.2))));
        shot(
            s,
            v(far * 1.05, far * 0.85, far * 1.5),
            v(-far * 0.1, 0.0, far * 0.08),
            wait * 3,
            "352_greater_vantress_from_the_south_east",
        );
        shot(
            s,
            v(16.0, 31.0, -wc + 26.0),
            v(-8.0, 9.0, -wc - 40.0),
            wait,
            "353_argent_heights_over_the_north_channel",
        );
        shot(
            s,
            at(2, -2) + v(-17.0, 36.0, 19.0),
            at(2, -2) + v(1.0, 0.0, -1.0),
            wait,
            "354_rainworks_cistern_courts",
        );
        shot(
            s,
            at(0, blocks) + v(34.0, 30.0, 34.0),
            at(0, blocks) + v(-22.0, 2.0, -26.0),
            wait,
            "355_chainyards_and_the_harbour_basin",
        );
        shot(
            s,
            at(2, 2) + v(-30.0, 21.0, 30.0),
            at(2, 2) + v(0.0, 2.0, -4.0),
            wait,
            "356_reedwalk_yards_under_thatch",
        );
        shot(
            s,
            v(wc + 0.5, 2.4, 44.0),
            v(wc - 0.5, 5.5, -30.0),
            wait,
            "357_the_east_channel_from_a_skiff",
        );
        s.push(Step::Do(Box::new(|world, _| hold_hour(world, 18.9))));
        shot(
            s,
            at(-2, 0) + v(26.0, 33.0, 24.0),
            at(-2, 0) + v(-6.0, 9.0, -3.0),
            wait,
            "358_lantern_ward_at_dusk",
        );
        shot(
            s,
            v(-far * 1.0, far * 0.7, -far * 1.35),
            v(far * 0.1, 0.0, far * 0.05),
            wait,
            "359_greater_vantress_at_dusk",
        );
    }
    ShotScript::new(dir, steps)
}
