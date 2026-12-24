//! What fills a generated city between its buildings: the things a household leaves
//! before its door, shops' stalls and signs, yard walls across the gaps between
//! neighbours, and washing and lanterns on lines across the lanes.
//!
//! A city script hands over its buildings as [`Plot`]s and a [`Street`] that says how thick
//! to lay it on. Everything placed is a kit piece, chosen by where the building stands, so
//! the same city comes out the same each time.

use std::f64::consts::PI;

use engine::prelude::*;
use engine_kit::{KitPiece, Style, house};

use crate::shots_arena_city::{hash, unit};
use crate::shots_kit::kit;

mod country;
mod lived;
pub(crate) use country::{Country, country};
pub(crate) use lived::{Living, lived_in, square, wares};

/// A building as the street sees it.
#[derive(Clone, Copy)]
pub(crate) struct Plot {
    /// The middle of its footprint, on the ground.
    pub at: DVec3,
    /// The way its front looks.
    pub yaw: f64,
    /// Its frontage, height and depth.
    pub size: [f64; 3],
}

impl Plot {
    /// Out of the front door.
    fn out(&self) -> DVec3 {
        DVec3::new(self.yaw.sin(), 0.0, self.yaw.cos())
    }

    /// Along the front: the way a piece's length runs when it is turned as the building is.
    fn along(&self) -> DVec3 {
        DVec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())
    }

    /// Whether `p` is on its footprint or within `margin` of it.
    fn covers(&self, p: DVec3, margin: f64) -> bool {
        let d = p - self.at;
        d.dot(self.along()).abs() < self.size[0] * 0.5 + margin
            && d.dot(self.out()).abs() < self.size[2] * 0.5 + margin
    }

    /// A point `off` out from the front wall and `side` along it from the middle.
    fn before(&self, side: f64, off: f64) -> DVec3 {
        self.at + self.out() * (self.size[2] * 0.5 + off) + self.along() * side
    }

    fn key(&self) -> (i32, i32) {
        ((self.at.x * 3.0) as i32, (self.at.z * 3.0) as i32)
    }
}

/// How a city's streets are furnished.
pub(crate) struct Street<'a> {
    /// The kit style its pieces are built in.
    pub style: Style,
    /// One building in this many keeps a shop: a stall and a sign.
    pub shops: u32,
    /// One facing pair of houses in this many has a line across the lane between them.
    pub lines: u32,
    /// The widest lane a line is strung across, wall to wall.
    pub lane: f64,
    /// Where nothing may stand: the avenues, the waters, the squares.
    pub clear: &'a dyn Fn(DVec3) -> bool,
}

/// A kit piece for the street. Pieces that are alike share one mesh, so a city's thousands
/// of barrels and benches come in eight makes of each, and lengths go by the quarter metre.
fn piece(key: &str, style: Style, size: [f64; 3], flags: u32, seed: u32) -> KitPiece {
    let mut p = KitPiece::new(key, style);
    let long = if size[0] > 2.0 {
        (size[0] * 4.0).round() / 4.0
    } else {
        size[0]
    };
    p.size = [long as f32, size[1] as f32, size[2] as f32];
    p.flags = flags;
    p.seed = seed % 8;
    p
}

/// Whether `p` is free ground: off every building but `own`, and not where the street
/// keeps clear.
fn free(plots: &[Plot], own: usize, street: &Street, p: DVec3, margin: f64) -> bool {
    !(street.clear)(p)
        && plots
            .iter()
            .enumerate()
            .all(|(j, other)| j == own || !other.covers(p, margin))
}

