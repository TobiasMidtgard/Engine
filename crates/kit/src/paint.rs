//! Paint: the colours somebody picks for a house, in place of the ones its name gives it.
//! Limewash on the plaster and on rough stone, paint on doors and shutters, a stain on the
//! timbers. It is laid on the materials, so a painted wall and a plain one share a mesh.

use engine_render::StandardMaterial;
use serde::{Deserialize, Serialize};

use crate::mats::{Dye, Mat};
use crate::{Cover, Style};

/// A colour out of the pot: its name, and how it looks on the wall (sRGB).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coat {
    pub name: &'static str,
    pub rgb: u32,
}

const fn coat(name: &'static str, rgb: u32) -> Coat {
    Coat { name, rgb }
}

/// Limewash for walls: earth pigments in lime, never quite clean.
pub const LIMEWASH: [Coat; 15] = [
    coat("Chalk", 0xeee9dc),
    coat("Cream", 0xecdcb6),
    coat("Straw", 0xe2c88a),
    coat("Ochre", 0xcb9a4e),
    coat("Apricot", 0xd99f72),
    coat("Terracotta", 0xb8704f),
    coat("Rose", 0xd29a8f),
    coat("Barn red", 0x8a3b2d),
    coat("Sage", 0xa3ab86),
    coat("Sea green", 0x86a797),
    coat("Sky", 0x9fbac8),
    coat("Harbour blue", 0x64839b),
    coat("Dove", 0xbfbab0),
    coat("Slate", 0x7c8083),
    coat("Soot", 0x4a4642),
];

/// Paint for doors, shutters and window boxes.
pub const PAINTS: [Coat; 15] = [
    coat("Bare oak", 0x8f6b49),
    coat("Tar", 0x2c2826),
    coat("Barn red", 0x842d22),
    coat("Rust", 0xa9552f),
    coat("Mustard", 0xbd8f2f),
    coat("Moss", 0x66733f),
    coat("Bottle green", 0x2c4a37),
    coat("Teal", 0x2d6262),
    coat("Royal blue", 0x2d4a7c),
    coat("Sky", 0x7b9db1),
    coat("Plum", 0x563144),
    coat("Rose", 0xb07169),
    coat("Chalk", 0xe2dccd),
    coat("Dove", 0xa09c94),
    coat("Slate", 0x595e62),
];

/// Stain for the posts, rails and braces.
pub const STAINS: [Coat; 8] = [
    coat("Honey oak", 0x9c7549),
    coat("Dark oak", 0x553c2d),
    coat("Walnut", 0x3b2920),
    coat("Tar", 0x1f1b19),
    coat("Silver grey", 0x857f76),
    coat("Barn red", 0x74291f),
    coat("Moss", 0x4d5638),
    coat("Chalk", 0xdad2c1),
];

/// The colours picked for a piece: numbers from 1 into [`LIMEWASH`], [`PAINTS`] and
/// [`STAINS`]; 0 leaves it the colour its building's name gives it ([`Dye`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Paint {
    pub walls: u8,
    pub doors: u8,
    pub beams: u8,
}

/// How far a limewash hides rough stone and bricks: their own colour comes through where it
/// is worn.
const ON_STONE: f32 = 0.82;

impl Paint {
    pub fn is_none(&self) -> bool {
        *self == Paint::default()
    }

    /// The coat this paint lays on a material, and how far it hides what is under it.
    fn on(&self, mat: Mat, dye: Dye) -> Option<(Coat, f32)> {
        let from = |pots: &[Coat], n: u8| pots.get((n as usize).checked_sub(1)?).copied();
        match (mat, dye) {
            (_, Dye::Plaster) | (Mat::Lacquer, _) => Some((from(&LIMEWASH, self.walls)?, 1.0)),
            (Mat::Stone | Mat::Ashlar | Mat::Brick | Mat::Mortar, _) => {
                Some((from(&LIMEWASH, self.walls)?, ON_STONE))
            }
            (_, Dye::Paint) | (Mat::LacquerRed, _) => Some((from(&PAINTS, self.doors)?, 1.0)),
            (Mat::Beam, _) => Some((from(&STAINS, self.beams)?, 1.0)),
            _ => None,
        }
    }

