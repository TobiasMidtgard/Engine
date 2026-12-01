//! The one strand renderer for hair and fur: its API, reserved on day 0 of characters week
//! (engine-design/characters-week.md, Rendering's round R2), so Character (scalp hair, brows,
//! beards) and Softbody (animal fur) build against one set of types. Since R2 the renderer draws
//! every [`StrandInstance`] (`strand_feature.rs`; engine-design/render-perf/strand-renderer.md):
//! clients spawn one and retire their own strand draws.
//!
//! The shape follows the 2023-2025 shipped strand renderers (Frostbite's hair in Dragon Age:
//! The Veilguard, RE Engine, id Tech in Indiana Jones): a groom asset holds every strand's rest
//! shape and the guides a simulation moves; an instance places it on a body and picks a level
//! of detail. Up close each strand is drawn (shaded once per vertex, rasterized in compute with
//! real coverage); further out a share of the strands, each wider; past a few pixels nothing
//! (cards and shells to come).
//!
//! Fields may be added before R2 lands: build these with `..Default::default()`.

use engine_assets::{Asset, Handle};
use engine_core::math::Vec3;
use engine_core::prelude::*;

/// What kind of fibre a groom is made of: it picks the scattering model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum StrandFiber {
    /// Human hair (Marschner R, TT, TRT lobes; scalp hair, brows, lashes, beards).
    #[default]
    Human,
    /// Animal fur: the human lobes plus the medulla's diffuse scattering inside the fibre (Yan
    /// et al. 2015, "Physically-accurate fur reflectance").
    Fur,
}

/// One strand's guides: up to three, nearest first, and how much of each one's motion it takes
/// (summing to 1). `u32::MAX`: no guide.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrandFollow {
    pub guides: [u32; 3],
    pub weights: [f32; 3],
}

impl Default for StrandFollow {
    fn default() -> Self {
        Self {
            guides: [u32::MAX; 3],
            weights: [0.0; 3],
        }
    }
}

/// A groom: every strand's rest shape in the model space of the body it grows on, and the
/// guides that move it. An asset (`Assets<StrandGroom>`), shared by every instance that wears
/// it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StrandGroom {
    pub fiber: StrandFiber,
    /// Points per strand, root first; the same for every strand.
    pub points_per: u32,
    /// Per point: model-space position (m) and the fibre's radius there (m).
    pub points: Vec<[f32; 4]>,
    /// Per strand: its color at the root (linear RGB, the fibre's own pigment, before
    /// lighting) and its random value (0..1: grey hairs, color and width variation).
    pub roots: Vec<[f32; 4]>,
    /// Per strand: the color at its tip (linear RGB) and how rough its cuticle is (0..1).
    /// Empty: the root color all along, roughness from the fibre kind.
    pub tips: Vec<[f32; 4]>,
    /// Guides a simulation moves (`engine_world::HairGuides` order), `points_per` points each,
    /// model space. Empty for hair that holds its shape.
    pub guides: Vec<[f32; 3]>,
    /// Per strand, the guides it moves with (empty without guides).
    pub follow: Vec<StrandFollow>,
    /// The fibres lie one or two deep on the skin (brows, lashes, stubble), so little light
    /// scatters between them: with a full head's worth, fair brows glow orange.
    pub thin: bool,
    /// Crimped hair: how far waves too fine for the strands' points to draw (a few centimetres
    /// long, a couple of millimetres deep, as loosely waved hair has all down its length) tilt
    /// each fibre either way (rad; 0: none). The strands that follow guides are lit as if they
    /// waved so, each lock in step with itself and out of step with the next, so the light
    /// catches every crest of a lock and misses the hair between. Their shape stays as drawn.
    pub crimp: f32,
    /// Per strand, where along it (0 root .. 1 tip) its crimp begins, coming in over the next
    /// seventh of its length: where hair that lies combed over a head leaves it and hangs
    /// free (1: nowhere). Empty: from the root.
    pub crimp_from: Vec<f32>,
}

impl Asset for StrandGroom {}

impl StrandGroom {
    /// Strands in the groom.
    pub fn strand_count(&self) -> usize {
        self.points.len() / self.points_per.max(1) as usize
    }

    /// Guides in the groom.
    pub fn guide_count(&self) -> usize {
        self.guides.len() / self.points_per.max(1) as usize
    }

