//! Markup from a description: a level kit, a building generator or an importer says what a
//! piece offers (a perch here, a rope from there to there) and this turns it into what the
//! movement step reads ([`TraversalElement`], [`Zipline`] and the `engine_world`
//! [`Climbable`] contract).
//!
//! The describing module can't depend on movement and movement can't depend on it (modules
//! depend on the core only), so the description is plain data: a [`Feature`] is a [`Way`], two
//! points in the piece's frame, a width and a sag. A game that has both maps one onto the
//! other in a line or two and calls [`mark`]:
//!
//! ```ignore
//! for (piece, kit) in &built {
//!     let features = engine_kit::traverse::features(kit).into_iter().map(|f| Feature {
//!         way: way_of(f.way),
//!         a: f.a,
//!         b: f.b,
//!         width: f.width,
//!         sag: f.sag,
//!     });
//!     markup::mark(&mut commands, piece, features);
//! }
//! ```
//!
//! Each feature becomes a child of the piece (an entity holds one element), tagged
//! [`Marked`], so the markup moves with the piece and [`unmark`] takes it off again when the
//! piece changes.

use engine_core::math::{Quat, Vec3};
use engine_core::prelude::*;
use engine_world::locomotion::Climbable;

use crate::traverse::{ElementKind, TraversalElement};
use crate::zipline::Zipline;

/// What a feature is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Way {
    /// A small top to land and crouch on (a pile, a post, a chimney): `a` its top.
    Perch,
    /// A line 0.25 m wide or more, run along.
    Beam,
    /// A narrower line, balanced along.
    Rail,
    /// A taut rope, walked with balance.
    Tightrope,
    /// A slack line, crossed hand over hand.
    Clothesline,
    /// A cable ridden hanging from it.
    Zipline,
    /// Rungs or a net, climbed from `a` (feet on the lowest rung) to `b` (feet on the top one).
    Ladder,
    /// An upright pole or chain, `a` its foot and `b` its top.
    Pole,
    /// A level bar to hang and swing from.
    Bar,
    /// Canvas that throws a jumper back up: `a` its middle, `width` across.
    Awning,
    /// A soft landing from any height: `a` its top's middle, `width` across.
    Soft,
}

/// One feature of a piece, in the piece's frame, meters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    pub way: Way,
    /// The line's ends (equal for a point).
    pub a: Vec3,
    pub b: Vec3,
    /// A line's or a top's width, a pole's thickness, a ladder's width.
    pub width: f32,
    /// How far a rope hangs below the straight line at its middle.
    pub sag: f32,
}

impl Feature {
    pub fn point(way: Way, at: Vec3, width: f32) -> Self {
        Self {
            way,
            a: at,
            b: at,
            width,
            sag: 0.0,
        }
    }

    pub fn span(way: Way, a: Vec3, b: Vec3, width: f32) -> Self {
        Self {
            way,
            a,
            b,
            width,
            sag: 0.0,
        }
    }

    pub fn with_sag(self, sag: f32) -> Self {
        Self { sag, ..self }
    }
}

/// A child made by [`mark`].
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Marked(pub Way);

/// What one feature becomes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Markup {
    Element(TraversalElement),
    /// A zip line: its entity sits at the near anchor (`at`), in the piece's frame.
    Zipline {
        at: Vec3,
        line: Zipline,
    },
    Ladder(Climbable),
}

/// A zip line's riders let go this far before an anchor, m: clear of a mast's nest rail or a
/// roof's edge, with room to land.
pub const ZIP_END_CLEAR: f32 = 1.6;
/// Shortest zip line worth riding, m (shorter, it is a rope to walk).
pub const ZIP_SHORTEST: f32 = 2.0 * ZIP_END_CLEAR + 2.0;

/// Which way a climber on a ladder at `at` (the piece's frame) faces: toward the piece's own
/// upright through its origin (a mast's rungs, a crane's post), or −Z for a ladder that is
/// the piece.
fn ladder_facing(at: Vec3) -> Vec3 {
    let inward = -at.with_y(0.0);
    if inward.length() < 0.05 {
        Vec3::NEG_Z
    } else {
        inward.normalize()
    }
}

