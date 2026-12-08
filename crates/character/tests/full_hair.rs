//! Hanging hair as grown on a built person: hair that waves is a body of hair behind the
//! shoulders, wide and deep, where straight hair is a sheet on the back, and either ends at a
//! hemline, not in a tail. Needs the fetched human pack (`cargo run -p fetch-assets`); passes
//! with a note without it.

use std::path::Path;

use engine_character::strands::{StrandKind, StrandSet};
use engine_character::{Appearance, BuildOptions, HumanPack, build, mesh};
use engine_core::math::Vec3;

fn pack() -> Option<HumanPack> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets")
        .join(engine_character::pack::PACK_PATH);
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipped: the human pack isn't fetched (cargo run -p fetch-assets)");
        return None;
    };
    Some(HumanPack::parse(&bytes).expect("the human pack"))
}

/// The scalp hair of the default person in `style`, `curl` curly.
fn scalp(pack: &HumanPack, style: &str, curl: f32) -> StrandSet {
    let mut look = Appearance::default();
    look.hair.style = style.into();
    look.hair.curl = curl;
    let regions = mesh::Regions::new(pack);
    build::build(pack, &regions, &look, BuildOptions::default())
        .strands
        .into_iter()
        .find(|s| s.kind == StrandKind::Scalp)
        .expect("scalp hair")
}

/// The hairs that move with guides: the hair that hangs.
fn hanging(set: &StrandSet) -> impl Iterator<Item = &[[f32; 4]]> {
    let per = set.points_per as usize;
    (0..set.strand_count())
        .filter(|h| set.follow[*h].weights[0] > 0.0)
        .map(move |h| &set.points[h * per..(h + 1) * per])
}

/// The height of the highest root.
fn top(set: &StrandSet) -> f32 {
    hanging(set).map(|h| h[0][1]).fold(f32::MIN, f32::max)
}

/// Between which values the middle 96% of `values` lie.
fn spread(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    let at = |f: f32| values[((values.len() - 1) as f32 * f) as usize];
    at(0.98) - at(0.02)
}

/// How wide and how deep (m) the hair behind the head is in the 2 cm of height `under` its
/// highest root.
fn body(set: &StrandSet, under: f32) -> (f32, f32) {
    let level = top(set) - under;
    let points: Vec<[f32; 4]> = hanging(set)
        .flatten()
        .filter(|p| (p[1] - level).abs() < 0.01 && p[2] < 0.0)
        .copied()
        .collect();
    assert!(points.len() > 500, "hair {under} m under the top");
    (
        spread(points.iter().map(|p| p[0]).collect()),
        spread(points.iter().map(|p| p[2]).collect()),
    )
}

/// How far under the middle one of the hairs' ends the lowest twentieth of them end, m.
fn tail(set: &StrandSet) -> f32 {
    let mut ends: Vec<f32> = hanging(set).map(|h| h[h.len() - 1][1]).collect();
    ends.sort_by(f32::total_cmp);
    ends[ends.len() / 2] - ends[ends.len() / 20]
}

#[test]
fn wavy_hair_is_a_body_of_hair_behind_the_shoulders_and_straight_hair_a_sheet() {
    let Some(pack) = pack() else {
        return;
    };
    for style in ["long", "halfup"] {
        let straight = scalp(&pack, style, 0.0);
        let wavy = scalp(&pack, style, 0.35);
        let under = if style == "long" { 0.34 } else { 0.42 };
        let (sheet, body) = (body(&straight, under), body(&wavy, under));
        eprintln!("{style}: straight {sheet:?}, wavy {body:?}");
        assert!(
            body.0 > sheet.0 + 0.05 && body.0 < 0.36,
            "{style}: wavy hair {} m wide, straight {}",
            body.0,
            sheet.0
        );
        assert!(
            body.1 > 1.8 * sheet.1 && body.1 < 0.1,
            "{style}: wavy hair {} m deep, straight {}",
            body.1,
            sheet.1
        );
    }
}

