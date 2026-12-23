//! The places that are no village: a farmstead round its yard, a camp behind its stakes and an
//! abbey with its cloister.

use super::*;
use engine_kit::pieces::{camp, church};

/// A place's own axes: `u` meters to its right and `v` toward its gate, from its middle.
#[derive(Clone, Copy)]
struct Frame {
    middle: DVec2,
    yaw: f64,
}

impl Frame {
    fn at(&self, u: f64, v: f64) -> DVec2 {
        self.middle + facing(self.yaw + FRAC_PI_2) * u + facing(self.yaw) * v
    }

    /// A box `w` across and `d` deep about (`u`, `v`).
    fn rect(&self, u: f64, v: f64, w: f64, d: f64) -> Rect {
        Rect {
            mid: self.at(u, v),
            half: DVec2::new(w, d) * 0.5,
            yaw: self.yaw,
        }
    }
}

impl Site<'_> {
    /// A loose piece with room of its own `wide` meters across and deep; whether there was any.
    pub(super) fn put(
        &mut self,
        piece: KitPiece,
        p: DVec2,
        yaw: f64,
        wide: DVec2,
        gap: f64,
    ) -> bool {
        let room = Rect {
            mid: p,
            half: wide * 0.5,
            yaw,
        };
        if !self.free(&room, gap) || self.lie(&room).is_none_or(|(a, b)| b - a > 0.9) {
            return false;
        }
        self.plan.taken.push(room);
        self.stand(piece, p, yaw);
        true
    }

    /// Ground that nothing is built on and grass grows over: a churchyard, a garth, an orchard.
    pub(super) fn green(&mut self, r: Rect) {
        self.plan.planted.push(self.plan.taken.len());
        self.plan.taken.push(r);
    }

    /// Walls along the edges of `ring`, in stretches of about `each` meters that step with the
    /// ground, `deep` meters of them under it. `piece` makes one of a length; the gate's edge
    /// gets `gate` in its middle, `opening` wide.
    fn enclose(
        &mut self,
        ring: &[(DVec2, bool)],
        middle: DVec2,
        (each, deep): (f64, f64),
        piece: &dyn Fn(f64) -> KitPiece,
        (gate, opening): (&KitPiece, f64),
    ) {
        for (i, &(a, gated)) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()].0;
            let d = (b - a).normalize_or_zero();
            let mut out = yaw_of(DVec2::new(d.y, -d.x));
            if facing(out).dot((a + b) * 0.5 - middle) < 0.0 {
                out += PI;
            }
            let len = a.distance(b);
            let mut runs = vec![(0.0, len)];
            if gated {
                let (from, to) = ((len - opening) * 0.5, (len + opening) * 0.5);
                runs = vec![(0.0, from), (to, len)];
                self.stretch(a + d * len * 0.5, out, opening, deep, gate.clone());
            }
            for (from, to) in runs {
                let n = ((to - from) / each).round().max(1.0);
                let step = (to - from) / n;
                if step < 0.5 {
                    continue;
                }
                for k in 0..n as usize {
                    let mid = a + d * (from + (k as f64 + 0.5) * step);
                    self.stretch(mid, out, step, deep, piece(step + 0.03));
                }
            }
        }
    }

    /// One stretch of such a wall, no higher over the lowest ground under it than it goes down.
    fn stretch(&mut self, mid: DVec2, yaw: f64, len: f64, deep: f64, piece: KitPiece) {
        let rect = Rect {
            mid,
            half: DVec2::new(len * 0.5, 0.35),
            yaw,
        };
        let Some((low, high)) = self.lie(&rect) else {
            return;
        };
        let y = ((low + high) * 0.5).min(low + deep);
        let seed = self.rng.below(97);
        self.plan
            .loose
            .push((piece.seed(seed), turned(DVec3::new(mid.x, y, mid.y), yaw)));
        self.plan.taken.push(rect);
    }

    /// A post and rail fence, a hedge or a dry-stone wall round a box, open where a way of the
    /// place comes to it and in the middle of the side that looks at the gate.
    fn fence_in(&mut self, r: &Rect, piece: &KitPiece) {
        for side in 0..4 {
            let turned_by = FRAC_PI_2 * side as f64;
            let (half, out) = if side % 2 == 0 {
                (r.half.x, r.half.y)
            } else {
                (r.half.y, r.half.x)
            };
            let yaw = r.yaw + turned_by;
            let n = (half * 2.0 / CELL).round().max(1.0);
            let step = half * 2.0 / n;
            for k in 0..n as usize {
                let along = -half + step * (k as f64 + 0.5);
                if side == 0 && along.abs() < step * 0.6 {
                    continue;
                }
                let p = r.mid + facing(yaw + FRAC_PI_2) * along + facing(yaw) * out;
                if self.plan.ways.iter().any(|w| w.holds(p, 1.0)) {
                    continue;
                }
                let long = piece.clone().sized([step as f32, 0.0, 0.0]);
                self.stand(long, p, yaw);
            }
        }
    }

    // ----------------------------------------------------------------------- the farmstead

    /// A farm on its own: the house at the head of a yard with barns down both sides, a well,
    /// a duck pond, an orchard behind a hedge and fields beyond, a track out to the world.
    pub(super) fn farmstead(&mut self, size: usize, middle: DVec2, yaw: f64) {
        let f = Frame { middle, yaw };
        let k = size.min(2);
        let reach = self.kind.reach(size);
        let thatch = [Cover::Thatch, self.look.roofs[0]][usize::from(self.rng.chance(35))];
        let style = self.style();
        let deep = [15.0, 18.0, 22.0][k];
        let wide = [15.0, 17.0, 20.0][k];
        // The way in first: it runs up the yard to the door.
        let mut way = self.walk(f.at(0.0, deep * 0.5), yaw, reach + 34.0, 1.0);
        way.insert(0, f.at(0.0, 0.0));
        way.insert(0, f.at(0.6, -deep * 0.5 + 2.4));
        self.road("track", &way);
        let across = [3, 4, 5][k];
        let home: House = (
            "house",
            [across, 2, 2],
            style,
            Some(thatch),
            self.rng.chance(40),
        );
        for back in [0.0, 1.5, 3.0] {
            let at = f.at(0.0, -deep * 0.5 - 4.0 - back);
            if self.house(home, at, yaw, 0.6, SLOPE + 0.4) {
                break;
            }
        }
        // Barns look at the yard from both sides, the big one on the side of the fields.
        let far = if self.rng.chance(50) { 1.0 } else { -1.0 };
        let mut barns = vec![(far, [3, 2, 2], 0.0), (-far, [2, 2, 1], 2.0)];
        if size > 0 {
            barns.push((-far, [2, 2, 2], -7.5));
        }
        if size > 1 {
            barns.push((far, [2, 3, 2], -12.0));
        }
        let mut stands = Vec::new();
        for (side, cells, off) in barns {
            let barn: House = ("barn", cells, Style::Timber, Some(thatch), false);
            let half = cells[1] as f64 * CELL * 0.5;
            for more in [0.0, 1.5, 4.0] {
                let at = f.at(
                    side * (wide * 0.5 + half + more),
                    off + self.rng.range(-0.6, 0.6),
                );
                let face = yaw - side * FRAC_PI_2 + self.rng.range(-0.06, 0.06);
                if self.house(barn, at, face, 0.8, SLOPE) {
                    stands.push((at, face, cells));
                    break;
                }
            }
        }
        self.fronts(0);
        // The yard: well, cart, hay, wood, what the hens scratch about in.
        let side = -far * wide * 0.5;
        for (key, u, v, turn, room) in [
            ("well", side * 0.62, deep * 0.33, 0.2, 1.9),
            ("cart", -side * 0.62, deep * 0.46, 1.9, 2.6),
            ("hay", -side * 0.72, deep * 0.12, 0.0, 1.8),
            ("hay", -side * 0.9, deep * 0.3, 1.0, 1.8),
            ("woodpile", side * 0.7, -deep * 0.44, 0.0, 1.9),
            ("barrel", side * 0.52, -deep * 0.42, 0.0, 0.7),
            ("crate", -side * 0.55, -deep * 0.4, 0.4, 0.9),
        ] {
            let style = if key == "well" {
                Style::Stone
            } else {
                Style::Timber
            };
            let askew = self.rng.range(-0.2, 0.2);
            self.put(
                KitPiece::new(key, style),
                f.at(u, v),
                yaw + turn + askew,
                DVec2::splat(room),
                0.15,
            );
        }
        // The orchard behind a hedge, in rows.
        let rows = [3, 4, 5][k];
        let (ow, od) = (rows as f64 * 5.6, 3.0 * 5.6);
        'orchard: for (u, v) in [
            (-far * (wide * 0.5 + 12.0 + ow * 0.5), 0.0),
            (-far * ow * 0.2, -deep * 0.5 - 14.0 - od * 0.5),
            (far * ow * 0.7, -deep * 0.5 - 14.0 - od * 0.5),
        ] {
            let r = f.rect(u, v, ow, od);
            if !self.free(&r, 1.0) || self.lie(&r).is_none_or(|(a, b)| b - a > 5.0) {
                continue;
            }
            for i in 0..rows {
                for j in 0..3 {
                    if self.rng.chance(8) {
                        continue;
                    }
                    let (a, b) = (
                        u + (i as f64 + 0.5 - rows as f64 * 0.5) * 5.6 + self.rng.range(-0.4, 0.4),
                        v + (j as f64 - 1.0) * 5.6 + self.rng.range(-0.4, 0.4),
                    );
                    if let Some(at) = self.on_ground(f.at(a, b)) {
                        let tall = self.rng.range(0.42, 0.6) as f32;
                        self.plan.trees.push(("rowan", at, tall));
                    }
                }
            }
            let hedge = KitPiece::new("hedge", Style::Timber).flags(garden::HEDGE_THORN);
            self.fence_in(&r, &hedge);
            self.green(r);
            break 'orchard;
        }
        // Fields on the other side, each with its fence, as the ground lets them.
        let fields = [2, 4, 6][k];
        let mut laid = 0;
        for ring in 0..3 {
            for row in [0.0, 1.0, -1.0, 2.0] {
                if laid == fields {
                    break;
                }
                let u = far * (wide * 0.5 + 17.0 + ring as f64 * 13.6);
                let v = row * 10.2 + self.rng.range(-0.5, 0.5);
                let field: House = ("farm", [3, 2, 1], Style::Timber, None, false);
                if self.house(field, f.at(u, v), yaw, 1.2, SLOPE) {
                    laid += 1;
                }
            }
        }
        // Ducks want water.
        for (u, v) in [
            (side * 1.9, deep * 0.5 + 8.0),
            (-side * 1.9, deep * 0.5 + 8.0),
            (side * 0.2, -deep * 0.5 - 17.0),
        ] {
            let r = f.rect(u, v, 8.4, 8.4);
            if self.free(&r, 0.8) && self.lie(&r).is_some_and(|(a, b)| b - a < 0.55) {
                self.plan.taken.push(r);
                self.stand(KitPiece::new("pond", Style::Stone), f.at(u, v), yaw);
                break;
            }
        }
        self.yards(0, 100);
        self.trees(10 + 6 * k, middle, wide * 0.6, reach);
        self.trees(26 + 10 * k, middle, reach * 0.9, reach * 1.5);
    }

    // ---------------------------------------------------------------------------- the camp

    /// Tents about a fire; the commander's pavilion looks at the gate over it. Past a handful
    /// of travellers it has a ring of stakes round it and lookouts.
    pub(super) fn camp(&mut self, size: usize, middle: DVec2, yaw: f64) {
        let f = Frame { middle, yaw };
        let k = size.min(2);
        let r = self.kind.reach(size);
        let walled = size > 0;
        let mut ring = Vec::new();
        if walled {
            ring = self.ring(middle, r, &[yaw]);
            let piece =
                |len: f64| KitPiece::new("palisade", Style::Timber).sized([len as f32, 0.0, 0.0]);
            let gate = piece(7.0).flags(camp::PALISADE_GATE);
            let deep = camp::STAKED as f64 - 0.15;
            self.enclose(&ring, middle, (5.5, deep), &piece, (&gate, 7.0));
        }
        // The fire everybody eats at, logs about it.
        let mut fires = vec![(0.0, 0.0)];
        if size > 1 {
            fires.extend([(-r * 0.42, r * 0.2), (r * 0.42, r * 0.16)]);
        }
        for (i, &(u, v)) in fires.iter().enumerate() {
            let at = f.at(u, v);
            let fire = KitPiece::new("campfire", Style::Timber).flags(if i == 0 {
                0
            } else {
                camp::FIRE_BARE
            });
            if !self.put(fire, at, yaw, DVec2::splat(1.9), 0.3) {
                continue;
            }
            let logs = 4;
            let first = self.rng.range(0.2, 0.7);
            for j in 0..logs {
                if self.rng.chance(15) {
                    continue;
                }
                let a = yaw + first + TAU * j as f64 / logs as f64 + self.rng.range(-0.2, 0.2);
                let far = self.rng.range(2.1, 2.5);
                let long = self.rng.range(1.5, 2.2);
                self.put(
                    KitPiece::new("log_seat", Style::Timber).sized([long as f32, 0.0, 0.0]),
                    at + facing(a) * far,
                    a,
                    DVec2::new(long, 0.5),
                    0.1,
                );
            }
        }
        // The way in, as far as the fire.
        let edge = if walled { r } else { 9.0 };
        let way = [
            f.at(0.3, 3.6),
            f.at(-0.3, edge * 0.6),
            f.at(0.0, edge + 4.0),
        ];
        self.road("path", &way);
        let out = self.walk(way[2], yaw, 42.0, 1.0);
        self.road(if walled { "track" } else { "path" }, &out);
        // The pavilion at the back, its stores beside it.
        let grand = [4.6, 5.6, 6.6][k];
        let mut back = -(edge * 0.55).max(grand * 0.5 + 4.6);
        let striped = if self.rng.chance(50) {
            camp::PAVILION_STRIPED
        } else {
            0
        };
        let pavilion = KitPiece::new("pavilion", Style::Timber)
            .sized([grand as f32, (grand * 0.82) as f32, grand as f32])
            .flags(striped);
        if size > 0 || self.rng.chance(60) {
            for more in [0.0, 1.5, -1.5] {
                if self.put(
                    pavilion.clone(),
                    f.at(0.0, back + more),
                    yaw,
                    DVec2::splat(grand + 1.6),
                    0.2,
                ) {
                    back += more;
                    break;
                }
            }
        }
        for (key, u, v, turn, wide, deep) in [
            ("arms_rack", 1.0, 0.7, 0.0, 1.7, 0.7),
            ("crate", -1.0, 0.75, 0.3, 0.9, 0.9),
            ("crate", -1.24, 0.5, 0.9, 0.9, 0.9),
            ("barrel", -0.98, 0.42, 0.0, 0.7, 0.7),
            ("barrel", 1.32, 0.3, 0.0, 0.7, 0.7),
        ] {
            let (u, v) = (u * (grand * 0.5 + 1.5), back + v * (grand * 0.5 + 0.6));
            let turn = yaw + turn + self.rng.range(-0.15, 0.15);
            let piece = KitPiece::new(key, Style::Timber);
            self.put(piece, f.at(u, v), turn, DVec2::new(wide, deep), 0.05);
        }
        // Tents in a ring about the fire, or in two, each with its door to it.
        let rings: &[(f64, usize)] = match k {
            0 => &[(7.2, 9)],
            1 => &[(0.66, 16)],
            _ => &[(0.38, 11), (0.72, 24)],
        };
        for &(out, n) in rings {
            let out = if walled { r * out } else { out };
            for i in 0..n {
                let a = TAU * i as f64 / n as f64 + self.rng.range(-0.05, 0.05);
                // (Not before the gate; and out of a big camp one or two have left.)
                if (PI - (a - PI).abs()) * out < 4.6 || (walled && self.rng.chance(10)) {
                    continue;
                }
                let at = middle + facing(yaw + a) * (out + self.rng.range(-0.5, 0.5));
                let open = if self.rng.chance(45) {
                    camp::TENT_OPEN
                } else {
                    0
                };
                let size = [
                    self.rng.range(2.2, 2.7) as f32,
                    self.rng.range(1.75, 2.05) as f32,
                    self.rng.range(3.1, 3.7) as f32,
                ];
                let turn = yaw + a + PI + self.rng.range(-0.16, 0.16);
                let tent = KitPiece::new("tent", Style::Timber).sized(size).flags(open);
                self.put(tent, at, turn, DVec2::new(3.3, 4.6), 0.1);
            }
        }
        // Lookouts inside the ring's corners.
        let mut towers = 0;
        let want = [0, 2, 3][k];
        for i in 0..ring.len() * 2 {
            if towers == want {
                break;
            }
            let (corner, _) = ring[(i * 2 + 1) % ring.len()];
            let inward = (middle - corner).normalize_or_zero();
            let at = corner + inward * 3.6;
            let tower = KitPiece::new("watch_tower", Style::Timber);
            if self.put(tower, at, yaw_of(-inward), DVec2::splat(4.6), 0.1) {
                towers += 1;
            }
        }
        // What an army leaves about.
        let lots = [
            ("woodpile", 2.2, 2),
            ("hay", 1.9, 2),
            ("cart", 3.0, 2),
            ("barrel", 0.8, 3),
        ];
        for (key, room, n) in lots {
            for _ in 0..n * (k + 1) {
                for _ in 0..10 {
                    let a = self.rng.range(0.0, TAU);
                    let p = middle + facing(a) * edge * self.rng.range(0.4, 0.9);
                    let piece = KitPiece::new(key, Style::Timber);
                    if self.put(piece, p, a, DVec2::splat(room), 0.2) {
                        break;
                    }
                }
            }
        }
        self.trees(24 + 10 * k, middle, edge + 6.0, edge * 2.1 + 6.0);
    }

    // --------------------------------------------------------------------------- the abbey

    /// An abbey behind its wall: the church with its two towers beside the cloister, the
    /// refectory and the dormitory on the cloister's other sides, the churchyard with its high
    /// cross beyond the church, herbs, an orchard, a fish pond and a guest house by the gate.
    pub(super) fn abbey(&mut self, size: usize, middle: DVec2, yaw: f64) {
        let f = Frame { middle, yaw };
        let k = size.min(2);
        let r = self.kind.reach(size);
        let c = [20.0, 24.0, 28.0][k];
        // The church stands to one side of the cloister, its front to the gate.
        let side = if self.rng.chance(50) { 1.0 } else { -1.0 };
        let (cu, cv) = (side * 5.0, -r * 0.16);
        let slate = Some(Cover::Slate);
        let walk = f.rect(cu, cv, c, c);
        let Some((low, high)) = self.lie(&walk) else {
            return;
        };
        if high - low > 1.5 {
            return;
        }
        let at = f.at(cu, cv);
        let seed = self.rng.below(97);
        self.plan.loose.push((
            KitPiece::new("cloister", Style::Stone)
                .cover(Cover::Slate)
                .sized([c as f32, 0.0, c as f32])
                .seed(seed),
            turned(DVec3::new(at.x, high - 0.05, at.y), yaw),
        ));
        // Its four walks are floor; its garth is grass, with a well and flowers.
        let deep = 3.8;
        for (u, v, w, d) in [
            (0.0, (c - deep) * 0.5, c, deep),
            (0.0, -(c - deep) * 0.5, c, deep),
            ((c - deep) * 0.5, 0.0, deep, c - deep * 2.0),
            (-(c - deep) * 0.5, 0.0, deep, c - deep * 2.0),
        ] {
            self.plan.taken.push(f.rect(cu + u, cv + v, w, d));
        }
        let garth = c - deep * 2.0;
        self.stand(KitPiece::new("well", Style::Stone), at, yaw);
        for (u, v) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let bed = KitPiece::new("flower_border", Style::Timber).sized([
                (garth * 0.3) as f32,
                0.9,
                0.8,
            ]);
            let p = f.at(cu + u * garth * 0.27, cv + v * garth * 0.3);
            self.stand(bed, p, yaw + if v > 0.0 { 0.0 } else { PI });
        }
        self.green(f.rect(cu, cv, garth, garth));
        // The church.
        let church: House = ("church", [3, 6, 3], Style::Castle, slate, false);
        let nave = f.at(cu - side * (c * 0.5 + 6.0 + 0.6), cv + 2.0);
        let mut front = None;
        if self.house(church, nave, yaw, 0.3, 2.4) {
            front = Some(nave + facing(yaw) * 14.5);
        }
        // The refectory behind, the dormitory on the far side, their doors outward.
        let stone = Style::Stone;
        let long = (c / CELL) as i32;
        let hall: House = ("house", [long - 1, 2, 2], stone, slate, false);
        self.house(hall, f.at(cu, cv - c * 0.5 - 4.5), yaw + PI, 0.2, 2.4);
        let beds: House = ("house", [long, 2, 2], stone, slate, false);
        self.house(
            beds,
            f.at(cu + side * (c * 0.5 + 4.5), cv),
            yaw + side * FRAC_PI_2,
            0.2,
            2.4,
        );
        // The wall round it all, and the way from its gate to the church's door and the
        // cloister's.
        let ring = self.ring(middle, r, &[yaw]);
        let piece = |len: f64| KitPiece::new("half", Style::Stone).sized([len as f32, 2.9, 0.6]);
        let gate = KitPiece::new("arch", Style::Castle).sized([4.0, 4.4, 1.1]);
        self.enclose(&ring, middle, (4.0, -0.08), &piece, (&gate, 4.0));
        let door = front.unwrap_or(f.at(cu, cv + c * 0.5 + 3.0));
        let fork = f.at(0.0, r * 0.62);
        self.road(
            "street",
            &[f.at(0.0, r + 5.0), f.at(0.0, r - 3.0), fork, door],
        );
        self.road("path", &[fork, f.at(cu, cv + c * 0.5 + 1.0)]);
        let out = self.walk(f.at(0.0, r + 5.0), yaw, 46.0, 1.0);
        self.road("track", &out);
        // The churchyard beyond the church: rows of graves about the high cross.
        let (gw, gd) = ([13.0, 16.0, 19.0][k], [18.0, 22.0, 26.0][k]);
        let gu = cu - side * (c * 0.5 + 13.6 + gw * 0.5);
        let yard = f.rect(gu, cv, gw, gd);
        if self.free(&yard, 0.2) && self.lie(&yard).is_some() {
            self.graves(&yard);
            let low_wall = KitPiece::new("fence", Style::Stone);
            self.fence_in(&yard, &low_wall);
            self.green(yard);
        }
        // Who comes to stay, who shoes their horses, where the corn is kept.
        let guests: House = ("house", [3, 2, 2], stone, slate, true);
        let barn: House = (
            "barn",
            [2, 3, 2],
            Style::Timber,
            Some(Cover::Shingle),
            false,
        );
        let smithy: House = ("smithy", [2, 2, 1], stone, slate, false);
        let cottage: House = ("cottage", [2, 2, 1], stone, Some(Cover::Thatch), false);
        let mut wants = vec![
            (guests, side * 13.0, r * 0.6),
            (barn, side * r * 0.56, r * 0.3),
        ];
        if size > 0 {
            wants.push((smithy, -side * 13.0, r * 0.66));
            wants.push((cottage, -side * r * 0.5, r * 0.42));
        }
        if size > 1 {
            wants.push((barn, side * r * 0.62, -r * 0.45));
            wants.push((cottage, side * 27.0, r * 0.5));
        }
        for (house, u, v) in wants {
            for (du, dv) in [
                (0.0, 0.0),
                (3.0, -2.0),
                (-3.0, -2.0),
                (0.0, 4.0),
                (0.0, -6.0),
            ] {
                let p = f.at(u + du, v + dv);
                let inward = yaw_of(f.at(0.0, r * 0.4) - p);
                // (Square to the abbey, as monks build.)
                let turns = ((inward - yaw) / FRAC_PI_2).round();
                if p.distance(middle) < r - 8.0
                    && self.house(house, p, yaw + turns * FRAC_PI_2, 0.8, SLOPE)
                {
                    break;
                }
            }
        }
        // Herbs in beds, a fish pond, an orchard, and what stands about.
        'herbs: for (u, v) in [
            (side * r * 0.45, -r * 0.62),
            (-side * r * 0.3, -r * 0.66),
            (side * 8.0, r * 0.36),
        ] {
            let bed_room = f.rect(u, v, 10.4, 7.0);
            if !self.free(&bed_room, 0.5) || self.lie(&bed_room).is_none_or(|(a, b)| b - a > 1.4) {
                continue;
            }
            for i in 0..3 {
                for j in 0..2 {
                    let p = f.at(u + (i as f64 - 1.0) * 3.4, v + (j as f64 - 0.5) * 2.9);
                    let bed = KitPiece::new("flower_border", Style::Timber).sized([2.8, 0.6, 1.5]);
                    self.stand(bed, p, yaw);
                }
            }
            self.green(bed_room);
            break 'herbs;
        }
        for (u, v) in [
            (side * r * 0.3, r * 0.42),
            (side * r * 0.62, 0.0),
            (-side * r * 0.35, -r * 0.6),
            (0.0, -r * 0.75),
        ] {
            let pond = f.rect(u, v, 8.4, 8.4);
            if self.free(&pond, 0.6) && self.lie(&pond).is_some_and(|(a, b)| b - a < 0.55) {
                self.plan.taken.push(pond);
                self.stand(KitPiece::new("pond", Style::Stone), f.at(u, v), yaw);
                break;
            }
        }
        for (key, u, v, room) in [
            ("cart", side * 8.0, r * 0.7, 3.0),
            ("woodpile", side * (c * 0.5 + 12.0), cv - 9.0, 2.2),
            ("hay", side * r * 0.5, r * 0.12, 1.9),
            ("bench", -side * 4.0, r * 0.4, 1.9),
        ] {
            let turn = yaw + self.rng.range(-0.3, 0.3);
            self.put(
                KitPiece::new(key, Style::Timber),
                f.at(u, v),
                turn,
                DVec2::splat(room),
                0.2,
            );
        }
        self.yards(0, 70);
        self.trees(12 + 6 * k, middle, 14.0, r - 4.0);
        self.trees(34 + 12 * k, middle, r + 6.0, r * 1.7);
    }

    /// Rows of old graves in a yard, no two alike, about a high cross.
    fn graves(&mut self, yard: &Rect) {
        let f = Frame {
            middle: yard.mid,
            yaw: yard.yaw,
        };
        self.stand(
            KitPiece::new("high_cross", Style::Stone),
            yard.mid,
            yard.yaw,
        );
        let (cols, rows) = (
            ((yard.half.x * 2.0 - 2.0) / 2.05) as usize,
            ((yard.half.y * 2.0 - 2.0) / 3.3) as usize,
        );
        for i in 0..cols {
            for j in 0..rows {
                let u = (i as f64 + 0.5 - cols as f64 * 0.5) * 2.05 + self.rng.range(-0.2, 0.2);
                let v = (j as f64 + 0.5 - rows as f64 * 0.5) * 3.3 + self.rng.range(-0.25, 0.25);
                // (The cross has room, and so has the way to it.)
                if u.hypot(v) < 3.0 || (u.abs() < 1.2 && v > 0.0) || self.rng.chance(24) {
                    continue;
                }
                let kind = match self.rng.below(100) {
                    0..44 => 0,
                    44..66 => church::GRAVE_CROSS,
                    66..80 => church::GRAVE_SLAB,
                    _ => church::GRAVE_WOOD,
                };
                let turn = yard.yaw + self.rng.range(-0.09, 0.09);
                let grave = KitPiece::new("gravestone", Style::Stone).flags(kind);
                self.stand(grave, f.at(u, v), turn);
            }
        }
    }
}
