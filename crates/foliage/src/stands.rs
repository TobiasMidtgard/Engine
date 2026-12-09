//! Which trees make each kind of woodland ([`engine_world::StandKind`]), and how a spot picks
//! one from its stand mix.
//!
//! A stand is a community, not a species: a spruce forest has some birch and larch in it, a
//! birch and aspen wood a pine or two. Species within a stand come in groves (aspen spreads
//! by suckers into clones, a beech hall is beech wall to wall), so the pick follows a noise
//! field tens of meters across rather than a coin per tree.

use engine_core::math::noise::fbm2;
use engine_world::{Biome, StandKind, StandMix};

use crate::far_woods::FarTree;

/// The canopy trees of a stand and their shares (summing to 1), most common first.
pub(crate) fn canopy(kind: StandKind) -> &'static [(FarTree, f32)] {
    use FarTree::*;
    match kind {
        StandKind::SpruceForest => &[(Spruce, 0.82), (Birch, 0.08), (Larch, 0.06), (Pine, 0.04)],
        StandKind::PineHeath => &[(Pine, 0.84), (Birch, 0.08), (Larch, 0.04), (Spruce, 0.04)],
        StandKind::BirchAspen => &[(Birch, 0.58), (Aspen, 0.32), (Pine, 0.05), (Spruce, 0.05)],
        StandKind::OakHazel => &[(Oak, 0.72), (Birch, 0.12), (Aspen, 0.08), (Alder, 0.08)],
        StandKind::AlderCarr => &[(Alder, 0.8), (Birch, 0.15), (Spruce, 0.05)],
        StandKind::BeechHall => &[(Beech, 0.9), (Oak, 0.06), (Larch, 0.04)],
        StandKind::MountainBirch => &[(MountainBirch, 0.94), (Pine, 0.06)],
    }
}

/// The understory and floor plants a stand brings (for ecology regions grown as that stand):
/// species names from the built-in library.
pub fn floor_species(kind: StandKind) -> &'static [&'static str] {
    match kind {
        StandKind::SpruceForest => &["fern", "bluebell"],
        StandKind::PineHeath => &["juniper", "grass"],
        StandKind::BirchAspen => &["rowan", "fern", "grass", "wildflowers"],
        StandKind::OakHazel => &["hazel", "rowan", "fern", "bluebell", "wildflowers", "grass"],
        StandKind::AlderCarr => &["goat willow", "fern", "grass"],
        StandKind::BeechHall => &["bluebell"],
        StandKind::MountainBirch => &["juniper", "grass"],
    }
}

/// The species names of a stand's canopy (for ecology regions grown as that stand).
pub fn canopy_species(kind: StandKind) -> Vec<&'static str> {
    canopy(kind).iter().map(|(t, _)| t.species()).collect()
}

/// Groves: how far apart the patches of one species within a stand are, meters.
const GROVE_M: f64 = 34.0;

/// The tree at world position `x`, `z` in a wood of mix `mix`. `stand_roll` and `tree_roll`
/// (0..1) are the tree's own random numbers: the first picks the stand from the mix, the
/// second blurs the grove edges a little.
pub(crate) fn pick(mix: &StandMix, x: f64, z: f64, stand_roll: f32, tree_roll: f32) -> FarTree {
    let mix = mix.normalized();
    let kind = {
        let mut left = stand_roll.clamp(0.0, 0.9999);
        let mut chosen = StandKind::BirchAspen;
        for k in StandKind::ALL {
            let w = mix.weight(k);
            if w <= 0.0 {
                continue;
            }
            chosen = k;
            if left < w {
                break;
            }
            left -= w;
        }
        chosen
    };
    grove(canopy(kind), x, z, 0x5a7d ^ kind as u64, tree_roll)
}