    /// Colours the material of one of a piece's meshes: with this paint where it has one for
    /// it, with the building's own colour (from the piece's `seed`) where not.
    pub fn lay(&self, m: &mut StandardMaterial, mat: Mat, dye: Dye, seed: u32) {
        let Some((coat, hides)) = self.on(mat, dye) else {
            for (base, c) in m.base_color.iter_mut().zip(dye.color(seed)) {
                *base *= c;
            }
            return;
        };
        // (What the texture is by itself is taken out, so the wall comes out the colour that
        // was picked, with the texture's light and dark on it.)
        let under = m.preset.map_or([1.0; 3], |p| p.mean_albedo());
        let picked = StandardMaterial::hex(coat.rgb).base_color;
        for k in 0..3 {
            let own = m.base_color[k];
            m.base_color[k] = own + (picked[k] / under[k].max(0.02) - own) * hides;
        }
    }
}

/// Colours that go together: walls, doors, timbers and what the roof is covered with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scheme {
    pub name: &'static str,
    pub paint: Paint,
    pub cover: Cover,
}

const fn scheme(name: &'static str, [walls, doors, beams]: [u8; 3], cover: Cover) -> Scheme {
    Scheme {
        name,
        paint: Paint {
            walls,
            doors,
            beams,
        },
        cover,
    }
}

pub const SCHEMES: [Scheme; 12] = [
    scheme("Miller", [1, 3, 4], Cover::Thatch),
    scheme("Alpine", [2, 7, 2], Cover::Shingle),
    scheme("Harvest", [3, 6, 1], Cover::Thatch),
    scheme("Provence", [4, 10, 1], Cover::Clay),
    scheme("Rosehip", [7, 8, 3], Cover::Clay),
    scheme("Old town", [6, 2, 4], Cover::Clay),
    scheme("Falun", [8, 13, 8], Cover::Slate),
    scheme("Orchard", [9, 5, 2], Cover::Shingle),
    scheme("Harbour", [1, 9, 5], Cover::Slate),
    scheme("Lagoon", [10, 13, 4], Cover::Clay),
    scheme("Frost", [11, 15, 5], Cover::Slate),
    scheme("Smithy", [13, 4, 4], Cover::Slate),
];

/// The schemes quiet enough for a whole village of `style`: with them its houses differ and
/// still belong together.
pub fn quiet(style: Style) -> &'static [usize] {
    match style {
        Style::Timber => &[0, 1, 2, 4, 7, 8],
        Style::Stone => &[0, 2, 8, 11],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KitPiece;
    use crate::mats::material;

    #[test]
    fn every_scheme_is_made_of_colours_there_are() {
        for s in SCHEMES {
            let p = s.paint;
            assert!((1..=LIMEWASH.len()).contains(&(p.walls as usize)), "{s:?}");
            assert!((1..=PAINTS.len()).contains(&(p.doors as usize)), "{s:?}");
            assert!((1..=STAINS.len()).contains(&(p.beams as usize)), "{s:?}");
        }
        for style in Style::ALL {
            assert!(quiet(style).iter().all(|&k| k < SCHEMES.len()));
        }
    }

    /// A painted wall is the same mesh in the colour that was picked; a saved piece says
    /// nothing of paint it does not have, and one saved before there was paint loads.
    #[test]
    fn paint_goes_on_the_material_and_not_on_the_mesh() {
        let plain = KitPiece::new("wall", Style::Timber).seed(3);
        let mut painted = plain.clone();
        painted.paint.walls = 8;
        assert_eq!(plain.key(), painted.key());

        let mut m = material(Mat::Plaster);
        painted
            .paint
            .lay(&mut m, Mat::Plaster, Dye::Plaster, painted.seed);
        let under = m.preset.unwrap().mean_albedo();
        let want = StandardMaterial::hex(LIMEWASH[7].rgb).base_color;
        for k in 0..3 {
            assert!((m.base_color[k] * under[k] - want[k]).abs() < 1e-4);
        }
        // Its door, with nothing picked, keeps the house's own colour.
        let mut own = material(Mat::Boards);
        plain
            .paint
            .lay(&mut own, Mat::Boards, Dye::Paint, plain.seed);
        let mut door = material(Mat::Boards);
        painted
            .paint
            .lay(&mut door, Mat::Boards, Dye::Paint, painted.seed);
        assert_eq!(own.base_color, door.base_color);

        let text = serde_json::to_string(&plain).unwrap();
        assert!(!text.contains("paint"), "{text}");
        assert_eq!(serde_json::from_str::<KitPiece>(&text).unwrap(), plain);
        let text = serde_json::to_string(&painted).unwrap();
        assert_eq!(serde_json::from_str::<KitPiece>(&text).unwrap(), painted);
    }
}
