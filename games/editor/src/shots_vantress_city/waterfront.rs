//! Vantress's waterfront: long piers out from the city's edge with boats tied up on both sides
//! of them, short jetties with a rowing boat along its channels, boats alongside its quays and
//! more under way between its islands. The boats are the kit's, put together from parts
//! ([`engine_kit::pieces::boats`]); like the galleries they come after everything else and go
//! only where nothing is in their way (`VANTRESS_WATERFRONT=off`: the city without them, for a
//! picture of before).

use engine_kit::house::Space;
use engine_kit::pieces::boats::{self, MAST_DOWN, OFF_QUAY, TIED_RIGHT};

use super::galleries::{Strung, strung};
use super::*;

/// A boat of parts at its place on the water: its middle, which way its bow looks.
#[derive(Debug, Clone)]
pub(super) struct Berth {
    piece: KitPiece,
    at: DVec3,
    bow: DVec3,
}

/// A pier out from a raft's side: the middle of its foot on the deck's edge, which way it runs
/// out, how long it is and how wide; the stage at its end, how wide that is across.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pier {
    foot: DVec3,
    out: DVec3,
    long: f64,
    wide: f64,
    stage: f64,
    letter: u8,
    roll: u32,
}

/// How far out the plank walks along the quays reach.
const SKIRT: f64 = 2.3;

/// How deep the stage at a pier's end is.
const STAGE: f64 = 3.4;

/// The boats there are: which piece, its length and breadth, its seed, and whether its mast
/// stands. (A few dozen boats of so many designs: each design is one mesh in memory.)
type Design = (&'static str, [f32; 2], u32, bool);
const DESIGNS: &[Design] = &[
    ("fishing_boat", [8.4, 2.6], 3, true),
    ("fishing_boat", [7.4, 2.4], 1, true),
    ("fishing_boat", [9.4, 2.8], 12, true),
    ("fishing_boat", [8.4, 2.6], 6, false),
    ("fishing_boat", [7.8, 2.5], 9, false),
    ("barge", [11.6, 3.3], 0, true),
    ("barge", [10.4, 3.1], 1, false),
    ("barge", [11.6, 3.3], 2, true),
    ("barge", [11.0, 3.2], 3, false),
    ("barge", [10.4, 3.1], 4, false),
    ("barge", [11.6, 3.3], 7, false),
    ("houseboat", [10.6, 3.7], 0, false),
    ("houseboat", [9.4, 3.5], 2, false),
    ("houseboat", [11.4, 3.8], 4, false),
    ("houseboat", [10.0, 3.6], 5, false),
    ("market_boat", [6.4, 1.7], 1, false),
    ("market_boat", [6.0, 1.6], 2, false),
    ("market_boat", [6.8, 1.8], 6, false),
    ("rowing_boat", [4.6, 1.5], 0, false),
    ("rowing_boat", [4.2, 1.4], 2, false),
    ("rowing_boat", [5.0, 1.6], 5, false),
    ("rowing_boat", [4.6, 1.5], 9, false),
];

fn wanted() -> bool {
    std::env::var("VANTRESS_WATERFRONT").as_deref() != Ok("off")
}

/// The kinds a ward's quays draw, most often first.
fn trades(letter: u8) -> &'static [&'static str] {
    match letter {
        b'T' => &["market_boat", "houseboat", "fishing_boat"],
        b'A' => &["market_boat"],
        b'K' => &["market_boat", "barge", "houseboat", "market_boat"],
        b'L' => &["houseboat", "fishing_boat", "market_boat", "houseboat"],
        b'F' => &["fishing_boat", "barge", "fishing_boat"],
        b'W' | b'P' | b'R' => &["barge", "fishing_boat", "barge"],
        _ => &["fishing_boat", "houseboat", "barge", "fishing_boat"],
    }
}

fn piece(design: &Design, tied: bool) -> KitPiece {
    let &(key, [long, wide], seed, mast) = design;
    KitPiece::new(key, L)
        .sized([long, (DECK + 0.03) as f32, wide])
        .seed(seed)
        .flags(if mast { 0 } else { MAST_DOWN } | if tied { TIED_RIGHT } else { 0 })
}

