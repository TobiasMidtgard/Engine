//! "Dress it": one click puts round a house what people leave about one.
//!
//! [`dressing`] plans it, pure: for each side of the ground floor what suits it (a doorstep
//! bench under a window, a wash tub, firewood or eel pots along a blank wall, a sign by a
//! shop's door), kept out of the ways in, off what already stands there and off whatever is
//! not flat ground. [`dress`] asks the scene for the ground and the eaves, hangs rain chains
//! and gutters from them, and puts it all under the building in one undo step. Pressed
//! again, it takes its own things away and lays the house out another way; what somebody
//! put there by hand stays.

use std::collections::HashMap;

use engine::core::math::{DVec3, Quat, Vec3};
use engine::core::prelude::*;
use engine::world::BuildingUse;
use engine_kit::pieces::{rain, street};
use engine_kit::{KitPiece, Style};

use crate::editor::{self, Editor};
use crate::kit::{self, CELL};
use crate::town::{self, Placed};
use crate::undo::Command;

/// From the middle of a wall to clear of its footing.
const WALL: f64 = 0.3;
/// Half a doorway's width that stays open, and how far out from it.
const DOORWAY: (f64, f64) = (0.8, 2.2);
/// The same before a shop front: people stand along its whole counter.
const COUNTER: (f64, f64) = (1.7, 1.5);
/// How uneven the ground under a thing may be, meters.
const FLAT: f64 = 0.14;

/// How much a click leaves about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Much {
    Little,
    #[default]
    LivedIn,
    Lot,
}

impl Much {
    pub const ALL: [Much; 3] = [Much::Little, Much::LivedIn, Much::Lot];

    pub fn label(self) -> &'static str {
        match self {
            Much::Little => "A little",
            Much::LivedIn => "Lived in",
            Much::Lot => "A lot",
        }
    }

    /// Sides in a hundred that get something, and most things a side gets.
    fn share(self) -> (u32, usize) {
        match self {
            Much::Little => (45, 1),
            Much::LivedIn => (80, 2),
            Much::Lot => (100, 3),
        }
    }
}

/// What "Dress it" put round each building this session, and which arrangement it was.
#[derive(Debug, Default)]
pub struct Dressed {
    pub much: Much,
    by: HashMap<Entity, (Vec<Entity>, u32)>,
}

/// One side of the ground floor, 4 m of it: the wall piece on it, its middle on the ground
/// and the turn that faces out, in the building's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Side {
    pub key: &'static str,
    pub at: DVec3,
    pub yaw: f64,
}

impl Side {
    fn out(&self) -> DVec3 {
        DVec3::new(self.yaw.sin(), 0.0, self.yaw.cos())
    }

    /// A point `along` it (to the right, seen from inside) and `out` from the wall's middle.
    fn point(&self, along: f64, out: f64) -> DVec3 {
        let o = self.out();
        self.at + DVec3::new(o.z, 0.0, -o.x) * along + o * out
    }

    /// The box, in x and z, from `along - half` to `along + half` and `from` to `to` out.
    fn patch(&self, along: f64, half: f64, from: f64, to: f64) -> Patch {
        let (a, b) = (self.point(along - half, from), self.point(along + half, to));
        Patch {
            low: a.min(b),
            high: a.max(b),
        }
    }
}

/// A box on the ground, along the building's own axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Patch {
    pub low: DVec3,
    pub high: DVec3,
}

impl Patch {
    pub fn round(at: DVec3, r: f64) -> Patch {
        let r = DVec3::new(r, 0.0, r);
        Patch {
            low: at - r,
            high: at + r,
        }
    }

    pub fn meets(&self, o: &Patch) -> bool {
        self.low.x < o.high.x
            && o.low.x < self.high.x
            && self.low.z < o.high.z
            && o.low.z < self.high.z
    }
}

/// What is dressed: its ground floor's sides, what is in the way, and what it is.
#[derive(Debug, Clone)]
pub struct Lot {
    pub sides: Vec<Side>,
    /// The ground floor's own cells, and what stands about already.
    pub taken: Vec<Patch>,
    pub style: Style,
    pub use_: BuildingUse,
    pub much: Much,
    pub seed: u32,
}

/// A thing put by a wall: its piece and own size, how it stands (its middle out from the
/// wall's face, its half size along the wall and out from it), and whether it is low enough
/// to stand under a window.
#[derive(Debug, Clone)]
struct Thing {
    piece: KitPiece,
    half: (f64, f64),
    low: bool,
}

