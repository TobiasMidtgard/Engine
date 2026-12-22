//! The wild gives way to what is built: the woods a landscape grows by itself stand back from
//! houses, walls and roads, and close again over a place that is taken down. Nothing to press
//! and nothing kept in the scene: a clearing follows from what stands in it.
//!
//! What is built marks the cells of a coarse grid about it; a castle's court, walled in on all
//! sides, counts with it; a few circles then cover what is marked, as the woods want it
//! (`engine_foliage`'s `keep_clear`).

use std::collections::{HashMap, HashSet, VecDeque};

use engine::prelude::*;
use engine_foliage::{FarWoods, KeepClear, NearWoods, WildGrass, flora::WildFlora};
use engine_kit::{KitGhost, KitPiece, KitRoad};

/// A cell of the grid, meters.
const CELL: f64 = 4.0;
/// How often the town is looked at, seconds.
const EVERY: f64 = 0.25;

/// How far the woods stand back from a piece, meters: a castle keeps its foreground open, a
/// house its garden, a fence or a lamp little more than its own place.
fn stand_back(key: &str) -> f64 {
    match key {
        "curtain" | "tower" | "gatehouse" | "battlement" => 36.0,
        "fence" | "lamp" | "barrel" | "crate" | "signpost" | "bench" | "plot" | "hay" => 4.0,
        k if engine_kit::pieces::walls::is_wall(k) => 10.0,
        "floor" | "roof" | "corner" | "footing" | "raft" => 10.0,
        _ => 6.0,
    }
}

/// Circles that cover every place within its reach of a `built` spot (x, z, reach): few and
/// wide, and nothing left standing in a court that is closed in on all sides.
pub fn circles(built: &[(DVec2, f64)]) -> Vec<(DVec2, f64)> {
    // (The grid hangs on the first spot, so that the circles move with the world when the
    // world is moved under the player.)
    let Some(origin) = built
        .iter()
        .map(|b| b.0)
        .reduce(|a, b| if (b.x, b.y) < (a.x, a.y) { b } else { a })
    else {
        return Vec::new();
    };
    // Many pieces of a wall share a cell: the one that reaches furthest speaks for it.
    let mut spots: HashMap<(i32, i32), f64> = HashMap::new();
    for (p, reach) in built {
        let c = ((*p - origin) / CELL).round();
        let far = spots.entry((c.x as i32, c.y as i32)).or_default();
        *far = far.max(*reach);
    }
    let mut marked: HashSet<(i32, i32)> = HashSet::new();
    for (&(i, j), &reach) in &spots {
        let r = reach / CELL;
        let n = r.ceil() as i32;
        for (u, v) in (-n..=n).flat_map(|u| (-n..=n).map(move |v| (u, v))) {
            if f64::from(u * u + v * v) <= r * r {
                marked.insert((i + u, j + v));
            }
        }
    }
    let mut out = Vec::new();
    while let Some(&start) = marked.iter().min() {
        // One place at a time: all that hangs together.
        let mut place = HashSet::from([start]);
        let mut next = VecDeque::from([start]);
        marked.remove(&start);
        while let Some((i, j)) = next.pop_front() {
            for (u, v) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let c = (i + u, j + v);
                if marked.remove(&c) {
                    place.insert(c);
                    next.push_back(c);
                }
            }
        }
        out.extend(cover(place).into_iter().map(|(c, r)| (origin + c, r)));
    }
    out
}