/// The markup for `f`. `None` for a feature with nothing to it (a rope of no length).
pub fn markup(f: &Feature) -> Option<Markup> {
    let line = |kind| {
        ((f.b - f.a).length() > 0.05).then(|| {
            Markup::Element(TraversalElement::line(kind, f.a, f.b, f.width).with_sag(f.sag))
        })
    };
    match f.way {
        Way::Perch => Some(Markup::Element(TraversalElement::perch(f.a, f.width))),
        Way::Beam => line(ElementKind::Beam),
        Way::Rail => line(ElementKind::Rail),
        Way::Tightrope => line(ElementKind::Tightrope),
        Way::Clothesline => line(ElementKind::Clothesline),
        Way::Pole => {
            // Foot first, whichever way it was written.
            let (a, b) = if f.a.y <= f.b.y {
                (f.a, f.b)
            } else {
                (f.b, f.a)
            };
            ((b - a).length() > 0.05)
                .then(|| Markup::Element(TraversalElement::line(ElementKind::PoleV, a, b, f.width)))
        }
        Way::Bar => line(ElementKind::PoleH),
        Way::Zipline => {
            let to = f.b - f.a;
            if to.length() < ZIP_SHORTEST {
                return line(ElementKind::Tightrope);
            }
            Some(Markup::Zipline {
                at: f.a,
                line: Zipline {
                    to,
                    sag: f.sag,
                    end_clear: ZIP_END_CLEAR,
                    ..Default::default()
                },
            })
        }
        Way::Ladder => {
            let (a, b) = if f.a.y <= f.b.y {
                (f.a, f.b)
            } else {
                (f.b, f.a)
            };
            (b.y - a.y > 0.3).then(|| {
                Markup::Ladder(
                    Climbable::ladder(a, b, ladder_facing(a))
                        .with_half_width((f.width * 0.5).max(0.25)),
                )
            })
        }
        Way::Awning => {
            let half = Vec3::new(f.width, 0.0, f.width) * 0.5;
            Some(Markup::Element(TraversalElement::face(
                ElementKind::Awning,
                f.a - half,
                f.a + half,
                Vec3::Y,
                0,
            )))
        }
        Way::Soft => Some(Markup::Element(TraversalElement {
            kind: ElementKind::Haystack,
            a: f.a,
            b: f.a,
            width: f.width,
            ..Default::default()
        })),
    }
}

/// Marks `piece` with `features` (each a child of it, tagged [`Marked`]); returns how many.
pub fn mark(
    commands: &mut Commands,
    piece: Entity,
    features: impl IntoIterator<Item = Feature>,
) -> usize {
    let mut n = 0;
    for f in features {
        let Some(m) = markup(&f) else {
            continue;
        };
        let tag = Marked(f.way);
        match m {
            Markup::Element(e) => {
                commands.spawn((tag, Transform::IDENTITY, e, ChildOf(piece)));
            }
            Markup::Zipline { at, line } => {
                commands.spawn((
                    tag,
                    Transform::from_translation(at.as_dvec3()).with_rotation(Quat::IDENTITY),
                    line,
                    ChildOf(piece),
                ));
            }
            Markup::Ladder(c) => {
                commands.spawn((tag, Transform::IDENTITY, c, ChildOf(piece)));
            }
        }
        n += 1;
    }
    n
}

