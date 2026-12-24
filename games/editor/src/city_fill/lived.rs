//! What shows that people live in a city's houses of parts: washing, ladders and ivy on their
//! bare walls, long galleries on their fronts with stairs outside that go up to them, and
//! pigeon lofts, casks and terraces on their roofs. The houses are found in the world by their
//! kit piece, so any script that has built its streets can ask for it, and nothing goes where
//! something stands already.

use engine::prelude::*;
use engine_kit::house::{self, Space};
use engine_kit::pieces::aloft::{KINDS, LOFT, PATCH, PIPE};
use engine_kit::{Cover, KitPiece};

use super::Plot;
use crate::shots_arena_city::{hash, unit};
use crate::shots_kit::kit;

/// How thickly a city's houses are lived in, each in a hundred.
pub(crate) struct Living<'a> {
    /// Of the bare bays of a front, how many have something on them.
    pub walls: u32,
    /// Of the houses with room for a long gallery, how many have one.
    pub galleries: u32,
    /// Of the places on a roof, how many are taken.
    pub roofs: u32,
    /// Of the stretches at the foot of a front, how many have something standing on them.
    pub steps: u32,
    /// The covering of a gallery's own roof.
    pub cover: Cover,
    /// No pigeon lofts, stove pipes or patched leaks: a city that is particular.
    pub neat: bool,
    /// Where nothing may stand on the ground: the stairs, the waters.
    pub clear: &'a dyn Fn(DVec3) -> bool,
}

/// What [`lived_in`] placed.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Lived {
    pub walls: usize,
    pub galleries: usize,
    pub stairs: usize,
    pub roofs: usize,
    pub steps: usize,
}

/// A thing in the house's own frame, in the world: where it stands and the way it faces.
fn stands(at: DVec3, yaw: f64, own: &Transform) -> (DVec3, f64) {
    let ahead = own.rotation * Vec3::Z;
    (
        at + DQuat::from_rotation_y(yaw) * own.translation,
        yaw + (ahead.x as f64).atan2(ahead.z as f64),
    )
}

/// The way something turned by `rotation` about the vertical faces.
fn heading(rotation: Quat) -> f64 {
    let ahead = rotation * Vec3::Z;
    (ahead.x as f64).atan2(ahead.z as f64)
}

/// The longest thing in a street that can be in a gallery's way, meters: what is longer is the
/// ground, a wall of the city or a terrace.
const LONGEST: f32 = 7.0;

/// Whether two spaces are near enough to be worth a look.
fn near(a: &Space, b: &Space) -> bool {
    let reach = a.half[0].hypot(a.half[1]) + b.half[0].hypot(b.half[1]);
    (a.at - b.at).with_y(0.0).length_squared() < reach * reach
}