/// What households leave before their doors, at the two ends of each front: doorstep
/// benches, barrels and crates, rain barrels, woodpiles, wash tubs, tubs with a bench round
/// them; and before one building in [`Street::shops`] a stall under an umbrella, a sign on
/// its post, and now and then a hand cart or a cook's stand. Returns how many it placed.
pub(crate) fn fronts(world: &mut World, plots: &[Plot], street: &Street) -> usize {
    let mut placed = 0;
    for (i, plot) in plots.iter().enumerate() {
        let [wide, _, _] = plot.size;
        if !(4.0..=30.0).contains(&wide) {
            continue;
        }
        let (a, b) = plot.key();
        let seed = hash(a, b, 71);
        let style = street.style;
        let mut put = |world: &mut World,
                       key: &str,
                       size: [f64; 3],
                       flags: u32,
                       at: DVec3,
                       yaw: f64,
                       salt: u32| {
            if free(plots, i, street, at, 0.35) {
                kit(
                    world,
                    piece(key, style, size, flags, seed.wrapping_add(salt)),
                    at,
                    yaw,
                );
                placed += 1;
            }
        };
        for (end, side) in [(0u32, -1.0), (1, 1.0)] {
            let roll = hash(a, b, 72 + end) % 14;
            let inset = 0.9 + 0.8 * unit(a, b, 74 + end);
            let s = side * (wide * 0.5 - inset);
            match roll {
                0 | 1 => put(
                    world,
                    "stoop",
                    [0.0; 3],
                    0,
                    plot.before(s, 0.36),
                    plot.yaw,
                    end,
                ),
                2 | 3 => {
                    // Barrels and a crate, stood close.
                    let n = 2 + (roll % 2) as usize + (seed % 2) as usize;
                    for k in 0..n {
                        let key = if k == n - 1 { "crate" } else { "barrel" };
                        let off = 0.45 + 0.7 * (k % 2) as f64 * unit(a, b, 80 + k as u32);
                        let at = plot.before(s - side * 0.72 * k as f64, off);
                        put(
                            world,
                            key,
                            [0.0; 3],
                            0,
                            at,
                            plot.yaw + unit(a, k as i32, 81) * PI,
                            10 + k as u32,
                        );
                    }
                }
                4 if wide > 7.0 => put(
                    world,
                    "tree_tub",
                    [0.0; 3],
                    0,
                    plot.before(s - side * 0.5, 1.5),
                    plot.yaw,
                    end,
                ),
                5 => put(
                    world,
                    "rain_barrel",
                    [0.0; 3],
                    seed % 2,
                    plot.before(side * (wide * 0.5 - 0.45), 0.42),
                    plot.yaw,
                    end,
                ),
                6 => put(
                    world,
                    "woodpile",
                    [0.0; 3],
                    0,
                    plot.before(s, 0.5),
                    plot.yaw,
                    end,
                ),
                7 => put(
                    world,
                    "wash_tub",
                    [0.0; 3],
                    0,
                    plot.before(s, 1.0),
                    plot.yaw,
                    end,
                ),
                8 => {
                    // Crates, two below and one on them.
                    for (k, (dx, up)) in [(0.0, 0.0), (0.78, 0.0), (0.36, 0.7)]
                        .into_iter()
                        .enumerate()
                    {
                        let at = plot.before(s - side * dx, 0.5) + DVec3::Y * up;
                        put(
                            world,
                            "crate",
                            [0.0; 3],
                            0,
                            at,
                            plot.yaw + 0.2 * unit(a, k as i32, 83),
                            20 + k as u32,
                        );
                    }
                }
                9 => put(
                    world,
                    "bench",
                    [0.0; 3],
                    0,
                    plot.before(s, 0.35),
                    plot.yaw,
                    end,
                ),
                _ => {}
            }
        }
        if wide >= 6.0 && seed.is_multiple_of(street.shops.max(1)) {
            // A shop: its sign at one corner, a stall before it with an umbrella over it.
            let corner = wide * 0.5 - 0.3;
            put(
                world,
                "shop_sign",
                [0.0; 3],
                engine_kit::pieces::street::SIGN_LANTERN,
                plot.before(-corner, 0.3),
                plot.yaw,
                30,
            );
            let at = plot.before(wide * 0.12, 1.5);
            put(world, "stall", [0.0; 3], 0, at, plot.yaw, 31);
            if seed.is_multiple_of(3) {
                put(
                    world,
                    "umbrella",
                    [2.6, 2.9, 2.6],
                    engine_kit::pieces::rain::UMBRELLA_UP,
                    plot.before(wide * 0.12 + 2.3, 1.4),
                    plot.yaw,
                    32,
                );
            }
        } else if wide > 8.0 && seed % 19 == 3 {
            put(
                world,
                "cart",
                [0.0; 3],
                0,
                plot.before(0.0, 2.1),
                plot.yaw + PI * 0.5 + 0.2,
                33,
            );
        } else if seed % 29 == 5 {
            put(
                world,
                "cook_stand",
                [0.0; 3],
                0,
                plot.before(wide * 0.2, 1.4),
                plot.yaw,
                34,
            );
        }
    }
    placed
}

