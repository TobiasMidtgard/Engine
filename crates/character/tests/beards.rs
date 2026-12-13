//! Beards as grown on a built person: a goatee is the chin and the moustache, and a trimmed
//! beard lies on the face and stops under the jaw. Needs the fetched human pack
//! (`cargo run -p fetch-assets`); passes with a note without it.

use std::path::Path;

use engine_character::strands::{StrandKind, StrandSet};
use engine_character::{Appearance, BuildOptions, HumanPack, build, mesh};
use engine_core::prelude::*;

fn pack() -> Option<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets")
        .join(engine_character::pack::PACK_PATH);
    let bytes = std::fs::read(path).ok();
    if bytes.is_none() {
        eprintln!("skipped: the human pack isn't fetched (cargo run -p fetch-assets)");
    }
    bytes
}

/// The beard of a grown man in `style`.
fn beard(pack: &HumanPack, style: &str) -> StrandSet {
    let mut look = Appearance {
        sex: 1.0,
        age: 38.0,
        ..Default::default()
    };
    look.beard.style = style.into();
    look.beard.density = 0.9;
    let regions = mesh::Regions::new(pack);
    build::build(pack, &regions, &look, BuildOptions::default())
        .strands
        .into_iter()
        .find(|s| s.kind == StrandKind::Beard)
        .expect("beard")
}

/// Every hair's points.
fn hairs(set: &StrandSet) -> Vec<Vec<Vec3>> {
    let per = set.points_per as usize;
    (0..set.strand_count())
        .map(|h| {
            set.points[h * per..(h + 1) * per]
                .iter()
                .map(|p| Vec3::new(p[0], p[1], p[2]))
                .collect()
        })
        .collect()
}

/// How high the lowest hairs grow: a stray one or two aside, the lowest in two hundred.
fn lowest_root(set: &StrandSet) -> f32 {
    let mut roots: Vec<f32> = hairs(set).iter().map(|h| h[0].y).collect();
    roots.sort_by(f32::total_cmp);
    roots[roots.len() / 200]
}

/// A goatee has no hair on the throat: its lowest hair grows from the chin, well above where
/// a short beard's lowest grows. (Grown on the whole of the beard's middle, it hung down the
/// throat in a strip.)
#[test]
fn a_goatee_is_the_chin_and_moustache_and_not_the_throat() {
    let Some(bytes) = pack() else { return };
    let pack = HumanPack::parse(&bytes).expect("pack");
    let goatee = lowest_root(&beard(&pack, "goatee"));
    let full = lowest_root(&beard(&pack, "full"));
    assert!(
        goatee > full + 0.015,
        "a goatee's lowest root at {goatee:.3} m, a full beard's at {full:.3} m"
    );
}

/// A trimmed beard hangs no fringe: its lowest hairs end less than a centimetre below where
/// the lowest grow, and they grow under the jaw, not down the throat. (Hairs short
/// enough to lie on the face drooped off the underside of the jaw and over the throat in a
/// haze.)
#[test]
fn a_short_beard_lies_on_the_face_and_hangs_no_fringe_below_the_jaw() {
    let Some(bytes) = pack() else { return };
    let pack = HumanPack::parse(&bytes).expect("pack");
    let short = beard(&pack, "short");
    let full = beard(&pack, "full");
    let root = lowest_root(&short);
    let mut ends: Vec<f32> = hairs(&short).iter().map(|h| h[h.len() - 1].y).collect();
    ends.sort_by(f32::total_cmp);
    let lowest = ends[ends.len() / 200];
    assert!(
        lowest > root - 0.009,
        "lowest hair at {lowest:.3} m, lowest root at {root:.3} m"
    );
    assert!(
        root > lowest_root(&full) + 0.006,
        "a short beard's lowest root at {root:.3} m, a full beard's at {:.3} m",
        lowest_root(&full)
    );
}