/// The circles of one place.
fn cover(mut place: HashSet<(i32, i32)>) -> Vec<(DVec2, f64)> {
    let (mut lo, mut hi) = ((i32::MAX, i32::MAX), (i32::MIN, i32::MIN));
    for &(i, j) in &place {
        lo = (lo.0.min(i - 1), lo.1.min(j - 1));
        hi = (hi.0.max(i + 1), hi.1.max(j + 1));
    }
    // What the open country cannot reach is inside.
    let mut open = HashSet::from([lo]);
    let mut next = VecDeque::from([lo]);
    while let Some((i, j)) = next.pop_front() {
        for (u, v) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let c = (i + u, j + v);
            let within = c.0 >= lo.0 && c.1 >= lo.1 && c.0 <= hi.0 && c.1 <= hi.1;
            if within && !place.contains(&c) && open.insert(c) {
                next.push_back(c);
            }
        }
    }
    for c in (lo.0..=hi.0).flat_map(|i| (lo.1..=hi.1).map(move |j| (i, j))) {
        if !open.contains(&c) {
            place.insert(c);
        }
    }
    // How far each cell is from the edge of the place (in from both corners, straight steps 1
    // and slanted ones the root of 2), then the deepest first, each circle as wide as fits.
    let wide = (hi.0 - lo.0 + 1) as usize;
    let high = (hi.1 - lo.1 + 1) as usize;
    let mut deep = vec![0.0f64; wide * high];
    for &(i, j) in &place {
        deep[(j - lo.1) as usize * wide + (i - lo.0) as usize] = f64::MAX;
    }
    const SLANT: f64 = std::f64::consts::SQRT_2;
    for back in [false, true] {
        for n in 0..wide * high {
            let n = if back { wide * high - 1 - n } else { n };
            if deep[n] == 0.0 {
                continue;
            }
            // (The rim is never marked, so every neighbour is on the grid.)
            let near = if back {
                [(1, 1.0), (wide, 1.0), (wide + 1, SLANT), (wide - 1, SLANT)]
                    .map(|(d, cost)| deep[n + d] + cost)
            } else {
                [(1, 1.0), (wide, 1.0), (wide + 1, SLANT), (wide - 1, SLANT)]
                    .map(|(d, cost)| deep[n - d] + cost)
            };
            deep[n] = near.into_iter().fold(deep[n], f64::min);
        }
    }
    let mut cells: Vec<(f64, i32, i32)> = place
        .iter()
        .map(|&(i, j)| (deep[(j - lo.1) as usize * wide + (i - lo.0) as usize], i, j))
        .collect();
    cells.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut out: Vec<(DVec2, f64)> = Vec::new();
    for (d, i, j) in cells {
        let c = DVec2::new(f64::from(i), f64::from(j)) * CELL;
        // (Cells on the very edge may stay with the woods: an edge is never drawn to a line.)
        let slack = if d < 1.5 { CELL } else { CELL * 0.3 };
        if out.iter().any(|(o, r)| o.distance(c) < r + slack) {
            continue;
        }
        out.push((c, d * CELL));
    }
    out
}

/// What was last seen of the town.
#[derive(Default)]
pub struct Seen {
    next: f64,
    built: Vec<(DVec2, f64)>,
    /// How many of the woods' own circles are ours: the last ones in the lists.
    ours: usize,
}