/// The neighbour whose front begins where this one's ends, to its right as its piece's
/// length runs, and the gap between them.
fn neighbour(plots: &[Plot], i: usize) -> Option<(usize, f64)> {
    let plot = &plots[i];
    let mut best: Option<(usize, f64)> = None;
    for (j, other) in plots.iter().enumerate() {
        if j == i || (other.yaw - plot.yaw).sin().abs() > 0.35 || (other.yaw - plot.yaw).cos() < 0.0
        {
            continue;
        }
        let d = other.at - plot.at;
        let (run, off) = (d.dot(plot.along()), d.dot(plot.out()));
        let gap = run - (plot.size[0] + other.size[0]) * 0.5;
        if run > 0.0 && off.abs() < 5.0 && (d.y).abs() < 1.0 && best.is_none_or(|(_, g)| gap < g) {
            best = Some((j, gap));
        }
    }
    best
}

/// A yard wall across each gap between two neighbours, set a little back from their
/// fronts, with a gateway at one end, and something kept in the yard behind it: a
/// woodpile, a haycock, a stack of timber. Returns how many gaps it closed.
pub(crate) fn gaps(world: &mut World, plots: &[Plot], street: &Street) -> usize {
    let mut closed = 0;
    for i in 0..plots.len() {
        let Some((j, gap)) = neighbour(plots, i) else {
            continue;
        };
        if !(1.6..=9.0).contains(&gap) {
            continue;
        }
        let (plot, other) = (&plots[i], &plots[j]);
        let (a, b) = plot.key();
        let seed = hash(a, b, 91);
        let from = plot.before(plot.size[0] * 0.5, -0.5);
        let to = other.before(-other.size[0] * 0.5, -0.5);
        let mid = (from + to) * 0.5;
        if (street.clear)(mid) {
            continue;
        }
        let d = to - from;
        let len = d.length();
        let yaw = (-d.z).atan2(d.x);
        // A gateway a metre wide at one end or the other.
        let gate = if seed.is_multiple_of(2) { 1.0 } else { -1.0 };
        let wall = len - 1.1;
        if wall > 0.8 {
            let at = mid - d / len * (gate * 0.55);
            kit(
                world,
                piece("fence", street.style, [wall, 1.7, 0.0], 0, seed),
                at,
                yaw,
            );
        }
        // In the yard, against the wall's back.
        let inside = mid - plot.out() * 1.3;
        if gap > 2.6 && free(plots, i, street, inside, 0.2) {
            let key = ["woodpile", "hay", "timber_stack", "barrel"][(seed / 7 % 4) as usize];
            kit(
                world,
                piece(key, street.style, [0.0; 3], 0, seed),
                inside,
                plot.yaw + PI,
            );
        }
        closed += 1;
    }
    closed
}