    /// Whether the arrays agree with `points_per` and each other (what the renderer checks
    /// before drawing a groom; one that doesn't is skipped with a warning).
    pub fn is_valid(&self) -> bool {
        let per = self.points_per as usize;
        let strands = self.strand_count();
        per >= 2
            && self.points.len() == strands * per
            && self.roots.len() == strands
            && (self.tips.is_empty() || self.tips.len() == strands)
            && self.guides.len().is_multiple_of(per)
            && (self.follow.is_empty() || self.follow.len() == strands)
            && (self.crimp_from.is_empty() || self.crimp_from.len() == strands)
            && self.follow.iter().all(|f| {
                f.guides
                    .iter()
                    .all(|&g| g == u32::MAX || (g as usize) < self.guide_count())
            })
    }
}

/// How a groom is drawn: a level of detail.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub enum StrandLod {
    /// Every strand (up close).
    #[default]
    Strands,
    /// Cards generated from the groom: textured ribbons along its clumps (a few meters out).
    Cards,
    /// Shells over the body's surface (fur, far away).
    Shells,
    /// Not drawn.
    Hidden,
}

/// A groom worn by this entity: drawn at the entity's `Transform`, its guides posed by the
/// entity's `engine_world::HairGuidesPosed` when that matches the groom (skinned with the body
/// otherwise) and its strands kept out of the capsules those bring.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StrandInstance {
    pub groom: Handle<StrandGroom>,
    /// A fixed level of detail; `None` picks one by distance and screen size.
    #[serde(default)]
    pub lod: Option<StrandLod>,
    /// Scales every strand's width (1 = as groomed).
    #[serde(default = "one")]
    pub width_scale: f32,
    /// Multiplies the groom's colors (dye, wetness darkening, dust).
    #[serde(default = "white")]
    pub tint: [f32; 3],
    #[serde(default = "yes")]
    pub visible: bool,
}

fn one() -> f32 {
    1.0
}

fn white() -> [f32; 3] {
    [1.0; 3]
}

fn yes() -> bool {
    true
}

/// Poses an instance's guides when the renderer draws it, in place of an
/// `engine_world::HairGuidesPosed` filled every frame: a herd's coats are thousands of guide
/// points each, and most of the herd is out of view most of the time.
///
/// The function fills `out` with the groom's guides as they stand now ([`StrandGroom::guides`]
/// order and length, the instance's model space) from what the world holds for the instance,
/// and says whether it could (`false`, or another length: the guides stay at rest). The
/// renderer calls it once a frame for each instance it draws and for no other, after
/// transforms have propagated and not on the main thread alone, so it reads the world and
/// nothing else. An instance carrying a matching `HairGuidesPosed` too is drawn from that.
#[derive(Component, Clone, Copy)]
pub struct StrandGuidesWhenDrawn(pub fn(&World, Entity, &mut Vec<Vec3>) -> bool);

impl std::fmt::Debug for StrandGuidesWhenDrawn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StrandGuidesWhenDrawn")
    }
}

/// A shape drawn hair is kept out of: a sphere of radius `ra` at `a` swept to one of radius
/// `rb` at `b` (a tapered capsule), in the instance's model space, meters.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StrandCapsule {
    pub a: Vec3,
    pub ra: f32,
    pub b: Vec3,
    pub rb: f32,
}

/// The shapes an instance's strands are kept out of when the renderer draws it (a head, a
/// neck, shoulders): a simulation keeps its guides out of them, and the strands drawn between
/// the guides, moved by blending those, would cut through where the guides part around one.
/// Every drawn point but a strand's root that lies deeper in a shape than it does at rest is
/// moved out to its surface.
///
/// Asked like [`StrandGuidesWhenDrawn`] and right after it, for an instance whose guides are
/// posed this frame and for no other; the function fills `out` (the renderer takes the first
/// 32).
#[derive(Component, Clone, Copy)]
pub struct StrandKeptOutWhenDrawn(pub fn(&World, Entity, &mut Vec<StrandCapsule>));

impl std::fmt::Debug for StrandKeptOutWhenDrawn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StrandKeptOutWhenDrawn")
    }
}