/// One of `trees` (shares summing to 1, the commonest first) at world `x`, `z`: the commonest
/// takes the middle of a grove noise's range, where it spends the most time, and the rarer ones
/// the two tails, so they come as groves rather than scattered.
fn grove(trees: &[(FarTree, f32)], x: f64, z: f64, salt: u64, tree_roll: f32) -> FarTree {
    let n = fbm2(x / GROVE_M, z / GROVE_M, salt, 3, 2.0, 0.5);
    let u = (0.5 + SPREAD * n + 0.15 * (tree_roll - 0.5)).clamp(0.0, 0.9999);
    let (rest, common) = (&trees[1..], trees[0]);
    let low = rest.iter().step_by(2).rev();
    let high = rest.iter().skip(1).step_by(2);
    let mut edge = 0.0;
    for &(t, w) in low.chain(std::iter::once(&common)).chain(high) {
        edge += w;
        if u < edge {
            return t;
        }
    }
    common.0
}

/// The canopy trees of a country and their shares (summing to 1), most common first; `None`
/// where the stand mix decides (the temperate valley's woods).
pub(crate) fn regional_canopy(biome: Biome) -> Option<&'static [(FarTree, f32)]> {
    use FarTree::*;
    Some(match biome {
        Biome::Temperate => return None,
        // Pine and oak hill woods (the wiki's Bell Foothills).
        Biome::Foothills => &[
            (Pine, 0.42),
            (Oak, 0.3),
            (Spruce, 0.12),
            (Birch, 0.1),
            (Larch, 0.06),
        ],
        // Larch and spruce spires up to the tree line, crooked mountain birch above.
        Biome::Alpine => &[
            (Larch, 0.4),
            (Spruce, 0.32),
            (MountainBirch, 0.18),
            (Pine, 0.1),
        ],
        // Old broadleaf forest: beech halls, maples that flame in autumn, oaks.
        Biome::OldForest => &[
            (Beech, 0.36),
            (SugarMaple, 0.28),
            (Oak, 0.24),
            (Spruce, 0.07),
            (Birch, 0.05),
        ],
        // Flooded carr: alder and willow, birch on the hummocks.
        Biome::MarshWood => &[
            (Alder, 0.5),
            (GoatWillow, 0.25),
            (Birch, 0.15),
            (BlackSpruce, 0.1),
        ],
        // Wind-bent copses on the moor.
        Biome::Moorland => &[(MountainBirch, 0.45), (Pine, 0.35), (Birch, 0.2)],
        // Beech clumps on the crests, the odd oak.
        Biome::Downland => &[(Beech, 0.75), (Oak, 0.15), (Aspen, 0.1)],
        // Hot delta swamp: palms and swamp trees over the reed.
        Biome::Delta => &[
            (TropicalCanopy, 0.4),
            (CoconutPalm, 0.35),
            (GoatWillow, 0.25),
        ],
        // Steppe gullies: willow and aspen, a lone old oak.
        Biome::Steppe => &[(GoatWillow, 0.5), (Aspen, 0.3), (BurOak, 0.2)],
        // Big lone field oaks and hedgerow trees.
        Biome::Farmland => &[(BurOak, 0.45), (Oak, 0.35), (Aspen, 0.2)],
        // Pine heath on grey hills.
        Biome::DryHills => &[(Pine, 0.8), (Birch, 0.1), (Larch, 0.1)],
        // Olive groves, cypress spires and stone pine umbrellas.
        Biome::Mediterranean => &[(Olive, 0.4), (Cypress, 0.3), (StonePine, 0.3)],
        // Acacias in the dry valleys, palms at the water.
        Biome::Desert => &[(UmbrellaThorn, 0.75), (CoconutPalm, 0.25)],
    })
}

/// The tree a country grows at world `x`, `z` (`None`: the stand mix's own pick stands).
pub(crate) fn regional_pick(biome: Biome, x: f64, z: f64, tree_roll: f32) -> Option<FarTree> {
    let trees = regional_canopy(biome)?;
    Some(grove(trees, x, z, 0xb10e ^ biome as u64, tree_roll))
}

