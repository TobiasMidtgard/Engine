//! The kit's surfaces: the engine's procedural material presets, tinted, plus plain painted,
//! glazed and lit ones. Vertex tints from the builder vary each stone, tile and plank.

use engine_render::{MaterialPreset, StandardMaterial};
use serde::{Deserialize, Serialize};

use crate::pattern::Art;

/// The woods a timber can be ([`Mat::Sawn`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Wood {
    Beam,
    Planks,
    Boards,
    Roof,
    Shutter,
    Shingle,
    Lacquer,
    LacquerRed,
    Deck,
}

/// A surface pieces are made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Mat {
    Plaster,
    Beam,
    Planks,
    Boards,
    Stone,
    Footing,
    Roof,
    Iron,
    Brass,
    Glass,
    Shutter,
    Linen,
    Wool,
    Soil,
    Crop,
    Ember,
    Flame,
    Marble,
    Water,
    Canvas,
    Stripe,
    Cobbles,
    Bark,
    Apple,
    Gravel,
    // Added with the detailed kit (2026-12-11).
    Mortar,
    Ashlar,
    Brick,
    ClayTile,
    Slate,
    Shingle,
    Thatch,
    Copper,
    Lacquer,
    LacquerRed,
    Deck,
    Ceramic,
    Rope,
    ChainRed,
    Algae,
    LitWindow,
    Leaves,
    FlowerRed,
    FlowerGold,
    FlowerViolet,
    AwningRed,
    AwningBlue,
    AwningGold,
    AwningGreen,
    Paper,
    Gold,
    Banner,
    Lead,
    Hay,
    DarkWater,
    // Added with Vantress's upper layers.
    Bamboo,
    // Added with the sump: what floats on Vantress's water.
    Duckweed,
    Scum,
    Slick,
    // Added with the tannery: what stands in its pits and runs in its flumes.
    Liquor,
    LimeMilk,
    // Added with the lived-in streets: what grows on an old deck, what stands in its
    // hollows after rain, and basket work.
    Moss,
    Sedge,
    Puddle,
    Wicker,
    // Added with Arena City: pale dressed limestone, as light as plaster.
    Limestone,
    // Added with the Sifting Basin: mud plaster, packed earth, desert sand, glazed blue tile
    // and the pale tile and clear water of a pool.
    Adobe,
    Earth,
    Sand,
    BlueTile,
    PoolTile,
    PoolWater,
    /// The thin cream cloth of a sifting sail: the sun shows through it.
    Sailcloth,
    // Added with Veyrhold: the quarry's dark hushstone, cut long ago or fresh, the dust
    // trodden on its benches, the pale seam magic leaves in it, spent stone on the heaps,
    // upland heath, rock fused to coloured glass, and ward light.
    Hushstone,
    HushFresh,
    HushPaving,
    Seam,
    Tailings,
    Heath,
    /// Wet flagstones of the quarry floor: dark and shining.
    HushWet,
    /// The flame of a ledge lantern: bright enough to show as a point of light by day.
    HushLantern,
    // Added with Orath: the black foundation stone under the Hollow Crown.
    Blackstone,
    /// The water of one of Orath's Four Waters: clear, green over its stone bed.
    StreamWater,
    // Added with Keth Veyra: the dam's weathered stone, the same stone where water runs
    // over it, white water, the deep water of a reservoir, and meadow.
    DamStone,
    DamWet,
    Foam,
    LakeWater,
    RiverWater,
    Meadow,
    Woodland,
    // Added with the Second City: the grey canvas of a night-sail and the sea of the Grey
    // Coast.
    NightCanvas,
    SeaWater,
    FusedViolet,
    FusedCyan,
    FusedAmber,
    FusedGreen,
    WardCyan,
    WardViolet,
    /// The rope of a line to walk and the cable of a line to ride: rope and iron, but parts
    /// of their own ([`crate::KitStrand`]), so that a game can take them out of sight while it
    /// draws the line pressed down under somebody.
    LineRope,
    LineSteel,
    /// Rain water on its way down a chain or into a barrel: drawn only while it rains.
    Runnel,
    /// Gold leaf on a painted board: letters and mouldings that read from across the water in
    /// any light, where polished [`Mat::Gold`] only mirrors a dark sky.
    Gilt,
    /// One length of timber by itself, a post, a board or a beam, its grain running the long
    /// way ([`crate::grain`]). The builder makes a narrow box of wood this; a wide one keeps
    /// the engine's planks, side by side with joints.
    Sawn(Wood),
    /// A length of rope: [`Mat::Rope`] with its strands laid round each other
    /// ([`crate::twine`]). The builder makes every thin rod of rope this.
    Laid,
    /// Undyed jute in a coarse weave ([`crate::weave`]): sacks. Its mesh lays it out by UV.
    Sacking,
    /// Cloth (or a page, or fire) that wears a picture: its mesh lays it out by UV, 0 to 1.
    Drawn(Art),
}

