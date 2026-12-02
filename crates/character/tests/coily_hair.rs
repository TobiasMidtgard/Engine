//! Coily hair as grown on a built person: hair more than half curly hangs in ringlets, where
//! wavy hair waves and hangs nearly as long as it is. Needs the fetched human pack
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

/// The long scalp hair of the default person, `curl` curly.
fn long_hair(pack: &HumanPack, curl: f32) -> StrandSet {
    let mut look = Appearance::default();
    look.hair.style = "long".into();
    look.hair.curl = curl;
    let regions = mesh::Regions::new(pack);
    build::build(pack, &regions, &look, BuildOptions::default())
        .strands
        .into_iter()
        .find(|s| s.kind == StrandKind::Scalp)
        .expect("scalp hair")
}

/// For every hair that hangs at least 12 cm below `below`: how long that part of it is for
/// each meter from its start to its end (wavy hair fans out as it falls, so not for each meter
/// it falls), and how often its way winds round there (turns, either way).
fn winds(set: &StrandSet, below: f32) -> Vec<(f32, f32)> {
    let per = set.points_per as usize;
    (0..set.strand_count())
        .filter_map(|h| {
            let hangs: Vec<Vec3> = set.points[h * per..(h + 1) * per]
                .iter()
                .map(|p| Vec3::new(p[0], p[1], p[2]))
                .filter(|p| p.y < below)
                .collect();
            let (first, last) = (*hangs.first()?, *hangs.last()?);
            let falls = first.y - last.y;
            if falls < 0.12 {
                return None;
            }
            let long: f32 = hangs.windows(2).map(|w| w[1].distance(w[0])).sum();
            // How its way turns, seen from above: a ringlet's goes round and round one way,
            // a wave's swings to one side and back (a turn of half a circle at once, either
            // way round, which is no winding and is left out).
            let mut turned = 0.0;
            let mut before: Option<Vec2> = None;
            for w in hangs.windows(2) {
                let way = Vec2::new(w[1].x - w[0].x, w[1].z - w[0].z);
                if way.length() < 0.0015 {
                    continue;
                }
                if let Some(b) = before {
                    let angle = b.angle_to(way);
                    if angle.abs() < 2.0 {
                        turned += angle;
                    }
                }
                before = Some(way);
            }
            Some((
                long / first.distance(last),
                turned.abs() / std::f32::consts::TAU,
            ))
        })
        .collect()
}

fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

#[test]
fn hair_more_than_half_curly_hangs_in_ringlets_and_wavy_hair_does_not() {
    let Some(bytes) = pack() else {
        return;
    };
    let pack = HumanPack::parse(&bytes).expect("the human pack");
    let (wavy, coily) = (long_hair(&pack, 0.35), long_hair(&pack, 0.9));
    // Wavy hair is crimped all down its length (lit so, not drawn); straight hair is not.
    assert!(wavy.crimp > 0.2 && coily.crimp < wavy.crimp);
    assert_eq!(long_hair(&pack, 0.0).crimp, 0.0);
    // Below the jaw, where the hair hangs free of the head.
    let jaw = |s: &StrandSet| {
        let top = s.points.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        top - 0.22
    };
    let (wavy, coily) = (winds(&wavy, jaw(&wavy)), winds(&coily, jaw(&coily)));
    assert!(wavy.len() > 2000 && coily.len() > 2000, "hairs that hang");
    let long = |w: &[(f32, f32)]| median(w.iter().map(|w| w.0).collect());
    let turns = |w: &[(f32, f32)]| median(w.iter().map(|w| w.1).collect());
    // A ringlet's hair is a third longer than its way down or more, and goes round it turn
    // after turn; a wave's is a few percent longer and goes to and fro.
    assert!(
        long(&coily) > 1.3,
        "coily hair is {} long for its way",
        long(&coily)
    );
    assert!(
        long(&wavy) < 1.2,
        "wavy hair is {} long for its way",
        long(&wavy)
    );
    assert!(
        turns(&coily) > 1.5,
        "coily hair turns {} times",
        turns(&coily)
    );
    assert!(
        turns(&wavy) < 0.75,
        "wavy hair turns {} times",
        turns(&wavy)
    );
}
