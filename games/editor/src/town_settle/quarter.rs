//! A quarter of a city: closed rows of houses out of ready-made parts (`engine_kit::house`) down
//! both sides of its streets, a market where they meet, lanes behind them, and what people leave
//! at their walls.

use engine_kit::house::{PARTY_LEFT, PARTY_RIGHT};

use super::*;
use crate::town_house::{self, HouseMade};

/// How deep its houses are, meters, and the yard between the backs of two rows.
const DEEP: f64 = 8.0;
const YARD: f64 = 2.4;
/// How far a row stands off its street's edge.
const OFF: f64 = 0.7;
/// The most the ground under one house may rise.
const RISE: f64 = 1.7;

impl Plan {
    /// How many houses it has, the ones out of parts among them.
    pub fn homes(&self) -> usize {
        let made = self.loose.iter().filter(|(p, _)| p.piece == "house");
        self.lots.len() + made.count()
    }
}

impl Site<'_> {
    pub(super) fn quarter(&mut self, size: usize, middle: DVec2, yaw: f64) {
        let reach = self.kind.reach(size);
        // The street through it, with a bend at its market.
        let lean = self.rng.range(-0.3, 0.3);
        let mut main = self.walk(middle, yaw + PI + lean, reach, 0.4);
        main.reverse();
        let here = length(&main);
        main.extend(self.walk(middle, yaw, reach, 0.4).into_iter().skip(1));
        if length(&main) < 30.0 {
            return;
        }
        self.road("street", &main);
        let main = ease(&main);
        let (wide, narrow) = (width("street"), width("lane"));

        // The market at the bend, on whichever side has ground for it.
        let mut side = if self.rng.chance(50) { 1.0 } else { -1.0 };
        let market: House = ("market", [4, 3, 1], Style::Stone, None, false);
        'market: for off in [0.0, 9.0, -9.0, 18.0, -18.0] {
            for turn in [side, -side] {
                let (p, d) = along(&main, (here + off).clamp(8.0, length(&main) - 8.0));
                let out = DVec2::new(-d.y, d.x) * turn;
                let green = p + out * (wide * 0.5 + 0.4 + 6.0);
                if self.house(market, green, yaw_of(-out), 0.4, 1.4) {
                    side = turn;
                    break 'market;
                }
            }
        }

        // Lanes off the street to both sides, and one behind the houses on each side that
        // joins them.
        let back = wide * 0.5 + OFF + DEEP + YARD + DEEP + OFF + narrow * 0.5;
        let mut lanes: Vec<Vec<DVec2>> = Vec::new();
        for (k, turn) in [side, -side].into_iter().enumerate() {
            // (A small quarter has a lane behind it on one side only.)
            if size == 0 && k == 1 {
                break;
            }
            let ends = [0.06, 0.94].map(|t| t * length(&main));
            let steps = ((ends[1] - ends[0]) / 9.0).ceil().max(2.0) as usize;
            let mut way = Vec::new();
            for n in 0..=steps {
                let s = ends[0] + (ends[1] - ends[0]) * n as f64 / steps as f64;
                let (p, d) = along(&main, s);
                let out = DVec2::new(-d.y, d.x) * turn;
                way.push(p + out * (back + self.rng.range(-0.7, 0.7)));
            }
            lanes.extend(self.lane(&way));
            for t in [0.06, 0.5, 0.94]
                .into_iter()
                .take(if size == 0 { 1 } else { 3 })
            {
                let s = t * length(&main) + self.rng.range(-3.0, 3.0);
                let (p, d) = along(&main, s.clamp(1.0, length(&main) - 1.0));
                let out = DVec2::new(-d.y, d.x) * turn;
                let bend = d * self.rng.range(-3.0, 3.0);
                // (Past the back lane as far again in a large one: more rows there.)
                let far = if size == 2 { back * 1.75 } else { back };
                lanes.extend(self.lane(&[p, p + out * far * 0.5 + bend, p + out * far]));
            }
        }

        // The rows: the street's first, then those of the lanes, lower.
        let made = HouseMade {
            look: self.look.parts.clone(),
            floors: 3,
            shop: true,
            few: true,
            ..HouseMade::default()
        };
        for turn in [side, -side] {
            self.terraces(&main, wide, turn, &made);
        }
        for way in &lanes {
            let low = HouseMade {
                floors: 2 + self.rng.below(2),
                shop: self.rng.chance(30),
                balcony: self.rng.chance(50),
                ..made.clone()
            };
            for turn in [1.0, -1.0] {
                self.terraces(way, narrow, turn, &low);
            }
        }
        self.lamps(&main, wide, 12.0);
        for way in &lanes {
            self.lamps(way, narrow, 21.0);
        }
        let (n, r) = ([10, 16, 24][size.min(2)], reach);
        self.trees(n, middle, r * 0.5, r * 1.3);
    }

    /// A cobbled lane along `way` as far as the ground carries it.
    fn lane(&mut self, way: &[DVec2]) -> Option<Vec<DVec2>> {
        let mut on: Vec<DVec2> = Vec::new();
        for &p in way {
            let Some(y) = (self.ground)(p) else { break };
            let before = on.last().and_then(|&q| Some((q, (self.ground)(q)?)));
            if before.is_some_and(|(q, h)| (y - h).abs() > 0.4 * p.distance(q)) {
                break;
            }
            on.push(p);
        }
        // (Not through the market: as far as it, or from there on.)
        let clear = |p: DVec2| !self.plan.taken.iter().any(|t| t.holds(p, 1.9));
        let from = on.iter().position(|p| clear(*p))?;
        let mut free = vec![on[from]];
        'on: for w in on[from..].windows(2) {
            let steps = (w[0].distance(w[1]) / 0.8).ceil().max(1.0) as usize;
            for k in 1..=steps {
                if !clear(w[0].lerp(w[1], k as f64 / steps as f64)) {
                    if k > 4 {
                        free.push(w[0].lerp(w[1], (k - 3) as f64 / steps as f64));
                    }
                    break 'on;
                }
            }
            free.push(w[1]);
        }
        let on = free;
        if on.len() < 2 || length(&on) < 12.0 {
            return None;
        }
        self.road("lane", &on);
        Some(ease(&on))
    }

    /// Rows of houses wall to wall down one side of a street, an alley between one row and the
    /// next.
    pub(super) fn terraces(&mut self, way: &[DVec2], width: f64, side: f64, made: &HouseMade) {
        let len = length(way);
        let mut s = self.rng.range(0.6, 3.0);
        while s + 6.0 < len {
            let want = 10.0 + 2.0 * self.rng.below(6) as f64;
            let long = want.min(((len - s) * 0.5).floor() * 2.0);
            if self.terrace(way, (s, long), width, side, made) == 0 {
                // (Nothing stood there: a crossing, or steep ground. A little further on.)
                s += 2.0;
                continue;
            }
            s += long
                + if self.rng.chance(45) {
                    0.5
                } else {
                    self.rng.range(1.3, 2.4)
                };
        }
    }

    /// One row, `long` meters from `s` along `way`; how many of its houses stand.
    fn terrace(
        &mut self,
        way: &[DVec2],
        (s, long): (f64, f64),
        width: f64,
        side: f64,
        made: &HouseMade,
    ) -> usize {
        let (p0, p1) = (along(way, s).0, along(way, s + long).0);
        let Some(d) = (p1 - p0).try_normalize() else {
            return 0;
        };
        let out = DVec2::new(-d.y, d.x) * side;
        // Straight, and clear of the street where that bends toward it.
        let bulge = (0..=8)
            .map(|k| (along(way, s + long * k as f64 / 8.0).0 - p0).dot(out))
            .fold(0.0, f64::max);
        let a = p0 + out * (bulge + width * 0.5 + OFF + self.rng.range(0.0, 0.35));
        let on = |p: DVec2| DVec3::new(p.x, 0.0, p.y);
        let one = HouseMade {
            roll: 1 + self.rng.below(900),
            ..made.clone()
        };
        let row = one.row_of(Style::Timber, on(a), on(a + d * long), on(p0 - out));
        // Which of them have ground to stand on, and room.
        let boxes: Vec<Option<Rect>> = row
            .iter()
            .map(|(piece, at)| {
                let size = piece.size();
                let front = at.rotation * Vec3::Z;
                let r = Rect {
                    mid: flat(at.translation),
                    half: DVec2::new(size.x as f64, size.z as f64) * 0.5,
                    yaw: (front.x as f64).atan2(front.z as f64),
                };
                let fits = self.free(&r, 0.25)
                    && self.lie(&r).is_some_and(|(low, high)| high - low < RISE);
                fits.then_some(r)
            })
            .collect();
        let mut stand = 0;
        for (k, (piece, at)) in row.into_iter().enumerate() {
            let Some(rect) = boxes[k] else { continue };
            // (A wall that was to be shared with a house that is not there is an outer wall.)
            let there = |n: Option<usize>| n.and_then(|n| *boxes.get(n)?).is_some();
            let mut flags = piece.flags & !(PARTY_LEFT | PARTY_RIGHT);
            for (n, flag) in [(k.checked_sub(1), PARTY_LEFT), (Some(k + 1), PARTY_RIGHT)] {
                if there(n) {
                    flags |= flag;
                }
            }
            let piece = piece.flags(flags);
            let Some((_, high)) = self.lie(&rect) else {
                continue;
            };
            let at = Transform {
                translation: at.translation.with_y(high),
                ..at
            };
            let (at, under) = town_house::seated(&piece, at, self.ground).unwrap_or((at, vec![]));
            self.goods(&piece, &rect);
            self.plan.loose.push((piece, at));
            self.plan.loose.extend(under);
            self.plan.taken.push(rect);
            stand += 1;
        }
        stand
    }

    /// What stands at a house's front wall, off its door and out of the street.
    pub(super) fn goods(&mut self, piece: &KitPiece, rect: &Rect) {
        let plan = engine_kit::house::plan(piece, &engine_kit::house::traits(&piece.look));
        let doors: Vec<f64> = plan
            .parts
            .iter()
            .filter(|p| matches!(p.part, "door" | "shop"))
            .map(|p| p.at.x as f64)
            .collect();
        for _ in 0..3 {
            let (name, wide, deep) = match self.rng.below(100) {
                0..34 => ("barrel", 0.6, 0.6),
                34..58 => ("crate", 0.7, 0.7),
                58..74 => ("bench", 1.6, 0.4),
                74..84 => ("woodpile", 2.0, 0.5),
                _ => continue,
            };
            let x = self.rng.range(-1.0, 1.0) * (rect.half.x - wide * 0.5 - 0.2);
            if doors.iter().any(|d| (d - x).abs() < 0.75 + wide * 0.5) {
                continue;
            }
            let v = (rect.half.y + 0.1 + deep * 0.5) / rect.half.y;
            let spot = Rect {
                mid: rect.point(x / rect.half.x, v),
                half: DVec2::new(wide, deep) * 0.5,
                yaw: rect.yaw,
            };
            if self.plan.taken.iter().any(|t| t.meets(&spot, 0.05))
                || self.kind != Kind::Quarter && self.plan.ways.iter().any(|w| w.meets(&spot, 0.0))
            {
                continue;
            }
            let turn = if name == "crate" {
                self.rng.range(-0.3, 0.3)
            } else {
                0.0
            };
            self.plan.taken.push(spot);
            self.stand(
                KitPiece::new(name, Style::Timber),
                spot.mid,
                rect.yaw + turn,
            );
        }
    }
}