fn hash(a: u32, b: u32, c: u32) -> u32 {
    let mut h = a
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(b.wrapping_mul(0x85eb_ca77))
        .wrapping_add(c.wrapping_mul(0xc2b2_ae3d));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// A thing of `key` for a house of `style`, rolled with `h`.
fn thing(key: &str, style: Style, h: u32) -> Thing {
    // (A layout and one of the 25 colours: `KitPiece::seed`.)
    let seed = h % 5 + 25 * ((h >> 8) % 4);
    let piece = KitPiece::new(key, style).seed(seed);
    let (piece, half, low) = match key {
        "stoop" => (piece, (0.95, 0.32), true),
        "wash_tub" => (piece, (0.95, 0.6), true),
        "barrel" => (piece, (0.34, 0.34), true),
        "crate" => (piece, (0.4, 0.4), true),
        "umbrella" => (piece.flags(rain::UMBRELLA_SHUT), (0.2, 0.2), true),
        "timber_stack" if h & 0x1000 != 0 => (piece.flags(street::SAWHORSE), (1.7, 0.95), true),
        "timber_stack" => (piece, (1.7, 0.5), true),
        "bench" => (piece, (0.85, 0.25), true),
        "eel_pots" => (piece, (0.95, 0.55), false),
        "net_rack" => (piece, (1.7, 0.55), false),
        "woodpile" => (piece, (1.05, 0.45), false),
        "hay" => (piece, (0.85, 0.55), true),
        "cart" => (piece, (1.45, 0.8), false),
        "shop_sign" => (piece.flags(street::SIGN_LANTERN), (0.15, 0.6), false),
        _ => (piece, (0.35, 0.35), false),
    };
    Thing { piece, half, low }
}

/// What stands along the walls of a building of this use and style, likeliest first.
fn goods(use_: &BuildingUse, style: Style) -> Vec<&'static str> {
    use BuildingUse as U;
    let vantress = style == Style::Lacquer;
    let mut out = match use_ {
        U::Workshop => vec![
            "timber_stack",
            "crate",
            "cart",
            "barrel",
            "timber_stack",
            "wash_tub",
        ],
        U::Shop | U::Store => vec!["crate", "barrel", "cart", "crate", "stoop"],
        U::Tavern => vec!["barrel", "bench", "barrel", "crate", "woodpile", "stoop"],
        U::Farm => vec!["hay", "cart", "woodpile", "barrel", "stoop", "hay"],
        U::Barracks => vec!["barrel", "crate", "bench", "woodpile"],
        U::Shrine => vec!["stoop"],
        _ => vec!["stoop", "wash_tub", "woodpile", "barrel", "crate", "stoop"],
    };
    if vantress && !matches!(use_, U::Shrine | U::Barracks) {
        out.push("eel_pots");
        out.push("net_rack");
    }
    out
}