impl Mat {
    /// This wood as one length of timber, if it is wood.
    pub fn sawn(self) -> Option<Mat> {
        Some(Mat::Sawn(match self {
            Mat::Beam => Wood::Beam,
            Mat::Planks => Wood::Planks,
            Mat::Boards => Wood::Boards,
            Mat::Roof => Wood::Roof,
            Mat::Shutter => Wood::Shutter,
            Mat::Shingle => Wood::Shingle,
            Mat::Lacquer => Wood::Lacquer,
            Mat::LacquerRed => Wood::LacquerRed,
            Mat::Deck => Wood::Deck,
            Mat::Sawn(wood) => wood,
            _ => return None,
        }))
    }

    /// The wood a timber is of, by its name for planks; anything else is itself.
    pub fn whole(self) -> Mat {
        match self {
            Mat::Sawn(Wood::Beam) => Mat::Beam,
            Mat::Sawn(Wood::Planks) => Mat::Planks,
            Mat::Sawn(Wood::Boards) => Mat::Boards,
            Mat::Sawn(Wood::Roof) => Mat::Roof,
            Mat::Sawn(Wood::Shutter) => Mat::Shutter,
            Mat::Sawn(Wood::Shingle) => Mat::Shingle,
            Mat::Sawn(Wood::Lacquer) => Mat::Lacquer,
            Mat::Sawn(Wood::LacquerRed) => Mat::LacquerRed,
            Mat::Sawn(Wood::Deck) => Mat::Deck,
            Mat::Laid => Mat::Rope,
            mat => mat,
        }
    }

    /// What the pictures on this surface's material `m` come to on average (linear): its
    /// colour times this is the colour it shows from across the street.
    pub fn under(self, m: &StandardMaterial) -> [f32; 3] {
        match self {
            Mat::Sawn(_) => [crate::grain::MEAN; 3],
            Mat::Laid | Mat::LineRope => [crate::twine::MEAN; 3],
            Mat::Sacking => [crate::weave::MEAN; 3],
            _ => m.preset.map_or([1.0; 3], |p| p.mean_albedo()),
        }
    }

    /// Glass and water draw no shadow and have no collider.
    pub fn casts_shadow(self) -> bool {
        !matches!(
            self,
            Mat::Glass
                | Mat::Water
                | Mat::DarkWater
                | Mat::Flame
                | Mat::Duckweed
                | Mat::Scum
                | Mat::Slick
                | Mat::Liquor
                | Mat::LimeMilk
                | Mat::Puddle
                | Mat::PoolWater
                | Mat::StreamWater
                | Mat::LakeWater
                | Mat::RiverWater
                | Mat::SeaWater
                | Mat::WardCyan
                | Mat::WardViolet
                | Mat::HushLantern
                | Mat::Runnel
                | Mat::Drawn(Art::Flame(_) | Art::Shaft | Art::Evening(_))
        )
    }

