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
        .collect()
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