/// Where everything goes, in the building's frame. `ground` tells how high the ground (or
/// the deck) lies at a point, `None` over water or where something else stands.
pub fn dressing(
    lot: &Lot,
    ground: &mut dyn FnMut(DVec3) -> Option<f64>,
) -> Vec<(KitPiece, Transform)> {
    let mut out: Vec<(KitPiece, Transform)> = Vec::new();
    // The ways in stay open.
    let mut taken = lot.taken.clone();
    for s in &lot.sides {
        match s.key {
            "door" | "arch" => taken.push(s.patch(0.0, DOORWAY.0, 0.0, DOORWAY.1)),
            "shop" => taken.push(s.patch(0.0, COUNTER.0, 0.0, COUNTER.1)),
            _ => {}
        }
    }
    let mut put = |out: &mut Vec<(KitPiece, Transform)>,
                   s: &Side,
                   t: &Thing,
                   along: f64,
                   back: f64,
                   turn: f64|
     -> bool {
        let patch = s.patch(along, t.half.0, back, back + 2.0 * t.half.1);
        if taken.iter().any(|o| o.meets(&patch)) {
            return false;
        }
        let at = s.point(along, back + t.half.1);
        let Some(y) = ground(at) else { return false };
        let flat = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .into_iter()
            .all(|(a, b)| {
                let p = s.point(along + a * t.half.0, back + t.half.1 * (1.0 + b));
                ground(p).is_some_and(|g| (g - y).abs() < FLAT)
            });
        if !flat || y.abs() > 0.6 {
            return false;
        }
        taken.push(patch);
        let rotation = Quat::from_rotation_y((s.yaw + turn) as f32);
        out.push((
            t.piece.clone(),
            Transform::from_translation(at.with_y(y)).with_rotation(rotation),
        ));
        true
    };
    let trade = matches!(
        lot.use_,
        BuildingUse::Shop | BuildingUse::Tavern | BuildingUse::Workshop
    );
    // By the doors first: the sign of a trade, the umbrellas in their jar, a barrel.
    let mut signed = false;
    for (k, s) in lot.sides.iter().enumerate() {
        let h = hash(lot.seed, k as u32, 1);
        let side = if h & 1 == 0 { 1.0 } else { -1.0 };
        match s.key {
            "door" | "shop" => {
                if trade && !signed {
                    let sign = thing("shop_sign", lot.style, h >> 4);
                    let along = if s.key == "shop" { 1.95 } else { 1.3 };
                    signed = put(&mut out, s, &sign, side * along, WALL, 0.0)
                        || put(&mut out, s, &sign, -side * along, WALL, 0.0);
                }
                if s.key == "door" && h >> 8 & 3 != 0 {
                    let jar = thing("umbrella", lot.style, h >> 10);
                    let _ = put(&mut out, s, &jar, -side * 1.05, WALL, 0.0)
                        || put(&mut out, s, &jar, side * 1.05, WALL, 0.0);
                }
            }
            _ => {}
        }
    }
    // Then the walls between them, each with what suits it.
    let goods = goods(&lot.use_, lot.style);
    let (share, most) = lot.much.share();
    let mut last: [&str; 2] = [""; 2];
    for (k, s) in lot.sides.iter().enumerate() {
        let k = k as u32;
        if hash(lot.seed, k, 2) % 100 >= share || matches!(s.key, "half" | "balcony") {
            continue;
        }
        let window = s.key == "window";
        let mut here = 0;
        for tries in 0..14 {
            if here == most {
                break;
            }
            let h = hash(lot.seed, k, 10 + tries);
            // The likelier things come first in the list.
            let n = goods.len() as f32;
            let r = (h & 0xffff) as f32 / 65536.0;
            let key = goods[((r * r * 0.7 + r * 0.3) * n) as usize % goods.len()];
            // A house does not have the same thing on two walls running.
            if last.contains(&key) && !matches!(key, "barrel" | "crate") {
                continue;
            }
            // Later things are the small ones that fill the gaps.
            if here > 0 && !matches!(key, "barrel" | "crate" | "stoop") {
                continue;
            }
            let t = thing(key, lot.style, h >> 7);
            if window && !t.low {
                continue;
            }
            let room = (2.0 - t.half.0).max(0.0);
            let along = ((h >> 16 & 0xff) as f64 / 127.5 - 1.0) * room;
            // Nothing stands quite straight.
            let askew = match key {
                "stoop" | "woodpile" | "shop_sign" => 0.0,
                "barrel" | "crate" => ((h >> 20) % 100) as f64 / 100.0 * 1.2 - 0.6,
                _ => ((h >> 20) % 100) as f64 / 100.0 * 0.16 - 0.08,
            };
            let gap = 0.02 + ((h >> 24) % 10) as f64 * 0.008;
            if put(&mut out, s, &t, along, WALL + gap, askew) {
                here += 1;
                last = [last[1], key];
                // Barrels and crates come in twos.
                if matches!(key, "barrel" | "crate") && lot.much != Much::Little {
                    let next = thing(
                        if h >> 28 & 1 == 0 { "barrel" } else { "crate" },
                        lot.style,
                        h >> 11,
                    );
                    let step = t.half.0 + next.half.0 + 0.03;
                    let _ = put(&mut out, s, &next, along + step, WALL + gap, askew * 0.4)
                        || put(&mut out, s, &next, along - step, WALL + gap, askew * 0.4);
                }
            }
        }
    }
    out
}

/// The sides of a building's ground floor, going round it, with the wall piece on each.
pub fn sides(placed: &[Placed]) -> Vec<Side> {
    let floors = town::floors(placed);
    let Some(cells) = floors.get(&0) else {
        return Vec::new();
    };
    town::perimeter(cells)
        .into_iter()
        .filter_map(|(at, yaw)| {
            let wall = placed.iter().find(|p| {
                p.level() == 0
                    && matches!(p.piece.snap, kit::Snap::Edge)
                    && (p.local.translation.with_y(0.0) - at).length() < 0.05
                    && matches!(
                        p.piece.key,
                        "wall" | "door" | "window" | "shop" | "balcony" | "arch" | "half"
                    )
            })?;
            Some(Side {
                key: wall.piece.key,
                at,
                yaw,
            })
        })
        .collect()
}