/// Dresses every house of parts in the world. `plots` are all the city's buildings, for what
/// stands beside a house. `CITY_LIVED=off` leaves them bare, for a picture of before.
pub(crate) fn lived_in(world: &mut World, plots: &[Plot], living: &Living) -> Lived {
    let mut count = Lived::default();
    if std::env::var("CITY_LIVED").as_deref() == Ok("off") {
        return count;
    }
    let mut homes: Vec<(KitPiece, DVec3, f64)> = Vec::new();
    let mut taken: Vec<Space> = Vec::new();
    let mut pieces = world.query_filtered::<(&KitPiece, &Transform), Without<ChildOf>>();
    for (piece, t) in pieces.iter(world) {
        let (at, yaw) = (t.translation, heading(t.rotation));
        if piece.piece == "house" {
            homes.push((piece.clone(), at, yaw));
            continue;
        }
        let size = piece.size();
        let strung = piece.piece == "line";
        if strung || size.x.max(size.z) <= LONGEST {
            // (A line sags, and washing hangs under it.)
            let under = if strung { 1.6 } else { 0.0 };
            taken.push(Space {
                at: at - DVec3::Y * under,
                yaw,
                half: [size.x as f64 * 0.5, (size.z as f64 * 0.5).max(0.1)],
                tall: size.y as f64 + under,
            });
        }
    }
    // (The query's order is the world's; the dice are the house's own, by where it stands.)
    let built: Vec<Space> = plots
        .iter()
        .map(|p| Space {
            at: p.at,
            yaw: p.yaw,
            half: [p.size[0] * 0.5, p.size[2] * 0.5],
            tall: p.size[1],
        })
        .collect();
    for (piece, at, yaw) in homes {
        let key = ((at.x * 3.0).round() as i32, (at.z * 3.0).round() as i32);
        let dice = |salt: u32| move |k: u32| hash(key.0, key.1, salt + k) >> 4;
        let roll = dice(400);
        let plan = house::plan(&piece, &house::traits(&piece.look));
        let gallery = (roll(0) % 100 < living.galleries)
            .then(|| {
                let fits = |g: &house::Gallery| {
                    g.spaces(at, yaw).iter().all(|space| {
                        let grounded = space.at.y < at.y + 0.5;
                        !(grounded && (living.clear)(space.at))
                            && !taken.iter().any(|t| near(t, space) && t.meets(space))
                            && !built.iter().any(|b| {
                                let own = (b.at - at).with_y(0.0).length() < 1.0;
                                !own && near(b, space) && b.meets(space)
                            })
                    })
                };
                house::galleries(&plan, living.cover, dice(420))
                    .into_iter()
                    .find(fits)
            })
            .flatten();
        if let Some(gallery) = &gallery {
            count.galleries += 1;
            count.stairs += usize::from(gallery.pieces.len() > 1);
            taken.extend(gallery.spaces(at, yaw));
            for (piece, own) in &gallery.pieces {
                let (at, yaw) = stands(at, yaw, own);
                kit(world, piece.clone(), at, yaw);
            }
        }
        // (A plot can be a whole row, this house one of it.)
        let holds = |b: &Space| {
            let own = DQuat::from_rotation_y(-b.yaw) * (at - b.at);
            own.x.abs() < b.half[0] && own.z.abs() < b.half[1]
        };
        let mut hung = house::hangings(&plan, living.walls, dice(500));
        hung.retain(|(_, own)| gallery.as_ref().is_none_or(|g| !g.hides(own)));
        for (piece, own) in house::doorsteps(&plan, living.steps, living.neat, &hung, dice(900)) {
            // (Along the street only: what is behind a house may be the edge of its terrace.)
            if (own.rotation * Vec3::Z).z < 0.5 {
                continue;
            }
            let (at, yaw) = stands(at, yaw, &own);
            let size = piece.size();
            let space = Space {
                at,
                yaw,
                half: [size.x as f64 * 0.5, size.z as f64 * 0.5],
                tall: size.y as f64,
            };
            let meets = |t: &Space| near(t, &space) && t.meets(&space);
            if (living.clear)(at)
                || taken.iter().any(meets)
                || built.iter().any(|b| !holds(b) && meets(b))
            {
                continue;
            }
            taken.push(space);
            kit(world, piece, at, yaw);
            count.steps += 1;
        }
        for (piece, own) in hung {
            let (at, yaw) = stands(at, yaw, &own);
            kit(world, piece, at, yaw);
            count.walls += 1;
        }
        for (piece, own) in house::toppings(&plan, living.roofs, dice(700)) {
            if living.neat && matches!(piece.seed % KINDS, LOFT | PATCH | PIPE) {
                continue;
            }
            let (at, yaw) = stands(at, yaw, &own);
            let (half, tall) = house::takes(piece.seed);
            let space = Space {
                at,
                yaw,
                half: half.map(f64::from),
                tall: tall as f64,
            };
            if taken.iter().any(|t| near(t, &space) && t.meets(&space)) {
                continue;
            }
            kit(world, piece, at, yaw);
            count.roofs += 1;
        }
    }
    count
}

impl std::fmt::Display for Lived {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} things on the walls, {} galleries ({} with a stair), {} things on the roofs, {} at the doors",
            self.walls, self.galleries, self.stairs, self.roofs, self.steps
        )
    }
}

