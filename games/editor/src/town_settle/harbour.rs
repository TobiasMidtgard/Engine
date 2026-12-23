//! A fishing village on a shore: a street along the water with the strand before it, nets and
//! boats on that, piers out over the water, houses that look at the sea and a light at the end
//! of it.

use engine_kit::pieces::boats::{MAST_DOWN, OFF_QUAY, TIED_LEFT, TIED_RIGHT};
use engine_kit::pieces::{crossings, landmarks, water};

use super::*;

/// How far the middle of the street keeps from the water's edge, and how wide it is, meters.
const STRAND: f64 = 11.0;
const STREET: f64 = 4.6;
/// How high a pier's planks lie over the water.
const DECK: f64 = 0.95;
/// The stage at a long pier's end, across and out.
const STAGE: [f64; 2] = [9.0, 3.2];
/// How far under the cursor the sea comes up to where there was none, and how long the wind
/// has worked on its waves, meters.
pub const STEP_BACK: f64 = 1.1;
pub(super) const FETCH: f32 = 900.0;
/// Water narrower than this is a brook or a pond, and nobody's harbour.
const OPEN: [f64; 4] = [5.0, 11.0, 18.0, 26.0];

/// The water's edge, point by point: where, and which way the water lies.
type Shore = Vec<(DVec2, DVec2)>;

/// The box a boat or a pier covers.
fn under((piece, at): &(KitPiece, Transform)) -> Rect {
    let size = piece.size();
    let x = at.rotation * Vec3::X;
    Rect {
        mid: flat(at.translation),
        half: DVec2::new(size.x as f64 * 0.5, size.z as f64 * 0.5),
        yaw: (-x.z as f64).atan2(x.x as f64),
    }
}