#[test]
fn hanging_hair_ends_at_a_hemline_not_in_a_tail() {
    let Some(pack) = pack() else {
        return;
    };
    for (style, curl) in [
        ("long", 0.0),
        ("long", 0.35),
        ("halfup", 0.35),
        ("medium", 0.2),
    ] {
        let tail = tail(&scalp(&pack, style, curl));
        eprintln!("{style} {curl}: tail {tail}");
        // (0.13 m on long hair with every hair as long as the next.)
        assert!(tail < 0.09, "{style} {curl}: a tail {tail} m under the hem");
    }
}

#[test]
fn wavy_hair_under_a_knot_widens_from_the_head_down_without_a_waist() {
    let Some(pack) = pack() else {
        return;
    };
    // (Under the top of the knot: beside the ear, at the jaw, on the neck, at the shoulders.)
    let levels = [0.23, 0.29, 0.35, 0.41];
    let wavy = scalp(&pack, "halfup", 0.35);
    let widths = levels.map(|under| body(&wavy, under).0);
    eprintln!("wavy {widths:?}");
    // (0.12 m at the jaw and on the neck, narrower than the head, filled out from the jaw
    // down only.)
    assert!(widths[1] > 0.19, "{} m wide at the jaw", widths[1]);
    // (Its waves take it a centimetre or two in and out.)
    for pair in widths.windows(2) {
        assert!(pair[1] > pair[0] - 0.03, "a waist: {widths:?}");
    }
    // Beside the head it is left loose from ear to ear and stands off the head behind the
    // ears. (Left loose at the back of the head only, it was 0.16 m wide there, narrower
    // than the head.)
    let beside = body(&wavy, 0.11).0;
    assert!(beside > 0.18, "{beside} m wide beside the head");
    // Hair that waves only a little is a body too, not the strip straight hair hangs in.
    let slight = body(&scalp(&pack, "halfup", 0.18), 0.29).0;
    assert!(
        slight > 0.2,
        "hair a fifth curly {slight} m wide at the jaw"
    );
    // Straight hair hangs as wide as it grows.
    let straight = body(&scalp(&pack, "halfup", 0.0), 0.29).0;
    assert!(
        straight < 0.13,
        "straight hair {straight} m wide at the jaw"
    );
}

/// How much the hair behind the head bends (rad a metre, the mean over its points) between
/// `from` and `to` m under its highest root.
fn bends(set: &StrandSet, from: f32, to: f32) -> f32 {
    let top = top(set);
    let (mut turned, mut along) = (0.0, 0.0);
    for hair in hanging(set) {
        for w in hair.windows(3) {
            let [a, b, c] = [w[0], w[1], w[2]].map(|p| Vec3::new(p[0], p[1], p[2]));
            if b.z >= 0.0 || top - b.y < from || top - b.y > to {
                continue;
            }
            turned += (b - a).angle_between(c - b);
            along += (c - b).length();
        }
    }
    assert!(along > 10.0, "hair {from} to {to} m under the top");
    turned / along
}

#[test]
fn long_wavy_hair_waves_from_where_the_back_of_the_head_stands_upright() {
    let Some(pack) = pack() else {
        return;
    };
    // (Under the crown: over the upper back of the head, above its center.)
    let (from, to) = (0.08, 0.12);
    let wavy = bends(&scalp(&pack, "long", 0.35), from, to);
    let straight = bends(&scalp(&pack, "long", 0.0), from, to);
    eprintln!("wavy {wavy}, straight {straight}");
    // (7.1 rad a metre waving from the head's center down only, straight hair 5.1: it hung
    // off the head as straight as a board and began to wave at the jaw.)
    assert!(
        wavy > 8.6 && wavy > 1.7 * straight,
        "wavy hair bends {wavy} rad a metre there, straight {straight}"
    );
}