    /// The surface (engine_world SurfaceMaterials name) for friction, footsteps, fire and
    /// destruction.
    pub fn surface(self) -> &'static str {
        use Mat::*;
        match self {
            Beam | Planks | Boards | Roof | Shutter | Bark | Shingle | Lacquer | LacquerRed
            | Deck | Bamboo | Sawn(_) => "wood",
            Stone | Footing | Marble | Cobbles | Ashlar | Brick | ClayTile | Slate | Mortar
            | Ceramic | Limestone | BlueTile | PoolTile | Hushstone | HushFresh | HushPaving
            | HushWet | Seam | Blackstone | DamStone | DamWet => "rock",
            Plaster | Adobe => "concrete",
            Iron | Brass | Copper | ChainRed | Gold | Gilt | Lead | LineSteel => "metal",
            Glass | LitWindow | FusedViolet | FusedCyan | FusedAmber | FusedGreen => "glass",
            Linen | Wool | Canvas | Sailcloth | Stripe | AwningRed | AwningBlue | AwningGold
            | AwningGreen | Paper | Banner | Rope | Laid | LineRope | NightCanvas | Sacking => {
                "fabric"
            }
            Soil | Gravel | Earth | Sand | Tailings | Heath | Meadow | Woodland => "dirt",
            Crop | Leaves | Thatch | Hay | Algae | FlowerRed | FlowerGold | FlowerViolet
            | Duckweed | Moss | Sedge | Wicker => "leaves",
            Water | DarkWater | Scum | Slick | Liquor | LimeMilk | Puddle | PoolWater
            | StreamWater | Runnel | Foam | LakeWater | RiverWater | SeaWater => "water",
            Drawn(Art::Flame(_) | Art::Shaft) => "default",
            Drawn(Art::Shield(_)) => "wood",
            Drawn(Art::Tower(_)) => "concrete",
            Drawn(
                Art::Hay
                | Art::Tuft(_)
                | Art::Ivy(_)
                | Art::Posy(_)
                | Art::Bloom(_)
                | Art::Hedge(_),
            ) => "leaves",
            Drawn(_) => "fabric",
            Ember | Flame | Apple | WardCyan | WardViolet | HushLantern => "default",
        }
    }
}

/// A colour a building picks by its seed (`seed % 25`): its plaster, and the paint on its doors
/// and shutters. A dyed part of a piece is a mesh of its own and gets the colour from its
/// material, not from its vertices, so equal pieces of differently coloured buildings share
/// one mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Dye {
    #[default]
    None,
    Plaster,
    Paint,
}

impl Dye {
    /// The colour for a piece's seed, as a multiplier on the material's colour.
    pub fn color(self, seed: u32) -> [f32; 3] {
        const PLASTER: [[f32; 3]; 5] = [
            [1.0, 1.0, 1.0],
            [1.0, 0.92, 0.76],
            [1.0, 0.88, 0.82],
            [0.93, 0.95, 0.96],
            [0.98, 0.93, 0.84],
        ];
        const PAINT: [[f32; 3]; 5] = [
            [1.0, 1.0, 1.0],
            [0.7, 0.85, 1.3],
            [1.5, 0.75, 0.6],
            [1.05, 1.15, 0.75],
            [0.6, 0.6, 0.6],
        ];
        match self {
            Dye::None => [1.0; 3],
            Dye::Plaster => PLASTER[(seed % 5) as usize],
            Dye::Paint => PAINT[((seed / 5) % 5) as usize],
        }
    }
}