/// Takes the markup [`mark`] put on a piece off again: `children` are the piece's children.
pub fn unmark(
    commands: &mut Commands,
    children: impl IntoIterator<Item = Entity>,
    marked: &Query<(), With<Marked>>,
) {
    for c in children {
        if marked.contains(c) {
            commands.entity(c).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_becomes_what_the_step_reads() {
        let v = Vec3::new;
        let kind = |f: Feature| match markup(&f) {
            Some(Markup::Element(e)) => e.kind,
            other => panic!("{other:?}"),
        };
        let (a, b) = (v(-3.0, 4.0, 0.0), v(3.0, 4.0, 0.0));
        assert_eq!(kind(Feature::point(Way::Perch, a, 0.3)), ElementKind::Perch);
        assert_eq!(kind(Feature::span(Way::Beam, a, b, 0.4)), ElementKind::Beam);
        assert_eq!(kind(Feature::span(Way::Rail, a, b, 0.1)), ElementKind::Rail);
        assert_eq!(
            kind(Feature::span(Way::Bar, a, b, 0.06)),
            ElementKind::PoleH
        );
        assert_eq!(
            kind(Feature::span(Way::Clothesline, a, b, 0.03)),
            ElementKind::Clothesline
        );
        assert_eq!(
            kind(Feature::point(Way::Soft, a, 2.0)),
            ElementKind::Haystack
        );
        let rope = markup(&Feature::span(Way::Tightrope, a, b, 0.06).with_sag(0.25)).unwrap();
        assert!(matches!(rope, Markup::Element(e) if e.sag == 0.25 && e.a == a && e.b == b));
        // A pole written top first is still climbed from its foot.
        let pole = markup(&Feature::span(
            Way::Pole,
            v(1.0, 6.0, 0.0),
            v(1.0, 0.0, 0.0),
            0.09,
        ));
        assert!(matches!(pole, Some(Markup::Element(e)) if e.a.y == 0.0 && e.b.y == 6.0));
        // An awning is a level patch `width` across.
        let Some(Markup::Element(awning)) = markup(&Feature::point(Way::Awning, a, 2.0)) else {
            panic!()
        };
        assert_eq!(awning.kind, ElementKind::Awning);
        assert_eq!((awning.b - awning.a), v(2.0, 0.0, 2.0));
        assert_eq!(awning.normal, Vec3::Y);
    }

    #[test]
    fn a_zip_line_starts_at_its_first_point_and_a_stub_of_one_is_a_rope() {
        let v = Vec3::new;
        let f =
            Feature::span(Way::Zipline, v(-10.0, 0.0, 0.0), v(10.0, -6.0, 0.0), 0.03).with_sag(0.4);
        let Some(Markup::Zipline { at, line }) = markup(&f) else {
            panic!()
        };
        assert_eq!(at, f.a);
        assert_eq!(line.to, v(20.0, -6.0, 0.0));
        assert_eq!(line.sag, 0.4);
        let stub = Feature::span(Way::Zipline, v(0.0, 0.0, 0.0), v(3.0, 0.0, 0.0), 0.03);
        assert!(matches!(
            markup(&stub),
            Some(Markup::Element(e)) if e.kind == ElementKind::Tightrope
        ));
    }

    #[test]
    fn rungs_up_a_post_are_climbed_facing_the_post() {
        let v = Vec3::new;
        // A mast's rungs on its +z face: the climber faces −z, into the mast.
        let Some(Markup::Ladder(c)) = markup(&Feature::span(
            Way::Ladder,
            v(0.0, 0.6, 0.3),
            v(0.0, 8.0, 0.3),
            0.5,
        )) else {
            panic!()
        };
        assert_eq!(c.facing, Vec3::NEG_Z);
        assert_eq!((c.bottom.y, c.top.y), (0.6, 8.0));
        // A crane's on its −z face: the climber faces +z.
        let Some(Markup::Ladder(c)) = markup(&Feature::span(
            Way::Ladder,
            v(0.0, 0.8, -0.38),
            v(0.0, 5.0, -0.38),
            0.4,
        )) else {
            panic!()
        };
        assert_eq!(c.facing, Vec3::Z);
        assert!(c.half_width >= 0.25);
    }

    #[test]
    fn marking_makes_a_child_for_each_feature_and_unmarking_takes_them_off() {
        let mut world = World::new();
        let piece = world.spawn(Transform::from_xyz(10.0, 2.0, 0.0)).id();
        let other = world.spawn((Transform::IDENTITY, ChildOf(piece))).id();
        let v = Vec3::new;
        let features = [
            Feature::point(Way::Perch, v(0.0, 3.0, 0.0), 0.3),
            Feature::span(Way::Zipline, v(-10.0, 0.0, 0.0), v(10.0, -6.0, 0.0), 0.03),
            Feature::span(Way::Ladder, v(0.0, 0.6, 0.3), v(0.0, 8.0, 0.3), 0.5),
            // Nothing to it: skipped.
            Feature::span(Way::Beam, v(1.0, 0.0, 0.0), v(1.0, 0.0, 0.0), 0.3),
        ];
        let mut queue = bevy_ecs::world::CommandQueue::default();
        let n = mark(&mut Commands::new(&mut queue, &world), piece, features);
        queue.apply(&mut world);
        assert_eq!(n, 3);
        let children: Vec<Entity> = world.get::<Children>(piece).unwrap().iter().collect();
        assert_eq!(children.len(), 4);
        assert_eq!(
            world
                .query::<(&Marked, &TraversalElement)>()
                .iter(&world)
                .count(),
            1
        );
        let (line, t) = world
            .query::<(&Zipline, &Transform)>()
            .single(&world)
            .unwrap();
        assert_eq!(line.to, v(20.0, -6.0, 0.0));
        assert_eq!(t.translation.as_vec3(), v(-10.0, 0.0, 0.0));
        assert_eq!(
            world.query::<(&Marked, &Climbable)>().iter(&world).count(),
            1
        );

        let mut state =
            bevy_ecs::system::SystemState::<(Commands, Query<(), With<Marked>>)>::new(&mut world);
        let (mut commands, marked) = state.get_mut(&mut world).unwrap();
        unmark(&mut commands, children, &marked);
        state.apply(&mut world);
        let left: Vec<Entity> = world.get::<Children>(piece).unwrap().iter().collect();
        assert_eq!(left, vec![other], "only the markup goes");
    }
}