/// A box of a measured body that drawn hair is kept out of: the signed distance to its
/// surface at `size` samples `cell` meters apart from `min` (x fastest, then y, then z), in
/// [`engine_world::HairBody::UNIT`]s, negative inside, and per sample how much of the surface
/// nearest it this box carries (0..=255). `to_box` takes a point of the instance's model space
/// to the box's own space now. Where boxes overlap, the distance is theirs blended by those
/// weights (as [`engine_world::HairBody`] says, whose parts these are).
///
/// The sample arrays are sent to the GPU once and found again by their address, so hand in
/// clones of the same `Arc`s every frame.
#[derive(Debug, Clone)]
pub struct StrandBox {
    pub to_box: Mat4,
    pub min: Vec3,
    pub cell: f32,
    pub size: [u16; 3],
    pub distance: std::sync::Arc<[i16]>,
    pub weight: std::sync::Arc<[u8]>,
}

/// The measured body an instance's strands are kept out of when the renderer draws it: skin
/// and clothes as they are drawn, where [`StrandKeptOutWhenDrawn`]'s capsules only stand in
/// for a body. Every drawn point but a strand's root is moved out to a hair's breadth above
/// the surface.
///
/// Asked like [`StrandKeptOutWhenDrawn`] and with it; the function fills `out` (the renderer
/// takes the first 12 boxes).
#[derive(Component, Clone, Copy)]
pub struct StrandBodyWhenDrawn(pub fn(&World, Entity, &mut Vec<StrandBox>));

impl std::fmt::Debug for StrandBodyWhenDrawn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StrandBodyWhenDrawn")
    }
}

/// How a guide's hair is now, for the strands that follow it: `wet` from 0 (dry) to 1 (soaked:
/// its hairs gather into a rope around the guide, darker and glossier), `cut` the share of its
/// length left after a cut (1: whole), and `shed` how far gone the cut-off piece is (0: it has
/// just come off and is drawn where the guide's points past the cut are, falling; 1: gone).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrandGuideState {
    pub wet: f32,
    pub cut: f32,
    pub shed: f32,
}

impl Default for StrandGuideState {
    fn default() -> Self {
        Self {
            wet: 0.0,
            cut: 1.0,
            shed: 1.0,
        }
    }
}

/// The state of an instance's guides when the renderer draws it ([`StrandGuideState`], one a
/// guide in [`StrandGroom::guides`] order; none, or another number: dry and whole).
///
/// Asked like [`StrandKeptOutWhenDrawn`] and with it. An instance drawn from its own
/// `engine_world::HairGuidesPosed` takes its `wet`, `cut` and `shed` instead.
#[derive(Component, Clone, Copy)]
pub struct StrandStateWhenDrawn(pub fn(&World, Entity, &mut Vec<StrandGuideState>));

impl std::fmt::Debug for StrandStateWhenDrawn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StrandStateWhenDrawn")
    }
}

impl StrandInstance {
    /// `groom` as groomed, its level of detail picked by distance.
    pub fn new(groom: Handle<StrandGroom>) -> Self {
        Self {
            groom,
            lod: None,
            width_scale: one(),
            tint: white(),
            visible: yes(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groom(strands: usize, per: u32) -> StrandGroom {
        StrandGroom {
            points_per: per,
            points: vec![[0.0, 0.0, 0.0, 5e-5]; strands * per as usize],
            roots: vec![[0.1, 0.05, 0.02, 0.5]; strands],
            ..Default::default()
        }
    }

    #[test]
    fn counts_and_checks_follow_the_arrays() {
        let mut g = groom(10, 8);
        assert_eq!(g.strand_count(), 10);
        assert!(g.is_valid());
        g.guides = vec![[0.0; 3]; 16];
        g.follow = vec![
            StrandFollow {
                guides: [1, u32::MAX, u32::MAX],
                weights: [1.0, 0.0, 0.0],
            };
            10
        ];
        assert_eq!(g.guide_count(), 2);
        assert!(g.is_valid());
        g.follow[3].guides[0] = 2;
        assert!(!g.is_valid(), "a guide past the end");
        g.follow[3].guides[0] = 0;
        g.roots.pop();
        assert!(!g.is_valid(), "a strand without a root color");
        assert!(!groom(4, 1).is_valid(), "a strand needs two points");
    }

    #[test]
    fn grooms_round_trip_through_json() {
        let g = groom(2, 4);
        let back: StrandGroom = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(back, g);
        let i: StrandInstance = serde_json::from_str(r#"{"groom": 3}"#).unwrap();
        assert_eq!(i, StrandInstance::new(Handle::from_index(3)));
    }
}