/// Lines across the lanes between houses that face each other: washing on most, a string
/// of lanterns on one in three. Returns how many it strung.
pub(crate) fn lines(world: &mut World, plots: &[Plot], street: &Street) -> usize {
    let mut strung = 0;
    for (i, plot) in plots.iter().enumerate() {
        let (a, b) = plot.key();
        let seed = hash(a, b, 97);
        if !seed.is_multiple_of(street.lines.max(1)) || plot.size[1] < 5.0 {
            continue;
        }
        // The house across the lane: it looks back at this one from a few metres off.
        let across = plots.iter().enumerate().find(|(j, other)| {
            let d = other.at - plot.at;
            let wall_to_wall = d.dot(plot.out()) - (plot.size[2] + other.size[2]) * 0.5;
            *j != i
                && (other.yaw - plot.yaw).cos() < -0.8
                && (2.5..=street.lane).contains(&wall_to_wall)
                && d.dot(plot.along()).abs() < (plot.size[0] + other.size[0]) * 0.3
                && d.y.abs() < 1.0
                && other.size[1] >= 5.0
        });
        let Some((_, other)) = across else {
            continue;
        };
        let side = (unit(a, b, 98) - 0.5) * plot.size[0] * 0.5;
        let from = plot.before(side, 0.02);
        let reach = (other.at - from).dot(plot.out()) - other.size[2] * 0.5;
        let to = from + plot.out() * (reach - 0.02);
        let mid = (from + to) * 0.5;
        if (street.clear)(mid) {
            continue;
        }
        let height = (plot.size[1].min(other.size[1]) * 0.62).clamp(3.6, 7.5);
        let lanterns = (seed / 5).is_multiple_of(3);
        let flags = if lanterns { 2 } else { 1 };
        let d = to - from;
        kit(
            world,
            piece(
                "line",
                street.style,
                [reach, if lanterns { 0.5 } else { 0.35 }, 0.0],
                flags,
                seed,
            ),
            mid + DVec3::Y * height,
            (-d.z).atan2(d.x),
        );
        strung += 1;
    }
    strung
}

/// A knot of goods and gear round `at`, as a trader or a carter leaves them: crates in a
/// stack, barrels, a hand cart, a table under an umbrella, a brazier with a bench by it, hay
/// and firewood, a tree in a tub. `yaw` is the way it faces and `seed` picks which. Returns
/// how many pieces it placed.
pub(crate) fn clutter(world: &mut World, style: Style, at: DVec3, yaw: f64, seed: u32) -> usize {
    let out = DVec3::new(yaw.sin(), 0.0, yaw.cos());
    let along = DVec3::new(yaw.cos(), 0.0, -yaw.sin());
    let (a, b) = ((at.x * 2.0).round() as i32, (at.z * 2.0).round() as i32);
    let turn = |salt: u32| yaw + (unit(a, b, seed.wrapping_add(salt)) - 0.5) * 0.9;
    let mut placed = 0;
    let mut put = |world: &mut World, key: &str, flags: u32, p: DVec3, yaw: f64, salt: u32| {
        kit(
            world,
            piece(key, style, [0.0; 3], flags, seed.wrapping_add(salt)),
            p,
            yaw,
        );
        placed += 1;
    };
    match seed % 10 {
        0 | 1 => {
            // Crates, two on the ground and one on top.
            put(world, "crate", 0, at - along * 0.4, turn(1), 1);
            put(world, "crate", 0, at + along * 0.42, turn(2), 2);
            put(world, "crate", 0, at + DVec3::Y * 0.7, turn(3), 3);
            if seed % 10 == 1 {
                put(world, "barrel", 0, at + along * 1.2 + out * 0.2, turn(4), 4);
            }
        }
        2 | 3 => {
            put(world, "barrel", 0, at - along * 0.36, turn(1), 1);
            put(world, "barrel", 0, at + along * 0.36, turn(2), 2);
            put(world, "barrel", 0, at + out * 0.62, turn(3), 3);
            if seed % 10 == 3 {
                put(world, "crate", 0, at - along * 1.15, turn(4), 4);
            }
        }
        4 => {
            put(world, "cart", 0, at, turn(1), 1);
            put(world, "barrel", 0, at + along * 2.0 + out * 0.3, turn(2), 2);
        }
        5 => {
            put(world, "table", 0, at, yaw, 1);
            put(
                world,
                "umbrella",
                engine_kit::pieces::rain::UMBRELLA_UP,
                at - out * 0.75,
                turn(2),
                2,
            );
            put(world, "bench", 0, at + out * 0.95, yaw, 3);
        }
        6 => {
            put(world, "brazier", 0, at, turn(1), 1);
            put(world, "bench", 0, at + out * 1.5, yaw, 2);
            put(world, "bench", 0, at - along * 1.6, yaw + PI * 0.5, 3);
        }
        7 => {
            put(world, "hay", 0, at, turn(1), 1);
            put(world, "woodpile", 0, at + along * 2.3, yaw, 2);
        }
        8 => {
            put(world, "tree_tub", 1, at, turn(1), 1);
        }
        _ => {
            put(world, "cart", 0, at, turn(1), 1);
            put(world, "crate", 0, at - along * 2.1, turn(2), 2);
            put(
                world,
                "crate",
                0,
                at - along * 2.1 + DVec3::Y * 0.7,
                turn(3),
                3,
            );
            put(world, "hay", 0, at + out * 2.2, turn(4), 4);
        }
    }
    placed
}