/// What of a building stands in the way on the ground: its floors, and the free pieces put
/// about it by hand.
fn in_the_way(placed: &[Placed]) -> Vec<Patch> {
    let floors = town::floors(placed);
    let mut out: Vec<Patch> = floors
        .get(&0)
        .into_iter()
        .flatten()
        .map(|&(x, z)| {
            let low = DVec3::new(x as f64 * CELL, 0.0, z as f64 * CELL);
            Patch {
                low,
                high: low + DVec3::new(CELL, 0.0, CELL),
            }
        })
        .collect();
    for p in placed {
        if p.level() == 0 && !matches!(p.piece.snap, kit::Snap::Edge | kit::Snap::Cell) {
            let s = p.piece.size;
            let r = 0.5 * (s[0].max(0.3).hypot(s[2].max(0.3))) as f64;
            out.push(Patch::round(p.local.translation, r.min(2.0)));
        } else if p.piece.key == "porch" {
            out.push(Patch::round(p.local.translation, 1.9));
        }
    }
    out
}

/// Dresses building `b`: takes away what it put there before, plans another arrangement and
/// puts it down, all one undo step. Returns how many things stand there now.
pub fn dress(world: &mut World, editor: &mut Editor, b: Entity) -> usize {
    let mut commands = Vec::new();
    let (before, roll) = editor.build.dressed.by.remove(&b).unwrap_or_default();
    for e in before {
        // (Undone since, or taken out by hand: gone.)
        if world.get::<ChildOf>(e).is_some_and(|c| c.parent() == b) {
            commands.push(town::despawn_piece(world, e));
        }
    }
    let placed = town::pieces(world, Some(b));
    let sides = sides(&placed);
    let t = editor::now(world);
    let name = crate::scene_ops::label(world, b);
    if sides.is_empty() {
        editor.info(
            t,
            format!("{name} has no walls on the ground floor to dress yet"),
        );
        return 0;
    }
    let base = town::building_seed(world, Some(b));
    let lot = Lot {
        style: town::wall_style(world, &placed, 0),
        use_: world
            .get::<engine::world::Building>(b)
            .map_or(BuildingUse::Home, |x| x.use_.clone()),
        much: editor.build.dressed.much,
        seed: hash(base, roll, 7),
        taken: in_the_way(&placed),
        sides,
    };
    let f = town::frame(world, b);
    let mut wanted = eaves(world, f, &lot, b);
    let mut full = lot.clone();
    for (piece, at) in &wanted {
        if piece.piece == "rain_barrel" || piece.piece == "rain_chain" {
            full.taken.push(Patch::round(at.translation, 0.42));
        }
    }
    let mut ground = |p: DVec3| {
        let above = town::to_world(f, Transform::from_translation(p + DVec3::Y * 2.0));
        let hit =
            crate::picking::pick_surface(world, above.translation, Vec3::NEG_Y, 4.0, &|_| false)?;
        Some(town::to_local(f, hit).y)
    };
    wanted.extend(dressing(&full, &mut ground));
    let mut put = Vec::new();
    for (piece, at) in &wanted {
        let (e, cmd) = town::spawn_kit(world, piece, *at, Some(b));
        commands.push(cmd);
        put.push(e);
    }
    let n = put.len();
    editor.build.dressed.by.insert(b, (put, roll + 1));
    if commands.is_empty() {
        editor.info(
            t,
            format!("No room round {name}: everything about it is taken"),
        );
        return 0;
    }
    editor
        .history
        .record(world, Command::Group(format!("Dress {name}"), commands), t);
    editor.info(
        t,
        format!(
            "Dressed {name}: {n} thing{} round it. Press again for another arrangement",
            if n == 1 { "" } else { "s" }
        ),
    );
    n
}