impl Berth {
    fn yaw(&self) -> f64 {
        (-self.bow.z).atan2(self.bow.x)
    }

    /// What it takes up: its hull and cabin, and its mast with what holds that up.
    fn spaces(&self) -> Vec<Space> {
        let size = self.piece.size().as_dvec3();
        let up = boats::tall(&self.piece) as f64;
        let space = |along: f64, half: [f64; 2], tall: f64| Space {
            at: self.at + self.bow * along - DVec3::Y * 0.5,
            yaw: self.yaw(),
            half,
            tall: tall + 0.5,
        };
        let mut out = vec![space(0.0, [size.x * 0.5 + 0.2, size.z * 0.5 + 0.1], 3.3)];
        if up > 3.8 {
            let mast = match self.piece.piece.as_str() {
                "fishing_boat" => size.x * 0.12,
                "barge" => size.x * 0.39,
                _ => 0.0,
            };
            out.push(space(mast * 0.6, [size.x * 0.3, size.z * 0.3], up * 0.72));
            out.push(space(mast, [0.4, 0.4], up));
        }
        out
    }
}

impl Pier {
    /// Whether it is a jetty: a short walk as wide at its end as at its foot.
    fn small(&self) -> bool {
        self.stage <= self.wide
    }

    /// Its walk and its stage: the middle of each, half its size along and across.
    fn floors(&self) -> [(DVec3, [f64; 2]); 2] {
        [
            (
                self.foot + self.out * (self.long * 0.5 - 0.1),
                [self.long * 0.5 + 0.1, self.wide * 0.5],
            ),
            (
                self.foot + self.out * (self.long + STAGE * 0.5),
                [STAGE * 0.5, self.stage * 0.5],
            ),
        ]
    }

    fn spaces(&self) -> [Space; 2] {
        self.floors().map(|(at, half)| Space {
            at: at - DVec3::Y * 0.9,
            yaw: (-self.out.z).atan2(self.out.x),
            half,
            // (Who walks there, and the lantern poles.)
            tall: 3.4,
        })
    }
}

/// What is in the way out here.
struct Water {
    /// Each with whether it belongs to a quay's edge, a plank walk or a row of piles: those a
    /// pier may cross at its foot ([`open_quay`]).
    stands: Vec<(bool, Space)>,
    air: Vec<Strung>,
    slips: Vec<(i32, i32)>,
}

impl Water {
    fn now(quays: &Quays) -> Self {
        Self {
            stands: SET.with(|s| {
                s.borrow()
                    .iter()
                    .map(|s| {
                        let edge = matches!(s.what.as_str(), "pile_walk" | "quay_piles");
                        (edge, s.space())
                    })
                    .collect()
            }),
            air: strung(),
            slips: quays
                .slips
                .iter()
                .flat_map(|&((i, j), (di, dj))| [(i + di, j + dj), (i + 2 * di, j + 2 * dj)])
                .collect(),
        }
    }

    /// Whether `space` is open water with nothing in it or over it, no deck within `apart`.
    fn free(&self, space: &Space, apart: f64) -> bool {
        let turn = DQuat::from_rotation_y(space.yaw);
        let (a, b) = (space.half[0] + apart, space.half[1] + apart);
        let steps = 6;
        let open = (0..=steps).all(|n| {
            let t = n as f64 / steps as f64 * 2.0 - 1.0;
            [-b, 0.0, b].into_iter().all(|z| {
                let (i, j) = raft_at(space.at + turn * DVec3::new(t * a, 0.0, z));
                !present(i, j) && !self.slips.contains(&(i, j))
            })
        });
        // (Not before the eye of a view taken from the water.)
        let seen = !stamping()
            && BOAT_EYES.iter().any(|&(i, j, x, z)| {
                let eye = centre(i, j) + DVec3::new(x, 0.0, z);
                (eye.x - space.at.x).hypot(eye.z - space.at.z) < space.half[0] + 9.0
            });
        open && !seen && self.clear(space, false)
    }

    /// Whether nothing stands in `space` or hangs in it (but `over` a quay's edge).
    fn clear(&self, space: &Space, over: bool) -> bool {
        !self
            .stands
            .iter()
            .any(|(walk, s)| !(over && *walk) && s.meets(space))
            && !self.air.iter().any(|line| line.crosses(space))
    }