/// What a market stall (the generated `market_stall` in any cloth, unscaled) sells: trays on its
/// counter and a row of the same trade's goods on the ledge behind the seller. `at` and `yaw`
/// are the stall's own; `seed` picks one of the five trades.
pub(crate) fn wares(world: &mut World, style: engine_kit::Style, at: DVec3, yaw: f64, seed: u32) {
    let trade = seed % 5;
    for (size, y, z) in [
        ([2.2, 0.5, 0.7], 0.722, 0.3),
        ([2.1, 0.4, 0.2], 1.004, -0.69),
    ] {
        let goods = KitPiece::new("wares", style).sized(size).seed(trade);
        let own = DQuat::from_rotation_y(yaw) * DVec3::new(0.0, y, z);
        kit(world, goods, at + own, yaw);
    }
}

/// Fills the open ground from `low` to `high` (at `low`'s height) as a market does: a knot of
/// goods, a stall of the kit's own, a cook or a tree in a tub every `each` metres or so, never
/// in line, and lanterns strung from one to the next. `clear` keeps the ways through it open.
/// Returns how many pieces it placed.
pub(crate) fn square(
    world: &mut World,
    style: engine_kit::Style,
    (low, high): (DVec3, DVec3),
    each: f64,
    clear: &dyn Fn(DVec3) -> bool,
) -> usize {
    let across = |a: f64, b: f64| ((b - a) / each).floor().max(1.0) as i32;
    let (n, m) = (across(low.x, high.x), across(low.z, high.z));
    let spot = |i: i32, j: i32| {
        let off = |salt: u32| (unit(i, j, salt) - 0.5) * 0.5 + 0.5;
        DVec3::new(
            low.x + each * (i as f64 + off(31)),
            low.y,
            low.z + each * (j as f64 + off(32)),
        )
    };
    let mut placed = 0;
    for i in 0..n {
        for j in 0..m {
            let at = spot(i, j);
            if clear(at) {
                continue;
            }
            let roll = hash(i, j, 33);
            // (A row of stalls looks one way, the next one back at it.)
            let yaw = if j % 2 == 0 {
                0.0
            } else {
                std::f64::consts::PI
            };
            let one = |world: &mut World, key: &str, flags: u32| {
                super::thing(world, style, key, [0.0; 3], flags, at, yaw, roll / 9)
            };
            placed += match roll % 9 {
                0..=2 => one(world, "stall", 0),
                3 => one(world, "cook_stand", 0),
                4 => one(world, "tree_tub", 1),
                _ => super::clutter(world, style, at, yaw, roll / 9),
            };
            let next = spot(i + 1, j);
            if i + 1 < n && (i + j) % 2 == 0 && !clear(next) {
                let back = DVec3::Z * (each * 0.3);
                placed += super::strung(world, style, at + back, next + back, false, roll / 7);
            }
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_kit::Style;

    /// A row of houses gets washing, galleries and something on the roofs, the same every
    /// time, and no gallery where the house across the lane stands too near.
    #[test]
    fn houses_are_lived_in_where_there_is_room() {
        let row = |across: f64| {
            let mut app = App::new();
            app.register_component::<KitPiece>("A piece of the building kit");
            let world = &mut app.world;
            let mut plots = Vec::new();
            for i in 0..12 {
                let at = DVec3::new(9.0 * i as f64, 0.0, 0.0);
                let piece = KitPiece::new("house", Style::Stone)
                    .sized([8.0, 6.0, 6.0])
                    .seed(i as u32);
                kit(world, piece, at, 0.0);
                let size = [8.0, 9.0, 6.0];
                plots.push(Plot { at, yaw: 0.0, size });
                let at = at + DVec3::Z * (6.0 + across);
                plots.push(Plot {
                    at,
                    yaw: std::f64::consts::PI,
                    size,
                });
            }
            let living = Living {
                walls: 60,
                galleries: 100,
                roofs: 80,
                steps: 80,
                cover: Cover::Slate,
                neat: false,
                clear: &|_| false,
            };
            lived_in(world, &plots, &living)
        };
        let (wide, again, narrow) = (row(8.0), row(8.0), row(0.8));
        println!("{wide} / {narrow}");
        assert!(wide.walls > 5 && wide.galleries > 3 && wide.roofs > 5 && wide.steps > 5);
        assert_eq!(format!("{wide}"), format!("{again}"));
        assert_eq!(narrow.galleries, 0);
    }
}