/// What grows in a wood's hem in a country: shrubs and young trees (species names).
pub fn regional_hem(biome: Biome) -> &'static [&'static str] {
    match biome {
        Biome::Temperate | Biome::Foothills => &["hazel", "goat willow", "rowan", "juniper"],
        Biome::Alpine | Biome::Moorland | Biome::DryHills => {
            &["juniper", "mountain birch", "rowan"]
        }
        Biome::OldForest => &["hazel", "rowan", "hazel"],
        Biome::MarshWood | Biome::Delta => &["goat willow", "alder", "goat willow"],
        Biome::Downland => &["juniper", "hazel", "juniper"],
        Biome::Steppe | Biome::Farmland => &["goat willow", "hazel", "rowan"],
        Biome::Mediterranean => &["juniper", "olive"],
        Biome::Desert => &["umbrella thorn"],
    }
}

/// Whether a country's woods are old growth: trees of every age from saplings to giants,
/// dead ones left standing and lying, and the road a track under the crowns rather than a
/// ride cut through them.
pub(crate) fn old_growth(biome: Biome) -> bool {
    biome == Biome::OldForest
}

/// How near a road a country's trees stand, of [`crate::road_clearance_m`]: an old wood
/// crowds its tracks, the crowns closing over them.
pub(crate) fn road_crowding(biome: Biome) -> f32 {
    if old_growth(biome) { 0.5 } else { 1.0 }
}

/// Side of a square of the giants' lattice, meters: an old wood's giants (trees of the wood's
/// own kinds grown to twice a grown tree's size, centuries old) stand at most one to a
/// square, each by its square's own spot, and the wood's other trees leave them room.
pub(crate) const GIANT_STEP_M: f64 = 20.0;
/// The tree nearest a giant's spot is the giant, if one stands within this of it. Meters.
pub(crate) const GIANT_REACH_M: f64 = 9.0;
/// The other trees this close to a giant's spot are not there: nothing grows to any size
/// under it. Meters.
pub(crate) const GIANT_ROOM_M: f64 = 5.5;

/// Share of the lattice's spots that hold a giant in a country.
pub(crate) fn giants_share(biome: Biome) -> f32 {
    if old_growth(biome) { 0.85 } else { 0.0 }
}

/// A giant's spot: the lattice square it is of, where it is (world X/Z) and the giant's size,
/// of a grown tree of its kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GiantSpot {
    pub square: (i64, i64),
    pub at: (f64, f64),
    pub size: f32,
}

/// A lattice square's spot, if a giant stands there in a country where `share` of them do.
fn giant_spot(i: i64, j: i64, share: f32) -> Option<GiantSpot> {
    let h = |k: i64| engine_core::math::hash01(i, j, k, 0x61a7_7e55);
    (h(2) < share).then(|| GiantSpot {
        square: (i, j),
        at: (
            (i as f64 + 0.15 + 0.7 * h(0) as f64) * GIANT_STEP_M,
            (j as f64 + 0.15 + 0.7 * h(1) as f64) * GIANT_STEP_M,
        ),
        size: 1.7 + 0.5 * h(3),
    })
}