/// The material a surface is drawn with.
pub fn material(m: Mat) -> StandardMaterial {
    use MaterialPreset as P;
    let preset = |p: P| StandardMaterial::preset(p);
    let hex = StandardMaterial::hex;
    match m {
        Mat::Plaster => preset(P::Plaster)
            .with_triplanar_world()
            .with_tint_hex(0xeadfc8),
        Mat::Beam => preset(P::WoodPlanks)
            .with_triplanar()
            .with_tint_hex(0x5b4636),
        Mat::Planks => preset(P::WoodPlanks)
            .with_triplanar()
            .with_tint_hex(0xb28a5e),
        Mat::Boards => preset(P::WoodPlanks)
            .with_triplanar()
            .with_tint_hex(0x7d6a58),
        // (Each stone is a stone of its own: the rock's cracks at a stone's size, not a
        // cliff's.)
        Mat::Stone => preset(P::Rock)
            .with_triplanar_world()
            .with_texture_scale(1.1)
            .with_tint_hex(0xc4bdb1),
        Mat::Footing => preset(P::Rock)
            .with_triplanar_world()
            .with_texture_scale(1.4)
            .with_tint_hex(0x9e978d),
        Mat::Roof => preset(P::WoodPlanks)
            .with_triplanar()
            .with_tint_hex(0x6a3f33),
        Mat::Iron | Mat::LineSteel => preset(P::PaintedMetal).with_tint_hex(0x2b2b2e),
        Mat::Brass => hex(0xc0954a).with_metallic(1.0).with_roughness(0.38),
        Mat::Glass => hex(0x9fb6c2).with_roughness(0.04).with_alpha(0.32),
        Mat::Shutter => preset(P::WoodPlanks)
            .with_triplanar()
            .with_tint_hex(0x4f6e66),
        Mat::Linen => hex(0xe9e1d0).with_roughness(0.9).with_subsurface(0.2),
        Mat::Wool => hex(0x8b3a2c).with_roughness(0.95).with_subsurface(0.15),
        Mat::Soil => preset(P::ForestSoil)
            .with_triplanar_world()
            .with_tint_hex(0x8a6e55),
        Mat::Crop => hex(0x6d8c34).with_roughness(0.8).with_subsurface(0.35),
        Mat::Ember => hex(0x3a1a0c)
            .with_roughness(0.9)
            .with_emissive([1.0, 0.38, 0.1], 6.0),
        Mat::Flame => hex(0xffd08a).with_emissive([1.0, 0.72, 0.35], 14.0),
        Mat::Marble => preset(P::Marble).with_triplanar_world(),
        Mat::Water => hex(0x24414a).with_roughness(0.03).with_alpha(0.85),
        Mat::Canvas => hex(0xe8dcc0).with_roughness(0.92).with_subsurface(0.25),
        Mat::Stripe => hex(0xa8362b).with_roughness(0.92).with_subsurface(0.25),
        Mat::Cobbles => preset(P::Cobblestone).with_triplanar_world(),
        Mat::Bark => preset(P::Bark).with_triplanar(),
        Mat::Apple => hex(0xb2321f).with_roughness(0.45),
        Mat::Gravel => preset(P::Gravel)
            .with_triplanar_world()
            .with_tint_hex(0xc2ad8e),
        Mat::Mortar => preset(P::Concrete)
            .with_triplanar_world()
            .with_tint_hex(0x8d877c),
        Mat::Limestone => preset(P::Plaster)
            .with_triplanar_world()
            .with_tint_hex(0xe4d9c2)
            .with_roughness(0.82),
        Mat::Adobe => preset(P::Plaster)
            .with_triplanar_world()
            .with_tint_hex(0xdcb49c)
            .with_roughness(0.92),
        Mat::Earth => preset(P::Plaster)
            .with_triplanar_world()
            .with_tint_hex(0xd9c7a8)
            .with_roughness(0.96),
        Mat::Sand => preset(P::Plaster)
            .with_triplanar_world()
            .with_tint_hex(0xe6d7ba)
            .with_roughness(0.97),
        Mat::BlueTile => hex(0x1f4f9a).with_roughness(0.16),
        Mat::PoolTile => hex(0x8fd6cc).with_roughness(0.3),
        Mat::PoolWater => hex(0x3fb8b2).with_roughness(0.03).with_alpha(0.72),
        Mat::Runnel => hex(0xd4e2e6).with_roughness(0.03).with_alpha(0.42),
        Mat::Sailcloth => hex(0xf1e8d2).with_roughness(0.9).with_subsurface(0.85),
        Mat::Hushstone => preset(P::Concrete)
            .with_triplanar_world()
            .with_tint_hex(0x4c566f)
            .with_roughness(0.88),
        Mat::HushFresh => preset(P::Concrete)
            .with_triplanar_world()
            .with_tint_hex(0x8494b6)
            .with_roughness(0.78),
        Mat::HushWet => preset(P::Concrete)
            .with_triplanar_world()
            .with_tint_hex(0x3e4350)
            .with_roughness(0.36),
        Mat::HushPaving => preset(P::Gravel)
            .with_triplanar_world()
            .with_tint_hex(0x626c86)
            .with_roughness(0.93),
        Mat::HushLantern => hex(0xffd08a).with_emissive([1.0, 0.66, 0.28], 70.0),
        Mat::StreamWater => hex(0x3d7469).with_roughness(0.04).with_alpha(0.78),
        Mat::DamStone => preset(P::Concrete)
            .with_triplanar_world()
            .with_tint_hex(0x8d8c88)
            .with_roughness(0.88),
        Mat::DamWet => preset(P::Concrete)
            .with_triplanar_world()
            .with_tint_hex(0x56575a)
            .with_roughness(0.42),
        Mat::Foam => hex(0xf1f6f4).with_roughness(0.6),
        Mat::LakeWater => hex(0x2c6f78).with_roughness(0.05),
        Mat::RiverWater => hex(0x357a6c).with_roughness(0.06),
        Mat::NightCanvas => hex(0x5b5d60).with_roughness(0.95),
        Mat::SeaWater => hex(0x1f3d49).with_roughness(0.07),
        Mat::Meadow => preset(P::Gravel)
            .with_triplanar_world()
            .with_tint_hex(0x6f8a45)
            .with_roughness(0.96),
        Mat::Woodland => preset(P::Gravel)
            .with_triplanar_world()
            .with_tint_hex(0x3f5a34)
            .with_roughness(0.97),
        Mat::Blackstone => preset(P::Concrete)
            .with_triplanar_world()
            .with_tint_hex(0x34353c)
            .with_roughness(0.7),
        Mat::Seam => hex(0xe9eef6)
            .with_roughness(0.5)
            .with_emissive([0.75, 0.86, 1.0], 0.35),
        Mat::Tailings => preset(P::Gravel)
            .with_triplanar_world()
            .with_tint_hex(0x6c758c)
            .with_roughness(0.95),
        Mat::Heath => preset(P::Gravel)
            .with_triplanar_world()
            .with_tint_hex(0x8d9a5c)
            .with_roughness(0.96),
        Mat::FusedViolet => hex(0x221a30)
            .with_roughness(0.08)
            .with_emissive([0.6, 0.3, 1.0], 0.06),
        Mat::FusedCyan => hex(0x162c34)
            .with_roughness(0.08)
            .with_emissive([0.2, 0.85, 1.0], 0.04),
        Mat::FusedAmber => hex(0x33250f)
            .with_roughness(0.08)
            .with_emissive([1.0, 0.62, 0.18], 0.04),
        Mat::FusedGreen => hex(0x16291f)
            .with_roughness(0.08)
            .with_emissive([0.25, 1.0, 0.55], 0.03),
        Mat::WardCyan => hex(0xbff4ff).with_emissive([0.25, 0.9, 1.0], 16.0),
        Mat::WardViolet => hex(0xe2c8ff).with_emissive([0.66, 0.36, 1.0], 16.0),
        Mat::Ashlar => preset(P::Concrete)
            .with_triplanar_world()
            .with_tint_hex(0xcfc2a8)
            .with_roughness(0.86),
        Mat::Brick => preset(P::Brick)
            .with_triplanar_world()
            .with_tint_hex(0xb7735a),
        Mat::ClayTile => preset(P::Concrete)
            .with_triplanar()
            .with_tint_hex(0xa9583c)
            .with_roughness(0.72),
        Mat::Slate => preset(P::Concrete)
            .with_triplanar()
            .with_tint_hex(0x4f5760)
            .with_roughness(0.55),
        Mat::Shingle => preset(P::WoodPlanks)
            .with_triplanar()
            .with_tint_hex(0x7a7064)
            .with_roughness(0.85),
        Mat::Thatch => preset(P::Bark)
            .with_triplanar()
            .with_tint_hex(0xc9ad6e)
            .with_roughness(1.0),
        Mat::Copper => preset(P::PaintedMetal)
            .with_tint_hex(0x5e9e8a)
            .with_roughness(0.62),
        Mat::Lacquer => preset(P::WoodPlanks)
            .with_triplanar()
            .with_tint_hex(0x221c18)
            .with_roughness(0.42),
        Mat::LacquerRed => preset(P::WoodPlanks)
            .with_triplanar()
            .with_tint_hex(0x9a2a1e)
            .with_roughness(0.34),
        // Weathered to a pale grey-brown by sun and swamp water: a walk is lighter than the
        // roofs beside it, and reads from the air.
        Mat::Deck => preset(P::WoodPlanks)
            .with_triplanar()
            .with_tint_hex(0x93a3ab)
            .with_roughness(0.82),
        Mat::Ceramic => hex(0xdcd6c6).with_roughness(0.22),
        // Hemp that has hung out in the rain for years: grey first, then brown.
        Mat::Rope => hex(0x887a62).with_roughness(0.95),
        // (Its strands are laid on when the piece is built, as a timber's grain is.)
        Mat::Laid | Mat::LineRope => {
            let mut m = material(Mat::Rope);
            for c in &mut m.base_color[..3] {
                *c /= crate::twine::MEAN;
            }
            m
        }
        Mat::Sacking => {
            let mut m = hex(0x80735e).with_roughness(0.97).with_subsurface(0.1);
            for c in &mut m.base_color[..3] {
                *c /= crate::weave::MEAN;
            }
            m
        }
        Mat::ChainRed => preset(P::PaintedMetal).with_tint_hex(0x9a271b),
        // Glow algae at the water line: a faint sheen after dark, not a lit edge at dusk.
        Mat::Algae => hex(0x263f2a)
            .with_roughness(0.6)
            .with_emissive([0.1, 0.62, 0.58], 0.03),
        Mat::LitWindow => hex(0xf0c890)
            .with_roughness(0.1)
            .with_emissive([1.0, 0.7, 0.4], 3.0),
        Mat::Leaves => hex(0x4d6e2c).with_roughness(0.85).with_subsurface(0.4),
        Mat::FlowerRed => hex(0xc23a35).with_roughness(0.7).with_subsurface(0.3),
        Mat::FlowerGold => hex(0xe2b33c).with_roughness(0.7).with_subsurface(0.3),
        Mat::FlowerViolet => hex(0x7d4fa3).with_roughness(0.7).with_subsurface(0.3),
        Mat::AwningRed => hex(0xb3352a).with_roughness(0.9).with_subsurface(0.25),
        Mat::AwningBlue => hex(0x2f5d8c).with_roughness(0.9).with_subsurface(0.25),
        Mat::AwningGold => hex(0xd49a2e).with_roughness(0.9).with_subsurface(0.25),
        Mat::AwningGreen => hex(0x2f7a5a).with_roughness(0.9).with_subsurface(0.25),
        Mat::Paper => hex(0xf2c27a)
            .with_roughness(0.8)
            .with_emissive([1.0, 0.62, 0.3], 4.0),
        Mat::Gold => hex(0xd4a640).with_metallic(1.0).with_roughness(0.3),
        // (Its grain is laid on when the piece is built, as the pictures below are.)
        Mat::Sawn(wood) => {
            let planks = material(Mat::Sawn(wood).whole());
            let mut m = hex(0xffffff).with_roughness(match wood {
                Wood::Lacquer => 0.36,
                Wood::LacquerRed => 0.32,
                Wood::Deck | Wood::Planks => 0.64,
                _ => 0.76,
            });
            // The colour the same wood has in planks.
            let under = planks.preset.map_or([1.0; 3], |p| p.mean_albedo());
            for (k, u) in under.iter().enumerate() {
                m.base_color[k] = planks.base_color[k] * u / crate::grain::MEAN;
            }
            m
        }
        // (The picture itself is laid on when the piece is built.)
        Mat::Drawn(Art::Flame(_)) => {
            let mut m = hex(0x000000)
                .with_roughness(1.0)
                .with_alpha(1.0)
                .with_emissive([1.0; 3], 15.0);
            m.double_sided = true;
            m
        }
        Mat::Drawn(Art::Evening(_)) => {
            let mut m = hex(0x000000)
                .with_roughness(1.0)
                .with_emissive([1.0; 3], 5.0);
            m.receives_wetness = false;
            m
        }
        Mat::Drawn(Art::Shaft) => {
            let mut m = hex(0x000000)
                .with_roughness(1.0)
                .with_alpha(1.0)
                .with_emissive([1.0; 3], 4.0);
            m.double_sided = true;
            m.receives_wetness = false;
            m
        }
        Mat::Drawn(Art::Shield(_)) => hex(0xffffff).with_roughness(0.62),
        Mat::Drawn(Art::Tower(_)) => hex(0xffffff).with_roughness(0.86),
        Mat::Drawn(Art::Hay) => hex(0xffffff).with_roughness(1.0).with_subsurface(0.3),
        Mat::Drawn(Art::Tuft(_)) => {
            let mut m = hex(0xffffff)
                .with_roughness(1.0)
                .with_subsurface(0.3)
                .with_alpha_mask(0.45);
            m.double_sided = true;
            m
        }
        Mat::Drawn(Art::Ivy(_) | Art::Posy(_) | Art::Bloom(_) | Art::Hedge(_)) => {
            // (Matt: a sheen on hundreds of leaves turned a wall white against the light.)
            let mut m = hex(0xffffff)
                .with_roughness(0.95)
                .with_subsurface(0.35)
                .with_alpha_mask(0.5);
            m.reflectance = 0.2;
            m.double_sided = true;
            m
        }
        Mat::Drawn(Art::Page { .. }) => hex(0xffffff).with_roughness(0.9),
        // (Thin: a lamp under it glows through.)
        Mat::Drawn(Art::Tent) => hex(0xffffff).with_roughness(0.9).with_subsurface(0.85),
        Mat::Drawn(_) => hex(0xffffff).with_roughness(0.92).with_subsurface(0.2),
        Mat::Gilt => hex(0xe0ab3a).with_metallic(0.2).with_roughness(0.5),
        Mat::Banner => hex(0x23407a).with_roughness(0.9).with_subsurface(0.2),
        Mat::Lead => hex(0x3a3d40).with_metallic(0.6).with_roughness(0.5),
        Mat::Hay => hex(0xc8ac62).with_roughness(1.0).with_subsurface(0.3),
        Mat::DarkWater => hex(0x0e1a1c).with_roughness(0.05),
        // Cane that has stood out in the weather: grey straw, not the yellow of fresh cut.
        Mat::Bamboo => hex(0x80745a).with_roughness(0.78),
        // A carpet of leaves the size of a lentil: matt and dull green, a shade off the water.
        Mat::Duckweed => hex(0x374020).with_roughness(0.95),
        // Grey-brown froth: what a city's drains leave on still water.
        Mat::Scum => hex(0x4e4c3a).with_roughness(0.75),
        // Oil on the water: nearly black, and a mirror to the sky.
        Mat::Slick => hex(0x1b1a1e).with_roughness(0.07).with_metallic(0.55),
        // Oak-bark tan liquor: strong tea in a pit, still enough to mirror the sky.
        Mat::Liquor => hex(0x2b1a0d).with_roughness(0.08),
        // Milk of lime, where the hides lose their hair: grey-white and dull.
        Mat::LimeMilk => hex(0x8f8c7c).with_roughness(0.35),
        // A cushion of moss in a seam or the lee of a rim beam: matt, dark, a little yellow.
        Mat::Moss => hex(0x1f2712).with_roughness(1.0),
        // Sedge and rush that seed themselves in a deck's cracks.
        Mat::Sedge => hex(0x4a5829).with_roughness(0.8).with_subsurface(0.35),
        // Rain standing in a deck's hollows: wet black wood under a film that mirrors the sky.
        Mat::Puddle => preset(P::WoodPlanks)
            .with_triplanar()
            .with_tint_hex(0x2a2823)
            .with_roughness(0.13),
        // Split willow and cane, woven: eel pots, creels, hampers.
        Mat::Wicker => hex(0x7b6440).with_roughness(0.9),
    }
}