/// One piece of street furniture (a zero in `size` is the catalogue's own measure).
#[allow(clippy::too_many_arguments)]
pub(crate) fn thing(
    world: &mut World,
    style: Style,
    key: &str,
    size: [f64; 3],
    flags: u32,
    at: DVec3,
    yaw: f64,
    seed: u32,
) -> usize {
    kit(world, piece(key, style, size, flags, seed), at, yaw);
    1
}

/// A string of lanterns (or, with `washing`, a clothesline) from a lamp post at `from` to
/// another at `to`.
pub(crate) fn strung(
    world: &mut World,
    style: Style,
    from: DVec3,
    to: DVec3,
    washing: bool,
    seed: u32,
) -> usize {
    let d = to - from;
    let reach = DVec3::new(d.x, 0.0, d.z).length();
    if !(2.0..=40.0).contains(&reach) {
        return 0;
    }
    let yaw = (-d.z).atan2(d.x);
    for (k, end) in [from, to].into_iter().enumerate() {
        kit(
            world,
            piece("lamp", style, [0.0; 3], 0, seed.wrapping_add(k as u32)),
            end,
            yaw,
        );
    }
    kit(
        world,
        piece(
            "line",
            style,
            [reach, (reach * 0.06).clamp(0.3, 0.9), d.y],
            if washing { 1 } else { 2 },
            seed,
        ),
        (from + to) * 0.5 + DVec3::Y * 2.75,
        yaw,
    );
    3
}

/// Whether this machine has the part set of the look `look` (`engine_kit::house`), from which
/// a city's common houses are merged. `CITY_HOUSES=models` says no for every look: the
/// cities are then built of whole models, as they were.
pub(crate) fn has_look(look: &str) -> bool {
    static THERE: std::sync::Mutex<Vec<(String, bool)>> = std::sync::Mutex::new(Vec::new());
    let mut there = THERE.lock().unwrap();
    if let Some((_, has)) = there.iter().find(|(l, _)| l == look) {
        return *has;
    }
    let has = std::env::var("CITY_HOUSES").as_deref() != Ok("models")
        && std::path::Path::new(&format!("assets/fetched/city/house/{look}.glb")).is_file();
    there.push((look.to_string(), has));
    has
}

/// The different houses of parts built so far, of every look: look, bays, floors, depth,
/// seed, flags.
static DESIGNS: std::sync::Mutex<std::collections::BTreeSet<(String, [u32; 5])>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// How many different houses of parts the look `look` has been asked for.
pub(crate) fn designs(look: &str) -> usize {
    DESIGNS
        .lock()
        .unwrap()
        .iter()
        .filter(|(l, _)| l == look)
        .count()
}