    /// Whether a boat fits there; a tied one lies within a hand of the deck it is tied to.
    fn fits(&self, berth: &Berth, apart: f64) -> bool {
        berth.spaces().iter().all(|s| self.free(s, apart))
    }

    fn take(&mut self, spaces: impl IntoIterator<Item = Space>) {
        self.stands.extend(spaces.into_iter().map(|s| (false, s)));
    }
}

/// A boat of one of `kinds` tied up with its right side to a quay: `edge` is the middle of
/// where it lies along that, at the water, `quay` the way in to it.
fn tied_up(
    water: &Water,
    kinds: &[&str],
    roll: u32,
    edge: DVec3,
    quay: DVec3,
    most: f64,
) -> Option<Berth> {
    // Its right side is to the quay: so it looks this way along it.
    let bow = DVec3::new(quay.z, 0.0, -quay.x);
    let first = roll as usize;
    (0..kinds.len())
        .flat_map(|k| {
            let kind = kinds[(first + k) % kinds.len()];
            let of: Vec<&Design> = DESIGNS.iter().filter(|d| d.0 == kind).collect();
            let from = (roll >> 6) as usize;
            (0..of.len())
                .map(|n| of[(from + n) % of.len()])
                .collect::<Vec<_>>()
        })
        .filter(|d| d.1[0] as f64 <= most)
        .find_map(|design| {
            let off = OFF_QUAY as f64 + design.1[1] as f64 * 0.5;
            [0.0, 1.4, -1.4, 2.8, -2.8].into_iter().find_map(|slide| {
                let berth = Berth {
                    piece: piece(design, true),
                    at: (edge - quay * off + bow * slide).with_y(water_y()),
                    bow,
                };
                water.fits(&berth, 0.1).then_some(berth)
            })
        })
}

