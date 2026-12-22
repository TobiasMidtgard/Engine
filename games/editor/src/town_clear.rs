//! The wild gives way to what is built: the woods a landscape grows by itself stand back from
//! houses, walls and roads, and close again over a place that is taken down. Nothing to press
//! and nothing kept in the scene: a clearing follows from what stands in it.
//!
//! What is built marks the cells of a coarse grid about it; a castle's court, walled in on all
//! sides, counts with it; a few circles then cover what is marked, as the woods want it
//! (`engine_foliage`'s `keep_clear`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use engine::prelude::*;
use engine::render::GrassField;
use engine::world::{BiomeMap, BiomeQuery, BiomeSample};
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

/// Where no grass grows about a piece at `at`: under it and as far round it as feet wear it
/// down. (The woods stand back from a house; the grass comes up to its wall.)
fn bare(p: &KitPiece, at: &Transform, out: &mut Vec<(DVec2, f64)>) {
    let worn = match p.piece.as_str() {
        "floor" | "footing" if p.level == 0 => 0.3,
        "tower" | "gatehouse" | "curtain" => 0.7,
        "paving" | "plot" | "pond" | "fountain" | "well" | "windmill" | "lighthouse" => 0.4,
        "door" if p.level == 0 => {
            // The step before it, worn by whoever goes in and out.
            let step = at.translation + at.rotation.as_dquat() * DVec3::new(0.0, 0.0, 1.5);
            out.push((DVec2::new(step.x, step.z), 1.3));
            return;
        }
        _ => return,
    };
    let s = p.size();
    let (wide, deep) = (f64::from(s.x), f64::from(s.z));
    let (long, short) = (wide.max(deep).max(1.0), wide.min(deep).max(1.0));
    let along = if wide >= deep { DVec3::X } else { DVec3::Z };
    let along = at.rotation.as_dquat() * along;
    // A row of circles over a box, wide enough to meet at its edge.
    let n = (long / (short * 0.7)).ceil().max(1.0) as i32;
    let step = long / f64::from(n);
    let radius = (short * 0.5).hypot(step * 0.5) + worn - 0.3;
    for k in 0..n {
        let c = at.translation + along * ((f64::from(k) + 0.5) * step - long * 0.5);
        out.push((DVec2::new(c.x, c.z), radius));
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

/// Mild country everywhere: meadows with their flowers, for a land that says nothing of its own.
struct Mild;

impl BiomeQuery for Mild {
    fn sample(&self, _: f64, _: f64) -> Option<BiomeSample> {
        Some(BiomeSample::default())
    }
}

/// The country about here was laid by [`mild_country`], to be taken up again by it.
#[derive(Resource)]
pub struct OurCountry;

/// Lays mild country over a world that has none of its own.
pub fn lay_mild_country(world: &mut World) {
    if !world.contains_resource::<BiomeMap>() {
        world.insert_resource(BiomeMap::new(Arc::new(Mild)));
        world.insert_resource(OurCountry);
    }
}

/// Grass and wild flowers grow only where a world says what country it is, and a landscape made
/// in the editor does not: a house built on one stood on a painted lawn. So while anything is
/// built on such a landscape it is mild country, as long as the Build tool's switch is on. (A
/// script's pictures show what the script made.)
pub fn mild_country(world: &mut World) {
    let wanted = world
        .get_resource::<crate::editor::Editor>()
        .is_some_and(|e| e.build.wild)
        && !world.contains_resource::<crate::shots::ShotScript>()
        && world.contains_resource::<engine::world::Ground>();
    let ours = world.contains_resource::<OurCountry>();
    if wanted && !world.contains_resource::<BiomeMap>() {
        let mut built = world.query_filtered::<(), (With<KitPiece>, Without<KitGhost>)>();
        if built.iter(world).next().is_some() {
            lay_mild_country(world);
        }
    } else if !wanted && ours && !world.contains_resource::<crate::shots::ShotScript>() {
        world.remove_resource::<OurCountry>();
        world.remove_resource::<BiomeMap>();
    }
}

/// What was last seen of the town.
#[derive(Default)]
pub struct Seen {
    next: f64,
    built: Vec<(DVec2, f64)>,
    /// How many of the woods' own circles are ours: the last ones in the lists.
    ours: usize,
    /// The same for the wild grass, which comes closer.
    bare: Vec<(DVec2, f64)>,
    ours_bare: usize,
}

/// Keeps the woods, the wild flowers and the wild grass out of what is built. Waits until a
/// house that is being dragged is put down.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn give_way(
    time: Res<Time>,
    pieces: Query<(&KitPiece, &GlobalTransform), Without<KitGhost>>,
    roads: Query<(&KitRoad, &GlobalTransform), Without<KitGhost>>,
    models: Query<&GlobalTransform, With<crate::models::Model>>,
    sown: Query<(&GrassField, &GlobalTransform), With<crate::scene_ops::InScene>>,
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
    let mut trodden = Vec::new();
    for (p, at) in &pieces {
        let at = Transform::from_translation(at.translation()).with_rotation(at.rotation());
        bare(p, &at, &mut trodden);
    }
    for (road, at) in &roads {
        let at = flat(at.translation());
        let wide = f64::from(road.width) * 0.5 + 5.0;
        for r in road.rows.iter().step_by(4) {
            let mid = at + DVec2::new(f64::from(r[0]), f64::from(r[1]));
            built.push((mid, wide));
            trodden.push((mid, wide - 4.2));
        }
    }
    built.extend(models.iter().map(|at| (flat(at.translation()), 8.0)));
    trodden.extend(models.iter().map(|at| (flat(at.translation()), 3.0)));
    // (Grass sown by hand, or with a village, is its own.)
    for (field, at) in &sown {
        let reach = f64::from(field.size[0].min(field.size[1])) * 0.5;
        if reach > 8.0 {
            trodden.push((flat(at.translation()), reach - 4.0));
        }
    }
    if built != seen.built || trodden != seen.bare {
        // (Something is still on the move: wait for it to hold still.)
        (seen.built, seen.bare) = (built, trodden);
        return;
    }
    let clear = |(c, r): &(DVec2, f64)| KeepClear {
        center: DVec3::new(c.x, 0.0, c.y),
        radius: *r as f32,
    };
    if let Some(mut grass) = woods.3 {
        let list: Vec<KeepClear> = seen.bare.iter().map(clear).collect();
        if !holds(&grass.keep_clear, seen.ours_bare, &list) {
            renew(&mut grass.keep_clear, seen.ours_bare, &list);
        }
        seen.ours_bare = list.len();
    }
    let (Some(mut far), Some(mut near)) = (woods.0, woods.1) else {
        return;
    };
    let list: Vec<KeepClear> = circles(&seen.built).iter().map(clear).collect();
    if holds(&far.keep_clear, seen.ours, &list) {
        return;
    }
    // The trees of a wood are laid out anew behind the scenes and change places when they are
    // ready, as they do for a new forest cover: no wood blinks because a shed was put up. (A
    // picture that lays things out in the frame itself is not kept waiting.)
    if near.background {
        let quiet = far.bypass_change_detection();
        renew(&mut quiet.keep_clear, seen.ours, &list);
        cover.set_changed();
    } else {
        renew(&mut far.keep_clear, seen.ours, &list);
        near.set_changed();
    }
    if let Some(mut flora) = woods.2 {
        renew(&mut flora.keep_clear, seen.ours, &list);
    }
    seen.ours = list.len();
}

/// Whether the last `ours` circles of `all` are those of `list`, give or take a hand.
fn holds(all: &[KeepClear], ours: usize, list: &[KeepClear]) -> bool {
    let same = |a: &KeepClear, b: &KeepClear| {
        let (dx, dz) = (a.center.x - b.center.x, a.center.z - b.center.z);
        dx.hypot(dz) < 0.2 && (a.radius - b.radius).abs() < 0.2
    };
    let was = &all[all.len().saturating_sub(ours)..];
    was.len() == list.len() && was.iter().zip(list).all(|(a, b)| same(a, b))
}

/// Puts `list` in the place of the last `ours` circles of `all`.
fn renew(all: &mut Vec<KeepClear>, ours: usize, list: &[KeepClear]) {
    all.truncate(all.len().saturating_sub(ours));
    all.extend_from_slice(list);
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
    fn grass_grows_up_to_the_wall() {
        // A house of two cells by one, its door to +z, turned a quarter.
        let turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let spot = |x: f64, z: f64| {
            let at = DVec3::new(100.0, 0.0, 50.0) + turn.as_dquat() * DVec3::new(x, 0.0, z);
            Transform::from_translation(at).with_rotation(turn)
        };
        let piece = |key: &str| KitPiece::new(key, engine_kit::Style::Timber);
        let mut list = Vec::new();
        for (p, at) in [
            (piece("floor"), spot(2.0, 2.0)),
            (piece("floor"), spot(6.0, 2.0)),
            (piece("floor").level(1), spot(20.0, 2.0)),
            (piece("door"), spot(2.0, 4.0)),
            (piece("wall"), spot(6.0, 4.0)),
        ] {
            bare(&p, &at, &mut list);
        }
        let grows = |x: f64, z: f64| {
            let p = spot(x, z).translation;
            !clear(&list, DVec2::new(p.x, p.z))
        };
        for (x, z) in [(0.2, 0.2), (4.0, 2.0), (7.9, 3.9), (2.0, 5.2)] {
            assert!(!grows(x, z), "in the house or on its step: {x} {z}");
        }
        for (x, z) in [(6.0, 5.4), (4.0, -1.4), (20.0, 2.0), (2.0, 7.5)] {
            assert!(grows(x, z), "beside the house: {x} {z}");
        }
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
