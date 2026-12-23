//! Glue between the building kit (`engine_kit`) and the movement module (`engine_movement`).
//!
//! The kit says what each piece offers someone crossing a city by hand, foot and rope
//! (`engine_kit::traverse::features`); movement reads its own markup. Neither may depend on
//! the other (modules depend on the core only), so a game adds this plugin beside both:
//! every built piece is marked with what it offers (`engine_movement::markup`), and marked
//! again when it changes. A ghost (a piece still being placed) is not marked.
//!
//! Ladders and nets get the `Climbable` contract from the kit's own plugin; the rungs up a
//! mast or a crane get theirs here. A string of paper lanterns is left unmarked (the kit
//! describes every line as a rope).

use engine_core::prelude::*;
use engine_kit::pieces::layers;
use engine_kit::traverse::{self, Way as KitWay};
use engine_kit::{KitBuilt, KitPiece};
use engine_movement::markup::{self, Feature, Marked, Way};

/// Marks kit pieces for movement. Add after `engine_kit::KitPlugin` and
/// `engine_movement::MovementPlugin`.
pub struct KitMovesPlugin;

impl Plugin for KitMovesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, mark_pieces.after(engine_kit::build_pieces));
    }
}

fn way(w: KitWay) -> Way {
    match w {
        KitWay::Perch => Way::Perch,
        KitWay::Beam => Way::Beam,
        KitWay::Rail => Way::Rail,
        KitWay::Tightrope => Way::Tightrope,
        KitWay::Clothesline => Way::Clothesline,
        KitWay::Zipline => Way::Zipline,
        KitWay::Ladder => Way::Ladder,
        KitWay::Pole => Way::Pole,
        KitWay::Bar => Way::Bar,
        KitWay::Awning => Way::Awning,
        KitWay::Soft => Way::Soft,
    }
}

/// What `piece` offers, as movement's features (the piece's frame). The ladder of a piece
/// that is itself a ladder or a net is left out: the kit's plugin puts the `Climbable` on
/// the piece.
pub fn features(piece: &KitPiece) -> Vec<Feature> {
    let own_climb = traverse::climb(piece).is_some();
    // A string of paper lanterns is not a rope to walk.
    if piece.piece == "line" && piece.flags & 3 == layers::LANTERNS {
        return Vec::new();
    }
    traverse::features(piece)
        .into_iter()
        .filter(|f| !(own_climb && f.way == KitWay::Ladder))
        .map(|f| Feature {
            way: way(f.way),
            a: f.a,
            b: f.b,
            width: f.width,
            sag: f.sag,
        })
        .chain(cities(piece))
        .collect()
}

/// What the pieces of the cities after Vantress offer (the kit's `traverse` knows Vantress's
/// timber): the iron railings of the Second City's roof street and its bridges, a chimney
/// stack's top, a night-sail's masts, the stone balustrade and the rim's parapet of an Arena
/// City terrace.
fn cities(piece: &KitPiece) -> Vec<Feature> {
    use engine_kit::pieces::{arena, eaves};
    let s = piece.size();
    let v = Vec3::new;
    let mut out = Vec::new();
    // An iron railing's top bar (`eaves::railing`), from `x0` to `x1` at `z`, standing on `y`.
    let mut railing = |x0: f32, x1: f32, y: f32, z: f32| {
        if x1 - x0 >= 0.3 {
            out.push(Feature::span(
                Way::Rail,
                v(x0, y + 1.155, z),
                v(x1, y + 1.155, z),
                0.1,
            ));
        }
    };
    let sides = |flags: u32| {
        [(1.0, eaves::NO_RAIL_FRONT), (-1.0, eaves::NO_RAIL_BACK)]
            .into_iter()
            .filter(move |(_, off)| flags & off == 0)
            .map(|(side, _)| side)
    };
    match piece.piece.as_str() {
        "eaves_deck" if piece.flags & eaves::LEADS == 0 => {
            let (l, h, w) = (s.x.max(2.0), s.y.max(3.0), s.z.max(2.0));
            for side in sides(piece.flags) {
                railing(-l * 0.5, l * 0.5, h, side * (w * 0.5 - 0.1));
            }
        }
        "eaves_bridge" => {
            let (l, w) = (s.x.max(3.0), s.z.max(1.5));
            for side in sides(piece.flags) {
                let z = side * (w * 0.5 - 0.1);
                if piece.flags & eaves::CABIN != 0 {
                    let half = (l * 0.14).clamp(1.8, 3.4);
                    railing(-l * 0.5, -half - 0.1, 0.0, z);
                    railing(half + 0.1, l * 0.5, 0.0, z);
                } else {
                    railing(-l * 0.5, l * 0.5, 0.0, z);
                }
            }
        }
        // A night-sail's two masts: climbed, and slid down.
        "night_sail" => {
            let (l, h) = (s.x.max(4.0), s.y.max(4.0));
            for end in [-1.0, 1.0] {
                out.push(Feature::span(
                    Way::Pole,
                    v(end * l * 0.5, 0.5, 0.0),
                    v(end * l * 0.5, h, 0.0),
                    0.4,
                ));
            }
        }
        "chimney_stack" => {
            let (w, h, d) = (s.x.max(0.4), s.y.max(0.6), s.z.max(0.4));
            out.push(Feature::point(Way::Perch, v(0.0, h, 0.0), w.min(d) + 0.3));
        }
        "terrace" => {
            let (r, rise, d) = (s.x.max(4.0), s.y.max(0.3), s.z.max(1.0));
            let tenths = piece.flags & arena::ANGLE_BITS;
            let half = if tenths == 0 {
                4.0f32
            } else {
                tenths as f32 / 20.0
            };
            let tan = half.to_radians().tan();
            let (wi, wo) = (r * tan, (r + d) * tan);
            if piece.flags & arena::NO_RAIL == 0 && wi > 0.3 {
                out.push(Feature::span(
                    Way::Beam,
                    v(-wi, rise + 1.1, -0.2),
                    v(wi, rise + 1.1, -0.2),
                    0.3,
                ));
            }
            if piece.flags & arena::RIM != 0 {
                out.push(Feature::span(
                    Way::Beam,
                    v(-wo, rise + 1.25, -d + 0.225),
                    v(wo, rise + 1.25, -d + 0.225),
                    0.45,
                ));
            }
        }
        _ => {}
    }
    out
}