/// Where the piers go, and every boat: along the piers, along the quays, and under way.
pub(super) fn planned_waterfront(
    cells: &[(i32, i32)],
    quays: &Quays,
) -> (Vec<Pier>, Vec<Berth>, usize) {
    let v = DVec3::new;
    let mut water = Water::now(quays);
    let mut piers: Vec<Pier> = Vec::new();
    let mut berths: Vec<Berth> = Vec::new();
    let mut sides: Vec<Side> = cells
        .iter()
        .filter(|&&(i, j)| present(i, j))
        .flat_map(|&at| OUT.into_iter().map(move |out| (at, out)))
        .filter(|&(at, (di, dj))| {
            let here = (at, (di, dj));
            !present(at.0 + di, at.1 + dj)
                && !quays.landed.contains(&here)
                && !quays.slips.contains(&here)
                && quays.twin(here).is_none()
        })
        .collect();
    let dice = |((i, j), (di, dj)): Side, salt: u32| hash(i * 4 + di, j * 4 + dj, salt);
    sides.sort_by_key(|s| dice(*s, 201));
    let half_of = |di: i32| if di != 0 { RAFT.0 * 0.5 } else { RAFT.1 * 0.5 };

    // The piers: out into the wide water round the city, a good way from each other. (Not off
    // a ward the Build tool stamps: nobody knows there what lies beyond its decks.)
    for &side in sides.iter().filter(|_| !stamping()) {
        let ((i, j), (di, dj)) = side;
        let h = dice(side, 202);
        let letter = cell(i, j);
        if letter == b'A' {
            continue;
        }
        let out = v(di as f64, 0.0, dj as f64);
        let along = v(-dj as f64, 0.0, di as f64);
        let most = 13.0 + ((h >> 12) % 60) as f64 / 10.0;
        let slides = [((h >> 4) % 100) as f64 / 25.0 - 2.0, 2.9, -2.9, 0.0];
        let pier = slides
            .into_iter()
            .flat_map(|slide| [most, 13.0, 9.6].map(|long| (slide, long)))
            .map(|(slide, long)| Pier {
                foot: centre(i, j) + out * half_of(di) + along * slide,
                out,
                long,
                wide: 2.1 + ((h >> 20) % 5) as f64 * 0.1,
                stage: 6.2 + ((h >> 23) % 5) as f64 * 0.5,
                letter,
                roll: h,
            })
            .find(|pier| {
                let far = pier.foot + out * pier.long * 0.6;
                let near = |q: &Pier| {
                    let at = q.foot + q.out * q.long * 0.6;
                    at.distance(far) < if q.out == out { 27.0 } else { 22.0 }
                };
                // Room for it from three meters out, with a boat on both sides of it.
                let clear = 3.0;
                let beyond = pier.long + STAGE + 1.0 - clear;
                let room = Space {
                    at: pier.foot + out * (clear + beyond * 0.5) - DVec3::Y * 0.9,
                    yaw: (-out.z).atan2(out.x),
                    half: [beyond * 0.5, pier.wide * 0.5 + 3.4],
                    tall: 3.6,
                };
                let [walk, stage] = pier.spaces();
                !piers.iter().any(near)
                    && water.free(&room, 0.0)
                    && water.free(&stage, 0.6)
                    && water.clear(&walk, true)
            });
        let Some(pier) = pier else { continue };
        let long = pier.long;
        let [walk, stage] = pier.spaces();
        water.take([walk, stage]);
        for (n, hand) in [(0u32, 1.0f64), (1, -1.0)] {
            let kinds = trades(letter);
            let roll = h.rotate_left(7 * n + 3);
            // One or two along each side of it, the first well clear of the deck.
            let mut from = 1.0;
            while long - from > 6.5 {
                let most = (long - from).min(12.0);
                let edge = |s: f64| pier.foot + out * s + along * (hand * pier.wide * 0.5);
                let found = tied_up(
                    &water,
                    kinds,
                    roll.rotate_left(from as u32),
                    edge(from + most * 0.5),
                    along * -hand,
                    most - 0.4,
                );
                let Some(berth) = found else { break };
                from = (berth.at - pier.foot).dot(out) + berth.piece.size[0] as f64 * 0.5 + 0.9;
                water.take(berth.spaces());
                berths.push(berth);
            }
        }
        // One across its end, on every other.
        if h & 1 == 0 {
            let end = pier.foot + out * (long + STAGE);
            let across = tied_up(&water, trades(letter), h >> 5, end, -out, 9.6);
            if let Some(berth) = across {
                water.take(berth.spaces());
                berths.push(berth);
            }
        }
        piers.push(pier);
    }

    // Jetties: short walks out from the quays, in the channels too, each with a small boat at
    // it and water enough beyond its end to row past.
    for &side in sides.iter().filter(|_| !stamping()) {
        let ((i, j), (di, dj)) = side;
        let h = dice(side, 205);
        let letter = cell(i, j);
        if letter == b'A' || h % 100 >= 85 {
            continue;
        }
        let out = v(di as f64, 0.0, dj as f64);
        let along = v(-dj as f64, 0.0, di as f64);
        let hand = if h & 0x100 == 0 { 1.0 } else { -1.0 };
        let half = half_of(dj) - 1.0;
        let slides = (0..9).map(|n| {
            let t = ((h >> 10) as usize + n * 4) % 9;
            half * (t as f64 / 4.0 - 1.0)
        });
        let jetty = slides
            .flat_map(|slide| [4.4, 3.2, 1.8].map(|long| (slide, long)))
            .map(|(slide, long)| Pier {
                foot: centre(i, j) + out * half_of(di) + along * slide,
                out,
                long,
                wide: 1.5,
                stage: 1.5,
                letter,
                roll: h,
            })
            .find(|jetty| {
                // Room from beyond the plank walk that runs along most quays.
                let reach = jetty.long + STAGE + 2.0 - SKIRT;
                let room = Space {
                    at: jetty.foot + out * (SKIRT + reach * 0.5) + along * hand - DVec3::Y * 0.9,
                    yaw: (-out.z).atan2(out.x),
                    half: [reach * 0.5, 1.9],
                    tall: 3.4,
                };
                water.free(&room, 0.0) && water.clear(&jetty.spaces()[0], true)
            });
        let Some(jetty) = jetty else { continue };
        water.take(jetty.spaces());
        let far = jetty.long + STAGE;
        let edge = jetty.foot + out * (SKIRT + 2.5) + along * (hand * jetty.wide * 0.5);
        let kinds = ["rowing_boat", "rowing_boat", "market_boat"];
        let boat = tied_up(&water, &kinds, h >> 7, edge, along * -hand, far - 1.2);
        if let Some(berth) = boat {
            water.take(berth.spaces());
            berths.push(berth);
        }
        piers.push(jetty);
    }

    // Alongside the quays, wherever there is room beside what already lies there.
    for &side in &sides {
        let ((i, j), (di, dj)) = side;
        let h = dice(side, 203);
        let letter = cell(i, j);
        let share = match letter {
            b'A' => 22,
            b'P' => 45,
            _ => 66,
        };
        if h % 100 >= share {
            continue;
        }
        let out = v(di as f64, 0.0, dj as f64);
        // (Off the deck's edge, off its piles, or off the plank skirt before it.)
        let berth = [0.0, 0.4, 1.3, 1.9].into_iter().find_map(|step| {
            let edge = centre(i, j) + out * (half_of(di) + step);
            tied_up(&water, trades(letter), h >> 8, edge, -out, 12.0)
        });
        if let Some(berth) = berth {
            water.take(berth.spaces());
            berths.push(berth);
        }
    }

    // Under way on the open water: a boat's length and more from every deck, heading along the
    // shore it is off.
    let moored = berths.len();
    for &(i, j) in cells {
        let h = hash(i, j, 204);
        if stamping() || cell(i, j) != b'.' || !h.is_multiple_of(5) {
            continue;
        }
        let ring = |r: i32| (-r..=r).any(|a| (-r..=r).any(|b| present(i + a, j + b)));
        if ring(1) || !ring(3) {
            continue;
        }
        // (A rowing boat under way would want somebody at her oars.)
        let decked = DESIGNS.partition_point(|d| d.0 != "rowing_boat");
        let design = &DESIGNS[(h >> 8) as usize % decked];
        let level = (-3..=3).filter(|a| present(i + a, j)).count();
        let heading = if level > 0 { FRAC_PI_2 } else { 0.0 }
            + if h & 0x40 == 0 {
                0.0
            } else {
                std::f64::consts::PI
            }
            + (((h >> 16) % 100) as f64 / 50.0 - 1.0) * 0.35;
        let berth = Berth {
            piece: piece(design, false),
            at: centre(i, j).with_y(water_y()),
            bow: v(heading.cos(), 0.0, -heading.sin()),
        };
        if design.0 != "houseboat" && water.fits(&berth, 1.0) {
            water.take(berth.spaces());
            berths.push(berth);
        }
    }
    (piers, berths, moored)
}