impl Site<'_> {
    /// The last dry ground from `from` on toward `to`; `None` if that starts wet or meets no
    /// water within `far`.
    fn edge(&mut self, from: DVec2, to: DVec2, far: f64) -> Option<DVec2> {
        (self.ground)(from)?;
        let mut dry = 0.0;
        while (self.ground)(from + to * (dry + 2.0)).is_some() {
            dry += 2.0;
            if dry > far {
                return None;
            }
        }
        let mut wet = dry + 2.0;
        for _ in 0..5 {
            let mid = (dry + wet) * 0.5;
            if (self.ground)(from + to * mid).is_some() {
                dry = mid;
            } else {
                wet = mid;
            }
        }
        Some(from + to * dry)
    }

    /// The shore nearest to `middle`, itself on land or in the water, and which way the water
    /// lies there.
    fn shore(&mut self, middle: DVec2, far: f64) -> Option<(DVec2, DVec2)> {
        let round = |k: usize| facing(TAU * k as f64 / 24.0);
        let mut from = middle;
        if (self.ground)(middle).is_none() {
            let mut land = None;
            'out: for ring in 1..=(far / 4.0) as usize {
                for k in 0..24 {
                    let p = middle + round(k) * ring as f64 * 4.0;
                    if (self.ground)(p).is_some() && (self.ground)(p + round(k) * 8.0).is_some() {
                        land = Some(p + round(k) * 8.0);
                        break 'out;
                    }
                }
            }
            from = land?;
        }
        let mut best: Option<(f64, DVec2, DVec2)> = None;
        for k in 0..24 {
            let Some(at) = self.edge(from, round(k), far) else {
                continue;
            };
            let away = at.distance(from);
            let open = OPEN
                .iter()
                .all(|s| (self.ground)(at + round(k) * *s).is_none());
            if open && best.is_none_or(|b| away < b.0) {
                best = Some((away, at, round(k)));
            }
        }
        let (_, at, mut out) = best?;
        // Square to the shore as it runs a few strides to either side.
        let t = DVec2::new(-out.y, out.x);
        let beside = [-9.0, 9.0].map(|s| self.edge(at + t * s - out * 9.0, out, 24.0));
        if let [Some(a), Some(b)] = beside {
            let d = (b - a).normalize_or(t);
            out = DVec2::new(d.y, -d.x);
        }
        Some((at, out))
    }

    /// The shore followed `reach` meters to both sides of a point of it, as far as it doesn't
    /// turn its back on the place.
    fn strand(&mut self, at: DVec2, out: DVec2, reach: f64) -> Shore {
        const STRIDE: f64 = 6.0;
        let mut whole = vec![(at, out)];
        for side in [-1.0, 1.0] {
            let (mut p, mut n) = (at, out);
            let mut run = Vec::new();
            for _ in 0..(reach / STRIDE) as usize {
                let t = DVec2::new(-n.y, n.x) * side;
                let next = [15.0, 8.0, 3.0]
                    .into_iter()
                    .find_map(|back| self.edge(p + t * STRIDE - n * back, n, back + 15.0));
                let Some(q) = next else {
                    break;
                };
                let d = (q - p).normalize_or(t);
                let there = DVec2::new(d.y, -d.x) * side;
                if there.dot(out) < 0.4 {
                    break;
                }
                n = (n * 1.4 + there).normalize_or(n);
                p = q;
                run.push((p, n));
            }
            if side < 0.0 {
                run.reverse();
                run.append(&mut whole);
                whole = run;
            } else {
                whole.append(&mut run);
            }
        }
        whole
    }

    /// The line of the street behind the strand: its longest stretch about the middle that
    /// climbs no more than a cart can.
    fn quay(&mut self, shore: &Shore, at: DVec2, reach: f64) -> Vec<DVec2> {
        let mut line: Vec<DVec2> = shore.iter().map(|(p, n)| *p - *n * STRAND).collect();
        for _ in 0..3 {
            let was = line.clone();
            for i in 1..line.len().saturating_sub(1) {
                line[i] = (was[i - 1] + was[i] * 2.0 + was[i + 1]) * 0.25;
            }
        }
        line.dedup_by(|b, a| a.distance(*b) < 3.0);
        let Some(mid) = (0..line.len()).min_by(|a, b| {
            let far = |i: usize| line[i].distance(at);
            far(*a).total_cmp(&far(*b))
        }) else {
            return line;
        };
        let mut goes = |a: DVec2, b: DVec2| match ((self.ground)(a), (self.ground)(b)) {
            (Some(p), Some(q)) => (p - q).abs() / a.distance(b).max(0.1) < 0.3,
            _ => false,
        };
        let (mut first, mut last) = (mid, mid);
        while first > 0
            && line[first - 1].distance(at) < reach
            && goes(line[first], line[first - 1])
        {
            first -= 1;
        }
        while last + 1 < line.len()
            && line[last + 1].distance(at) < reach
            && goes(line[last], line[last + 1])
        {
            last += 1;
        }
        line[first..=last].to_vec()
    }

    /// A pier straight out from the shore at `edge`, `long` meters over the water, boats tied up
    /// on both sides of it; with a `head` it ends in a stage across.
    fn pier(&mut self, edge: DVec2, out: DVec2, long: f64, head: bool) {
        let Some(low) = (self.ground)(edge) else {
            return;
        };
        // It starts where the strand is as high as its planks.
        let mut back = 1.0;
        while back < STRAND - STREET {
            match (self.ground)(edge - out * back) {
                Some(y) if y < low + DECK * 0.7 => back += 0.5,
                _ => break,
            }
        }
        let (along, across) = (yaw_of(out) - FRAC_PI_2, DVec2::new(-out.y, out.x));
        let wide = if head { 2.3 } else { 1.8 };
        let at = |p: DVec2, y: f64, yaw: f64| turned(DVec3::new(p.x, y, p.y), yaw);
        let walk = KitPiece::new("pile_walk", Style::Timber)
            .sized([(back + long) as f32, 0.4, wide as f32])
            .flags(crossings::NO_RAIL)
            .seed(self.rng.below(97));
        let mid = edge + out * (long - back) * 0.5;
        self.plan.afloat.push((walk, at(mid, DECK, along)));
        self.plan.taken.push(Rect {
            mid: edge - out * back * 0.5,
            half: DVec2::new(wide * 0.5 + 0.5, back * 0.5 + 0.8),
            yaw: yaw_of(out),
        });
        let end = edge + out * long;
        let lamp = |rng: &mut Rng| {
            let storm = if rng.chance(50) { water::STORM } else { 0 };
            KitPiece::new("boat_lamp", Style::Timber)
                .sized([0.7, 2.6, 0.3])
                .flags(storm)
        };
        // Each with its place and which way its x looks.
        let mut things: Vec<(KitPiece, DVec2, DVec2)> = Vec::new();
        let plain = |key: &str| KitPiece::new(key, Style::Timber);
        if head {
            let stage = plain("pile_walk")
                .sized([STAGE[0] as f32, 0.4, STAGE[1] as f32])
                .flags(crossings::NO_RAIL)
                .seed(self.rng.below(97));
            let mid = end + out * (STAGE[1] * 0.5 + 0.02);
            self.plan
                .afloat
                .push((stage, at(mid, DECK - 0.02, yaw_of(out) + PI)));
            let (u, v) = (STAGE[0] * 0.5, STAGE[1] * 0.5);
            things.extend([
                (
                    lamp(&mut self.rng),
                    mid + across * (u - 0.2) + out * (v - 0.2),
                    across,
                ),
                (
                    lamp(&mut self.rng),
                    mid - across * (u - 0.2) + out * (v - 0.2),
                    -across,
                ),
                (plain("eel_pots"), mid + across * (u - 1.1), out),
                (plain("barrel"), mid - across * (u - 0.8) - out * 0.5, out),
                (
                    plain("barrel"),
                    mid - across * (u - 1.5) - out * 0.8,
                    across,
                ),
                (
                    plain("crate"),
                    mid - across * (u - 1.2) + out * 0.5,
                    across + out,
                ),
                (
                    plain("net_rack"),
                    mid + across * 0.4 - out * (v - 0.7),
                    across,
                ),
            ]);
        } else {
            let side = across * (wide * 0.5 - 0.15);
            things.extend([
                (lamp(&mut self.rng), end - out * 0.5 - side, -across),
                (plain("crate"), end - out * 1.4 + side * 0.5, out),
            ]);
        }
        let halfway = edge + out * long * 0.45 + across * (wide * 0.5 - 0.12);
        things.push((lamp(&mut self.rng), halfway, across));
        for (piece, p, x) in things {
            let piece = piece.seed(self.rng.below(97));
            self.plan
                .afloat
                .push((piece, at(p, DECK - 0.02, yaw_of(x) - FRAC_PI_2)));
        }
        // Boats on both sides, bow in or bow out, and not at every berth.
        for side in [-1.0, 1.0] {
            let mut s = 3.5 + self.rng.range(0.0, 1.5);
            loop {
                // (The first berth is always somebody's who fishes.)
                let first = side < 0.0 && s < 5.1;
                let boat = self.some_boat(long - s - 0.4, first);
                let Some((piece, [length, breadth])) = boat else {
                    break;
                };
                let off = side * (wide * 0.5 + OFF_QUAY as f64 + breadth * 0.5);
                let p = edge + out * (s + length * 0.5) + across * off;
                s += length + self.rng.range(0.7, 1.6);
                if self.rng.chance(16) && !first {
                    continue;
                }
                // (Its x is its bow, and its z its right side.)
                let inward = self.rng.chance(35);
                let (bow, right) = if inward { (-out, -side) } else { (out, side) };
                let tied = if right < 0.0 { TIED_RIGHT } else { TIED_LEFT };
                let flags = piece.flags | tied;
                self.moor(piece.flags(flags), p, bow, [length, breadth]);
            }
        }
    }

    /// Puts a boat `size` long and wide on the water at `p`, her bow toward `bow`, if there is
    /// water under all of her and nothing else lies there.
    fn moor(&mut self, piece: KitPiece, p: DVec2, bow: DVec2, size: [f64; 2]) {
        let right = DVec2::new(-bow.y, bow.x);
        let wet = [-0.5, 0.0, 0.5].into_iter().all(|u| {
            [-0.5, 0.5]
                .into_iter()
                .all(|v| (self.ground)(p + bow * (u * size[0]) + right * (v * size[1])).is_none())
        });
        let yaw = yaw_of(bow) - FRAC_PI_2;
        let boat = (piece, turned(DVec3::new(p.x, 0.0, p.y), yaw));
        let here = under(&boat);
        // (Not the lanterns and casks on a pier: the boats that are there, and the piers.)
        let mut large = self.plan.afloat.iter().filter(|o| o.0.size().x > 3.0);
        if wet && !large.any(|o| under(o).meets(&here, 0.25)) {
            self.plan.afloat.push(boat);
        }
    }

    /// A boat that lies along a pier in `room` meters, and how long and broad she is: mostly
    /// those that fish, here and there one that brings barrels or that somebody lives on.
    fn some_boat(&mut self, room: f64, fishes: bool) -> Option<(KitPiece, [f64; 2])> {
        let long = self.rng.range(7.4, 9.2);
        let (key, long, slim) = match self.rng.below(if fishes { 58 } else { 100 }) {
            0..58 => ("fishing_boat", long, 0.305),
            58..68 => ("barge", 10.8, 0.29),
            68..76 => ("houseboat", 9.8, 0.36),
            _ => ("rowing_boat", long * 0.62, 0.33),
        };
        let (key, long, slim) = match room {
            r if r > long => (key, long, slim),
            r if r > 7.4 => ("fishing_boat", 7.4, 0.32),
            r if r > 4.6 => ("rowing_boat", 4.6, 0.33),
            _ => return None,
        };
        let size = [long, long * slim];
        let mast = if self.rng.chance(45) { MAST_DOWN } else { 0 };
        let piece = KitPiece::new(key, Style::Timber)
            // (How high the quay is that she is tied to.)
            .sized([size[0] as f32, (DECK + 0.03) as f32, size[1] as f32])
            .flags(mast)
            .seed(self.rng.below(97));
        Some((piece, size))
    }

    /// A boat out on the water.
    fn boat(&mut self, p: DVec2, yaw: f64) {
        let Some((piece, size)) = self.some_boat(20.0, false) else {
            return;
        };
        self.moor(piece, p, facing(yaw + FRAC_PI_2), size);
    }

    /// A boat drawn up on the strand, leaning on its bilge.
    fn beached(&mut self, p: DVec2, yaw: f64) -> bool {
        let room = Rect {
            mid: p,
            half: DVec2::new(3.0, 1.2),
            yaw,
        };
        let Some((low, high)) = self.lie(&room) else {
            return false;
        };
        if !self.free(&room, 0.3) || high - low > 1.6 {
            return false;
        }
        let bow = facing(yaw + FRAC_PI_2);
        let ends = [-2.2, 2.2].map(|s| (self.ground)(p + bow * s).unwrap_or(low));
        let pitch = ((ends[1] - ends[0]) / 4.4).atan();
        let lean = self.rng.range(0.16, 0.26) * if self.rng.chance(50) { 1.0 } else { -1.0 };
        let y = (ends[0] + ends[1]) * 0.5 + 0.21;
        let mut at = turned(DVec3::new(p.x, y, p.y), yaw);
        at.rotation *= Quat::from_rotation_z(pitch as f32) * Quat::from_rotation_x(lean as f32);
        let boat = KitPiece::new("rowing_boat", Style::Timber)
            .sized([4.7, 1.0, 1.6])
            .seed(self.rng.below(97));
        self.plan.loose.push((boat, at));
        self.plan.taken.push(room);
        true
    }

    /// The whole place.
    pub(super) fn harbour(&mut self, size: usize, middle: DVec2) {
        let k = size.min(2);
        let (reach, most) = (self.kind.reach(size), self.kind.houses(size));
        let Some((at, out)) = self.shore(middle, reach) else {
            return;
        };
        let shore = self.strand(at, out, reach + 26.0);
        let street = self.quay(&shore, at, reach);
        if length(&street) < 24.0 {
            return;
        }
        self.plan.sea = true;
        // Sand and pebbles along the water. (No road that anything has to keep off.)
        let beach = shore.iter().filter_map(|(p, _)| self.on_ground(*p));
        let beach: Vec<DVec3> = beach.collect();
        self.plan.roads.push(("strand", beach));
        self.plan.middle = at - out * (STRAND + 8.0);
        self.road("street", &street);
        let street = ease(&street);
        let here = nearest(&street, at);
        // The way up from the water into the land, and on to the next place.
        let (gate, _) = along(&street, here);
        let lane = self.walk(gate, yaw_of(-out), reach * 0.75, 1.0);
        let lane_kind = if size > 0 { "street" } else { "track" };
        if lane.len() > 2 {
            self.road(lane_kind, &lane);
            let (end, d) = along(&lane, length(&lane));
            let on = self.walk(end, yaw_of(d), 56.0, 1.0);
            self.road("track", &on);
        }
        let lane = ease(&lane);
        // A second row behind the first: a lane along the hill to both sides of the way up.
        let mut backs = Vec::new();
        let (fork, d) = along(&lane, STREET * 0.5 + 21.0);
        for side in [-1.0, 1.0] {
            if length(&lane) < 24.0 {
                break;
            }
            let to = yaw_of(DVec2::new(-d.y, d.x) * side);
            let back = self.walk(fork, to, reach * 0.72, 1.0);
            if back.len() > 2 {
                self.road("track", &back);
                backs.push(ease(&back));
            }
        }
        // Nobody builds on the strand: it is kept until the houses stand.
        let kept = self.plan.taken.len();
        for w in shore.windows(2) {
            let (p, n) = ((w[0].0 + w[1].0) * 0.5, (w[0].1 + w[1].1).normalize_or(out));
            let deep = STRAND - STREET * 0.5 - 0.4;
            self.plan.taken.push(Rect {
                mid: p - n * deep * 0.5,
                half: DVec2::new(w[0].0.distance(w[1].0) * 0.5 + 0.4, deep * 0.5),
                yaw: yaw_of(n),
            });
        }
        let strand = kept..self.plan.taken.len();
        self.on_the_quay(&street, here, out);
        let far = |q: DVec2| q.distance(gate) / reach;
        let first = self.plan.lots.len();
        self.rows(&street, STREET, first + most * 3 / 5, &far);
        for back in &backs {
            let so_far = self.plan.lots.len();
            let share = most.saturating_sub(so_far).div_ceil(2) + 1;
            self.rows(back, 3.4, so_far + share, &|q| far(q).clamp(0.3, 0.75));
        }
        if lane.len() > 2 {
            let wide = if size > 0 { STREET } else { 3.4 };
            self.rows(&lane, wide, most, &|q| far(q).max(0.3));
        }
        self.light(&shore, &street);
        self.barns(gate, reach, 1);
        self.fronts(0);
        self.yards(first, 45);
        // (The strand is free again; whatever was taken after it moves up, and so do the marks
        // of what is planted there.)
        let n = strand.len();
        self.plan.strand = self.plan.taken.drain(strand).collect();
        for i in &mut self.plan.planted {
            if *i >= kept {
                *i -= n;
            }
        }
        self.lamps(&street, STREET, 15.0);
        self.waterside(k, &shore, at);
        for end in [0.0, length(&street)] {
            let (p, d) = along(&street, end);
            let post = p + DVec2::new(-d.y, d.x) * (STREET * 0.5 + 0.7);
            self.stand(KitPiece::new("signpost", Style::Timber), post, yaw_of(d));
        }
        self.trees(most * 2, gate - out * reach * 0.4, 8.0, reach);
        self.trees(
            most * 3,
            gate - out * reach * 0.4,
            reach * 0.8,
            reach * 1.35,
        );
    }

    /// What looks at the water from the middle of the street: the inn, and a chapel up behind
    /// it.
    fn on_the_quay(&mut self, street: &[DVec2], here: f64, out: DVec2) {
        let inn: House = ("inn", [4, 3, 2], Style::Timber, Some(self.cover()), false);
        let side = if self.rng.chance(50) { 1.0 } else { -1.0 };
        'inn: for off in [11.0, -11.0, 17.0, -17.0, 24.0, -24.0, 31.0] {
            let (p, d) = along(street, here + off * side);
            let n = DVec2::new(d.y, -d.x);
            let n = if n.dot(out) < 0.0 { -n } else { n };
            for more in [0.0, 2.0, 5.0] {
                let mid = p - n * (STREET * 0.5 + 1.6 + more + 6.0);
                if self.house(inn, mid, yaw_of(n), 0.6, SLOPE) {
                    break 'inn;
                }
            }
        }
        // It looks out over the roofs at who is late.
        let chapel: House = ("chapel", [2, 4, 2], Style::Castle, None, false);
        let (p, _) = along(street, here);
        'chapel: for away in [34.0, 42.0, 28.0, 50.0] {
            for turn in [0.45, -0.45, 0.8, -0.8, 1.1, -1.1] {
                let to = (-out).rotate(DVec2::from_angle(turn * side));
                if self.house(chapel, p + to * away, yaw_of(out), 1.5, SLOPE) {
                    break 'chapel;
                }
            }
        }
    }

    /// The light at an end of the shore, past the last house, and the path out to it.
    fn light(&mut self, shore: &Shore, street: &[DVec2]) {
        let tower: House = ("lighthouse", [2, 2, 5], Style::Stone, None, false);
        let n = shore.len();
        let mut spots: Vec<usize> = (0..n / 3).flat_map(|i| [i, n - 1 - i]).collect();
        if self.rng.chance(50) {
            spots.reverse();
            spots.sort_by_key(|i| (*i).min(n - 1 - *i));
        }
        for i in spots {
            let (p, out) = shore[i];
            let mid = p - out * (STRAND + 3.0);
            if !self.house(tower, mid, yaw_of(-out), 1.0, SLOPE + 0.6) {
                continue;
            }
            let ends = [street[0], street[street.len() - 1]];
            let from = if ends[0].distance(mid) < ends[1].distance(mid) {
                ends[0]
            } else {
                ends[1]
            };
            let door = mid - out * 6.5;
            if from.distance(door) > 9.0 {
                let way = [from, (from + door) * 0.5 - out * 1.5, door];
                self.road("path", &way);
            }
            return;
        }
    }

    /// The strand itself: piers, a crane, a boat on the stocks, boats drawn up, nets, pots and
    /// the morning's catch.
    fn waterside(&mut self, size: usize, shore: &Shore, at: DVec2) {
        let Some(mid) = shore.iter().position(|(p, _)| *p == at) else {
            return;
        };
        let last = shore.len() - 1;
        // The strides along the shore the street runs behind.
        let inside = |i: isize| (i > 0 && (i as usize) < last).then_some(i as usize);
        let mut berths = Vec::new();
        for (n, off) in [0, 5, -5].into_iter().take(size + 1).enumerate() {
            let Some(i) = inside(mid as isize + off) else {
                continue;
            };
            let (p, out) = shore[i];
            let long = [18.0, 23.0, 28.0][size] - n as f64 * 6.0 + self.rng.range(-1.0, 1.0);
            let clear = (2..=9).all(|s| (self.ground)(p + out * s as f64 * long / 8.0).is_none());
            if clear {
                self.pier(p, out, long, n == 0 && size > 0);
                berths.push((p, out, long));
            }
        }
        let beside = |out: DVec2| DVec2::new(-out.y, out.x);
        if let Some(&(p, out, _)) = berths.first() {
            let t = beside(out);
            if size > 0 {
                let crane = KitPiece::new("crane", Style::Timber)
                    .sized([5.0, 6.2, 1.9])
                    .flags(1);
                let yaw = yaw_of(out) - FRAC_PI_2;
                self.put(crane, p + t * 4.4 - out * 1.6, yaw, DVec2::splat(2.4), 0.2);
            }
            // The catch, sold where it lands.
            for s in [-5.0, -8.6, 8.4] {
                let trade = [3, 8, 13][self.rng.below(3) as usize];
                let stall = KitPiece::new("stall", Style::Timber);
                let spot = p + t * s - out * (STRAND - STREET * 0.5 - 2.6);
                if self.put(stall, spot, yaw_of(-out), DVec2::new(2.8, 2.4), 0.2)
                    && let Some((piece, _)) = self.plan.loose.last_mut()
                {
                    piece.seed = trade;
                }
            }
        }
        if size > 0
            && let Some(i) = [8, -8, 7, -7, 9, -9]
                .into_iter()
                .find_map(|off| inside(mid as isize + off))
        {
            self.stocks(shore[i].0, shore[i].1);
        }
        // Boats drawn up, and what dries between them.
        for (i, &(p, out)) in shore.iter().enumerate() {
            let away = i.abs_diff(mid);
            if away as f64 * 6.0 > self.kind.reach(size) || i == 0 || i == last {
                continue;
            }
            let t = beside(out);
            if self.rng.chance(38) {
                let yaw = yaw_of(out) - FRAC_PI_2 + self.rng.range(-0.35, 0.35);
                let along = self.rng.range(-1.5, 1.5);
                self.beached(p - out * 4.2 + t * along, yaw);
            }
            let (key, wide, turn) = match self.rng.below(100) {
                0..34 => ("net_rack", DVec2::new(3.4, 1.4), 0.0),
                34..54 => ("eel_pots", DVec2::new(2.1, 1.4), PI),
                54..68 => ("woodpile", DVec2::new(2.1, 1.0), 0.0),
                68..80 => ("barrel", DVec2::splat(0.8), 0.0),
                80..90 => ("crate", DVec2::splat(0.9), 0.0),
                _ => continue,
            };
            let spot = p - out * self.rng.range(5.6, 6.8) + t * self.rng.range(-2.0, 2.0);
            let yaw = yaw_of(out) + turn + self.rng.range(-0.25, 0.25);
            self.put(KitPiece::new(key, Style::Timber), spot, yaw, wide, 0.3);
        }
        // A few out on the water, at their moorings.
        for _ in 0..2 + size * 2 {
            let i = self.rng.below(shore.len() as u32) as usize;
            let (p, out) = shore[i];
            let q = p + out * self.rng.range(16.0, 42.0);
            let near = |(a, n, long): &(DVec2, DVec2, f64)| {
                let d = q - *a;
                d.dot(beside(*n)).abs() < 14.0 && d.dot(*n) < long + 12.0
            };
            let wet = [-5.0, 0.0, 5.0]
                .into_iter()
                .all(|s| (self.ground)(q + beside(out) * s).is_none());
            if wet && !berths.iter().any(near) {
                let yaw = self.rng.range(0.0, TAU);
                self.boat(q, yaw);
            }
        }
    }

    /// A boat being built on a slipway that runs down the strand into the water.
    fn stocks(&mut self, p: DVec2, out: DVec2) {
        let head = p - out * 6.4;
        let room = Rect {
            mid: p - out * 3.0,
            half: DVec2::new(2.6, 3.8),
            yaw: yaw_of(out),
        };
        let (Some(top), Some(low)) = (self.on_ground(head), (self.ground)(p)) else {
            return;
        };
        if !self.free(&room, 0.3) || top.y - low > 3.0 {
            return;
        }
        let long = 11.0;
        // (Its timbers go on into the water as steeply as they come down the strand.)
        let drop = ((top.y - low).max(0.35) / 6.4 * long).clamp(0.7, 3.4);
        let ways = KitPiece::new("slipway", Style::Timber)
            .sized([4.4, drop as f32, long as f32])
            .flags(landmarks::SLIP_HULL)
            .seed(self.rng.below(97));
        let at = turned(top + DVec3::Y * 0.25, yaw_of(out));
        self.plan.loose.push((ways, at));
        self.plan.taken.push(room);
        for (key, u) in [("woodpile", 3.9), ("workbench", -3.8)] {
            let q = p - out * 5.4 + DVec2::new(-out.y, out.x) * u;
            let piece = KitPiece::new(key, Style::Timber);
            self.put(piece, q, yaw_of(-out), DVec2::new(2.0, 1.0), 0.2);
        }
    }
}

