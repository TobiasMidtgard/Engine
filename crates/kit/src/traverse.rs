//! What each piece offers someone crossing a city by hand, foot and rope: perches to land on,
//! beams and rails to balance along, ropes to walk, lines to ride, ladders and nets to climb,
//! awnings that throw a jumper up and hay that breaks a fall.
//!
//! The kit only describes them, in the piece's own frame ([`features`]). A game's movement
//! system turns them into its own markup (`engine_movement`'s `TraversalElement` and
//! `Zipline` take the same points); ladders, nets and roofers' ladders also get the
//! `engine_world` [`Climbable`] contract from [`crate::KitPlugin`], so any character
//! controller that reads the contract climbs them. The numbers the pieces are sized by are
//! in [`crate::pieces::layers`].

use engine_core::math::Vec3;
use engine_world::Climbable;
use serde::Serialize;

use crate::pieces::{crossings, layers, roofs, water};
use crate::{KitPiece, LEVEL};

/// A kind of traversal feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// A small top to land and stand on (a pile, a post, a chimney).
    Perch,
    /// A line 0.25 m wide or more, walked and run along.
    Beam,
    /// A narrower line, balanced along.
    Rail,
    /// A taut rope, walked with balance; it sags under the walker.
    Tightrope,
    /// A slack line, crossed hand over hand.
    Clothesline,
    /// A cable ridden from the high end to the low end.
    Zipline,
    /// A ladder or net, climbed.
    Ladder,
    /// An upright pole or chain, climbed and swung round.
    Pole,
    /// A level bar, swung from.
    Bar,
    /// Canvas that throws a jumper back up.
    Awning,
    /// A soft landing from any height.
    Soft,
}

/// One feature, in the piece's frame, meters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Feature {
    pub way: Way,
    /// The line's ends (equal for a point).
    pub a: Vec3,
    pub b: Vec3,
    /// A line's or a top's width, a pole's thickness.
    pub width: f32,
    /// How far a rope hangs below the straight line at its middle.
    pub sag: f32,
}

fn point(way: Way, at: Vec3, width: f32) -> Feature {
    Feature {
        way,
        a: at,
        b: at,
        width,
        sag: 0.0,
    }
}

fn span(way: Way, a: Vec3, b: Vec3, width: f32) -> Feature {
    Feature {
        way,
        a,
        b,
        width,
        sag: 0.0,
    }
}