/// Opens the rows of old piles along the quays where a pier starts: what is left of a row on
/// either side of its foot is laid anew.
fn open_quay(world: &mut World, piers: &[Pier]) {
    /// From pile to pile, as they were laid.
    const APART: f64 = 1.95;
    let mut q = world.query::<(Entity, &KitPiece, &Transform)>();
    let rows: Vec<(Entity, KitPiece, DVec3, DVec3, f64)> = q
        .iter(world)
        .filter(|(_, piece, _)| piece.piece == "quay_piles")
        .map(|(e, piece, t)| {
            let along = (t.rotation * Vec3::X).as_dvec3();
            let yaw = (-along.z).atan2(along.x);
            (e, piece.clone(), t.translation, along, yaw)
        })
        .collect();
    for (e, row, at, along, yaw) in rows {
        let half = row.size[0] as f64 * 0.5;
        let mut gaps: Vec<(f64, f64)> = piers
            .iter()
            .filter_map(|p| {
                let rel = p.foot - at;
                let (t, wide) = (rel.dot(along), p.wide * 0.5 + 0.2);
                let here = along.dot(p.out).abs() < 0.1 && rel.dot(p.out).abs() < 1.0;
                (here && t.abs() < half + wide).then_some((t, wide))
            })
            .collect();
        if gaps.is_empty() {
            continue;
        }
        world.entity_mut(e).despawn();
        SET.with(|s| {
            s.borrow_mut()
                .retain(|q| q.what != "quay_piles" || q.at.distance(at) > 0.1);
        });
        gaps.push((half, 0.0));
        gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from = -half;
        for (mid, wide) in gaps {
            let room = mid - wide - from;
            let run = (room / APART).floor() * APART;
            if run > 0.0 {
                let mut piece = row.clone();
                piece.size[0] = run as f32;
                kit(world, piece, at + along * (from + room * 0.5), yaw);
            }
            from = from.max(mid + wide);
        }
    }
}