type Built<'a> = (Entity, &'a KitPiece, &'a KitBuilt, Option<&'a Children>);

/// Marks pieces that were just built or rebuilt.
pub fn mark_pieces(
    mut commands: Commands,
    built: Query<Built, Changed<KitBuilt>>,
    marked: Query<(), With<Marked>>,
) {
    for (e, piece, done, children) in &built {
        if let Some(children) = children {
            markup::unmark(&mut commands, children.iter(), &marked);
        }
        if !done.ghost {
            markup::mark(&mut commands, e, features(piece));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_kit::Style;

    fn piece(key: &str, size: [f32; 3], flags: u32) -> KitPiece {
        let mut p = KitPiece::new(key, Style::Castle);
        p.size = size;
        p.flags = flags;
        p
    }

    #[test]
    fn the_roof_streets_railings_are_rails_to_balance_on() {
        use engine_kit::pieces::eaves;
        let deck = features(&piece("eaves_deck", [22.0, 26.0, 8.0], 0));
        let rails: Vec<_> = deck.iter().filter(|f| f.way == Way::Rail).collect();
        assert_eq!(rails.len(), 2);
        for r in &rails {
            assert!((r.a.y - 27.155).abs() < 0.01 && (r.a.z.abs() - 3.9).abs() < 0.01);
            assert!((r.b.x - r.a.x - 22.0).abs() < 0.01);
        }
        // (An open roof of lead has none, and a side a house stands at has none.)
        assert!(features(&piece("eaves_deck", [22.0, 26.0, 8.0], eaves::LEADS)).is_empty());
        let one = features(&piece("eaves_deck", [22.0, 26.0, 8.0], eaves::NO_RAIL_BACK));
        assert_eq!(one.len(), 1);
        assert!(one[0].a.z > 0.0);
        // A bridge with a cabin: a rail each side of it, both sides of the bridge.
        let bridge = features(&piece("eaves_bridge", [24.0, 3.0, 4.0], eaves::CABIN));
        assert_eq!(bridge.iter().filter(|f| f.way == Way::Rail).count(), 4);
    }

    #[test]
    fn chimneys_masts_and_balustrades_of_the_cities_are_marked() {
        let stack = features(&piece("chimney_stack", [1.2, 2.4, 0.8], 0));
        assert!(matches!(stack.as_slice(), [f] if f.way == Way::Perch && f.a.y == 2.4));
        let sail = features(&piece("night_sail", [14.0, 9.0, 6.0], 0));
        assert_eq!(sail.iter().filter(|f| f.way == Way::Pole).count(), 2);
        // An Arena City terrace 16° wide: its balustrade along the inner edge.
        let terrace = features(&piece(
            "terrace",
            [70.0, 9.0, 13.0],
            engine_kit::pieces::arena::sector(16.0),
        ));
        let rail = terrace
            .iter()
            .find(|f| f.way == Way::Beam)
            .expect("a balustrade");
        assert!((rail.a.y - 10.1).abs() < 0.01);
        assert!((rail.b.x - 70.0 * 8f32.to_radians().tan()).abs() < 0.01);
    }
}