/// The nearest giant's spot within [`GIANT_REACH_M`] of a place, and how far off it is,
/// meters.
pub(crate) fn by_a_giant(x: f64, z: f64, share: f32) -> Option<(GiantSpot, f64)> {
    if share <= 0.0 {
        return None;
    }
    let (i, j) = (
        (x / GIANT_STEP_M).floor() as i64,
        (z / GIANT_STEP_M).floor() as i64,
    );
    (-1..=1)
        .flat_map(|dj| (-1..=1).map(move |di| (di, dj)))
        .filter_map(|(di, dj)| giant_spot(i + di, j + dj, share))
        .map(|s| (s, (s.at.0 - x).hypot(s.at.1 - z)))
        .filter(|&(_, d)| d < GIANT_REACH_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// How far the grove noise is stretched over the shares: fbm2 spends most of its time
/// within ±0.5, so this keeps the rarer trees' tails near their share.
const SPREAD: f32 = 1.25;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn an_old_wood_has_a_giant_in_most_of_its_squares() {
        let share = giants_share(Biome::OldForest);
        assert_eq!(giants_share(Biome::Farmland), 0.0);
        let mut found = 0;
        for i in -20..20 {
            for j in -20..20 {
                let Some(spot) = giant_spot(i, j, share) else {
                    continue;
                };
                found += 1;
                assert!((1.7..=2.2).contains(&spot.size));
                // The spot is inside its own square, and a tree by it finds it.
                let (x, z) = spot.at;
                assert_eq!((x / GIANT_STEP_M).floor() as i64, i);
                assert_eq!((z / GIANT_STEP_M).floor() as i64, j);
                let (by, d) = by_a_giant(x + 1.0, z - 1.0, share).expect("by its giant");
                assert_eq!(by.square, (i, j));
                assert!((d - 2f64.sqrt()).abs() < 1e-6);
                assert!(
                    by_a_giant(x + GIANT_REACH_M + 0.1, z, share).is_none_or(|(s, _)| s != spot)
                );
                assert!(by_a_giant(x, z, 0.0).is_none());
            }
        }
        assert!(
            (1280..1440).contains(&found),
            "{found} giants in 1600 squares"
        );
    }

    #[test]
    fn every_stand_sums_to_one_and_names_real_species() {
        let lib = crate::species::PlantLibrary::default();
        for k in StandKind::ALL {
            let sum: f32 = canopy(k).iter().map(|(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "{k:?}: {sum}");
            for name in canopy_species(k)
                .into_iter()
                .chain(floor_species(k).iter().copied())
            {
                assert!(lib.id(name).is_some(), "{k:?}: {name}");
            }
        }
    }

    fn census(mix: StandMix) -> HashMap<FarTree, f32> {
        let mut out = HashMap::new();
        let n = 120;
        for j in 0..n {
            for i in 0..n {
                let h = |k: i64| engine_core::math::hash01(i, j, k, 9);
                let t = pick(&mix, i as f64 * 6.0, j as f64 * 6.0, h(0), h(1));
                *out.entry(t).or_insert(0.0) += 1.0 / (n * n) as f32;
            }
        }
        out
    }

    #[test]
    fn a_stand_grows_its_own_trees_in_about_their_shares() {
        let beech = census(StandMix::only(StandKind::BeechHall));
        assert!(beech[&FarTree::Beech] > 0.75, "{beech:?}");
        let birch = census(StandMix::only(StandKind::BirchAspen));
        assert!(birch[&FarTree::Birch] > 0.4, "{birch:?}");
        assert!(birch[&FarTree::Aspen] > 0.15, "{birch:?}");
        let mixed = census(StandMix::from_conifer(0.5));
        let conifers: f32 = [FarTree::Spruce, FarTree::Pine, FarTree::Larch]
            .iter()
            .filter_map(|t| mixed.get(t))
            .sum();
        assert!((0.38..0.62).contains(&conifers), "{mixed:?}");
    }

    #[test]
    fn species_grow_in_groves() {
        // Neighbors 6 m apart are mostly the same tree; across the wood they differ.
        let mix = StandMix::only(StandKind::BirchAspen);
        let (mut same, mut pairs) = (0, 0);
        for j in 0..60 {
            for i in 0..60 {
                let h = |x: i64, y: i64, k: i64| engine_core::math::hash01(x, y, k, 4);
                let a = pick(&mix, i as f64 * 6.0, j as f64 * 6.0, h(i, j, 0), h(i, j, 1));
                let b = pick(
                    &mix,
                    (i + 1) as f64 * 6.0,
                    j as f64 * 6.0,
                    h(i + 1, j, 0),
                    h(i + 1, j, 1),
                );
                same += (a == b) as u32;
                pairs += 1;
            }
        }
        let share = same as f32 / pairs as f32;
        // Picking at random from 58/32/5/5 would match 0.44 of the time.
        assert!(share > 0.7, "{share}");
    }
}