/// Keeps the woods, the wild flowers and the wild grass out of what is built. Waits until a
/// house that is being dragged is put down.
#[allow(clippy::type_complexity)]
pub fn give_way(
    time: Res<Time>,
    pieces: Query<(&KitPiece, &GlobalTransform), Without<KitGhost>>,
    roads: Query<(&KitRoad, &GlobalTransform), Without<KitGhost>>,
    models: Query<&GlobalTransform, With<crate::models::Model>>,
    mut cover: ResMut<engine::world::ForestCover>,
    woods: (
        Option<ResMut<FarWoods>>,
        Option<ResMut<NearWoods>>,
        Option<ResMut<WildFlora>>,
        Option<ResMut<WildGrass>>,
    ),
    mut seen: Local<Seen>,
) {
    let now = time.real_elapsed_secs_f64();
    if now < seen.next {
        return;
    }
    seen.next = now + EVERY;
    let flat = |p: DVec3| DVec2::new(p.x, p.z);
    let mut built: Vec<(DVec2, f64)> = pieces
        .iter()
        .map(|(p, at)| (flat(at.translation()), stand_back(&p.piece)))
        .collect();
    for (road, at) in &roads {
        let at = flat(at.translation());
        let wide = f64::from(road.width) * 0.5 + 5.0;
        for r in road.rows.iter().step_by(4) {
            built.push((at + DVec2::new(f64::from(r[0]), f64::from(r[1])), wide));
        }
    }
    built.extend(models.iter().map(|at| (flat(at.translation()), 8.0)));
    if built != seen.built {
        // (Something is still on the move: wait for it to hold still.)
        seen.built = built;
        return;
    }
    let (Some(mut far), Some(mut near)) = (woods.0, woods.1) else {
        return;
    };
    let list: Vec<KeepClear> = circles(&seen.built)
        .into_iter()
        .map(|(c, r)| KeepClear {
            center: DVec3::new(c.x, 0.0, c.y),
            radius: r as f32,
        })
        .collect();
    let theirs = far.keep_clear.len().saturating_sub(seen.ours);
    let same = |a: &KeepClear, b: &KeepClear| {
        flat(a.center).distance(flat(b.center)) < 0.2 && (a.radius - b.radius).abs() < 0.2
    };
    let was = &far.keep_clear[theirs..];
    if was.len() == list.len() && was.iter().zip(&list).all(|(a, b)| same(a, b)) {
        return;
    }
    // The trees of a wood are laid out anew behind the scenes and change places when they are
    // ready, as they do for a new forest cover: no wood blinks because a shed was put up. (A
    // picture that lays things out in the frame itself is not kept waiting.)
    let set = |old: &mut Vec<KeepClear>| {
        let theirs = old.len().saturating_sub(seen.ours);
        old.truncate(theirs);
        old.extend_from_slice(&list);
    };
    if near.background {
        set(&mut far.bypass_change_detection().keep_clear);
        cover.set_changed();
    } else {
        set(&mut far.keep_clear);
        near.set_changed();
    }
    if let Some(mut flora) = woods.2 {
        set(&mut flora.keep_clear);
    }
    if let Some(mut grass) = woods.3 {
        set(&mut grass.keep_clear);
    }
    seen.ours = list.len();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clear(list: &[(DVec2, f64)], p: DVec2) -> bool {
        list.iter().any(|(c, r)| c.distance(p) < *r)
    }

    #[test]
    fn the_woods_leave_a_castle_its_court_and_its_foreground() {
        // A ring of wall 100 m across, and a hut a long way off.
        let mut built: Vec<(DVec2, f64)> = Vec::new();
        for k in 0..=25 {
            let t = k as f64 * 4.0 - 50.0;
            for p in [(t, -50.0), (t, 50.0), (-50.0, t), (50.0, t)] {
                built.push((DVec2::new(p.0 + 1000.0, p.1), 36.0));
            }
        }
        built.push((DVec2::new(400.0, 300.0), 10.0));
        let list = circles(&built);
        assert!(clear(&list, DVec2::new(1000.0, 0.0)), "the court");
        assert!(clear(&list, DVec2::new(1000.0, 80.0)), "before the gate");
        assert!(!clear(&list, DVec2::new(1000.0, 97.0)), "the woods beyond");
        assert!(clear(&list, DVec2::new(404.0, 300.0)));
        assert!(!clear(&list, DVec2::new(700.0, 150.0)), "the way between");
        assert!(list.len() < 60, "{} circles", list.len());
        assert!(circles(&[]).is_empty());
    }

    #[test]
    fn a_clearing_moves_with_the_world() {
        let built = [
            (DVec2::new(3.0, 5.0), 10.0),
            (DVec2::new(17.3, 9.1), 6.0),
            (DVec2::new(40.0, -8.0), 22.0),
        ];
        let by = DVec2::new(-512.7, 77.3);
        let moved: Vec<_> = built.iter().map(|(p, r)| (*p + by, *r)).collect();
        let (a, b) = (circles(&built), circles(&moved));
        assert_eq!(a.len(), b.len());
        for ((p, r), (q, s)) in a.iter().zip(&b) {
            assert!((*p + by).distance(*q) < 1e-6 && (r - s).abs() < 1e-9);
        }
    }
}