/// Everything `p` offers.
pub fn features(p: &KitPiece) -> Vec<Feature> {
    let s = p.size();
    let v = Vec3::new;
    let mut out = Vec::new();
    match p.piece.as_str() {
        "catwalk" if s.z <= 0.5 => {
            out.push(span(
                Way::Beam,
                v(-s.x * 0.5, 0.0, 0.0),
                v(s.x * 0.5, 0.0, 0.0),
                s.z,
            ));
        }
        "gallery" if p.flags & layers::NO_RAIL == 0 => {
            let z = p.style.thickness() * 0.5 + s.z - 0.05;
            out.push(span(
                Way::Rail,
                v(-s.x * 0.5, 1.065, z),
                v(s.x * 0.5, 1.065, z),
                0.11,
            ));
        }
        "scaffold" => {
            let z = p.style.thickness() * 0.5 + 0.18 + s.z;
            let lifts = (s.y / LEVEL).round().max(1.0) as usize;
            for l in 1..=lifts {
                let y = l as f32 * LEVEL - 0.13 + 1.2;
                out.push(span(
                    Way::Bar,
                    v(-s.x * 0.5, y, z + 0.05),
                    v(s.x * 0.5, y, z + 0.05),
                    0.06,
                ));
            }
            for x in [-s.x * 0.5 + 0.1, s.x * 0.5 - 0.1] {
                out.push(span(Way::Pole, v(x, 0.0, z), v(x, s.y + 0.9, z), 0.09));
            }
        }
        "mast" => {
            let h = s.y.max(6.0);
            let nest = h - 2.4;
            out.push(span(Way::Ladder, v(0.0, 0.6, 0.3), v(0.0, nest, 0.3), 0.5));
            out.push(point(Way::Perch, v(0.0, nest, 0.0), 1.9));
            out.push(span(
                Way::Bar,
                v(-1.5, h - 0.7, 0.0),
                v(1.5, h - 0.7, 0.0),
                0.08,
            ));
        }
        "line" => {
            let (a, b) = (v(-s.x * 0.5, 0.0, 0.0), v(s.x * 0.5, p.size[2], 0.0));
            let way = match p.flags & 3 {
                layers::CLOTHESLINE => Way::Clothesline,
                layers::ZIPLINE => Way::Zipline,
                _ => Way::Tightrope,
            };
            out.push(Feature {
                way,
                a,
                b,
                width: if way == Way::Tightrope { 0.06 } else { 0.03 },
                sag: s.y,
            });
        }
        "ladder" => out.push(span(Way::Ladder, v(0.0, 0.0, 0.12), v(0.0, s.y, 0.12), s.x)),
        // (Its rise is read raw: the far end may be the lower.) A plank is walked; a roofer's
        // ladder lies on slates too steep to walk and is climbed, from its lower end.
        "roof_plank" => {
            let (a, b) = (v(-s.x * 0.5, 0.0, 0.0), v(s.x * 0.5, p.size[2], 0.0));
            if p.flags & layers::ROOF_LADDER == 0 {
                out.push(span(Way::Beam, a, b, s.y));
            } else if b.y >= a.y {
                out.push(span(Way::Ladder, a, b, s.y));
            } else {
                out.push(span(Way::Ladder, b, a, s.y));
            }
        }
        "watch_tower" => {
            let (low, high) = crate::pieces::camp::lookout_ladder(s);
            out.push(span(Way::Ladder, low, high, 0.5));
        }
        "net" => out.push(span(Way::Ladder, v(0.0, 0.0, 0.25), v(0.0, s.y, 0.25), s.x)),
        "pile" => out.push(point(Way::Perch, v(0.0, s.y, 0.0), s.x + 0.04)),
        "crane" => {
            let (reach, h) = (s.x.max(3.0), s.y.max(4.0));
            let back = (reach * 0.3).clamp(1.2, 2.6);
            out.push(span(Way::Beam, v(-back, h, 0.0), v(reach, h, 0.0), 0.3));
            out.push(span(
                Way::Ladder,
                v(0.0, 0.8, -0.38),
                v(0.0, h - 0.3, -0.38),
                0.4,
            ));
            let tip = v(reach - 0.25, h - 0.58, 0.0);
            out.push(span(
                Way::Pole,
                tip - Vec3::Y * (h * 0.55).min(h - 1.4),
                tip,
                0.06,
            ));
        }
        "lantern" => out.push(point(Way::Perch, v(0.0, 3.1, 0.0), 0.12)),
        "lamp" => out.push(point(Way::Perch, v(0.0, s.y, 0.0), 0.25)),
        "anchor" => out.push(point(Way::Perch, v(0.0, 1.56, 0.0), 0.5)),
        "chimney" => out.push(point(Way::Perch, v(0.0, s.y, 0.0), 0.7)),
        "water_tower" => out.push(point(Way::Perch, v(0.0, 4.6, 0.0), 0.7)),
        "tank" => out.push(point(Way::Perch, v(0.0, s.y, 0.0), s.x * 0.4)),
        "awning" | "stall" => {
            out.push(point(Way::Awning, v(0.0, s.y - 0.2, 0.0), s.x.min(s.z)));
        }
        "hay" => out.push(point(Way::Soft, v(0.0, s.y, 0.0), s.x)),
        // The tops of its mooring posts, wherever it has them.
        "raft" => {
            for (_, _, at, h) in water::raft_posts(p) {
                out.push(point(Way::Perch, at + Vec3::Y * h, 0.2));
            }
        }
        "rope_bridge" => {
            for e in [-1.0f32, 1.0] {
                let z = e * (s.z * 0.5 + 0.05);
                out.push(Feature {
                    way: Way::Tightrope,
                    a: v(-s.x * 0.5, 1.15, z),
                    b: v(s.x * 0.5, 1.15, z),
                    width: 0.056,
                    sag: s.y * 0.75,
                });
            }
        }
        "pile_bridge" => {
            // Each rail in two runs, up to the bridge's top and down again.
            let top = v(0.0, s.y + 1.065, 0.0);
            for e in [-1.0f32, 1.0] {
                let z = e * (s.z * 0.5 - 0.07);
                for end in [-1.0f32, 1.0] {
                    out.push(span(
                        Way::Rail,
                        v(end * s.x * 0.5, 1.065, z),
                        top + v(0.0, 0.0, z),
                        0.1,
                    ));
                }
            }
        }
        "pile_walk" if p.flags & 3 != crossings::BOTH_RAILS => {
            // The mooring posts along its open side.
            let posts = ((s.x / 6.8).round() as usize).max(1);
            for k in 0..posts {
                let x = -s.x * 0.5 + s.x * (k as f32 + 0.5) / posts as f32;
                out.push(point(Way::Perch, v(x, 0.9, s.z * 0.5 + 0.1), 0.24));
            }
        }
        "ferry" => {
            // The rope from landing to landing, and the posts it is made fast to.
            let z = -(s.z * 0.5 - 0.12);
            let (a, b) = (v(-s.x * 0.5 - 0.4, 1.6, z), v(s.x * 0.5 + 0.4, 1.6, z));
            out.push(Feature {
                way: Way::Clothesline,
                a,
                b,
                width: 0.052,
                sag: 0.9,
            });
            for at in [a, b] {
                out.push(point(Way::Perch, at + Vec3::Y * 0.39, 0.2));
            }
        }
        "gangway" => {
            for e in [-1.0f32, 1.0] {
                let z = e * (s.z * 0.5 - 0.04);
                out.push(span(
                    Way::Rail,
                    v(-s.x * 0.5, 1.035, z),
                    v(s.x * 0.5, 1.035, z),
                    0.11,
                ));
            }
        }
        "half" | "fence" => {
            let w = p.style.thickness();
            let way = if w >= 0.25 { Way::Beam } else { Way::Rail };
            out.push(span(
                way,
                v(-s.x * 0.5, s.y, 0.0),
                v(s.x * 0.5, s.y, 0.0),
                w.max(0.08),
            ));
        }
        "roof" if p.flags & (roofs::FLAT | roofs::LEAN | roofs::HIP) == 0 => {
            // The ridge: capped wide enough to run along.
            let y = roofs::rise(s.z, p.cover);
            out.push(span(
                Way::Beam,
                v(-s.x * 0.5, y, 0.0),
                v(s.x * 0.5, y, 0.0),
                0.26,
            ));
        }
        _ => {}
    }
    out
}