/// Land with a bay in it, for the tests.
#[cfg(test)]
pub(super) fn on_a_bay(p: DVec2) -> bool {
    p.y < 14.0 + (p.x * 0.035).sin() * 7.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shore that climbs from the water, `steep` meters a meter.
    fn shore(steep: f64) -> impl Fn(DVec2) -> Option<f64> {
        move |p| {
            let back = 14.0 + (p.x * 0.035).sin() * 7.0 - p.y;
            on_a_bay(p).then_some(back * steep)
        }
    }

    /// On a flat shore and on a slope a fishing village has its pier, boats at it and nets on
    /// the strand; its houses stand on land, its boats lie in water, and no two boats in one
    /// another.
    #[test]
    fn a_fishing_village_has_piers_and_boats() {
        let boats = ["fishing_boat", "barge", "houseboat", "rowing_boat"];
        for steep in [0.03, 0.1] {
            let (mut lights, mut chapels, mut homes) = (0, 0, Vec::new());
            for size in 0..3 {
                for roll in 0..8 {
                    let what = format!("{steep} {size} {roll}");
                    let land = shore(steep);
                    let at = DVec2::new(6.0, -20.0);
                    let plan = lay_out(Kind::Harbour, size, at, 0.0, roll, "oak", &mut { &land });
                    let is = |key: &str| {
                        let all = plan.afloat.iter().chain(&plan.loose);
                        all.filter(|(p, _)| p.piece == key).count()
                    };
                    homes.push(plan.homes());
                    assert!(plan.fits(Kind::Harbour, size), "{what}: {}", plan.homes());
                    assert!(is("pile_walk") > 0, "{what}: no pier");
                    assert!(is("fishing_boat") > 0, "{what}: nobody fishes");
                    assert!(is("net_rack") + is("eel_pots") > 0, "{what}: no nets");
                    let has = |key: &str| plan.lots.iter().any(|l| l.key == key);
                    lights += usize::from(has("lighthouse"));
                    chapels += usize::from(has("chapel"));
                    for lot in &plan.lots {
                        let r = lot_rect(lot);
                        let dry = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
                            .iter()
                            .all(|(u, v)| on_a_bay(r.point(*u, *v)));
                        assert!(dry, "{what}: a {} in the water", lot.key);
                    }
                    let afloat = |b: &&(KitPiece, Transform)| boats.contains(&b.0.piece.as_str());
                    let all: Vec<Rect> = plan.afloat.iter().filter(afloat).map(under).collect();
                    let piers = plan.afloat.iter().filter(|(p, _)| p.piece == "pile_walk");
                    let piers: Vec<Rect> = piers.map(under).collect();
                    for (i, a) in all.iter().enumerate() {
                        assert!(!on_a_bay(a.mid), "{what}: a boat on land");
                        assert!(all[i + 1..].iter().all(|b| !a.meets(b, 0.1)), "{what}");
                        assert!(piers.iter().all(|p| !a.meets(p, 0.1)), "{what}: in a pier");
                    }
                }
            }
            println!("{steep}: {lights} lighthouses, {chapels} chapels in 24, homes {homes:?}");
            assert!(lights >= 16 && chapels >= 16, "{lights} {chapels}");
        }
    }

    /// Inland there is no fishing village, and the tool says why.
    #[test]
    fn no_shore_no_fishing_village() {
        let plan = lay_out(Kind::Harbour, 1, DVec2::ZERO, 0.0, 1, "", &mut |_| {
            Some(0.0)
        });
        assert!(!plan.fits(Kind::Harbour, 1) && plan.lots.is_empty());
        let told = plan.told(Kind::Harbour, 1).unwrap_or_default();
        assert!(told.contains("No shore"), "{told}");
    }
}