/// A house of parts of the look `look` for a plot `wide` across and `deepest` deep at most,
/// `floors` high, with `flags` of `engine_kit::house` laid on it (a shop, party walls, a flat
/// roof); `n` is the plot's own number. The piece, and its width, height to the ridge and
/// depth as it stands; `None` on a plot too shallow, or where the parts are not.
///
/// Every house that differs in anything is a mesh of its own, and a city has room for about
/// a hundred of those: so there are few sizes, and of each a shop, one with a balcony, a
/// hipped one and a plain one at most, in two cuts of the commoner sizes.
pub(crate) fn house_of_parts(
    look: &str,
    wide: f64,
    deepest: f64,
    floors: u32,
    flags: u32,
    n: i32,
) -> Option<(KitPiece, [f64; 3])> {
    if deepest < 5.0 || !has_look(look) {
        return None;
    }
    let bays = ((wide / 2.0).round() as u32).clamp(2, 5);
    let depth: u32 = if deepest >= 8.0 && (bays + floors).is_multiple_of(2) {
        8
    } else if deepest >= 7.0 && bays > 3 {
        7
    } else if deepest >= 6.0 {
        6
    } else {
        5
    };
    let roll = hash(n, bays as i32, 91) % 100;
    let mut flags = flags;
    let kind = if flags & house::SHOP != 0 {
        0
    } else if flags & house::FLAT != 0 {
        4
    } else if floors > 1 && roll < 30 {
        flags |= house::BALCONY;
        1
    } else if bays > 2 && roll > 84 {
        flags |= house::HIPPED;
        3
    } else {
        2
    };
    let twin = if floors > 3 || depth == 5 || bays == 2 {
        0
    } else {
        hash(n, 0, 92) % 2
    };
    let seed = 1 + kind + bays * 5 + floors * 23 + depth * 7 + twin * 61;
    DESIGNS
        .lock()
        .unwrap()
        .insert((look.to_string(), [bays, floors, depth, seed, flags]));
    let piece = KitPiece::new("house", Style::Stone)
        .look(look)
        .sized([bays as f32 * 2.0, floors as f32 * 3.0, depth as f32])
        .seed(seed)
        .flags(flags);
    let ridge = house::plan(&piece, &house::traits(&piece.look)).ridge as f64;
    Some((piece, [bays as f64 * 2.0, ridge, depth as f64]))
}

/// Houses of parts of the look `look` side by side along `length` metres, wall to wall, with
/// party walls between them: each one's piece, how far along the middle of its front is,
/// and its size. `choose` gives a house its floors and flags from its bays and a roll of a
/// hundred; `mirrored` says the row runs toward the houses' right hands (-X), not their
/// left. None where there is no room for a house, or the parts are not there.
pub(crate) fn row_of_parts(
    look: &str,
    length: f64,
    deepest: f64,
    n: i32,
    mirrored: bool,
    choose: &dyn Fn(u32, u32) -> (u32, u32),
) -> Vec<(KitPiece, f64, [f64; 3])> {
    let mut left = (length / 2.0).floor().max(0.0) as u32;
    if left < 2 || !has_look(look) {
        return Vec::new();
    }
    let mut bays = Vec::new();
    while left > 0 {
        let mut b = (2 + hash(n, bays.len() as i32, 71) % 4).min(left);
        if left - b == 1 {
            b = if b < 5 { b + 1 } else { b - 1 };
        }
        bays.push(b);
        left -= b;
    }
    let total: u32 = bays.iter().sum();
    let mut along = (length - total as f64 * 2.0) * 0.5;
    let (next, before) = if mirrored {
        (house::PARTY_RIGHT, house::PARTY_LEFT)
    } else {
        (house::PARTY_LEFT, house::PARTY_RIGHT)
    };
    let mut row = Vec::new();
    for (i, &b) in bays.iter().enumerate() {
        let m = n.wrapping_mul(7).wrapping_add(i as i32);
        let (floors, mut flags) = choose(b, hash(m, 0, 72) % 100);
        if i + 1 < bays.len() {
            flags |= next;
        }
        if i > 0 {
            flags |= before;
        }
        let Some((piece, size)) = house_of_parts(look, b as f64 * 2.0, deepest, floors, flags, m)
        else {
            return Vec::new();
        };
        row.push((piece, along + b as f64, size));
        along += b as f64 * 2.0;
    }
    row
}