/// Builds a pier: its walk and stage on piles, lanterns at its corners, and what is landed,
/// mended and stacked there.
fn pier(world: &mut World, p: &Pier) {
    let [(walk, half), (stage, broad)] = p.floors();
    let yaw = (-p.out.z).atan2(p.out.x);
    let along = DVec3::new(-p.out.z, 0.0, p.out.x);
    let plank = |long: f64, wide: f64, k: u32| {
        KitPiece::new("pile_walk", L)
            .sized([long as f32, 0.4, wide as f32])
            .seed((p.roll >> k) % 6 * 25)
            .flags(spans::NO_RAIL)
    };
    // (A step down from the deck; the stage lies across its end, a finger lower still.)
    let low = DVec3::Y * 0.06;
    kit(
        world,
        plank(half[0] * 2.0, half[1] * 2.0, 3),
        walk - low,
        yaw,
    );
    kit(
        world,
        plank(broad[1] * 2.0, broad[0] * 2.0, 9),
        stage - low * 1.5,
        yaw - FRAC_PI_2,
    );
    let put = |world: &mut World, key: &str, long: f32, at: DVec3, turn: f64, k: u32| {
        let piece = KitPiece::new(key, L)
            .sized([long, 0.0, 0.0])
            .seed((p.roll >> k) % 6 * 25);
        kit(world, piece, at - low * 1.5, turn);
    };
    if p.small() {
        // A lantern on a pole at one corner of its end, and something landed beside it.
        let side = if p.roll & 0x100 == 0 { -1.0 } else { 1.0 };
        let end = stage + p.out * (broad[0] - 0.25);
        if p.roll & 3 != 0 {
            let pole = KitPiece::new("boat_lamp", L)
                .sized([0.7, 2.3, 0.3])
                .seed((p.roll >> 4) % 4 * 25)
                .flags(if p.roll & 1 == 0 { rafts::STORM } else { 0 });
            kit(
                world,
                pole,
                end + along * (side * 0.6) - low * 1.5,
                (-p.out.z).atan2(p.out.x),
            );
        }
        if p.roll & 0x30 != 0 {
            let at = end - p.out * 0.75 + along * (side * 0.42);
            let name = ["cask", "basket", "crate_empty", "rice_sack"][(p.roll >> 6) as usize % 4];
            part(world, name, at - low * 1.5, (p.roll >> 9) as f64, 1.0);
        }
        return;
    }
    // Lanterns on poles: at the stage's outer corners, and one halfway out.
    for (n, at) in [
        stage + p.out * (broad[0] - 0.25) + along * (broad[1] - 0.25),
        stage + p.out * (broad[0] - 0.25) - along * (broad[1] - 0.25),
        walk + along * (half[1] - 0.12),
        p.foot + p.out * 0.6 - along * (half[1] - 0.12),
    ]
    .into_iter()
    .enumerate()
    {
        let storm = if (p.roll >> n) & 1 == 0 {
            rafts::STORM
        } else {
            0
        };
        let pole = KitPiece::new("boat_lamp", L)
            .sized([0.7, 2.5 + 0.1 * n as f32, 0.3])
            .seed((p.roll >> (2 * n)) % 4 * 25)
            .flags(storm);
        let side = if n % 2 == 0 { 1.0 } else { -1.0 };
        let out = along * side;
        kit(world, pole, at - low * 1.5, (-out.z).atan2(out.x));
    }
    // A net on its rack or sawn timber along the stage's back, casks and baskets before it.
    let side = if p.roll & 2 == 0 { 1.0 } else { -1.0 };
    let back = stage - p.out * (broad[0] - 0.75);
    let what = if matches!(p.letter, b'W' | b'R' | b'P') {
        "timber_stack"
    } else {
        "net_rack"
    };
    put(
        world,
        what,
        2.2,
        back + along * side * (broad[1] - 1.4),
        yaw + FRAC_PI_2,
        5,
    );
    let pots = stage + p.out * 0.5 - along * side * (broad[1] - 0.8);
    put(world, "eel_pots", 0.0, pots, yaw + 0.4, 8);
    for n in 0..3u32 {
        let at = stage
            + along * side * (broad[1] - 1.0 - 0.95 * n as f64)
            + p.out * (0.55 + 0.25 * (n % 2) as f64);
        good(world, p.letter, at - low * 1.5, p.roll >> (4 * n + 6));
    }
}