/// How wide a road of a kind is, meters.
pub(super) fn width(kind: &str) -> f64 {
    crate::town_lines::find(kind).map_or(3.0, |k| k.width as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn rects(plan: &Plan) -> Vec<(KitPiece, Rect, f64)> {
        plan.loose
            .iter()
            .filter(|(p, _)| p.piece == "house")
            .map(|(p, at)| {
                let (size, z) = (p.size(), at.rotation * Vec3::Z);
                let r = Rect {
                    mid: flat(at.translation),
                    half: DVec2::new(size.x as f64, size.z as f64) * 0.5,
                    yaw: (z.x as f64).atan2(z.z as f64),
                };
                (p.clone(), r, at.translation.y)
            })
            .collect()
    }

    /// Its rows are closed: most houses share a wall, none stands in another or in a street,
    /// each stands on its ground, and all of them are made of few different ones.
    #[test]
    fn a_quarter_is_closed_rows_on_its_streets() {
        let slope = |p: DVec2| Some(p.x * 0.05 + (p.y * 0.04).sin() * 1.2);
        for (n, land) in [|_: DVec2| Some(0.0), slope].into_iter().enumerate() {
            for size in 0..3 {
                for roll in 0..6 {
                    let (at, yaw) = (DVec2::new(30.0, 11.0), 0.3 + roll as f64);
                    let mut ground = land;
                    let plan = lay_out(Kind::Quarter, size, at, yaw, roll, "", &mut ground);
                    let houses = rects(&plan);
                    let what = format!("land {n}, size {size}, roll {roll}: {}", houses.len());
                    let both = PARTY_LEFT | PARTY_RIGHT;
                    let shared = houses.iter().filter(|h| h.0.flags & both != 0).count();
                    assert!(
                        shared * 10 >= houses.len() * 7,
                        "{what}, {shared} share a wall"
                    );
                    let designs: HashSet<String> = houses
                        .iter()
                        .map(|(p, ..)| format!("{:?} {} {}", p.size, p.flags, p.seed))
                        .collect();
                    assert!(designs.len() <= 90, "{what}, {} designs", designs.len());
                    for (k, (_, a, y)) in houses.iter().enumerate() {
                        for (_, b, _) in &houses[k + 1..] {
                            assert!(!a.meets(b, -0.05), "{what}: one in another at {}", a.mid);
                        }
                        assert!(
                            !plan.ways.iter().any(|w| w.meets(a, 0.1)),
                            "{what}: in a street"
                        );
                        for (u, v) in [(0.0, 0.0), (0.9, 0.9), (-0.9, 0.9), (0.9, -0.9)] {
                            let g = land(a.point(u, v)).unwrap_or_default();
                            assert!(g < y + 0.3, "{what}: buried at {}, {g} over {y}", a.mid);
                        }
                    }
                }
            }
        }
    }
}