/// How far (m, the median) a hair lies, 0.6 of the way down it, from the hair rooted nearest
/// beside it (within 2 mm): how closely hairs that grow side by side hang side by side.
fn apart(set: &StrandSet) -> f32 {
    let hairs: Vec<Vec<Vec3>> = hanging(set)
        .map(|h| h.iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect())
        .collect();
    let to_hair = |p: Vec3, hair: &[Vec3]| {
        hair.windows(2)
            .map(|w| {
                let along = w[1] - w[0];
                let t = ((p - w[0]).dot(along) / along.length_squared().max(1e-12)).clamp(0.0, 1.0);
                p.distance(w[0] + along * t)
            })
            .fold(f32::MAX, f32::min)
    };
    let mut gaps = Vec::new();
    for (i, hair) in hairs.iter().enumerate().step_by(4) {
        let beside = hairs
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, other)| (other[0].distance_squared(hair[0]), other))
            .filter(|(d, _)| *d < 0.002 * 0.002)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, other)) = beside {
            gaps.push(to_hair(hair[hair.len() * 6 / 10], other));
        }
    }
    assert!(gaps.len() > 500, "hairs rooted side by side");
    gaps.sort_by(f32::total_cmp);
    gaps[gaps.len() / 2]
}

#[test]
fn wavy_hair_hangs_in_strings_of_hairs_that_lie_side_by_side() {
    let Some(pack) = pack() else {
        return;
    };
    let wavy = apart(&scalp(&pack, "halfup", 0.35));
    let long = apart(&scalp(&pack, "long", 0.35));
    let straight = apart(&scalp(&pack, "long", 0.0));
    eprintln!("apart: wavy under a knot {wavy}, long wavy {long}, long straight {straight}");
    // (Each hair waving its own way about its lock, half a centimetre either way: 3.2 mm
    // from the hair rooted beside it, an even field of single hairs. Now 1 mm.)
    assert!(wavy < 0.0018, "{wavy} m apart under a knot");
    assert!(long < 0.0018, "{long} m apart");
    // Straight hair is combed and stays a smooth sheet of single hairs (2.9 mm).
    assert!(straight > 0.0022, "straight hair {straight} m apart");
}

/// How much of the hair behind the head is left `above` (m) the level where the middle one
/// of its hairs ends, against 0.16 m above it: the summed widths of the hairs that cross
/// each level.
fn cover(set: &StrandSet, above: f32) -> f32 {
    let back: Vec<&[[f32; 4]]> = hanging(set).filter(|h| h[h.len() - 1][2] < 0.0).collect();
    let mut ends: Vec<f32> = back.iter().map(|h| h[h.len() - 1][1]).collect();
    ends.sort_by(f32::total_cmp);
    let hem = ends[ends.len() / 2];
    let at = |level: f32| -> f32 {
        back.iter()
            .filter_map(|h| h.windows(2).find(|w| w[0][1] >= level && w[1][1] < level))
            .map(|w| 2.0 * w[0][3])
            .sum()
    };
    at(hem + above) / at(hem + 0.16)
}

#[test]
fn long_wavy_hair_is_nearly_as_thick_a_hand_above_its_hem_as_higher_up() {
    let Some(pack) = pack() else {
        return;
    };
    let wavy = cover(&scalp(&pack, "halfup", 0.35), 0.04);
    let long = cover(&scalp(&pack, "long", 0.35), 0.04);
    let straight = cover(&scalp(&pack, "long", 0.0), 0.04);
    eprintln!("cover: wavy under a knot {wavy}, long wavy {long}, long straight {straight}");
    // (Every strand thinning to a quarter by its end: 0.48, a veil of thin strings. Now
    // 0.61.)
    assert!(wavy > 0.55, "{wavy} of the hair under a knot is left");
    assert!(long > 0.55, "{long} of long hair is left");
    // Straight hair thins to its ends as it did (0.45).
    assert!(straight < 0.5, "{straight} of straight hair is left");
}