/// Builds the waterfront, noted in [`SET`]. Returns how many piers there are, how many boats
/// are tied up and how many are under way.
pub(super) fn waterfront(world: &mut World, cells: &[(i32, i32)], quays: &Quays) -> [usize; 3] {
    if !wanted() {
        return [0; 3];
    }
    let (piers, berths, moored) = planned_waterfront(cells, quays);
    open_quay(world, &piers);
    for p in &piers {
        pier(world, p);
    }
    for berth in &berths {
        let yaw = berth.yaw();
        for s in berth.spaces() {
            SET.with(|set| {
                set.borrow_mut().push(Set {
                    what: berth.piece.piece.clone(),
                    at: s.at,
                    yaw: s.yaw,
                    half: (s.half[0], s.half[1]),
                    tall: (s.tall, 0.0),
                })
            });
        }
        if tell() {
            engine::core::log::info!(
                "{} at {:.1} {:.1}, her bow to {:.2} {:.2}",
                berth.piece.piece,
                berth.at.x,
                berth.at.z,
                berth.bow.x,
                berth.bow.z
            );
        }
        shots_kit::kit(world, berth.piece.clone(), berth.at, yaw);
    }
    if tell() {
        for p in &piers {
            engine::core::log::info!(
                "pier at {:.1} {:.1}, {:.1} m out to {:.0} {:.0}",
                p.foot.x,
                p.foot.z,
                p.long + STAGE,
                p.out.x,
                p.out.z
            );
        }
    }
    [piers.len(), moored, berths.len() - moored]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The city has a waterfront worth the name, and nothing on it lies in anything: no boat
    /// in a deck, a bridge, a pier or another boat, no mast in a line.
    #[test]
    fn boats_lie_where_nothing_is_in_their_way() {
        SET.with(|s| s.borrow_mut().clear());
        super::super::galleries::clear_the_air();
        let (sizes, houses, masts, ..) = super::super::tests::planned();
        let ways = crossings(&sizes);
        let quays = Quays::of(&sizes, &ways);
        let mut world = World::new();
        world.insert_resource(engine::core::registry::TypeRegistry::default());
        for c in &ways {
            cross(&mut world, c);
        }
        strings(&mut world, &houses);
        high_road(&mut world, &sizes, &houses, &masts, &quays.twins);
        let cells: Vec<(i32, i32)> = (0..MAP.len() as i32)
            .flat_map(|j| (0..MAP[0].len() as i32).map(move |i| (i, j)))
            .collect();
        let before = Water::now(&quays);
        let (piers, berths, moored) = planned_waterfront(&cells, &quays);
        let jetties = piers.iter().filter(|p| p.small()).count();
        println!(
            "{} piers, {jetties} jetties, {moored} boats tied up, {} under way",
            piers.len() - jetties,
            berths.len() - moored
        );
        assert!(
            piers.len() - jetties >= 8,
            "{} piers",
            piers.len() - jetties
        );
        assert!(jetties >= 18, "{jetties} jetties");
        assert!(moored >= 45, "{moored} boats tied up");
        let mut all: Vec<(usize, Space)> = Vec::new();
        for (n, berth) in berths.iter().enumerate() {
            for s in berth.spaces() {
                assert!(before.free(&s, 0.0), "{berth:?}");
                all.push((n, s));
            }
        }
        for (k, (n, a)) in all.iter().enumerate() {
            let other = all[k + 1..].iter().find(|(m, b)| m != n && a.meets(b));
            assert!(other.is_none(), "{:?} in {:?}", berths[*n], other);
        }
        for p in &piers {
            assert!(before.clear(&p.spaces()[1], false), "{p:?}");
            for (_, s) in &all {
                assert!(!p.spaces().iter().any(|q| q.meets(s)), "{p:?} in {s:?}");
            }
        }
    }
}