/// Rain chains from the building's eaves into barrels, with a gutter along a straight one:
/// found by looking down on the roof along each outside corner.
fn eaves(
    world: &mut World,
    f: (DVec3, engine::core::math::DQuat),
    lot: &Lot,
    b: Entity,
) -> Vec<(KitPiece, Transform)> {
    let most = match lot.much {
        Much::Little => 1,
        Much::LivedIn => 2,
        Much::Lot => 4,
    };
    let mut out: Vec<(KitPiece, Transform)> = Vec::new();
    // (Castle roofs are flat behind battlements and drain inside.)
    if lot.style == Style::Castle {
        return out;
    }
    let mut chains = 0;
    let n = lot.sides.len();
    let start = hash(lot.seed, 0, 3) as usize;
    for k in 0..n {
        if chains == most {
            break;
        }
        let k = (start + k * 5) % n.max(1);
        let s = lot.sides[k];
        let h = hash(lot.seed, k as u32, 4);
        for end in [1.0, -1.0] {
            // The end of its wall, not in the middle of a run or an inside corner.
            let tip = s.point(end * 2.0, 0.0);
            let goes_on = lot.sides.iter().any(|o| {
                o.at.distance(s.at) > 0.1
                    && (o.yaw - s.yaw).abs() < 0.01
                    && [1.0, -1.0]
                        .into_iter()
                        .any(|e| o.point(e * 2.0, 0.0).distance(tip) < 0.05)
            });
            if goes_on || chains == most {
                continue;
            }
            let along = end * 1.62;
            let foot = s.point(along, WALL + 0.36);
            if lot.taken.iter().any(|t| t.meets(&Patch::round(foot, 0.36)))
                || (s.key == "door" || s.key == "shop") && lot.much != Much::Lot
            {
                continue;
            }
            let high = town::to_world(
                f,
                Transform::from_translation(s.point(along, 0.1) + DVec3::Y * 40.0),
            )
            .translation;
            let own = |e: Entity| e == b;
            let Some(roof) = crate::picking::pick_surface(world, high, Vec3::NEG_Y, 60.0, &own)
            else {
                continue;
            };
            let eye = roof
                + town::to_world(f, Transform::from_translation(s.at + s.out() * 30.0)).translation
                - town::to_world(f, Transform::from_translation(s.at)).translation;
            let Some((edge, under)) = town::eave(world, roof, eye, &|_| false) else {
                continue;
            };
            // An eave, that the water runs toward: not a gable's edge.
            let (edge, under) = (town::to_local(f, edge), town::to_local(f, under));
            if town::to_local(f, roof).y - edge.y < 0.05 || under.y.abs() > 0.4 {
                continue;
            }
            let long = edge.y - under.y - rain::BARREL_BRIM as f64;
            if !(1.2..14.0).contains(&long) {
                continue;
            }
            let seed = h % 5 + 25 * ((h >> 8) % 3);
            // Along a straight eave a gutter brings it the water of the whole wall.
            let run = lot
                .sides
                .iter()
                .filter(|o| {
                    (o.yaw - s.yaw).abs() < 0.01
                        && (o.at - s.at).dot(s.out()).abs() < 0.05
                        && (o.at - s.at).dot(s.point(-end, 0.0) - s.at) >= -0.05
                })
                .count();
            let drop = if h >> 12 & 3 != 0 {
                let len = (run as f64 * CELL - 0.8).min(7.0) as f32;
                let back = s.point(-end, 0.0) - s.at;
                let gutter = KitPiece::new("rain_gutter", lot.style)
                    .sized([len, 0.0, 0.0])
                    .seed(seed);
                out.push((
                    gutter,
                    Transform::from_translation(edge + s.out() * 0.02)
                        .with_rotation(Quat::from_rotation_y(back.z.atan2(-back.x) as f32)),
                ));
                rain::gutter_drop(len) as f64
            } else {
                0.0
            };
            let chain = KitPiece::new("rain_chain", lot.style)
                .sized([0.0, (long - drop) as f32, 0.0])
                .seed(seed);
            out.push((
                chain,
                Transform::from_translation(under + DVec3::Y * rain::BARREL_BRIM as f64),
            ));
            let barrel =
                KitPiece::new("rain_barrel", lot.style)
                    .seed(seed)
                    .flags(if h >> 16 & 1 == 0 {
                        rain::BARREL_LID
                    } else {
                        0
                    });
            out.push((
                barrel,
                Transform::from_translation(under)
                    .with_rotation(Quat::from_rotation_y(s.yaw as f32)),
            ));
            chains += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn house(use_: BuildingUse, style: Style, much: Much, seed: u32) -> Lot {
        // Three cells by two: a door in the middle of the front, windows about it.
        let cells: Vec<(i32, i32)> = (0..3).flat_map(|x| (0..2).map(move |z| (x, z))).collect();
        let sides: Vec<Side> = town::perimeter(&cells)
            .into_iter()
            .enumerate()
            .map(|(k, (at, yaw))| Side {
                key: match (at.x.round() as i32, at.z.round() as i32) {
                    (6, 8) => "door",
                    _ if k % 2 == 0 => "window",
                    _ => "wall",
                },
                at,
                yaw,
            })
            .collect();
        Lot {
            sides,
            taken: vec![Patch {
                low: DVec3::ZERO,
                high: DVec3::new(12.0, 0.0, 8.0),
            }],
            style,
            use_,
            much,
            seed,
        }
    }

    /// Every use, style and amount: nothing before the door, nothing inside the walls,
    /// nothing in anything else, and more of it the more is asked for.
    #[test]
    fn a_dressed_house_can_still_be_walked_into() {
        use BuildingUse as U;
        for use_ in [U::Home, U::Shop, U::Tavern, U::Workshop, U::Farm, U::Store] {
            for style in [Style::Timber, Style::Stone, Style::Lacquer] {
                let mut count = [0; 3];
                for (m, much) in Much::ALL.into_iter().enumerate() {
                    for seed in 0..40 {
                        let lot = house(use_.clone(), style, much, seed);
                        let things = dressing(&lot, &mut |_| Some(0.0));
                        count[m] += things.len();
                        let door = lot.sides.iter().find(|s| s.key == "door");
                        for (piece, at) in &things {
                            let p = at.translation;
                            assert!(
                                p.x < -0.1 || p.x > 12.1 || p.z < -0.1 || p.z > 8.1,
                                "{} at {p:?} is in the house",
                                piece.piece
                            );
                            let door = door.map(|s| s.patch(0.0, 0.6, 0.0, 2.0));
                            assert!(
                                door.is_none_or(|d| !d.meets(&Patch::round(p, 0.1))),
                                "{} at {p:?} stands before the door",
                                piece.piece
                            );
                        }
                        for (i, a) in things.iter().enumerate() {
                            for b in &things[i + 1..] {
                                assert!(
                                    a.1.translation.distance(b.1.translation) > 0.3,
                                    "{} in {}",
                                    a.0.piece,
                                    b.0.piece
                                );
                            }
                        }
                    }
                }
                println!("{use_:?} {style:?}: {count:?} things on 40 houses");
                assert!(count[0] >= 40 && count[0] < count[1] && count[1] < count[2]);
            }
        }
    }

    /// Nothing is put over water, on a step or on what already stands there.
    #[test]
    fn a_house_at_the_edge_of_its_raft_keeps_its_things_aboard() {
        for seed in 0..60 {
            let lot = house(BuildingUse::Home, Style::Lacquer, Much::Lot, seed);
            // The deck ends 0.9 m behind the back wall and beside the west one.
            let mut deck = |p: DVec3| (p.z > -0.9 && p.x > -0.9).then_some(0.0);
            for (piece, at) in dressing(&lot, &mut deck) {
                let p = at.translation;
                assert!(p.z > -0.9 && p.x > -0.9, "{} at {p:?}", piece.piece);
            }
            // A step 0.3 m up along the front: nothing stands half on it.
            let mut step = |p: DVec3| Some(if p.z > 8.6 { 0.3 } else { 0.0 });
            for (piece, at) in dressing(&lot, &mut step) {
                let p = at.translation;
                let deep = 0.2;
                assert!(
                    (p.z - 8.6).abs() > deep || p.x < 0.0 || p.x > 12.0,
                    "{} at {p:?}",
                    piece.piece
                );
            }
        }
    }

    /// The same roll gives the same house, the next one another.
    #[test]
    fn another_press_is_another_arrangement() {
        let lay = |seed| {
            dressing(
                &house(BuildingUse::Home, Style::Timber, Much::LivedIn, seed),
                &mut |_| Some(0.0),
            )
            .iter()
            .map(|(p, at)| {
                (
                    p.piece.clone(),
                    at.translation.to_array().map(|v| (v * 100.0) as i64),
                )
            })
            .collect::<Vec<_>>()
        };
        assert_eq!(lay(3), lay(3));
        assert_ne!(lay(3), lay(4));
    }
}
