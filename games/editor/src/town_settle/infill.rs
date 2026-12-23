//! What fills a walled town up to its walls: sheds that lean on them, and every bit of ground
//! that no house stands on somebody's garden, orchard, drying green or wood yard, each behind
//! its own fence with a path's width between them. Ground inside a wall was dear.

use super::*;
use engine::core::math::Mat3;
use engine_kit::pieces::layers::{CLOTHESLINE, LINE_HIGH, LINE_POSTS};

/// How deep a shed against the wall is, its eaves with it.
const SHED: f64 = 2.4;
/// The way left between two plots.
const PATH: f64 = 0.8;

/// What people do with a plot of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    Crops,
    Orchard,
    Washing,
    Flowers,
    Hay,
    Wood,
}

impl Site<'_> {
    /// Fills the ring of walls `ring` about `middle`, `r` meters out.
    pub(super) fn infill(&mut self, ring: &[(DVec2, bool)], middle: DVec2, r: f64) {
        self.sheds(ring, middle);
        // From the wall in, the largest plot that fits at each place.
        let mut back = 5.0;
        while back < r - 8.0 {
            let far = r - back;
            let n = (TAU * far / 2.6) as usize;
            let first = self.rng.range(0.0, TAU);
            for i in 0..n {
                let a = first + TAU * i as f64 / n as f64;
                let p = middle + facing(a) * far;
                let room = self.room(p);
                for (wide, deep) in [(12.6, 8.8), (9.4, 7.4), (7.6, 5.6), (5.4, 4.8)] {
                    if room < deep * 0.5 + 0.4 {
                        continue;
                    }
                    let plot = Rect {
                        mid: p,
                        half: DVec2::new(wide, deep) * 0.5,
                        yaw: a + PI,
                    };
                    let level = self.lie(&plot).is_some_and(|(a, b)| b - a < 2.6);
                    if level && self.free(&plot, PATH) {
                        self.plot(plot);
                        break;
                    }
                }
            }
            back += 2.2;
        }
    }

    /// How far it is from `p` to the nearest thing or road; 0 where the smallest plot would not
    /// fit (most of the ground, so it is found out quickly).
    fn room(&self, p: DVec2) -> f64 {
        let mut room = f64::MAX;
        for t in self.plan.taken.iter().chain(&self.plan.ways) {
            room = room.min(t.away(p));
            if room < 2.8 {
                return 0.0;
            }
        }
        room
    }

    /// Sheds along the foot of the walls, their backs to them.
    fn sheds(&mut self, ring: &[(DVec2, bool)], middle: DVec2) {
        for (i, &(a, gate)) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()].0;
            let (d, len) = ((b - a).normalize_or_zero(), a.distance(b));
            let mut yaw = yaw_of(DVec2::new(d.y, -d.x));
            if facing(yaw).dot(middle - a) < 0.0 {
                yaw += PI;
            }
            // (Clear of the towers and their doors, and of the way in.)
            let (mut s, end) = (5.0, len - 5.0);
            while !gate && s < end - 3.4 {
                let long = self.rng.range(4.0, 6.4).min(end - s);
                if self.rng.chance(62) {
                    let foot = a + d * (s + long * 0.5);
                    self.shed(foot, yaw, long);
                }
                s += long + self.rng.range(0.6, 4.0);
            }
        }
    }

    /// One shed whose back is at the wall that stands over `foot`: the nearest place clear of it.
    fn shed(&mut self, foot: DVec2, yaw: f64, long: f64) {
        for k in 0..12 {
            let away = SHED * 0.5 + 0.6 + 0.15 * k as f64;
            let rect = Rect {
                mid: foot + facing(yaw) * away,
                half: DVec2::new(long, SHED) * 0.5,
                yaw,
            };
            if !self.free(&rect, 0.03) {
                continue;
            }
            if self.lie(&rect).is_some_and(|(a, b)| b - a < 0.9) {
                let cover = self.cover();
                let size = [long as f32 - 0.5, 3.0, SHED as f32];
                let shed = KitPiece::new("lean_to", Style::Timber).sized(size);
                self.plan.taken.push(rect);
                self.stand(shed.cover(cover), rect.mid, yaw);
            }
            return;
        }
    }

    /// A plot: what grows or lies on it and what is round it.
    fn plot(&mut self, r: Rect) {
        let (wide, deep) = (r.half.x * 2.0, r.half.y * 2.0);
        let used = match self.rng.below(100) {
            0..36 => Use::Crops,
            36..56 if deep > 7.0 => Use::Orchard,
            56..74 if wide > 7.0 => Use::Washing,
            74..81 => Use::Flowers,
            81..90 => Use::Hay,
            90.. if deep < 8.0 => Use::Wood,
            _ => Use::Crops,
        };
        match used {
            Use::Crops => self.crops(&r),
            Use::Orchard => self.fruit(&r),
            Use::Washing => self.washing(&r),
            Use::Flowers => self.flowers(&r),
            Use::Hay => self.scatter(&r, &["hay", "hay", "cart", "hay"]),
            Use::Wood => self.scatter(&r, &["timber_stack", "woodpile", "crate", "barrel"]),
        }
        let round = match (used, self.rng.below(100)) {
            (Use::Flowers, _) | (_, 0..6) => KitPiece::new("hedge", Style::Timber),
            (_, 6..20) => KitPiece::new("hedge", Style::Timber).flags(garden::HEDGE_THORN),
            (_, 20..46) => KitPiece::new("fence", Style::Stone),
            _ => KitPiece::new("fence", Style::Timber),
        };
        self.close(&r, &round);
        if used == Use::Wood {
            // (Trodden bare.)
            self.plan.taken.push(r);
        } else {
            self.green(r);
        }
    }

    /// `piece` in long stretches along the edges of `r`, open in the middle of its front.
    fn close(&mut self, r: &Rect, piece: &KitPiece) {
        const GATE: f64 = 1.3;
        for side in 0..4 {
            let yaw = r.yaw + FRAC_PI_2 * side as f64;
            let (half, out) = if side % 2 == 0 {
                (r.half.x, r.half.y)
            } else {
                (r.half.y, r.half.x)
            };
            let runs: &[(f64, f64)] = if side == 0 {
                &[(-half, -GATE * 0.5), (GATE * 0.5, half)]
            } else {
                &[(-half, half)]
            };
            for &(from, to) in runs {
                let n = ((to - from) / 4.4).ceil().max(1.0);
                let step = (to - from) / n;
                for k in 0..n as usize {
                    let along = from + step * (k as f64 + 0.5);
                    let p = r.mid + facing(yaw + FRAC_PI_2) * along + facing(yaw) * out;
                    self.few(piece.clone().sized([step as f32, 0.0, 0.0]), p, yaw, 3);
                }
            }
        }
    }

    /// [`stand`](Self::stand) with one of `n` seeds: what there is a lot of shares its meshes.
    fn few(&mut self, piece: KitPiece, p: DVec2, yaw: f64, n: u32) {
        if let Some(at) = self.on_ground(p) {
            let seed = self.rng.below(n);
            self.plan.loose.push((piece.seed(seed), turned(at, yaw)));
        }
    }

    /// Where something `half` meters to each side lies at `p`: as the ground slopes there, so
    /// that no side of it is under the grass and none over it.
    pub(super) fn lying(&mut self, p: DVec2, yaw: f64, half: f64) -> Option<Transform> {
        let axes = [facing(yaw + FRAC_PI_2), facing(yaw)];
        let mut height = 0.0;
        let mut sides = [Vec3::ZERO; 2];
        for (side, d) in sides.iter_mut().zip(axes) {
            let (a, b) = (
                self.on_ground(p - d * half)?.y,
                self.on_ground(p + d * half)?.y,
            );
            height += (a + b) * 0.25;
            *side = DVec3::new(d.x * half * 2.0, b - a, d.y * half * 2.0).as_vec3();
        }
        let out = sides[1].normalize();
        let up = out.cross(sides[0]).normalize();
        Some(Transform {
            translation: DVec3::new(p.x, height, p.y),
            rotation: Quat::from_mat3(&Mat3::from_cols(up.cross(out), up, out)),
            ..Transform::default()
        })
    }

    /// Tilled ground in squares with room to walk between, a barrel of rain by the gate.
    fn crops(&mut self, r: &Rect) {
        let (wide, deep) = (r.half.x * 2.0 - 1.0, r.half.y * 2.0 - 1.0);
        let rows = (deep / 3.4).round().max(1.0);
        let cols = (wide / (deep / rows)).floor().max(1.0);
        let each = (deep / rows).min(wide / cols);
        // (To the nearest decimeter: many plots, few meshes.)
        let bed = ((each - 0.35) * 10.0).floor() / 10.0;
        for i in 0..cols as usize {
            for j in 0..rows as usize {
                let u = (i as f64 + 0.5 - cols * 0.5) * each;
                let v = (j as f64 + 0.5 - rows * 0.5) * each;
                let p = r.mid + turn(r.yaw, DVec2::new(u, v));
                let piece = KitPiece::new("plot", Style::Timber).sized([bed as f32, 0.3, 0.0]);
                if let Some(at) = self.lying(p, r.yaw, bed * 0.5) {
                    let seed = self.rng.below(4);
                    self.plan.loose.push((piece.seed(seed), at));
                }
            }
        }
        let corner = r.mid + turn(r.yaw, r.half - 0.55);
        self.few(KitPiece::new("rain_barrel", Style::Timber), corner, 0.0, 4);
    }

    /// Fruit trees in rows, grass under them, a seat.
    fn fruit(&mut self, r: &Rect) {
        let cols = (r.half.x * 2.0 / 3.7).floor().max(1.0);
        let rows = (r.half.y * 2.0 / 3.7).floor().max(1.0);
        for i in 0..cols as usize {
            for j in 0..rows as usize {
                if self.rng.chance(8) {
                    continue;
                }
                let u = (i as f64 + 0.5 - cols * 0.5) * 3.7 + self.rng.range(-0.3, 0.3);
                let v = (j as f64 + 0.5 - rows * 0.5) * 3.7 + self.rng.range(-0.3, 0.3);
                if let Some(at) = self.on_ground(r.mid + turn(r.yaw, DVec2::new(u, v))) {
                    let size = self.rng.range(0.34, 0.48) as f32;
                    self.plan.trees.push(("rowan", at, size));
                }
            }
        }
        let seat = r.mid + turn(r.yaw, DVec2::new(-r.half.x + 1.5, r.half.y - 0.6));
        self.few(KitPiece::new("bench", Style::Timber), seat, r.yaw + PI, 4);
    }

    /// The week's washing on lines between posts, the tub it was done in under them.
    fn washing(&mut self, r: &Rect) {
        let long = r.half.x * 2.0 - 2.4;
        let lines = if r.half.y > 3.2 { 2 } else { 1 };
        for k in 0..lines {
            let v = (k as f64 - (lines - 1) as f64 * 0.5) * 2.6 - 0.5;
            let ends = [-1.0, 1.0].map(|s| r.mid + turn(r.yaw, DVec2::new(s * long * 0.5, v)));
            let [Some(a), Some(b)] = ends.map(|p| self.on_ground(p)) else {
                continue;
            };
            let mid = (a + b) * 0.5;
            let line = KitPiece::new("line", Style::Timber)
                .sized([long as f32, 0.16, (b.y - a.y) as f32])
                .flags(CLOTHESLINE | LINE_POSTS)
                .seed(self.rng.below(97));
            let at = DVec3::new(mid.x, a.y + LINE_HIGH as f64, mid.z);
            self.plan.loose.push((line, turned(at, r.yaw)));
        }
        let tub = r.mid + turn(r.yaw, DVec2::new(r.half.x - 1.6, r.half.y - 1.2));
        self.stand(KitPiece::new("wash_tub", Style::Timber), tub, r.yaw + 0.4);
    }

    /// Flowers along the hedge on three sides and a tub with a seat round it in the middle.
    fn flowers(&mut self, r: &Rect) {
        for side in 1..4 {
            // (Its back to the hedge, so it looks the other way.)
            let yaw = r.yaw + FRAC_PI_2 * side as f64;
            let (half, out) = if side % 2 == 0 {
                (r.half.x, r.half.y)
            } else {
                (r.half.y, r.half.x)
            };
            let long = ((half * 2.0 - 2.6) * 2.0).floor() * 0.5;
            let p = r.mid + facing(yaw) * (out - 0.85);
            let border =
                KitPiece::new("flower_border", Style::Timber).sized([long as f32, 1.5, 0.8]);
            self.stand(border, p, yaw + PI);
        }
        self.stand(KitPiece::new("tree_tub", Style::Timber), r.mid, r.yaw);
        if let Some(at) = self.on_ground(r.mid) {
            let top = at + DVec3::Y * 0.6;
            self.plan.trees.push(("hazel", top, 0.3));
        }
    }

    /// `goods` about the ground of `r`, clear of each other.
    fn scatter(&mut self, r: &Rect, goods: &[&'static str]) {
        let mut there: Vec<(DVec2, f64)> = Vec::new();
        for _ in 0..(r.half.x * r.half.y * 1.5) as usize {
            let key = goods[self.rng.below(goods.len() as u32) as usize];
            let room = match key {
                "timber_stack" => 1.8,
                "cart" => 1.7,
                "hay" | "woodpile" => 1.15,
                _ => 0.55,
            };
            let inside = r.half - (room + 0.3);
            if inside.min_element() < 0.0 {
                continue;
            }
            let at = DVec2::new(
                self.rng.range(-inside.x, inside.x),
                self.rng.range(-inside.y, inside.y),
            );
            if there.iter().any(|(q, far)| q.distance(at) < room + far) {
                continue;
            }
            there.push((at, room));
            let yaw = r.yaw + self.rng.range(-0.3, 0.3);
            self.stand(
                KitPiece::new(key, Style::Timber),
                r.mid + turn(r.yaw, at),
                yaw,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hill(p: DVec2) -> Option<f64> {
        Some(p.x * 0.05 + (p.y * 0.05).sin() * 1.5)
    }

    /// Hardly any ground inside the walls is left to nobody, and there is more than one thing
    /// done with it.
    #[test]
    fn a_walled_town_is_full_up_to_its_walls() {
        for size in 0..3 {
            for roll in 0..4 {
                let plan = lay_out(Kind::Town, size, DVec2::ZERO, 0.3, roll, "oak", &mut {
                    hill
                });
                let r = Kind::Town.reach(size) * 0.88;
                let (mut all, mut bare) = (0, 0);
                for (i, j) in (-60..=60).flat_map(|i| (-60..=60).map(move |j| (i, j))) {
                    let p = DVec2::new(i as f64, j as f64) * 1.5;
                    if p.length() < r {
                        all += 1;
                        let near = plan.taken.iter().chain(&plan.ways);
                        bare += usize::from(!near.into_iter().any(|t| t.holds(p, 1.6)));
                    }
                }
                assert!(
                    bare * 100 < all * 14,
                    "town {size} {roll}: {bare} of {all} bare"
                );
                let count = |key: &str| plan.loose.iter().filter(|(p, _)| p.piece == key).count();
                assert!(count("lean_to") > 4, "town {size} {roll}: few sheds");
                assert!(count("plot") > 10, "town {size} {roll}: few beds");
                assert!(plan.loose.len() < 3200, "{} pieces", plan.loose.len());
            }
        }
    }
}