/// A roofer's ladder is climbed with the feet this far out from its board, square to the
/// slope, m: an upright body 0.4 m in radius clears slates as steep as 65 degrees.
pub const ROOF_CLIMB_OFF: f32 = 0.26;

/// The climb a piece is, if it is one: ladders and nets, climbed facing the wall behind
/// them (−z) and stepped off over its top; a roofer's ladder, climbed up its slope from the
/// lower end and stepped off onto the ridge its hooks hold.
pub fn climb(p: &KitPiece) -> Option<Climbable> {
    let s = p.size();
    let (z, half) = match p.piece.as_str() {
        "ladder" => (0.12, s.x * 0.5),
        "net" => (0.25, s.x * 0.5),
        "roof_plank" if p.flags & layers::ROOF_LADDER != 0 => {
            let (a, b) = (
                Vec3::new(-s.x * 0.5, 0.0, 0.0),
                Vec3::new(s.x * 0.5, p.size[2], 0.0),
            );
            let (low, high) = if b.y >= a.y { (a, b) } else { (b, a) };
            let up = (high - low).with_y(0.0).normalize_or(Vec3::X);
            let along = (high - low).normalize_or(Vec3::Y);
            // The climber stands upright on a slope: its feet are held [`ROOF_CLIMB_OFF`] out
            // from the board, or the round foot of its body would be in the slates ahead.
            let out = (Vec3::Y - along * along.y).normalize_or(Vec3::Y) * ROOF_CLIMB_OFF;
            return Some(
                Climbable::ladder(low + along * 0.3 + out, high + out, up)
                    .with_half_width((s.y * 0.5).max(0.25))
                    .with_exit(high + up * 0.2 + Vec3::Y * 0.12),
            );
        }
        "watch_tower" => {
            // It leans in over the hatch; one climbs it from without, through the gap in the
            // boards, and steps off past the hatch.
            let (low, high) = crate::pieces::camp::lookout_ladder(s);
            let along = (high - low).normalize_or(Vec3::Y);
            let boards = high - along * (0.85 / along.y.max(0.5));
            return Some(
                Climbable::ladder(low + along * 0.3, high - along * 0.3, Vec3::Z)
                    .with_half_width(0.25)
                    .with_exit(boards.with_x(0.0) + Vec3::new(0.0, 0.05, 1.15)),
            );
        }
        _ => return None,
    };
    Some(
        Climbable::ladder(Vec3::new(0.0, 0.3, z), Vec3::new(0.0, s.y, z), Vec3::NEG_Z)
            .with_half_width(half.max(0.25)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Style;

    /// The numbers from crates/movement the layer pieces are sized by.
    const LEAP: f32 = 8.0;
    const VAULT: f32 = 1.3;
    const JUMP_AND_GRAB: f32 = 1.35 + 2.7;

    #[test]
    fn default_layer_pieces_fit_what_a_runner_can_do() {
        // A rail is low enough to vault, a storey is one jump and a pull, a default line or
        // catwalk is no longer than a running leap.
        let rail = features(&KitPiece::new("gallery", Style::Lacquer));
        assert!(rail.iter().all(|f| f.a.y <= VAULT));
        const { assert!(LEVEL <= JUMP_AND_GRAB) };
        for key in ["line", "catwalk"] {
            assert!(KitPiece::new(key, Style::Lacquer).size().x <= LEAP);
        }
    }

    #[test]
    fn lines_say_what_they_are() {
        let line = |flags| features(&KitPiece::new("line", Style::Lacquer).flags(flags))[0];
        assert_eq!(line(layers::TIGHTROPE).way, Way::Tightrope);
        assert_eq!(line(layers::CLOTHESLINE).way, Way::Clothesline);
        assert_eq!(line(layers::ZIPLINE).way, Way::Zipline);
        let down = KitPiece::new("line", Style::Lacquer)
            .sized([20.0, 0.4, -6.0])
            .flags(layers::ZIPLINE);
        assert_eq!(features(&down)[0].b.y, -6.0, "a line can run downhill");
    }

    #[test]
    fn a_roof_plank_is_walked_up_or_down_and_a_roofers_ladder_hooks_over_the_ridge() {
        use crate::mats::Mat;
        let plank = KitPiece::new("roof_plank", Style::Lacquer).sized([4.0, 0.6, -1.2]);
        let way = features(&plank)[0];
        assert_eq!(way.way, Way::Beam);
        assert_eq!((way.a.y, way.b.y), (0.0, -1.2), "it can run downhill");
        assert!(
            way.width >= 0.25,
            "wide enough to walk, not a rail to balance on"
        );
        assert!(climb(&plank).is_none(), "a plank is walked, not climbed");
        // Its boards end where it is told to: the far end 1.2 m under the near one.
        let low = |p: &KitPiece, mat: Mat| {
            let built = p.build();
            let ys = built
                .meshes
                .iter()
                .filter(|(m, _, _)| m.whole() == mat)
                .flat_map(|(_, _, mesh)| mesh.vertices.iter().map(|v| v.position[1]));
            ys.fold(f32::MAX, f32::min)
        };
        assert!((low(&plank, Mat::Deck) + 1.2).abs() < 0.15);
        let has = |p: &KitPiece, mat: Mat| p.build().meshes.iter().any(|(m, _, _)| *m == mat);
        assert!(!has(&plank, Mat::Iron) && !has(&plank, Mat::Paper));
        assert!(has(&plank.clone().flags(layers::ROOF_LADDER), Mat::Iron));
        assert!(has(&plank.clone().flags(layers::WAY_LAMP), Mat::Paper));
        // A roofer's ladder is climbed from whichever end is the lower, up the slates, and
        // left on the ridge at its higher end.
        for rise in [3.0f32, -3.0] {
            let ladder = KitPiece::new("roof_plank", Style::Lacquer)
                .sized([2.6, 0.42, rise])
                .flags(layers::ROOF_LADDER);
            let way = features(&ladder)[0];
            assert_eq!(way.way, Way::Ladder);
            assert!(way.b.y - way.a.y > 2.9, "described from the foot up");
            let c = climb(&ladder).expect("climbed, not walked");
            assert!(c.top.y - c.bottom.y > 2.5);
            assert!((c.top.distance(way.b) - ROOF_CLIMB_OFF).abs() < 0.01);
            let slope = (way.b - way.a).normalize();
            assert!(
                (c.top - way.b).dot(slope).abs() < 0.01,
                "held square off the board"
            );
            assert!((c.top - way.b).y > 0.0, "and above it");
            assert!(c.facing.dot(way.b - way.a) > 0.0, "faced up the slope");
            assert!(c.exit.y > way.b.y && c.exit.distance(c.top) < 0.45);
        }
    }

    #[test]
    fn a_rafts_perches_are_its_posts_tops_and_a_landing_has_none() {
        let on = |p: &KitPiece| {
            let solids = p.build().solids;
            let perches = features(p);
            for f in &perches {
                let top = solids.iter().any(|s| {
                    (s.center.x - f.a.x).abs() < 0.01
                        && (s.center.z - f.a.z).abs() < 0.01
                        && (s.center.y + s.half.y - f.a.y).abs() < 0.01
                });
                assert!(f.way == Way::Perch && top, "no post under {f:?}");
            }
            perches
        };
        let raft = KitPiece::new("raft", Style::Lacquer).sized([12.0, 0.6, 9.6]);
        assert_eq!(on(&raft).len(), 12, "three posts to a corner");
        assert_eq!(on(&raft.clone().flags(2 | 16)).len(), 6);
        let lane = raft
            .clone()
            .flags(water::NO_CORNER << 1 | water::NO_POST_Z << 1);
        let left = on(&lane);
        assert_eq!(left.len(), 10);
        assert!(
            left.iter().all(|f| !(f.a.x > 5.0 && f.a.z < -3.0)),
            "the landing at the +x -z corner is clear"
        );
        // A small raft has its corner posts and nothing in the middle of its sides, where
        // bridges land.
        let small = KitPiece::new("raft", Style::Lacquer).sized([3.2, 0.6, 3.2]);
        let posts = on(&small);
        assert_eq!(posts.len(), 4);
        assert!(posts.iter().all(|f| f.a.x.abs() > 1.2 && f.a.z.abs() > 1.2));
    }

    #[test]
    fn a_zip_line_gate_leaves_its_rider_room_and_stands_on_its_roof() {
        use crate::mats::Mat;
        let gate = KitPiece::new("zip_gate", Style::Lacquer)
            .sized([1.8, layers::GATE_UP, 1.2])
            .flags(layers::gate_legs(1.2));
        let built = gate.build();
        // The way through under the line, for a body 0.8 m wide: only the board's in it.
        for s in &built.solids {
            let clear = s.center.z.abs() - s.half.z > 0.5 || s.center.y + s.half.y < 0.01;
            assert!(clear, "{:?} stands in the rider's way", s.center);
        }
        let low = built.solids.iter().map(|s| s.center.y - s.half.y);
        assert!((low.fold(f32::MAX, f32::min) + 1.2).abs() < 0.06, "legs");
        let has = |p: &KitPiece, mat: Mat| p.build().meshes.iter().any(|(m, _, _)| *m == mat);
        assert!(!has(&gate, Mat::Paper));
        assert!(has(&gate.clone().flags(layers::GATE_LAMP), Mat::Paper));
    }

    #[test]
    fn ladders_and_nets_are_climbable_and_nothing_else_is() {
        let ladder =
            climb(&KitPiece::new("ladder", Style::Lacquer).sized([0.5, 6.0, 0.0])).unwrap();
        assert_eq!(ladder.top.y, 6.0);
        assert!(
            ladder.exit.z < ladder.top.z,
            "steps off over the top, toward the wall"
        );
        let net = climb(&KitPiece::new("net", Style::Lacquer)).unwrap();
        // The lookout's ladder lets one off on its boards, not in the hatch or over the edge.
        let tower = KitPiece::new("watch_tower", Style::Timber);
        let up = climb(&tower).unwrap();
        let built = tower.build();
        let under = built.solids.iter().any(|s| {
            let d = (up.exit - s.center).abs();
            let top = s.center.y + s.half.y;
            d.x < s.half.x && d.z < s.half.z - 0.2 && (up.exit.y - top).abs() < 0.12
        });
        assert!(under, "steps off onto nothing: {:?}", up.exit);
        assert!(net.half_width >= 1.4);
        assert!(climb(&KitPiece::new("wall", Style::Timber)).is_none());
    }
}
