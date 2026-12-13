//! Hair as strands: scalp hair, brows, lashes and beards, grown on the built skin.
//!
//! Every hair is a polyline of `points_per` points in model space (the character's own frame:
//! Y up, facing +Z), drawn by the shaders as a thin ribbon facing the camera. Roots are scattered
//! over the skin where a region mask says hair grows (scalp, brows, beard) or along the eyelid
//! margins (lashes), and each style decides where a hair heads from its root: brows lie along the
//! brow in a herringbone, lashes curl up and out, a short crop is combed back from the crown,
//! long hair falls under gravity over the head and shoulders. Long hair grows from *guides*:
//! nearby hairs follow one guide more closely toward their tips, which forms the clumps real
//! hair has. Hanging guides are then settled by a short simulation (gravity, bending, the skin
//! and the face) so they drape over the head and shoulders. Hairs never pass into the skin: each point is pushed back out over the nearest
//! skin vertex.
//!
//! Shading needs to know how deep in the hair each point sits (light reaching the inside of a
//! hairdo is dimmed by the hair around it): after growing, every point's occlusion is estimated
//! from a density grid of all points, marched outward from the head. A finer grid of the hair
//! and body ([`shadow_grid`]) goes to the GPU, where each light is marched through it, so the
//! hair a light reaches through the rest of the hairdo (or past the head) is dimmed.

use std::collections::HashMap;

use engine_core::math::{Quat, UVec3, Vec3};

use crate::appearance::{Appearance, AppearanceExt, BeardStyle, HairStyle, Rng};
use crate::clothes::{Cut, Top};
use crate::mesh::{
    BROW_CENTER, BROW_HALF, BROW_INNER, BROW_LENGTH, Landmarks, MASKS, Mask, SkinMesh, lerp_table,
    smoothstep,
};

/// Scales every hair's width. Scalp hairs are drawn near their true width and count (about
/// 100-150 μm wide and 130-190 per cm², where a real scalp has 70 μm and ~150): hairs a few
/// times too thick and too few merge into sheets with hard edges, the look of a wig.
const HAIR_WIDTH: f32 = 1.0;

/// Hanging hair is drawn as strands that each stand for a few hairs lying together, as film
/// and game grooms do (GTA VI's among them): a fraction of the hairs, each drawn this much
/// wider. A real head's hundred thousand hairs drawn one by one at their own width let the
/// light and the shirt through between them and read thin; drawn as bunches it holds
/// together as a mass of hair, at fewer strands to draw.
///
/// (As Tobias's gta-hair-sim draws them: 36,000 strands over a head of long hair, each wide
/// at the root and tapering to a fine end. Drawn as 58,000 strands under a pixel wide and
/// one width nearly to their ends, at a portrait's distance no single strand showed: the
/// hair was a smooth painted surface, and its ends a blunt hem.)
const BUNCHED_DENSITY: f32 = 0.42;
const BUNCHED_RADIUS: f32 = 0.00032;
/// A bunched strand's radius at its tip against its root's, and how the taper runs between
/// them: the strand's hairs end at different lengths, so it thins all the way down, slowly
/// at first, and its last sixth feathers out to half of that again.
const BUNCHED_TIP: f32 = 0.26;
const BUNCHED_TAPER: f32 = 1.32;
/// And near the end of a strand cut `blunt` (long hair that waves, cut to a hem): the hairs
/// of a strand cut at one length end together, so it keeps its width nearly to its end and
/// draws to a point over its last tenth. (Thinning to a quarter as hair that grew out does,
/// the hair of a head covered a third as much a hand above its hem as two hands above it,
/// and a fifth at the hem: its lower part was a veil of thin strings with the back showing
/// through, where the hair of the GTA VI stills is as dark and solid at its hem as above
/// it. As wide as that to its very end, every strand ended in a blunt stick, a hem of
/// chopped straw.)
const BLUNT_TIP: f32 = 0.55;
/// No two strands are as wide: each this share either side of the mean.
const BUNCHED_VARIES: f32 = 0.22;
/// The share of hanging hairs that stray from their lock: they gather into it a fifth as
/// much, wave further on their own and are finer. Against the light they are the loose
/// hairs about the edge of the hair; within it they cross the locks and break up their
/// edges.
const STRAYS: f32 = 0.075;

/// Hanging hair: hairs per simulated guide (each guide is one lock and one rope in the hair
/// sim; 125 cost 4.7 ms a step for one long-haired person on an RTX 5080).
const HANGING_PER_GUIDE: f32 = 250.0;
/// Hanging locks gather in chunks of neighboring locks rooted within about this span (m), as
/// real long hair falls in a few wavy hanks rather than an even sheet.
const CHUNK_CELL: f32 = 0.035;
/// How far a lock is drawn toward its chunk's mean shape below the crown (0..1).
const CHUNK_GATHER: f32 = 0.6;
/// How tightly the hairs of a hanging lock gather into strands a few millimetres wide (0..1).
/// (At 0.75 every lock split into strings with dark between them, the look of wet hair.)
const HANGING_STRANDS: f32 = 0.4;
/// And how tightly on hair that waves ([`fullness`]), which hangs in strings: the hairs of a
/// strand lie side by side as one string a millimetre or two wide, with the darker hair
/// under it showing between it and the next. (The GTA VI stills' sunlit wavy hair is such
/// strings, each lit along a hand's width of its length, crossing one another over a dark
/// ground; ours, every hair a little apart from the next and waving its own way, was an
/// even field of fine hairs with a speck of light on each, the surface of a fur.)
const HANGING_STRINGS: f32 = 0.85;
/// How much of its own wave ([`CHILD_WAVE`]) and of the way its end strays a hair of such
/// hair shares with its strand: the string waves as one, out of step with the strings
/// beside it, and crosses them.
const STRING_AS_ONE: f32 = 0.9;
/// The hairs of such a string are rooted within this much more than a strand's 4 mm (m): some
/// forty hairs to a string, a millimetre wide.
const STRING_CELL: f32 = 0.006;
/// And on long hair ([`long_cut`]) a string waves this much further about its lock than a
/// hair of its own would: a lock is a loose bundle of strings that cross each other and the
/// strings of the locks beside it. (Not on hair that ends at the jaw: a centimetre either way
/// on hair a hand long, its strings stood out of it all round and its curls fell flat.)
const STRING_WAVES: f32 = 1.0;
/// On long hair that waves, cut to a hem, the waves of a hair or a string about its lock die
/// down by this share over the last third of the hair: the strings of a hank meet at their
/// ends in a point, a tooth of the hem. (Waving a centimetre either way to their very ends,
/// they hung apart below the hem as a fringe of single strings a hand deep, where the hem
/// of the GTA VI stills is teeth two or three centimetres long.)
const STRINGS_MEET: f32 = 0.75;
/// How much shorter than the longest a hanging lock can end (a share of its length).
const LAYERED: f32 = 0.25;
/// How far out of step neighboring hanks of wavy hair wave (rad, end to end of the range).
const HANK_OUT_OF_STEP: f32 = 2.6;
/// How far each hanging hair waves on its own about its lock (m, a 5.6 mm child wave in
/// Tobias's gta-hair-sim).
const CHILD_WAVE: f32 = 0.005;
/// How much denser hair grows right at a part than elsewhere (0: no denser), easing off over
/// 12 mm either side.
const PART_FULLER: f32 = 0.6;
/// Passes of smoothing along every scalp hair after it is kept out of the skin and face.
const SMOOTH_PASSES: usize = 3;
/// Hair more than half curly hangs in ringlets (the "curly coils" of gta-hair-sim): the locks
/// of a hank coil together about the hank's middle, a turn every [`COIL_PITCH`] m of its fall
/// (from the least to the most, hank by hank) at [`COIL_RADIUS`] m where they hang free and
/// [`COIL_ON_HEAD`] of that where they lie on the head.
const COIL_PITCH: [f32; 2] = [0.05, 0.07];
const COIL_RADIUS: [f32; 2] = [0.010, 0.016];
const COIL_ON_HEAD: f32 = 0.15;
/// How much more the locks of a hank of coily hair gather than those of wavy hair.
const COIL_GATHERS: f32 = 0.3;

/// Hair that waves is crimped as well: along each lock run waves a few centimetres long and a
/// couple of millimetres deep, from where it leaves the head to its ends (the texture of hair
/// that dried loose, or was worn in a braid), and each tilts the fibres this far either way
/// (rad) on hair a third curly or more. Straight hair has none, and ringlets less: their
/// turns are drawn. Nor has hair where it lies combed on the head (`StrandSet::crimp_below`):
/// crimped there, the highlight over a combed crown broke up into glitter. (GTA VI's long hair in sunlight is lit along every such crest; ours, smooth
/// between its 13 cm waves, shone in a few broad patches.)
const CRIMP: f32 = 0.3;

/// [`CRIMP`] for hair of curl `curl` (0..1), as `StrandSet::crimp`.
fn crimp(curl: f32) -> f32 {
    let curl = curl.clamp(0.0, 1.0);
    CRIMP * smoothstep(0.1, 0.35, curl) * (1.0 - 0.6 * coils(curl))
}

/// How much of a ringlet hair of curl `curl` (0..1) is: none up to half curly (it waves), all
/// of one from four fifths.
fn coils(curl: f32) -> f32 {
    smoothstep(0.5, 0.8, curl.clamp(0.0, 1.0))
}

/// Which kind of hair a set holds (the shader colors and shades each its own way).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StrandKind {
    Scalp = 0,
    Brows = 1,
    Lashes = 2,
    Beard = 3,
}

/// Hairs of one kind, all with the same number of points.
#[derive(Debug, Clone, PartialEq)]
pub struct StrandSet {
    pub kind: StrandKind,
    pub points_per: u32,
    /// Per point: model-space position (m) and radius (m).
    pub points: Vec<[f32; 4]>,
    /// Per point: occlusion (0 dark .. 1 open), the hair's random value (0..1, picks grey
    /// hairs and color variation), position along the hair (0 root .. 1 tip), and how fine
    /// the hair is (scalp hair: 0 full .. 1 the finest hairline hair).
    pub attrs: Vec<[f32; 4]>,
    /// Hair that moves (long and medium scalp hair): the guides it grew from, `points_per`
    /// model-space points each, root first. Handed to the hair simulation as
    /// `engine_world::HairGuides`; empty for hair that holds its shape.
    pub guides: Vec<Vec3>,
    /// Per guide, the tie it is gathered in with every other guide of the same number (a
    /// ponytail's leave its tie together), 0 for a guide that grows free. Empty: none is tied.
    pub tied: Vec<u16>,
    /// Per hair, the guides it moves with. Empty without guides.
    pub follow: Vec<Follow>,
    /// Hairs in the set after [`Self::release_points`] dropped `points` and `attrs` (0
    /// before).
    pub released: usize,
    /// How far waves finer than the points can draw tilt the hairs that move (rad; 0: none):
    /// [`crimp`], drawn by the strand renderer as the light they catch.
    pub crimp: f32,
    /// The height (m, model space, at rest) down from which a crimped hair's waves come in:
    /// above it hair lies combed on the head ([`hangs_free`]).
    pub crimp_below: f32,
}

/// A [`StrandSet`] packed for the GPU ([`StrandSet::packed`]).
#[derive(Debug, Clone, Default)]
pub struct PackedStrands {
    /// Per point: x and y, then z and radius, 16-bit unorms.
    pub points: Vec<[u32; 2]>,
    /// Per point: occlusion and the hair's random value, 16-bit unorms.
    pub attrs: Vec<u32>,
    /// The box the positions are in (corner; w: the largest radius) and its size.
    pub box_min: [f32; 4],
    pub box_size: [f32; 4],
}

/// The guides one hair moves with: up to three, nearest root first, and how much of each
/// guide's motion it takes (summing to 1). Blending neighbors keeps a lock from splitting
/// into thin strips where two guides swing apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Follow {
    /// Guide indices (`u32::MAX`: none).
    pub guides: [u32; 3],
    pub weights: [f32; 3],
}

impl Follow {
    pub const NONE: Follow = Follow {
        guides: [u32::MAX; 3],
        weights: [0.0; 3],
    };
}

impl StrandSet {
    pub(crate) fn new(kind: StrandKind, points_per: u32) -> Self {
        Self {
            kind,
            points_per,
            points: Vec::new(),
            attrs: Vec::new(),
            guides: Vec::new(),
            tied: Vec::new(),
            follow: Vec::new(),
            released: 0,
            crimp: 0.0,
            crimp_below: 0.0,
        }
    }

    pub fn strand_count(&self) -> usize {
        if self.points.is_empty() {
            return self.released;
        }
        self.points.len() / self.points_per.max(1) as usize
    }

    /// Drop the full-precision points once the set is packed for the GPU (a head of long hair
    /// keeps about 100 MB of them otherwise); the count, guides and follows stay.
    pub fn release_points(&mut self) {
        self.released = self.strand_count();
        self.points = Vec::new();
        self.attrs = Vec::new();
    }

    /// Guides of hair that moves (see [`Self::guides`]).
    pub fn guide_count(&self) -> usize {
        self.guides.len() / self.points_per.max(1) as usize
    }

    /// The set as the GPU reads it, a third of the bytes: each point's position as 16-bit
    /// unorms in the set's box (under 0.02 mm steps for a head of hair) and its radius as one of
    /// the largest; occlusion and the hair's random value as 16-bit unorms (all the shader reads
    /// of `attrs`). WGSL unpacks them with `unpack2x16unorm` (strand_data.wgsl).
    pub fn packed(&self) -> PackedStrands {
        let unorm = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u32;
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        let mut radius = 0.0f32;
        for p in &self.points {
            lo = lo.min(Vec3::new(p[0], p[1], p[2]));
            hi = hi.max(Vec3::new(p[0], p[1], p[2]));
            radius = radius.max(p[3]);
        }
        if self.points.is_empty() {
            (lo, hi) = (Vec3::ZERO, Vec3::ZERO);
        }
        let size = (hi - lo).max(Vec3::splat(1e-6));
        let points = self
            .points
            .iter()
            .map(|p| {
                let t = (Vec3::new(p[0], p[1], p[2]) - lo) / size;
                let r = if radius > 0.0 { p[3] / radius } else { 0.0 };
                [unorm(t.x) | unorm(t.y) << 16, unorm(t.z) | unorm(r) << 16]
            })
            .collect();
        let attrs = self
            .attrs
            .iter()
            .map(|a| unorm(a[0]) | unorm(a[1]) << 16)
            .collect();
        PackedStrands {
            points,
            attrs,
            box_min: [lo.x, lo.y, lo.z, radius],
            box_size: [size.x, size.y, size.z, 0.0],
        }
    }

    fn push(&mut self, pts: &[Vec3], root_radius: f32, tip_radius: f32, random: f32) {
        self.push_cut(pts, root_radius, tip_radius, random, 0.0);
    }

    /// A strand that stands for a few hairs lying together ([`BUNCHED_RADIUS`]): it thins
    /// all the way down as its hairs end, and feathers out over its last sixth.
    fn push_bunched(&mut self, pts: &[Vec3], root_radius: f32, random: f32, blunt: f32) {
        self.push_bunched_from(pts, root_radius, random, true, blunt);
    }

    /// [`Self::push_bunched`], `rooted` or leaving a tie at its full width (a ponytail's tail:
    /// thin over their first centimetres, its strands were a comb of dashes above the band).
    /// `blunt` (0..1): how much it is cut at its end ([`BLUNT_TIP`]).
    fn push_bunched_from(
        &mut self,
        pts: &[Vec3],
        root_radius: f32,
        random: f32,
        rooted: bool,
        blunt: f32,
    ) {
        let tip = BUNCHED_TIP + (BLUNT_TIP - BUNCHED_TIP) * blunt;
        debug_assert_eq!(pts.len(), self.points_per as usize);
        let n = pts.len().max(2) - 1;
        for (i, p) in pts.iter().enumerate() {
            let t = i as f32 / n as f32;
            // (It comes out of the scalp as single hairs that gather: thin over its first
            // centimetres. As wide there as below, the strands along a part and over the
            // crown lay like the teeth of a comb.)
            let gathered = if rooted {
                0.4 + 0.6 * smoothstep(0.0, 0.1, t)
            } else {
                1.0
            };
            let r = root_radius
                * gathered
                * (1.0 + (tip - 1.0) * t.powf(BUNCHED_TAPER))
                * (1.0 - (0.52 + 0.33 * blunt) * smoothstep(0.84 + 0.06 * blunt, 1.0, t));
            self.points.push([p.x, p.y, p.z, r]);
            self.attrs.push([1.0, random, t, 0.0]);
        }
    }

    /// A strand of gathered hair: thin where it leaves the scalp as a bunched strand is, then
    /// one width to its end, which is `end` of that (it runs on into a knot or under a band,
    /// or, a short hair at the hairline, tapers out). `thin_root`: whether it starts at a
    /// root (a strand wound in a knot doesn't).
    fn push_sleek(&mut self, pts: &[Vec3], radius: f32, random: f32, end: f32, thin_root: bool) {
        debug_assert_eq!(pts.len(), self.points_per as usize);
        let n = pts.len().max(2) - 1;
        for (i, p) in pts.iter().enumerate() {
            let t = i as f32 / n as f32;
            let root = if thin_root {
                0.4 + 0.6 * smoothstep(0.0, 0.1, t)
            } else {
                0.5 + 0.5 * smoothstep(0.0, 0.06, t)
            };
            let r = radius * root * (1.0 + (end - 1.0) * smoothstep(0.75, 1.0, t));
            self.points.push([p.x, p.y, p.z, r]);
            self.attrs.push([1.0, random, t, 0.0]);
        }
    }

    /// A hair that keeps its width to `from` (0 root .. 1 tip) and tapers after: a cut hair,
    /// blunt but for its last stretch, where `push` tapers over all its length as a hair
    /// that grew to its end does.
    fn push_cut(
        &mut self,
        pts: &[Vec3],
        root_radius: f32,
        tip_radius: f32,
        random: f32,
        from: f32,
    ) {
        debug_assert_eq!(pts.len(), self.points_per as usize);
        let n = pts.len().max(2) - 1;
        for (i, p) in pts.iter().enumerate() {
            let t = i as f32 / n as f32;
            let u = ((t - from) / (1.0 - from).max(1e-3)).clamp(0.0, 1.0);
            let r = root_radius + (tip_radius - root_radius) * u;
            self.points.push([p.x, p.y, p.z, r]);
            self.attrs.push([1.0, random, t, 0.0]);
        }
    }
}

/// A point on the skin: position, normal, rest position and masks.
#[derive(Debug, Clone, Copy)]
struct SkinPoint {
    p: Vec3,
    n: Vec3,
    rest: Vec3,
    mask: f32,
}

/// Area- and mask-weighted random points on the skin.
struct Sampler<'a> {
    skin: &'a SkinMesh,
    cdf: Vec<f32>,
    tris: Vec<u32>,
    channel: usize,
}

impl<'a> Sampler<'a> {
    fn new(skin: &'a SkinMesh, channel: Mask, weight: impl Fn(Vec3, f32) -> f32) -> Self {
        let mut cdf = Vec::new();
        let mut tris = Vec::new();
        let mut total = 0.0;
        let c = channel as usize;
        for (t, tri) in skin.indices.as_chunks::<3>().0.iter().enumerate() {
            let (a, b, cc) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            let m = (skin.masks[a * MASKS + c]
                + skin.masks[b * MASKS + c]
                + skin.masks[cc * MASKS + c])
                / 3.0;
            if m <= 0.02 {
                continue;
            }
            let rest = (skin.rest[a] + skin.rest[b] + skin.rest[cc]) / 3.0;
            let area = (skin.positions[b] - skin.positions[a])
                .cross(skin.positions[cc] - skin.positions[a])
                .length()
                * 0.5;
            let w = area * weight(rest, m);
            if w <= 0.0 {
                continue;
            }
            total += w;
            cdf.push(total);
            tris.push(t as u32);
        }
        Self {
            skin,
            cdf,
            tris,
            channel: c,
        }
    }

    /// Covered area weight (m² times the weight function).
    fn total(&self) -> f32 {
        self.cdf.last().copied().unwrap_or(0.0)
    }

    fn sample(&self, r: &mut Rng) -> Option<SkinPoint> {
        let total = self.total();
        if total <= 0.0 {
            return None;
        }
        let x = r.f32() * total;
        let i = self.cdf.partition_point(|c| *c < x).min(self.cdf.len() - 1);
        let t = self.tris[i] as usize;
        let tri = &self.skin.indices[t * 3..t * 3 + 3];
        let (mut u, mut v) = (r.f32(), r.f32());
        if u + v > 1.0 {
            u = 1.0 - u;
            v = 1.0 - v;
        }
        let w = 1.0 - u - v;
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let s = self.skin;
        let mix3 = |x: &[Vec3]| x[a] * w + x[b] * u + x[c] * v;
        let m = |i: usize| s.masks[i * MASKS + self.channel];
        Some(SkinPoint {
            p: mix3(&s.positions),
            n: mix3(&s.normals).normalize_or(Vec3::Z),
            rest: mix3(&s.rest),
            mask: m(a) * w + m(b) * u + m(c) * v,
        })
    }
}

/// Nearest skin vertex lookups (a 1 cm hash grid), to keep hairs out of the skin.
pub struct SkinCollider<'a> {
    skin: &'a SkinMesh,
    cells: HashMap<[i32; 3], Vec<u32>>,
    cell: f32,
    /// How far the clothes stand off each skin vertex, m (empty: bare all over).
    clothes: Vec<f32>,
}

impl<'a> SkinCollider<'a> {
    pub fn new(skin: &'a SkinMesh) -> Self {
        let cell = 0.01;
        let mut cells: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, p) in skin.positions.iter().enumerate() {
            cells.entry(Self::key(*p, cell)).or_default().push(i as u32);
        }
        Self {
            skin,
            cells,
            cell,
            clothes: Vec::new(),
        }
    }

    /// The same skin under the clothes of `a`: hair is kept off the cloth over it.
    ///
    /// Clothes are the skin moved out a few millimetres under the neckline (clothes.rs), after
    /// the hair is grown: long hair laid a millimetre off the bare skin of the chest and back
    /// ended up inside the cloth, and showed as broken ends dipping in and out of a shirt.
    pub fn dressed(mut self, a: &Appearance, rest: &Landmarks) -> Self {
        let off = match Cut::of(a).top {
            Top::None => return self,
            Top::Shirt | Top::Tshirt => ON_SHIRT,
            Top::Gambeson | Top::Mail => ON_COAT,
        };
        let neckline = rest.head.y + ON_HEAD_ABOVE;
        self.clothes = self
            .skin
            .rest
            .iter()
            .map(|r| off * smoothstep(0.0, 0.02, neckline - r.y))
            .collect();
        self
    }

    fn key(p: Vec3, cell: f32) -> [i32; 3] {
        [
            (p.x / cell).floor() as i32,
            (p.y / cell).floor() as i32,
            (p.z / cell).floor() as i32,
        ]
    }

    /// Nearest skin vertex within 2 cells: (index, distance).
    pub fn nearest(&self, p: Vec3) -> Option<(usize, f32)> {
        let k = Self::key(p, self.cell);
        let mut best: Option<(usize, f32)> = None;
        for dx in -2..=2 {
            for dy in -2..=2 {
                for dz in -2..=2 {
                    let Some(list) = self.cells.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else {
                        continue;
                    };
                    for &i in list {
                        let d = (self.skin.positions[i as usize] - p).length_squared();
                        if best.is_none_or(|(_, b)| d < b) {
                            best = Some((i as usize, d));
                        }
                    }
                }
            }
        }
        best.map(|(i, d)| (i, d.sqrt()))
    }

    /// `p` moved out to at least `offset` m above the skin under it.
    pub fn push_out(&self, p: Vec3, offset: f32) -> Vec3 {
        let Some((i, _)) = self.nearest(p) else {
            return p;
        };
        let n = self.skin.normals[i];
        let h = (p - self.skin.positions[i]).dot(n);
        let offset = offset + self.clothes.get(i).copied().unwrap_or(0.0);
        if h < offset { p + n * (offset - h) } else { p }
    }

    /// `p` moved to `height` m above the skin under it, and the skin's normal there: hair
    /// combed flat lies on the head, where [`Self::push_out`] only keeps it from sinking in.
    pub fn lay(&self, p: Vec3, height: f32) -> (Vec3, Vec3) {
        let Some((i, _)) = self.nearest(p) else {
            return (p, Vec3::Y);
        };
        let n = self.skin.normals[i];
        let h = (p - self.skin.positions[i]).dot(n);
        let height = height + self.clothes.get(i).copied().unwrap_or(0.0);
        (p + n * (height - h), n)
    }
}

/// Every hair of an appearance on its built skin.
///
/// `lm` are the landmarks in model space, `rest` the base mesh's (rest-space region math).
pub fn grow_all(
    a: &Appearance,
    skin: &SkinMesh,
    margins: &[[Vec<Vec3>; 2]; 2],
    lm: &Landmarks,
    rest: &Landmarks,
) -> Vec<StrandSet> {
    let collider = SkinCollider::new(skin).dressed(a, rest);
    let mut out = Vec::new();
    if let Some(s) = grow_scalp(a, skin, &collider, lm, rest) {
        out.push(s);
    }
    out.push(grow_brows(a, skin, rest));
    out.push(grow_lashes(a, margins, lm));
    if let Some(s) = grow_beard(a, skin, &collider) {
        out.push(s);
    }
    out.retain(|s| !s.points.is_empty());
    for s in &mut out {
        let points = s.points_per.max(2) as f32 - 1.0;
        let weight = match (s.kind, a.hair_style()) {
            (StrandKind::Scalp, HairStyle::Long | HairStyle::HalfUp | HairStyle::Ponytail) => {
                31.0 / points
            }
            (StrandKind::Scalp, HairStyle::Medium) => 17.0 / points,
            _ => 1.0,
        };
        occlude(s, lm.head, weight);
    }
    out
}

/// A unit vector in the tangent plane of `n` closest to `d` (or any tangent if `d` ∥ `n`).
fn tangent(d: Vec3, n: Vec3) -> Vec3 {
    let t = d - n * d.dot(n);
    t.try_normalize()
        .unwrap_or_else(|| n.any_orthonormal_vector())
}

// Brows as transplant surgeons and groomers map them: the head's hairs stand nearly upright and
// short, the body's lie almost flat along the brow in a herringbone (lower rows rising, upper
// rows falling, meeting in a ridge), and the tail's turn down toward the temple, the edges
// feathered. Every hair curves over into the brow's flow as it grows rather than standing
// straight: straight hairs at their own random angles read as scratches.
fn grow_brows(a: &Appearance, skin: &SkinMesh, rest: &Landmarks) -> StrandSet {
    const N: u32 = 5;
    let mut set = StrandSet::new(StrandKind::Brows, N);
    let sampler = Sampler::new(skin, Mask::Brows, |_, m| m * m);
    let thick = a.brows.thickness.clamp(0.0, 1.0);
    // Real brows hold ~250 hairs per cm²; a fraction reads as full once drawn.
    let count = ((sampler.total() * 1e4) * (130.0 + 180.0 * thick)) as usize;
    let mut r = Rng::new(a.seed ^ 0xB120);
    let center = |u: f32| lerp_table(&BROW_CENTER, u);
    for _ in 0..count {
        let Some(sp) = sampler.sample(&mut r) else {
            break;
        };
        // None under the brow ridge, facing down into the eye socket: laid along the skin
        // there they head back into the socket, a dark line under the brow.
        if r.f32() < smoothstep(-0.15, -0.4, sp.n.y) {
            continue;
        }
        let side = sp.rest.x.signum();
        let eye = if side > 0.0 {
            rest.eyes[0]
        } else {
            rest.eyes[1]
        };
        let u = ((sp.rest.x * side - (eye.x * side - BROW_INNER)) / BROW_LENGTH).clamp(0.0, 1.0);
        let v = ((sp.rest.y - eye.y - center(u)) / lerp_table(&BROW_HALF, u)).clamp(-1.3, 1.3);
        // The arch's own slope, rising to its peak and falling after.
        let slope = ((center(u + 0.02) - center(u - 0.02)) / (0.04 * BROW_LENGTH)).atan();
        let head = 1.0 - smoothstep(0.08, 0.3, u);
        let tail = smoothstep(0.65, 1.0, u);
        // Angles above the lateral direction.
        let herringbone = (0.12 - 0.4 * (v - 0.2)) * (1.0 - 0.6 * u);
        let body = slope + herringbone - 0.15 * tail;
        let start = head * (1.2 - 0.1 * v) + (1.0 - head) * body + r.normal() * 0.08;
        let flow = slope - 0.05 - 0.15 * tail;
        let bend = 0.35 - 0.1 * head;
        let len = lerp_table(
            &[(0.0, 0.0045), (0.3, 0.0075), (0.6, 0.007), (1.0, 0.0045)],
            u,
        ) * r.range(0.75, 1.1)
            * (0.85 + 0.3 * thick)
            * (1.0 - 0.35 * head * v.max(0.0));
        let lift = r.range(0.05, 0.14);
        let lateral = Vec3::X * side;
        let step = len / (N - 1) as f32;
        let mut pts = [Vec3::ZERO; N as usize];
        let mut along = sp.p;
        for (i, p) in pts.iter_mut().enumerate() {
            let t = i as f32 / (N - 1) as f32;
            // Out of the skin at the root, then lying down along it.
            let h = len * lift * (t * 2.0).min(1.0) * (1.0 - 0.6 * t) + 0.0002;
            *p = along + sp.n * h;
            let angle = start + (flow - start) * bend * (t + 0.5 / (N - 1) as f32);
            along += tangent(lateral * angle.cos() + Vec3::Y * angle.sin(), sp.n) * step;
        }
        set.push(&pts, 0.00008 * HAIR_WIDTH, 0.00003 * HAIR_WIDTH, r.f32());
    }
    set
}

// Lashes as anatomy and groomers have them (Aumond and Bitton, "The eyelash follicle features
// and anomalies: A review", J. Optometry 2018): 90-160 on the upper lid in 5-6 rows and 75-80
// on the lower in 3-4, up to about 12 mm long, every one curved, and each at its own point of
// a growth cycle of months, so lengths vary. They gather into clumps whose tips meet, as
// MetaHuman's groomed lashes and XGen's clump modifier have them; a single row of evenly
// spaced, equal hairs reads as a comb.
fn grow_lashes(a: &Appearance, margins: &[[Vec<Vec3>; 2]; 2], lm: &Landmarks) -> StrandSet {
    const N: u32 = 6;
    let mut set = StrandSet::new(StrandKind::Lashes, N);
    let mut r = Rng::new(a.seed ^ 0x1A54);
    for (side, lids) in margins.iter().enumerate() {
        let eye = lm.eyes[side];
        let sx = if side == 0 { 1.0 } else { -1.0 };
        for (li, lid) in lids.iter().enumerate() {
            if lid.len() < 2 {
                continue;
            }
            let upper = li == 0;
            let lengths: Vec<f32> = lid.windows(2).map(|w| (w[1] - w[0]).length()).collect();
            let total: f32 = lengths.iter().sum();
            // A point along the margin `s` meters from its first point.
            let at = |mut s: f32| {
                for (k, l) in lengths.iter().enumerate() {
                    if s <= *l {
                        return lid[k] + (lid[k + 1] - lid[k]) * (s / l.max(1e-6));
                    }
                    s -= l;
                }
                lid[lid.len() - 1]
            };
            let across = |p: Vec3| {
                ((p.x - lid[0].x) * sx / ((lid[lid.len() - 1].x - lid[0].x) * sx).max(1e-4))
                    .clamp(0.0, 1.0)
            };
            // The lash from `root`, `len` long: out from the eye and forward, fanning outward
            // toward the outer corner, curling away from the eye (up on the upper lid, down on
            // the lower), most near the tip, so seen from the front they spread like rays.
            let lash = |root: Vec3, u: f32, len: f32| {
                let out = (root - eye).normalize_or(Vec3::Z);
                let up = if upper { 1.0 } else { -1.0 };
                let fan = Vec3::new(sx * (u - 0.35) * 0.6, 0.0, 0.0);
                let d = (out * 0.5 + Vec3::Z * 0.9 + fan).normalize();
                let away = (Vec3::new(out.x, 0.0, 0.0) + fan + Vec3::Y * up * 0.8).normalize();
                let curl = if upper { 0.55 } else { 0.25 };
                let mut pts = [Vec3::ZERO; N as usize];
                for (k, p) in pts.iter_mut().enumerate() {
                    let t = k as f32 / (N - 1) as f32;
                    *p = root + d * (len * t) + away * (len * curl * t * t);
                }
                pts
            };
            let peak = if upper { 0.0092 } else { 0.0048 };
            // Longest a little outside the middle, short at the corners.
            let shape = |u: f32| (1.0 - ((u - 0.6) / 0.62).powi(2)).max(0.12);
            let count = if upper { 130 } else { 60 };
            // Clumps of about five; fewer, looser ones on the lower lid.
            let clumps = if upper { 26 } else { 15 };
            let pull = if upper { 0.45 } else { 0.3 };
            let guides: Vec<[Vec3; N as usize]> = (0..clumps)
                .map(|k| {
                    let s = (k as f32 + 0.5 + r.range(-0.25, 0.25)) / clumps as f32 * total;
                    let root = at(s);
                    let u = across(root);
                    lash(root, u, peak * shape(u) * r.range(0.85, 1.05))
                })
                .collect();
            for _ in 0..count {
                let s = r.f32() * total;
                let mut root = at(s);
                let u = across(root);
                // Some lashes are still growing.
                let grown = if r.f32() < 0.15 {
                    r.range(0.35, 0.7)
                } else {
                    r.range(0.75, 1.1)
                };
                // Rows across the lid margin, from its front edge back (about a millimetre).
                let out = (root - eye).normalize_or(Vec3::Z);
                root += out * 0.0002 - Vec3::Z * (r.f32() * if upper { 0.0008 } else { 0.0005 });
                let mut pts = lash(root, u, peak * shape(u) * grown);
                // Toward its clump's tip, more toward the tip and less for short ones.
                let k = ((s / total * clumps as f32) as usize).min(clumps - 1);
                let guide = &guides[k];
                let w = pull * grown.min(1.0) * r.range(0.6, 1.0);
                for (i, p) in pts.iter_mut().enumerate().skip(1) {
                    let t = i as f32 / (N - 1) as f32;
                    let target = root + (guide[i] - guide[0]) * grown;
                    *p = p.lerp(target, w * t * t);
                }
                set.push(&pts, 0.00008, 0.000025, r.f32());
            }
        }
    }
    set
}

/// Where the chin turns under (rest space, m): goatees stop there.
const BEARD_CHIN: f32 = 0.624;
/// Half the width of the chin over which the beard's two halves turn from one side to the
/// other, m.
const BEARD_FANS_FROM: f32 = 0.02;
/// Below this height (rest space, m) is the throat, under the jaw.
const BEARD_THROAT: f32 = 0.613;
/// A beard's tufts, m across (rest space).
const BEARD_TUFT: f32 = 0.006;
/// How much of a hair's curl is its tuft's.
const BEARD_TOGETHER: f32 = 0.8;
/// How much of a long beard's tufting a trimmed beard has.
const BEARD_TRIMMED_TUFTS: f32 = 0.5;
/// How much of the way to its tuft's middle line a hair's end is drawn.
const BEARD_GATHERS: f32 = 0.8;
/// How high off the face a trimmed beard's hair lies at its end, per metre of its length.
const BEARD_LIES: f32 = 0.3;

fn grow_beard(a: &Appearance, skin: &SkinMesh, collider: &SkinCollider) -> Option<StrandSet> {
    let (len, per_cm2, n) = match a.beard_style() {
        BeardStyle::None => return None,
        // Stubble is many fine hairs (a few hundred per cm² on a man's cheek): at a few
        // dozen thick ones it reads as dirt.
        BeardStyle::Stubble => (0.0014, 140.0, 3u32),
        // Beard hairs are coarser than scalp hair, about 100-150 um (and as many per cm² as
        // the scalp's thinner areas): drawn twice as thick at half the count they read as
        // steel wool.
        BeardStyle::Short => (0.009, 95.0, 6),
        BeardStyle::Full => (0.03, 95.0, 9),
        BeardStyle::Goatee => (0.014, 95.0, 7),
    };
    let goatee = a.beard_style() == BeardStyle::Goatee;
    let stubble = a.beard_style() == BeardStyle::Stubble;
    let full = a.beard_style() == BeardStyle::Full;
    let sampler = Sampler::new(skin, Mask::Beard, |rest, m| {
        if goatee && rest.x.abs() > 0.024 {
            0.0
        } else {
            m
        }
    });
    let density = a.beard.density.clamp(0.0, 1.0);
    let count = (sampler.total() * 1e4 * per_cm2 * (0.3 + 0.7 * density)) as usize;
    let mut set = StrandSet::new(StrandKind::Beard, n);
    let mut r = Rng::new(a.seed ^ 0xBEA2D);
    let mut pts = vec![Vec3::ZERO; n as usize];
    for _ in 0..count {
        let Some(sp) = sampler.sample(&mut r) else {
            break;
        };
        // Patchy where the mask fades (cheek line, neck); stubble fades out sooner, without
        // stray hairs beyond.
        let edge = if stubble {
            (sp.mask - 0.3) / 0.7
        } else {
            sp.mask.powf(0.7)
        };
        if r.f32() > edge {
            continue;
        }
        // Moustache hairs fan down and out from the middle; the rest grow down the face and
        // under the jaw lie toward the throat.
        let above_lips = sp.rest.y > 0.668 && sp.rest.x.abs() < 0.03;
        // A goatee is the chin and the moustache: nothing under the chin. (Grown there too,
        // it hung down the throat in a strip.)
        if goatee && sp.rest.y < BEARD_CHIN {
            continue;
        }
        // A trimmed beard stops under the jaw: the throat below it is shaved. (Grown down to
        // the neckline it was a fringe of hair hanging over the throat.)
        if !full && !stubble && sp.rest.y < BEARD_THROAT {
            continue;
        }
        // (Fanned by the side of the face the hair is on, the two halves parted down the
        // middle of the chin in a seam: they fan out smoothly from it.)
        let side = (sp.rest.x / BEARD_FANS_FROM).clamp(-1.0, 1.0);
        let down = if above_lips {
            Vec3::new(side * 0.35, -1.0, 0.1)
        } else {
            Vec3::new(side * 0.12, -1.0, 0.25)
        };
        let d = tangent(down, sp.n);
        let l = f32::min(len, if above_lips { 0.014 } else { f32::MAX }) * r.range(0.6, 1.2);
        // A trimmed beard lies on the face; a full one stands off it in its own fullness.
        let lift = if full {
            r.range(0.25, 0.55)
        } else {
            r.range(0.1, 0.3)
        };
        let mut dir = (d + sp.n * lift).normalize();
        let seg = l / (n - 1) as f32;
        // Beard hair grows in tufts: the hairs of one turn and curl together and their ends
        // gather, so a beard reads as locks rather than an even fur.
        let cell = (sp.rest / BEARD_TUFT).floor();
        let mut tuft = Rng::new(
            a.seed
                ^ 0x7F7F
                ^ ((cell.x as i64 as u64).wrapping_mul(73_856_093))
                ^ ((cell.y as i64 as u64).wrapping_mul(19_349_663))
                ^ ((cell.z as i64 as u64).wrapping_mul(83_492_791)),
        );
        let from_middle = sp.rest - (cell + Vec3::splat(0.5)) * BEARD_TUFT;
        // (Trimmed short, a tuft is a few millimetres of hair: drawn together as hard as a long
        // beard's, the ends stood in rows of points like scales.)
        let together = if stubble {
            0.0
        } else if full {
            BEARD_TOGETHER
        } else {
            BEARD_TOGETHER * BEARD_TRIMMED_TUFTS
        };
        pts[0] = sp.p;
        for k in 1..n as usize {
            let t = k as f32 / (n - 1) as f32;
            let shared = Vec3::new(tuft.normal(), tuft.normal(), tuft.normal());
            let own = Vec3::new(r.normal(), r.normal(), r.normal());
            // Curl a little and, long, droop as it grows. (Trimmed hair too short to hang
            // drooped off the underside of the jaw in a haze.)
            let droop = if full { 0.25 * t } else { 0.0 };
            dir = (dir + (shared * together + own * (1.0 - together)) * 0.18 + Vec3::NEG_Y * droop)
                .normalize();
            let mut p = pts[k - 1] + dir * seg;
            // (The tuft's ends drawn in toward its middle line.)
            let across = from_middle - sp.n * from_middle.dot(sp.n);
            p -= across
                * (BEARD_GATHERS * together * together / BEARD_TOGETHER
                    * (t - (k - 1) as f32 / (n - 1) as f32));
            pts[k] = if full || stubble {
                collider.push_out(p, 0.0006 + l * 0.15 * t)
            } else {
                // Trimmed: never higher off the face than a lying hair reaches.
                let (on, n_at) = collider.lay(p, 0.0);
                let height = (p - on)
                    .dot(n_at)
                    .clamp(0.0006, 0.0008 + l * BEARD_LIES * t);
                on + n_at * height
            };
            if !full && !stubble {
                dir = (pts[k] - pts[k - 1]).try_normalize().unwrap_or(dir);
            }
        }
        let root = if stubble { 0.00005 } else { 0.000065 };
        set.push(&pts, root * HAIR_WIDTH, 0.00004 * HAIR_WIDTH, r.f32());
    }
    Some(set)
}

/// Style parameters of scalp hair.
struct Groom {
    /// Hair length, m.
    length: f32,
    points: u32,
    /// Hairs per cm² of scalp.
    density: f32,
    /// How strongly gravity bends the hair (0 stiff .. 1 limp).
    gravity: f32,
    /// How far the hair stands off the scalp at its tip, m.
    loft: f32,
    /// How closely hairs follow their clump toward the tip.
    clump: f32,
    root_radius: f32,
    /// Where a bun sits, from the head's center (m; zero without one).
    bun: Vec3,
    /// The style the hairs are grown as: a gathered style grows its loose hair as long hair.
    style: HairStyle,
    /// Whether the hair is parted on top.
    parted: bool,
}

/// Which part of the scalp a pass grows hair from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Region {
    All,
    /// The back of the head behind the ears, under the line that hair gathered into a knot on
    /// top is parted along: what hangs loose in a half-up style.
    Under,
    /// The rest of it: the front, the top and the sides, which are gathered.
    Over,
}

impl Region {
    /// How much of the hair rooted at `d` (from the head's center, rest) the region takes.
    ///
    /// The line runs from behind the top of the ear round the back of the head, rising to
    /// just under the knot.
    fn share(self, d: Vec3) -> f32 {
        if self == Region::All {
            return 1.0;
        }
        let around = d.x.atan2(d.z).abs();
        let up = d.normalize_or(Vec3::Y).y;
        let line = UNDER_LINE + UNDER_RISE * smoothstep(1.55, 2.78, around);
        let under = |line: f32| {
            smoothstep(UNDER_FROM - 0.06, UNDER_FROM + 0.06, around)
                * (1.0 - smoothstep(line - 0.03, line + 0.03, up))
        };
        // (The loose hair begins a finger above where the gathered hair ends, and falls over
        // its roots: begun where the other ended, the scalp showed between them as a seam.)
        if self == Region::Under {
            under(line + UNDER_LAP)
        } else {
            1.0 - under(line)
        }
    }

    /// How many hairs a lock of the region's hanging hair has, against a full head's. The
    /// hair left loose under a half-up style is a thin sheet with nothing lying over it:
    /// thrown over a shoulder in full-sized locks it lay there as a few ribbons.
    fn lock(self) -> f32 {
        if self == Region::Under { 0.5 } else { 1.0 }
    }
}

/// Where the hair left loose under a half-up style begins, round the head from the front (rad:
/// right behind the ears), and the height of its upper edge there and how much higher it is
/// at the middle of the back (as the height of the unit direction from the head's center).
/// (gta-hair-sim's line began farther back and level with the ear, 1.92 rad and 0.12: the
/// loose hair came off the back of the head only, narrower than the head, with a hand of
/// combed hair between it and the ear. In the GTA VI stills it hangs from right behind the
/// ear, along a line from the ear's top up to the knot, and covers the back of the head from
/// ear to ear.)
const UNDER_FROM: f32 = 1.85;
const UNDER_LINE: f32 = 0.3;
const UNDER_RISE: f32 = 0.5;
const UNDER_LAP: f32 = 0.03;

/// The hairline, irregular as a real one is: hair-restoration surgeons rebuild a slow wander of
/// a few millimetres and a finer zigzag, slightly different on each side, because a smooth,
/// even line reads as a wig (Bernstein and Rassman, "Follicular Unit Hair Transplantation").
struct RaggedHairline {
    recession: f32,
    phases: [f32; 4],
}

impl RaggedHairline {
    fn new(seed: u64, recession: f32) -> Self {
        let mut r = Rng::new(seed ^ 0x4A1E);
        Self {
            recession,
            phases: std::array::from_fn(|_| r.f32() * std::f32::consts::TAU),
        }
    }

    /// Height of the hairline over the head's center (m) at `theta` around it (0 in front).
    fn at(&self, theta: f32) -> f32 {
        let p = self.phases;
        crate::mesh::hairline(theta, self.recession)
            + 0.002 * (theta * 4.0 + p[0]).sin()
            + 0.0012 * (theta * 9.0 + p[1]).sin()
            + 0.0007 * (theta * 37.0 + p[2]).sin()
            + 0.0004 * (theta * 71.0 + p[3]).sin()
    }

    /// How far inside the hairline the scalp at `d` (rest, from the head's center) is, m,
    /// measured across the line: where the line runs steeply round the head (down the temple,
    /// behind the ear) the height over it alone is up to twice that, and a band of fine hairs
    /// so many millimetres high was half as wide there as over the forehead.
    fn inside(&self, d: Vec3) -> f32 {
        const D: f32 = 0.03;
        let theta = d.x.atan2(d.z);
        let rise = crate::mesh::hairline(theta + D, self.recession)
            - crate::mesh::hairline(theta - D, self.recession);
        let slope = rise / (2.0 * D * d.x.hypot(d.z).max(0.03));
        (d.y - self.at(theta)) / (1.0 + slope * slope).sqrt()
    }
}

fn grow_scalp(
    a: &Appearance,
    skin: &SkinMesh,
    collider: &SkinCollider,
    lm: &Landmarks,
    rest: &Landmarks,
) -> Option<StrandSet> {
    match a.hair_style() {
        HairStyle::HalfUp => {
            let tie = Tie::new(skin, lm, rest, KNOT_TOWARD)?;
            let loose = grow_scalp_as(a, HairStyle::Long, Region::Under, skin, collider, lm, rest);
            let mut set =
                loose.unwrap_or_else(|| StrandSet::new(StrandKind::Scalp, long_points(a)));
            grow_gathered(&mut set, a, &tie, Region::Over, skin, collider, rest);
            grow_knot(&mut set, a, &tie, collider);
            (!set.points.is_empty()).then_some(set)
        }
        HairStyle::Ponytail => {
            let tie = Tie::new(skin, lm, rest, TAIL_TOWARD)?;
            let mut set = StrandSet::new(StrandKind::Scalp, long_points(a));
            (set.crimp, set.crimp_below) = (crimp(a.hair.curl), lm.head.y - 0.02);
            grow_tail(&mut set, a, &tie, collider);
            grow_gathered(&mut set, a, &tie, Region::All, skin, collider, rest);
            grow_band(&mut set, a, &tie, collider);
            Some(set)
        }
        style => grow_scalp_as(a, style, Region::All, skin, collider, lm, rest),
    }
}

/// Points along a hair of long hair: wavy hair needs more for its waves.
fn long_points(a: &Appearance) -> u32 {
    32 + (24.0 * a.hair.curl.clamp(0.0, 1.0)) as u32
}

/// Scalp hair of one `style` from one `region` of the scalp.
fn grow_scalp_as(
    a: &Appearance,
    style: HairStyle,
    region: Region,
    skin: &SkinMesh,
    collider: &SkinCollider,
    lm: &Landmarks,
    rest: &Landmarks,
) -> Option<StrandSet> {
    let k = a.hair.length.clamp(0.5, 1.5);
    let parted = matches!(style, HairStyle::Medium | HairStyle::Long) && region == Region::All;
    let g = match style {
        HairStyle::Bald => return None,
        HairStyle::Buzz => Groom {
            length: 0.006 * k,
            points: 5,
            density: 150.0,
            gravity: 0.0,
            loft: 0.0015,
            clump: 0.0,
            root_radius: 0.00007,
            bun: Vec3::ZERO,
            style,
            parted,
        },
        HairStyle::Short => Groom {
            length: 0.055 * k,
            // Curly hair needs the points for its turns.
            points: 10 + (12.0 * a.hair.curl.clamp(0.0, 1.0)) as u32,
            density: 130.0,
            gravity: 0.25,
            loft: 0.012,
            // Set short hair lies in defined pieces with gaps between (at 0.55 neighbouring
            // hairs fanned a centimetre apart at their tips: a frizz).
            clump: 0.8,
            root_radius: 0.00006,
            bun: Vec3::ZERO,
            style,
            parted,
        },
        HairStyle::Medium => Groom {
            length: 0.2 * k,
            // Wavy hair needs the points for its waves.
            points: 18 + (12.0 * a.hair.curl.clamp(0.0, 1.0)) as u32,
            density: BUNCHED_DENSITY * 170.0,
            gravity: 1.0,
            loft: 0.022,
            clump: 0.6,
            root_radius: BUNCHED_RADIUS,
            bun: Vec3::ZERO,
            style,
            parted,
        },
        // (The gathered styles grow their loose hair as long hair, a region at a time.)
        HairStyle::Long | HairStyle::HalfUp | HairStyle::Ponytail => Groom {
            length: 0.42 * k,
            points: long_points(a),
            density: BUNCHED_DENSITY * 190.0,
            gravity: 1.0,
            // (Standing off the scalp as much as a real head of long hair does: at 1.2 cm it
            // lay flat as a wig on the head.)
            loft: 0.018,
            clump: 0.75,
            root_radius: BUNCHED_RADIUS,
            bun: Vec3::ZERO,
            style,
            parted,
        },
        HairStyle::Bun => Groom {
            length: 0.3,
            points: 20,
            density: 130.0,
            gravity: 0.0,
            loft: 0.004,
            clump: 0.6,
            root_radius: 0.00006,
            bun: Vec3::ZERO,
            style,
            parted,
        },
    };
    let head = rest.head;
    let mut g = g;
    if style == HairStyle::Bun {
        g.bun = bun_seat(skin, head);
    }
    let recession = a.hair.recession.clamp(0.0, 1.0);
    let ragged = RaggedHairline::new(a.seed, recession);
    let sampler = Sampler::new(skin, Mask::Scalp, |rest, m| {
        // A receded hairline: thinner front and temples (and the crown at the far end).
        let d = rest - head;
        let theta = d.x.atan2(d.z);
        let line = ragged.at(theta);
        // A soft hairline: single hairs thin out over most of a centimetre (and grow finer,
        // below) before the full density.
        let edge = ((d.y - line) / 0.008).clamp(0.0, 1.0).powf(0.7);
        let crown = 1.0
            - recession
                * recession
                * 0.7
                * smooth_bump(Vec3::new(d.x, d.y - 0.1, d.z + 0.03).length(), 0.05);
        // Fuller beside the part: there the hair is seen from its roots, down between the
        // hairs, and an even cover showed the scalp through a thin comb of them.
        let part = if parted && d.z > PART_END_Z && d.y > 0.03 {
            1.0 + PART_FULLER * (1.0 - ((d.x - PART_X).abs() / 0.012).clamp(0.0, 1.0))
        } else {
            1.0
        };
        m * m * edge * crown * part * region.share(d)
    });
    let total = (sampler.total() * 1e4 * g.density) as usize;
    if total == 0 {
        return None;
    }
    let mut r = Rng::new(a.seed ^ 0x5CA1);
    let mut set = StrandSet::new(StrandKind::Scalp, g.points);
    if g.gravity > 0.5 {
        (set.crimp, set.crimp_below) = (crimp(a.hair.curl), lm.head.y - 0.02);
    }
    // Guides first: one per clump, grown in full; then the hairs that follow them.
    // Long hair gathers into fewer, bigger locks.
    let per_guide = if g.gravity > 0.5 {
        (HANGING_PER_GUIDE * BUNCHED_DENSITY * region.lock()) as usize
    } else {
        65
    };
    let guides_n = if g.clump > 0.0 {
        (total / per_guide).clamp(60, 1500)
    } else {
        0
    };
    let mut guides: Vec<(SkinPoint, Vec<Vec3>)> = Vec::with_capacity(guides_n);
    let mut gr = Rng::new(a.seed ^ 0x6D1E);
    let curl = a.hair.curl.clamp(0.0, 1.0);
    let coils = coils(curl);
    let grows = grows_across(&sampler, head, a.seed);
    // How each hanging guide waves, once the guides have gathered into hanks (below).
    let mut waving: Vec<Option<LockWave>> = Vec::with_capacity(guides_n);
    for _ in 0..guides_n {
        let Some(sp) = sampler.sample(&mut gr) else {
            break;
        };
        let inland = {
            let d = sp.rest - head;
            ((d.y - ragged.at(d.x.atan2(d.z))) / HAIRLINE_BAND).clamp(0.0, 1.0)
        };
        let mut pts = grow_hair(a, &g, sp, collider, lm, rest, &mut gr, 1.0, inland);
        let mut wave = None;
        if g.gravity > 0.5 {
            if !settle(&mut pts, sp, collider, lm, rest) {
                continue;
            }
            spread_in_front(&mut pts, sp, collider, lm, rest);
            let hank = strand_center(sp.rest, CHUNK_CELL) * 1000.0;
            let d = sp.rest - rest.head;
            if falls_front(d, hash01(sp.rest)) < 0.0 {
                // (Whole hanks further out or in, and the hair from higher on the head over
                // the hair from under it, as it is combed.)
                let over = ((d.y + 0.04) / 0.14).clamp(0.0, 1.0);
                let place = 0.15 + 0.85 * (0.55 * over + 0.45 * hash01(hank + Vec3::Z));
                let lean = hash01(hank + Vec3::X) * 2.0 - 1.0;
                let beside = NAPE_HALF + (FULL_BESIDE - NAPE_HALF) * long_cut(g.length);
                fill_out(
                    &mut pts,
                    fullness(curl),
                    (grows, beside),
                    place,
                    lean,
                    collider,
                    lm,
                );
            }
            // Hanging hair waves as whole hanks, shorter and deeper the curlier it is: the
            // locks of a hank (a chunk, below) wave together, in a plane of their own and out
            // of step with the hank beside them, so the hair falls in wavy pieces that part
            // from each other, as wavy hair does. (All in step and all toward and away from the
            // head, the hair was one corrugated sheet whose waves did not show from behind.)
            let around = (sp.rest - rest.head).x.atan2((sp.rest - rest.head).z);
            let phase = around * 1.5
                + (sp.rest.y - rest.head.y) * 20.0
                + gr.range(-0.9, 0.9) * (0.4 + LOCK_OUT_OF_STEP * fullness(curl))
                + (hash01(hank) - 0.5) * HANK_OUT_OF_STEP * curl.min(0.5) * 2.0;
            // (No shorter than eight points to a wave: fewer draws a zigzag.)
            let last = pts.len() - 1;
            let segment = g.length / last as f32;
            // (Wavy hair waves long and deep, as the cascade of gta-hair-sim does: 2 to 3 cm
            // either way about every 13 cm. At 7 cm long and under a centimetre deep the waves
            // of hair a third curly were a ripple that hung straight as a curtain from behind.)
            let wavelength = (0.2 - 0.2 * curl.min(0.5) - 0.52 * (curl - 0.5).max(0.0))
                .max(0.05)
                .max(8.0 * segment)
                * gr.range(0.9, 1.1);
            let waves = g.length / wavelength;
            // As steep as the curl (a wave's slope: 0.25 nearly straight, 1 a deep S), no
            // sharper than half a radian from one point to the next. The smoothing every
            // drawn hair gets flattens short waves, so the lock waves that much deeper.
            let turn = std::f32::consts::TAU / wavelength;
            let slope = (0.25 + 2.6 * curl.min(0.5) + 0.2 * (curl - 0.5).max(0.0))
                * gr.range(0.005, 0.011)
                / 0.008;
            let flattened = (0.5 + 0.5 * (turn * segment).cos()).powi(SMOOTH_PASSES as i32);
            let amp = (slope / turn).min(0.5 / (turn * turn * segment)) / flattened.max(0.4);
            // Toward and away from the head (which turns the lock's highlight) and sideways,
            // each hank its own mix.
            let out = (sp.p - lm.head).normalize_or(Vec3::Z);
            let side = out.cross(Vec3::Y).normalize_or(Vec3::X);
            let tilt =
                gr.range(-0.3, 0.3) + (hash01(hank + Vec3::Y) - 0.5) * 2.4 * curl.min(0.5) * 2.0;
            let dir = (out + side * tilt).normalize();
            wave = Some(LockWave {
                dir,
                out,
                amp,
                phase,
                waves,
            });
        }
        guides.push((sp, pts));
        waving.push(wave);
    }
    // A lock from the front of the part that settled low across the forehead (nothing holds it
    // back there) hangs over the face as a stray rope below the swept hair: leave it out, and
    // its hairs join the locks beside it.
    if g.gravity > 0.5 {
        let stays: Vec<bool> = guides
            .iter()
            .map(|(_, pts)| !pts.iter().skip(2).any(|p| over_forehead(*p, lm)))
            .collect();
        let mut stay = stays.iter();
        guides.retain(|_| *stay.next().unwrap());
        let mut stay = stays.iter();
        waving.retain(|_| *stay.next().unwrap());
    }
    // Hanging locks gather into chunks: each lock is drawn toward the mean shape of the locks
    // rooted near it (on its own side of the part), down from the crown and loosening a little
    // at the ends, so the hair falls in hanks with gaps between them.
    // (And on its own side of the shoulder: drawn toward locks that hang behind it, a lock in
    // front of the shoulder ended up between them, inside the body, and the body pushed its
    // hairs out wherever its skin was nearest, strewn over the chest toward the arm.)
    if g.gravity > 0.5 && CHUNK_GATHER > 0.0 {
        // Hanks of hair that waves draw to a point toward the hem (about where it will be:
        // the hem is cut once the locks have their shape, below).
        let full = fullness(curl);
        let hem = hemline(&guides, head).filter(|_| full > 0.0);
        let mut chunks: HashMap<([i32; 3], bool, bool), Vec<usize>> = HashMap::new();
        for (i, (sp, _)) in guides.iter().enumerate() {
            let d = sp.rest - head;
            let side = parted && d.z > PART_END_Z && d.x > PART_X;
            let front = falls_front(d, hash01(sp.rest)) > 0.0;
            let key = (strand_center(sp.rest, CHUNK_CELL) * 1000.0)
                .as_ivec3()
                .to_array();
            chunks.entry((key, side, front)).or_default().push(i);
        }
        for members in chunks.values().filter(|m| m.len() >= 2) {
            let n = guides[members[0]].1.len();
            let mut mean = vec![Vec3::ZERO; n];
            for &i in members {
                for (m, p) in mean.iter_mut().zip(&guides[i].1) {
                    *m += *p / members.len() as f32;
                }
            }
            for &i in members {
                let pts = &mut guides[i].1;
                let last = (pts.len() - 1).max(1);
                for (k, p) in pts.iter_mut().enumerate() {
                    let t = k as f32 / last as f32;
                    let w = ((CHUNK_GATHER + COIL_GATHERS * coils)
                        * smoothstep(0.1, 0.5, t)
                        * hangs_free(*p, lm)
                        * hank_end(t, hem.map(|hem| p.y - hem), full))
                    .min(0.95);
                    *p += (mean[k] - *p) * w;
                }
            }
        }
    }
    // Each lock then waves about where it hangs in its hank, the locks of a hank roughly in
    // step ([`LOCK_OUT_OF_STEP`]). (Waved before they gathered, locks out of step with their
    // hank were drawn back onto its mean shape, and a hank waved as one ribbon.)
    for ((_, pts), wave) in guides.iter_mut().zip(&waving) {
        if let Some(wave) = wave {
            let full = fullness(curl);
            wave.over(
                pts,
                g.length,
                |p| waves_free(p, full, region == Region::Under, lm),
                |p| full * (1.0 - hangs_free(p, lm)),
            );
        }
    }
    let guide_grid = GuideGrid::new(&guides);
    // How much of its full length a hanging lock has (see the locks below).
    // (A lock that would end on top of a shoulder keeps its full length and falls past it:
    // with every lock layered, three times as many hair ends lay on top of the shoulders,
    // 5,900 of one long-haired person's against 1,700; this leaves 4,500. Lengthening single
    // hairs that end there too kinked a thousand of them over the shoulder.)
    // (Less on shorter hair: a quarter off locks 20 cm long chopped the hem of a bob ragged.)
    let layered = LAYERED * ((g.length - 0.14) / 0.15).clamp(0.3, 1.0);
    let on_shoulder = |end: Vec3| {
        let end = end - lm.head;
        end.x.abs() > 0.05 && end.z.abs() < 0.07 && (-0.2..-0.09).contains(&end.y)
    };
    let hem = if g.gravity > 0.5 {
        hemline(&guides, head)
    } else {
        None
    };
    let layers: Vec<f32> = guides
        .iter()
        .map(|(sp, pts)| {
            let random = hash01(sp.rest * 1000.0 + Vec3::Y);
            let Some(hem) = hem else {
                return 1.0 - layered * random;
            };
            // The locks of a hank of long hair that waves end mostly together, so the hem
            // is cut in teeth a hank wide. (Not of hair to the shoulders: its sides, cut
            // higher, stood out as wings at the jaw and left the nape's locks hanging alone.)
            let hank = hash01(strand_center(sp.rest, CHUNK_CELL) * 1000.0 + Vec3::Y);
            let full = fullness(curl) * long_cut(g.length);
            let random = random + (hank - random) * HANKS_END_TOGETHER * full;
            let d = sp.rest - head;
            let aside = (d.x.atan2(-d.z).abs() / 1.22).min(1.0).powf(1.25);
            let level = hem
                + (HEM_SIDES + HEM_SIDES_FULL * full) * aside
                + HEM_LAYERS * (1.0 - HEM_LAYERS_FULL * full) * layered * random * g.length;
            let layer = reach_to(pts, level);
            if on_shoulder(along(pts, layer)) {
                // (No further than a hand under the hem: at its full length a lock from the
                // nape hung alone far below the rest.)
                reach_to(pts, level - 0.08)
            } else {
                layer
            }
        })
        .collect();
    // A hair takes its shape (and its motion) only from guides on its own side of the part:
    // a hair following a guide from across it is combed the other way, and the part zigzags
    // along the edges of the guides' patches instead of running straight.
    let part_side = |rest: Vec3| {
        let d = rest - head;
        (parted && d.z > PART_END_Z).then_some(d.x > PART_X)
    };
    // Long and medium hair moves: every hair with the guide nearest its root.
    let moves = g.gravity > 0.5 && !guides.is_empty();
    for _ in 0..total {
        let Some(sp) = sampler.sample(&mut r) else {
            break;
        };
        let side = part_side(sp.rest);
        let same_side = |g: &SkinPoint| side.is_none_or(|s| part_side(g.rest) != Some(!s));
        // Hairs at the hairline are short and fine (vellus), as on a real forehead.
        let d = sp.rest - head;
        let line = ragged.at(d.x.atan2(d.z));
        let fine = ((d.y - line) / 0.01).clamp(0.0, 1.0);
        // Hairs grow for different spans, so lengths vary (by a third on short hair, where it
        // breaks up the even pile of a fur hat; less on long hair, whose tips thin out).
        let spread = shortest(
            g.gravity > 0.5,
            fullness(curl),
            fullness(curl) * long_cut(g.length),
        );
        let mut scale = r.range(spread, 1.08) * (0.3 + 0.7 * fine);
        // Hanging hair from the sideburn in front of the ear would fall across the cheek: there
        // it stays short, as a real sideburn's fine hairs do under the long hair over them.
        let mut sideburn = 0.0;
        if g.gravity > 0.5 {
            let t = d.x.atan2(d.z).abs();
            let ramp = |a: f32, b: f32, x: f32| ((x - a) / (b - a)).clamp(0.0, 1.0);
            sideburn =
                ramp(0.85, 0.95, t) * (1.0 - ramp(1.2, 1.3, t)) * (1.0 - ramp(0.02, 0.035, d.y));
            scale *= 1.0 - 0.9 * sideburn;
        }
        // The sideburn's short hairs lie on the skin. (Lofted off it and held aside from the
        // face like the long hair over them, hairs three centimetres long were moved a
        // centimetre here and not there, and crumpled into a tuft in front of the ear: 180
        // hairs of a long groom.)
        let lies = sideburn > 0.5;
        let thin = 0.55 + 0.45 * fine;
        // A few hairs stray from the groom: flyaways.
        // (Not from the front hairline, where they would cross the forehead.)
        // (Nor from the front of hanging hair, where one falls across the face.)
        let at_front = fine < 1.0 || (d.z > 0.03 && d.y < 0.07) || (g.gravity > 0.5 && d.z > 0.0);
        // (A third as many on a short cut, and lifted a third as far (below): at a centimetre
        // off a cut four centimetres long they stood out of its outline all round, pins in a
        // cushion.)
        let short_cut = g.style == HairStyle::Short;
        let strays = if short_cut { 0.005 } else { 0.015 };
        let flyaway = g.points > 5 && !at_front && r.f32() < strays;
        // Hanging hair also holds short hairs, broken or growing back (hairs shed and regrow
        // all the time, a few percent of them at any length; 4% here), which stand a little off the
        // combed surface over the top and back: the fine halo real long hair shows against the
        // light, where a groom of only full-length hairs has the clean edge of a wig.
        let regrowing = g.gravity > 0.5
            && !flyaway
            && fine >= 1.0
            && d.y > 0.03
            && d.z < 0.03
            && r.f32() < 0.04;
        // (Not beside the part or at its back end: there the hair arcs up off the head before
        // it falls to its side, a short hair in it ends at the top of the arc, and with no
        // longer hair lying over it a few dozen stood bare against the sky, a tuft of wires.
        // Those stay full length.)
        let short = if regrowing { r.range(0.1, 0.4) } else { 1.0 };
        let broken = regrowing
            && !(parted && (d.x - PART_X).abs() < 0.06 && d.z > PART_END_Z - 0.04 && d.y > 0.07);
        if broken {
            scale *= short;
        }
        let inland = ((d.y - line) / HAIRLINE_BAND).clamp(0.0, 1.0);
        let mut pts = grow_hair(a, &g, sp, collider, lm, rest, &mut r, scale, inland);
        // No two hairs grow quite the same way (groomers' "crossover"): turned a little about
        // the scalp's normal, most at the hairline, where combed-back hair otherwise lines up
        // like the teeth of a comb.
        if g.points > 5 {
            let turn = Quat::from_axis_angle(sp.n, r.normal() * (0.06 + 0.16 * (1.0 - fine)));
            let root = pts[0];
            for p in pts.iter_mut().skip(1) {
                *p = root + turn * (*p - root);
            }
        }
        // The strand of hairs this one grows with (see the locks below).
        // (Curls coil in wider strands: a short curl coils about as wide as its strand, and
        // strands narrower than that (7 mm at half curl) left hairs a few millimetres apart
        // coiling out of step, tips a centimetre apart: wool, not curls.)
        let strand = strand_center(
            sp.rest,
            if g.gravity > 0.5 {
                0.004 + STRING_CELL * fullness(curl)
            } else {
                0.003 + 0.012 * curl
            },
        );
        let mut lock_tone = None;
        // Whether the hair strays from its lock ([`STRAYS`]).
        let mut loose = false;
        // How far out in its lock the hair is (0 on the guide .. 1 at the lock's edge).
        let mut lock_edge = 0.0;
        // Follow the nearest guide if it is close (a lone hair far from any guide stays free).
        let reach = if g.gravity > 0.5 { 0.025 } else { 0.012 };
        let near = |gi: &usize| (guides[*gi].0.p - sp.p).length() < reach;
        let lock = guide_grid
            .nearest(sp.p, &guides, |i| same_side(&guides[i].0))
            .filter(near);
        // Beside the part with only locks from across it near: left free, it would hang
        // unsettled across the forehead; one hair fewer doesn't show.
        if !flyaway
            && lock.is_none()
            && guide_grid
                .nearest(sp.p, &guides, |_| true)
                .is_some_and(|gi| near(&gi))
        {
            continue;
        }
        // Nor does a hanging hair at the front with no lock near: it would hang unsettled
        // over the face.
        if !flyaway && lock.is_none() && g.gravity > 0.5 && d.z > 0.03 {
            continue;
        }
        // A hanging hair with no lock of its own (a flyaway, or one far from any guide) still
        // hangs as the settled hair around it does. (In its own grown shape it stood
        // centimetres off the hair and ran out along the shoulder.)
        if g.gravity > 0.5 && (flyaway || lock.is_none()) {
            let last = pts.len() - 1;
            if let Some(gi) = guide_grid.nearest(sp.p, &guides, |i| same_side(&guides[i].0)) {
                let (gsp, gpts) = &guides[gi];
                let off = sp.p - gsp.p;
                // (No longer than that lock: alone below its end it trails as a thread.)
                let reach = scale.min(1.0) * layers[gi];
                for (k, p) in pts.iter_mut().enumerate() {
                    let center = along(gpts, k as f32 / last as f32 * reach);
                    *p = center + beside_lock(off, center, 1.0, lm);
                }
            } else {
                let jitter = hash01(sp.rest);
                let front = falls_front(d, jitter);
                lay_off_shoulder(&mut pts, front, jitter, |_| 0.003, collider, lm);
            }
        }
        if !flyaway && let Some(gi) = lock {
            let (gsp, gpts) = &guides[gi];
            let off = sp.p - gsp.p;
            // (Not at the front, where a hair out of its lock hangs over the face.)
            loose = g.gravity > 0.5 && fine >= 1.0 && d.z < 0.03 && r.f32() < STRAYS;
            let c = g.clump
                * r.range(if g.gravity > 0.5 { 0.8 } else { 0.6 }, 1.0)
                * if loose { 0.2 } else { 1.0 };
            // Within its lock, a hair gathers with the hairs rooted a few millimetres around it
            // into a strand of its own (MetaHuman's secondary clumps): one clump level makes
            // each lock a smooth sheet, and the strands give it the breakup of real hair. Some
            // hairs stay out of any strand, and strands gather more or less tightly.
            let to_strand = strand - sp.rest;
            let to_strand = to_strand - sp.n * to_strand.dot(sp.n);
            let tight = if r.f32() < 0.08 || loose {
                0.0
            } else {
                // (Short hair's strands gather more loosely, 0.3-0.5 at the tip in groomers'
                // practice: gathered tightly its tips meet in gelled spikes.)
                ((if g.gravity > 0.5 {
                    HANGING_STRANDS + (HANGING_STRINGS - HANGING_STRANDS) * fullness(curl)
                } else {
                    0.45
                }) * (0.7 + 0.6 * hash01(strand * 1000.0)))
                .min(0.92)
            };
            // What the hair shares with its strand, drawn by lot for the strand (0..1 each).
            let string = |k: f32| hash01(strand * 1000.0 + Vec3::splat(k));
            let as_one = if g.gravity > 0.5 && tight > 0.0 {
                STRING_AS_ONE * (fullness(curl) / 0.5).min(1.0)
            } else {
                0.0
            };
            // The hairs of a lock share most of its tone, and a strand some of its own.
            lock_tone = Some(0.6 * hash01(gsp.rest) + 0.4 * hash01(strand * 1000.0 + Vec3::X));
            lock_edge = (off.length() / 0.025).min(1.0);
            // Hanging locks differ: some gather to a point at their end and some stay loose,
            // and they end at different lengths, as hair cut in layers and worn a while does.
            // (Every lock alike, half gathered and all one length, the hair was an even sheet
            // down to one hemline.)
            let (pointed, layer) = if g.gravity > 0.5 {
                // (Most locks of hair that waves end in a point.)
                let pointed = hash01(gsp.rest * 1000.0 + Vec3::Z);
                (lock_point(pointed, fullness(curl)), layers[gi])
            } else {
                (0.0, 1.0)
            };
            // A shorter hair follows its lock only as far as it reaches.
            let reach = scale.min(1.0) * layer;
            let end = if g.gravity > 0.5 {
                let e = Vec3::new(r.normal(), r.normal() * 0.3, r.normal()) * 0.02;
                let shared = Vec3::new(string(41.0) - 0.5, 0.0, string(43.0) - 0.5) * 0.07;
                let e = e + (shared - e) * as_one;
                (e - sp.n * e.dot(sp.n) * 0.5) * (1.0 - 0.6 * pointed)
            } else {
                Vec3::ZERO
            };
            // The ends of a wavy lock turn out of the hair, each lock its own amount.
            let flick = if g.gravity > 0.5 {
                TIP_FLICK * fullness(curl) * (0.6 + 0.4 * hash01(gsp.rest * 1000.0 + Vec3::X))
            } else {
                0.0
            };
            let last = pts.len() - 1;
            for (k, p) in pts.iter_mut().enumerate() {
                let t = k as f32 / last as f32;
                // (Hanging hair gathers into its strand gently from the root: gathered at once,
                // the hairs over the top of the head crossed each other on their way to their
                // strands instead of lying side by side as combed.)
                let into_strand = if g.gravity > 0.5 {
                    smoothstep(0.0, 0.35, t)
                } else {
                    t.sqrt()
                };
                let own = off + to_strand * (tight * into_strand);
                // Hanging locks gather down their length but loosen again over the last
                // third: gathered all the way, every lock ended in one point, a paintbrush,
                // where real ends spread and thin out unevenly. Each hair's end strays its
                // own way a little (`end`).
                // (Gathered over the first half of the length and then held: locks a
                // centimetre or two wide down the hair, as wide as the gaps between them are
                // dark. Gathering all the way down, the upper half was one even sheet. Only a
                // pointed lock's end draws tighter.)
                let gather = if g.gravity > 0.5 {
                    (c * smoothstep(0.05, 0.5, t)
                        * (1.0 + 0.3 * pointed * smoothstep(0.5, 1.0, t))
                        * (1.0 - 0.5 * (1.0 - pointed) * smoothstep(0.6, 1.0, t)))
                    .min(0.95)
                } else {
                    c * t.powf(0.8)
                };
                let center = along(gpts, t * reach);
                let mut own = own * (1.0 - gather);
                if g.gravity > 0.5 {
                    own = beside_lock(own, center, 0.6, lm);
                }
                let out = (center - lm.head).with_y(0.0).normalize_or_zero();
                let follow = center
                    + own
                    + end * (smoothstep(0.7, 1.0, t) * g.length)
                    + out * (flick * smoothstep(0.7, 1.0, t).powi(2));
                // Hanging hair takes its lock's shape all along (its own wander would cross
                // its neighbors' and look like straw); short hair only toward the tip.
                let w = if g.gravity > 0.5 {
                    (0.97 + 0.03 * t).min(1.0)
                } else {
                    (c * 1.2 * t.sqrt()).min(1.0)
                };
                *p = *p + (follow - *p) * w;
            }
            // Each hanging hair also waves a little on its own (child waves), out of step with
            // its neighbors: following its lock exactly, every hair of a lock was a copy of
            // the next, and at the edge of the hair they stacked as parallel wires.
            if g.gravity > 0.5 && g.points > 5 {
                let last = pts.len() - 1;
                let axis = (pts[last] - pts[0]).normalize_or(Vec3::NEG_Y);
                let d = Vec3::new(r.normal(), r.normal(), r.normal());
                let dir = (d - axis * d.dot(axis)).normalize_or(Vec3::X);
                // (As long as the hair is: a hair a few centimetres long, broken or growing
                // back, with the waves of a full-length one was a zigzag of wire.)
                let own = len_of(&pts);
                let (further, oftener) = if loose {
                    (r.range(1.35, 2.25), r.range(1.05, 1.55))
                } else {
                    (1.0, 1.0)
                };
                let amp = CHILD_WAVE * further * r.range(0.6, 1.4) * (own / 0.15).min(1.0);
                let waves = 2.35
                    * oftener
                    * r.range(0.85, 1.2)
                    * (g.length / 0.45).max(0.5)
                    * (own / g.length).min(1.0);
                let phase = r.range(0.0, std::f32::consts::TAU);
                // The wave of its string ([`STRING_AS_ONE`]), which the string's hairs share
                // where they lie side by side: by how far down the hair a point is (m), not
                // by its share of the hair's own length, or a shorter hair of the string would
                // wave out of step with a longer one.
                let d = Vec3::new(string(17.0), string(19.0), string(23.0)) - 0.5;
                let string_dir = (d - axis * d.dot(axis)).normalize_or(Vec3::X);
                let string_amp = CHILD_WAVE
                    * (1.0 + STRING_WAVES * long_cut(g.length))
                    * (0.6 + 0.8 * string(29.0))
                    * (own / 0.15).min(1.0);
                let string_turns = 2.35 * (0.85 + 0.35 * string(31.0)) * (g.length / 0.45).max(0.5)
                    / g.length
                    * std::f32::consts::TAU;
                let string_phase = string(37.0) * std::f32::consts::TAU;
                let full = fullness(curl);
                for (k, p) in pts.iter_mut().enumerate() {
                    let t = k as f32 / last as f32;
                    // (Sooner on hair that waves: straight side by side to a fifth of the
                    // way down, the hairs of a lock under a knot were one smooth ribbon
                    // with one highlight across it.)
                    let env = smoothstep(0.1 - 0.07 * full, 0.45 - 0.25 * full, t)
                        * waves_free(*p, full, region == Region::Under, lm);
                    let alone = dir * (amp * (phase + t * waves * std::f32::consts::TAU).sin());
                    let with_string =
                        string_dir * (string_amp * (string_phase + t * own * string_turns).sin());
                    // (The strings of a hank cut to a hem meet again at their ends.)
                    let meet =
                        1.0 - STRINGS_MEET * full * long_cut(g.length) * smoothstep(0.7, 1.0, t);
                    *p += (alone + (with_string - alone) * as_one) * (env * meet);
                }
            }
        }
        if regrowing {
            // Standing off the hair over it, more toward the tip.
            let out = (sp.p - lm.head).normalize_or(Vec3::Y);
            // (Drawn either way, so the hairs after this one grow as they did.)
            let lift = r.range(0.003, 0.01) * if broken { 1.0 } else { 0.0 };
            let last = pts.len() - 1;
            for (k, p) in pts.iter_mut().enumerate() {
                let t = k as f32 / last as f32;
                *p += out * (lift * t * t);
            }
        }
        if flyaway {
            // Lifted off the hair and curving away, more toward the tip.
            let out = (sp.p - lm.head).normalize_or(Vec3::Y);
            let aside = Vec3::new(r.normal(), r.normal(), r.normal()) * 0.6;
            // (At a twentieth of the hair's length one stood two centimetres outside the
            // head's outline, a wire against the sky.)
            let lift =
                (r.range(0.003, 0.009) + g.length * 0.025) * if short_cut { 0.35 } else { 1.0 };
            let last = pts.len() - 1;
            for (k, p) in pts.iter_mut().enumerate() {
                let t = k as f32 / last as f32;
                *p += (out + aside) * (lift * t * t);
            }
        }
        // Curls: a helix around the hair, growing from the root (tight coils on short hair).
        // Hanging hair waves with its lock (above), so its own coil is small. Anything longer
        // than a buzz turns once per wavelength of its curl, as hair is graded by the size of
        // its curve (Loussouarn et al. 2007: waves centimetres long, coils under one), and with
        // at least eight points a turn: a coarser helix zigzags, and the zigzags of
        // neighboring hairs cross like straw (slightly wavy short hair had two turns on ten
        // points).
        // (Not on hanging hair, which waves with its lock and on its own above: a coil of a
        // couple of millimetres turning every eight points drew loops where the hair is seen
        // end-on, at the edge of the head against the sky, like a coiled wire.)
        if curl > 0.02 && g.points > 4 && g.gravity <= 0.5 {
            let hanging = g.gravity > 0.5;
            let mut radius = (0.002 + 0.01 * curl) * (g.length / 0.05).min(1.0);
            let mut turns = 2.0 + 10.0 * curl * (g.length / 0.2).min(2.0);
            if g.points > 5 {
                let wavelength = 0.12 - 0.108 * curl;
                turns = (len_of(&pts) / wavelength).min((g.points - 1) as f32 / 8.0);
            }
            if hanging {
                radius *= 0.3;
            }
            // The hairs of a strand curl in step, and so coil together into ringlets; each
            // hair curling its own way makes a frizz like fur (Houdini and MetaHuman grooms
            // share the curl's phase within a clump). Strands differ a little in size.
            let phase =
                hash01(strand * 1000.0 + Vec3::Z) * std::f32::consts::TAU + r.normal() * 0.25;
            radius *= 0.8 + 0.4 * hash01(strand * 1000.0 + Vec3::Y);
            let last = pts.len() - 1;
            let base = pts.clone();
            for k in 1..pts.len() {
                let t = k as f32 / last as f32;
                let dir = (base[k] - base[k - 1]).normalize_or(Vec3::NEG_Y);
                // (A frame that turns smoothly along the hair, and alike on neighboring hairs, so
                // a strand's hairs coil in step: an arbitrary one flipped from point to point and
                // zigzagged short curls into wool.)
                let side = if hanging || g.points > 5 {
                    dir.cross(base[k] - lm.head)
                        .normalize_or(dir.any_orthonormal_vector())
                } else {
                    dir.any_orthonormal_vector()
                };
                let up = dir.cross(side);
                let a = phase + t * turns * std::f32::consts::TAU;
                pts[k] += (side * a.cos() + up * a.sin()) * (radius * t.min(0.3) / 0.3);
            }
        }
        // Keep out of the skin (and off the face) after clumping and curls.
        let last = pts.len() - 1;
        let mut face_side = None;
        let jitter = hash01(sp.rest);
        let loft = loft_at(a, &g, d);
        // A hanging hair crossing the middle of the forehead low, below the swept hair, shows
        // alone against the skin as a stray line: leave it out (the hair above it covers). (The
        // narrow side's hair, swept away from the middle, stays.)
        let stray = |p: &Vec3| over_forehead(*p, lm) && (*p - lm.head).x.abs() < PART_X;
        if g.gravity > 0.5 && !flyaway && pts.iter().skip(3).any(stray) {
            continue;
        }
        let root = pts[0];
        let off_skin = |t: f32| {
            if lies {
                0.0008
            } else {
                0.0008 + loft * t.min(0.4) / 0.4 * 0.6 * tuck(&g, t)
            }
        };
        for (k, p) in pts.iter_mut().enumerate().skip(1) {
            let t = k as f32 / last as f32;
            if g.gravity > 0.5 && !lies {
                *p = keep_off_face(
                    keep_off_forehead(*p, jitter, lm),
                    &mut face_side,
                    jitter,
                    root,
                    lm,
                    FACE_TO_COLLAR,
                );
            }
            *p = collider.push_out(*p, off_skin(t));
        }
        // A point pushed out of the thin ear one way while its neighbours went the other way
        // spikes the hair out by centimetres: take it back to between them (inside the ear's
        // edge, it doesn't show).
        for k in 1..last {
            let mid = (pts[k - 1] + pts[k + 1]) * 0.5;
            if (pts[k] - mid).length() > 0.012 {
                pts[k] = mid;
            }
        }
        // Smoothed along its length, and kept out of the skin again: the pushes above move each
        // point on its own (out of the skin, up off the forehead, back from the face), and
        // where one point was moved and the next wasn't the hair kinked. Down a lock of long
        // hair the kinks read as wire bent at every point, and across the front of the crown,
        // where the forehead's floor lifts some points and not their neighbours, as a glittering
        // staircase.
        if g.points > 5 {
            for _ in 0..SMOOTH_PASSES {
                let before = pts.clone();
                for k in 2..last {
                    pts[k] = before[k] * 0.5 + (before[k - 1] + before[k + 1]) * 0.25;
                }
            }
            for (k, p) in pts.iter_mut().enumerate().skip(2) {
                let t = k as f32 / last as f32;
                *p = collider.push_out(*p, off_skin(t));
            }
        }
        // Coily hair hangs in ringlets: every hair of a hank winds about the hank's middle in
        // step with the others, by how far it has fallen (not by how far along it is: the
        // hairs of a hank are rooted centimetres apart and reach a height at different shares
        // of their length, and wound by those they crossed each other in a tangle). After the
        // smoothing, which would flatten the turns.
        if g.gravity > 0.5 && coils > 0.0 && !lies {
            let hank = lock.map_or(sp.rest, |gi| guides[gi].0.rest);
            let hank = strand_center(hank, CHUNK_CELL) * 1000.0;
            let lot = |k: f32| hash01(hank + Vec3::splat(k));
            let pitch = COIL_PITCH[0] + (COIL_PITCH[1] - COIL_PITCH[0]) * lot(3.0);
            let radius = (COIL_RADIUS[0] + (COIL_RADIUS[1] - COIL_RADIUS[0]) * lot(5.0))
                * coils
                * r.range(0.85, 1.15);
            let hand = if lot(7.0) < 0.5 { -1.0 } else { 1.0 };
            let phase = lot(11.0) * std::f32::consts::TAU
                + r.normal() * if loose || flyaway { 0.9 } else { 0.2 };
            let turned = lot(13.0) * std::f32::consts::TAU;
            let (e1, e2) = (
                Vec3::new(turned.cos(), 0.0, turned.sin()),
                Vec3::new(-turned.sin(), 0.0, turned.cos()),
            );
            for (k, p) in pts.iter_mut().enumerate().skip(2) {
                let t = k as f32 / last as f32;
                let env = smoothstep(0.08, 0.35, t)
                    * (COIL_ON_HEAD + (1.0 - COIL_ON_HEAD) * hangs_free(*p, lm));
                let a = phase + hand * (lm.head.y - p.y) / pitch * std::f32::consts::TAU;
                *p += (e1 * a.cos() + e2 * a.sin()) * (radius * env);
                *p = collider.push_out(*p, off_skin(t));
            }
        }
        // A hair rooted clear of the part and held off the face to the other side of it crosses
        // the forehead alone, from the hairline to the far temple: leave it out.
        let crosses = |p: &Vec3| {
            let q = *p - lm.head;
            q.z > 0.05
                && q.y > -0.02
                && (q.x - PART_X) * (d.x - PART_X) < 0.0
                && (q.x - PART_X).abs() > 0.02
        };
        // (Nor one rooted on the part that swings to one side and back across to the other.)
        let beside = |side: f32| {
            pts.iter().skip(3).any(|p| {
                let q = *p - lm.head;
                q.z > 0.05 && q.y > -0.02 && (q.x - PART_X) * side > 0.015
            })
        };
        if parted
            && g.gravity > 0.5
            && !flyaway
            && (((d.x - PART_X).abs() > 0.006 && pts.iter().skip(3).any(crosses))
                || (beside(1.0) && beside(-1.0)))
        {
            continue;
        }
        // (Nor one that still hangs down the forehead after all of the above, clear below
        // where swept hair lies: smoothing can pull a hair lifted to the hairline back down
        // between its root and an end by the brow.)
        let hangs_low = |p: &Vec3| over_forehead(*p, lm) && (*p - lm.head).y < 0.042;
        if g.gravity > 0.5 && !flyaway && !lies && pts.iter().skip(3).any(hangs_low) {
            continue;
        }
        // Short scalp hair is cut, so it keeps its width almost to the end and tapers only
        // over its last fifth. Fine hairs at the hairline and short hairs growing back taper
        // all along, as a hair that grows to its end does.
        let cut = if broken { 0.0 } else { 0.8 * fine };
        // Hanging locks show their own tone; short or slicked hair mixes across its clumps,
        // and tones shared by whole clumps read as stripes.
        let tone = lock_tone.map_or(r.f32(), |l| {
            let w = if g.gravity > 0.5 { 0.6 } else { 0.25 };
            w * l + (1.0 - w) * r.f32()
        });
        if g.gravity > 0.5 {
            // Hanging hair is drawn as bunched strands, which thin all the way down. (Single
            // hairs of one width that thinned all the way down left the lower half of long
            // hair see-through; the strands start wide enough to thin and still cover.)
            // Loose hairs and short ones growing back are finer.
            let wide = if loose || flyaway {
                r.range(0.52, 0.78)
            } else {
                r.range(1.0 - BUNCHED_VARIES, 1.0 + BUNCHED_VARIES)
            };
            let short = if broken { 0.6 } else { 1.0 };
            // (Long hair that waves is cut to its hem; loose hairs and short ones are not.)
            let blunt = if loose || flyaway || broken {
                0.0
            } else {
                fullness(curl) * long_cut(g.length)
            };
            set.push_bunched(
                &pts,
                g.root_radius * HAIR_WIDTH * thin * wide * short,
                tone,
                blunt,
            );
        } else {
            set.push_cut(
                &pts,
                g.root_radius * HAIR_WIDTH * thin,
                g.root_radius * HAIR_WIDTH * thin * if cut > 0.0 { 0.4 } else { 0.25 },
                tone,
                cut,
            );
        }
        // Fine hairline hairs are short, so they don't sit in their own root shadow.
        let n = set.attrs.len();
        for attr in &mut set.attrs[n - g.points as usize..] {
            attr[3] = 1.0 - fine;
            // Hanging locks part toward their tips, and the hair seen between them is
            // deeper in shadow: darken each lock's edge.
            if g.gravity > 0.5 {
                attr[0] = 1.0 - 0.25 * lock_edge * lock_edge * attr[2].sqrt();
            }
        }
        if moves {
            set.follow
                .push(guide_grid.follow(sp.p, &guides, |i| same_side(&guides[i].0)));
        }
    }
    if moves {
        set.guides = guides.into_iter().flat_map(|(_, pts)| pts).collect();
    }
    Some(set)
}

/// How far hair lies off the skin under a shirt (its cloth stands 3 to 5 mm off the skin), m.
const ON_SHIRT: f32 = 0.006;
/// And under a padded coat (11 to 13 mm thick), m.
const ON_COAT: f32 = 0.015;
/// The length from its root over which a hanging hair holds its own direction, m.
const STIFF_ROOT: f32 = 0.06;
/// Hair lies held on the head down to this far under the head's center (about the jaw), m.
const ON_HEAD_ABOVE: f32 = -0.11;
/// How much of its swing a lock that waves beside the head stands off it ([`LockWave`]).
const LIFTS_OFF_HEAD: f32 = 0.4;
/// How far above the head's center (m) hair behind the head begins to wave ([`waves_free`]).
const WAVES_FROM: f32 = 0.05;
/// Hair growing this far ahead of the head's center (about the ear) falls in front of the
/// shoulder, the rest behind it, m.
const FALLS_FRONT_Z: f32 = 0.005;
/// How far a lock in front of a shoulder drifts toward the chest while it is laid, m.
const FRONT_SPREAD: f32 = 0.04;
/// How far the settled locks in front of a shoulder are then set apart across the chest, the
/// hairline's furthest in, m.
const FRONT_ACROSS: f32 = 0.055;
/// How far the outermost of them lies out over the front of the shoulder, m.
const FRONT_OUT: f32 = 0.012;
/// A hanging guide is laid down its side of the shoulder from this far under the head's
/// center (under the ear), m.
const DRAPES_BELOW: f32 = -0.06;
/// How far hair on top of a shoulder slips toward its front or back each settling step, m.
const OFF_SHOULDER: f32 = 0.0015;

/// Hanging hair settled under gravity: the grown guide is a first guess (lifted off the head),
/// and a short simulation lets it fall and drape over the scalp, the ears and the shoulders the
/// way hair does, instead of standing out where the walk left it. The guide is a chain of
/// points with fixed lengths that resists bending (stiffer at the root, where hair leaves the
/// scalp at its own angle), collides with the skin, and keeps off the face. Hair has no room
/// to lie in the scalp, so each guide rests on a layer of its own: hair from the crown over the
/// hair from lower down, as it is combed.
fn settle(
    pts: &mut [Vec3],
    sp: SkinPoint,
    collider: &SkinCollider,
    lm: &Landmarks,
    rest: &Landmarks,
) -> bool {
    const STEPS: usize = 120;
    const ITERATIONS: usize = 4;
    // m per step²: how far gravity pulls each step.
    const GRAVITY: f32 = 0.0006;
    let n = pts.len();
    if n < 4 {
        return true;
    }
    let seg: Vec<f32> = pts.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    // How far along the hair each point is, m.
    let mut arc = vec![0.0f32; n];
    for k in 1..n {
        arc[k] = arc[k - 1] + seg[k - 1];
    }
    // How high the root sits on the head: higher roots lie on top.
    let d = sp.rest - rest.head;
    let layer = ((d.y + 0.04) / 0.14).clamp(0.0, 1.0);
    let lie = |k: usize| {
        let t = k as f32 / (n - 1) as f32;
        0.0008 + (0.0015 + 0.0065 * layer) * (t / 0.15).min(1.0)
    };
    let jitter = hash01(sp.rest);
    let mut face_side = Some(if d.x > PART_X { 1.0 } else { -1.0 });
    let front = falls_front(d, jitter);
    let spread = hash01(sp.rest + Vec3::X);
    lay_off_shoulder(pts, front, spread, lie, collider, lm);
    let mut prev = pts.to_vec();
    // Points resting on the skin hold there by friction, so combed hair stays combed where it
    // lies on the head and only what hangs free falls.
    let mut touching = vec![false; n];
    for _ in 0..STEPS {
        // Move, damped (hair in air settles quickly).
        // (On the head: hair lying on the shoulders held there the same way stayed where it
        // landed, laid out along the shoulder toward the arm, its ends flipped out sideways.)
        let moving = pts[2..].iter_mut().zip(&mut prev[2..]).zip(&touching[2..]);
        for ((p, last), touch) in moving {
            let held = *touch && p.y > lm.head.y + ON_HEAD_ABOVE;
            let (keep, pull) = if held { (0.2, 0.25) } else { (0.75, 1.0) };
            let v = (*p - *last) * keep;
            *last = *p;
            *p += v + Vec3::new(0.0, -GRAVITY * pull, 0.0);
        }
        for it in 0..ITERATIONS {
            // Bending: each point toward the middle of its neighbors (stiffer near the root).
            // (Over its first centimetres, whatever its length: stiff over its first quarter,
            // a 44 cm lock from the front hairline stood 11 cm out sideways before it fell,
            // and hung 6 cm clear of the temple like a jug's handle.)
            for k in 2..n - 1 {
                let stiff = 0.05 + 0.3 * (1.0 - arc[k] / STIFF_ROOT).max(0.0);
                let mid = (pts[k - 1] + pts[k + 1]) * 0.5;
                pts[k] += (mid - pts[k]) * stiff;
            }
            // Lengths: from the root out, so the root stays put.
            for k in 1..n {
                let dir = (pts[k] - pts[k - 1]).normalize_or(Vec3::NEG_Y);
                pts[k] = pts[k - 1] + dir * seg[k - 1];
            }
            // The skin (and the face kept clear, eased so the chain doesn't jump), once the
            // chain has its shape.
            if it + 1 < ITERATIONS {
                continue;
            }
            for k in 2..n {
                // Under the jaw hair falls and swings in toward the body, never out from it:
                // the ends of locks lying on the chest swung out around it toward the arms,
                // and stopped there, turned out sideways.
                if pts[k].y < lm.head.y + ON_HEAD_ABOVE {
                    let (now, was) = (pts[k].x - lm.head.x, prev[k].x - lm.head.x);
                    if now * was > 0.0 && now.abs() > was.abs() {
                        pts[k].x = prev[k].x;
                    }
                }
                let aside =
                    keep_off_face(pts[k], &mut face_side, jitter, pts[0], lm, FACE_TO_CHEST);
                let p = pts[k] + (aside - pts[k]) * 0.35;
                let mut out = collider.push_out(p, lie(k));
                touching[k] = (out - p).length_squared() > 0.0;
                // Under the jaw the body pushes hair up, forward or back, not outward: the
                // chest and the shoulder face a little outward all over, and pushed the way
                // they face, the ends of the locks lying on them crept out toward the arm
                // and curled up.
                let push = out - p;
                let up_or_along = Vec3::new(0.0, push.y, push.z);
                if touching[k]
                    && p.y < lm.head.y + ON_HEAD_ABOVE
                    && push.x * (p.x - lm.head.x) > 0.0
                    && up_or_along.length_squared() > 0.25 * push.length_squared()
                {
                    out = p + up_or_along * (push.length_squared() / up_or_along.length_squared());
                }
                // Hair that lands on top of a shoulder slips off it to the front or the back,
                // whichever it is nearer, and never along it: the shoulder slopes away to the
                // arm, so pushed out of it the way it faces, hair was laid along it toward
                // the arm and its ends fanned out sideways.
                if touching[k]
                    && out.y < lm.head.y + ON_HEAD_ABOVE
                    && let Some((i, _)) = collider.nearest(out)
                    && collider.skin.normals[i].y > 0.3
                {
                    out.x = p.x;
                    out.z += front * OFF_SHOULDER;
                }
                pts[k] = out;
            }
        }
    }
    // A guide that crumpled (caught between the face and the skin, or on the ear) is no guide:
    // its hair goes with the guides around it. (Left in its grown shape, which only starts
    // the settling, one from the front hairline hung 6 cm clear of the temple with its 150
    // hairs, like a jug's handle.)
    // (Nor is one whose end turns upward: hair settled under gravity has none.)
    let folds = pts.windows(3).any(|w| (w[1] - w[0]).dot(w[2] - w[1]) < 0.0);
    let rises = pts[n / 3..]
        .windows(2)
        .any(|w| w[1].y - w[0].y > 0.5 * w[1].distance(w[0]));
    !folds && !rises
}

/// Spreads a settled guide that hangs in front of a shoulder across the chest.
///
/// Settled one by one, with nothing but gravity and the body, every lock in front hangs
/// straight down from the side of the head: ten thousand hairs in a rope two centimetres wide
/// down each side of the chest, where real hair, which takes up room and is held by the hair
/// beside it and by the clothes it lies on, lies as a curtain a hand wide. So below the jaw
/// each lock moves across: the hair from the hairline toward the middle of the chest, the hair
/// from beside the ear a little out over the front of the shoulder, in the order they hang
/// beside the face, with some mixing. From there down it hangs as hair does: straight under
/// where the body last held it forward, and further forward only where the body is in the way.
fn spread_in_front(
    pts: &mut [Vec3],
    sp: SkinPoint,
    collider: &SkinCollider,
    lm: &Landmarks,
    rest: &Landmarks,
) {
    let d = sp.rest - rest.head;
    if falls_front(d, hash01(sp.rest)) < 0.0 {
        return;
    }
    let jaw = lm.head.y + ON_HEAD_ABOVE;
    let Some(start) = pts.iter().position(|p| p.y < jaw) else {
        return;
    };
    if start < 2 || pts[start].z < lm.head.z {
        return;
    }
    let lengths: Vec<f32> = pts.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let side = (pts[start].x - lm.head.x).signum();
    let order = smoothstep(FALLS_FRONT_Z, 0.09, d.z);
    let mixed = 0.7 * order + 0.3 * hash01(sp.rest + Vec3::X);
    let across = side * (FRONT_OUT - (FRONT_OUT + FRONT_ACROSS) * mixed);
    let layer = ((d.y + 0.04) / 0.14).clamp(0.0, 1.0);
    let clear = 0.0023 + 0.0065 * layer;
    let mut z = pts[start - 1].z;
    for p in pts.iter_mut().skip(start) {
        p.x += across * smoothstep(0.0, 0.07, jaw - p.y);
        p.z = z;
        for _ in 0..60 {
            if collider.push_out(*p, clear) == *p {
                break;
            }
            p.z += 0.002;
        }
        z = p.z;
    }
    // Smooth again (the body's steps), and each point back at its own distance along the hair.
    for _ in 0..2 {
        let before = pts.to_vec();
        for k in start..pts.len() - 1 {
            pts[k] = before[k] * 0.5 + (before[k - 1] + before[k + 1]) * 0.25;
        }
    }
    let path = pts.to_vec();
    let mut seg = start - 1;
    let mut left = 0.0;
    for k in start..pts.len() {
        left += lengths[k - 1];
        while seg + 2 < path.len() && left > path[seg + 1].distance(path[seg]) {
            left -= path[seg + 1].distance(path[seg]);
            seg += 1;
        }
        let dir = (path[seg + 1] - path[seg]).normalize_or(Vec3::NEG_Y);
        pts[k] = path[seg] + dir * left;
    }
}

/// Hair that waves takes up room: its locks do not nest, so behind the shoulders it hangs as
/// a body of hair, this deep at its ends and this wide from the middle of the back to its edge
/// (m, at full [`fullness`]), where straight hair lies on the back as a sheet as wide as it
/// leaves the head ([`NAPE_HALF`] either way). (The GTA VI stills' wavy hair is a mass from
/// shoulder to shoulder, as the cascade of gta-hair-sim is laid; ours, every lock settled
/// alone onto the back within 8 mm of it and never outward, hung down the spine as a tail
/// narrower than the neck.)
const FULL_DEPTH: f32 = 0.045;
const FULL_HALF: f32 = 0.14;
const NAPE_HALF: f32 = 0.07;
/// And this wide either way where it begins to fill out, beside the head (m), on long hair
/// ([`long_cut`]): hair that waves stands a finger off the head behind the ears. (The GTA VI
/// stills' half-up hair is a quarter wider than the head at the ears; ours was as wide as the
/// head there and only widened from the jaw down. Hair that ends at the jaw keeps
/// [`NAPE_HALF`]: wider beside the head, it stood out in wings.)
const FULL_BESIDE: f32 = 0.095;

/// How much (0..1) hair `length` m long is cut as long hair is: from about 20 cm.
fn long_cut(length: f32) -> f32 {
    smoothstep(0.17, 0.24, length)
}
/// It begins to fill out this far above the head's center (well above the ear, m), a lock over
/// this length from its root (m): by the jaw it is wider than the head and stands off the
/// neck. (Filling out from the jaw down, the hair of the half-up style had a waist: a strip
/// narrower than the head from the knot down the neck, with the ears bare beside it, that
/// only widened at the shoulders, where the GTA VI stills' covers the neck from the knot
/// down and widens all the way.)
const FULL_FROM: f32 = 0.08;
const FULL_ROOT: f32 = 0.08;
/// Its hanks draw together toward the hem, over this height above it (m), this much more
/// than further up, and this share of its locks that would end loose end in a point: wavy
/// hair ends in pointed pieces with gaps between, a toothed hem, where straight hair's ends
/// spread into a fringe. (The GTA VI stills' hem is teeth two or three centimetres apart;
/// ours, loosening to its ends like straight hair, was the soft edge of a fur.)
/// (Over four centimetres, not ten: drawing together a hand's width above the hem, the hanks
/// stood apart from there down, teeth eight centimetres long with the back showing between
/// them, where the stills' hair is closed down to teeth two or three centimetres long.)
const HANK_POINTS: f32 = 0.5;
const HANK_POINTS_OVER: f32 = 0.04;
const LOCK_POINTS: f32 = 0.7;

/// How far out of step with its hank a lock of hair that waves waves, rad either way at full
/// [`fullness`], on top of the little any lock is: the locks of a hank part at the crests and
/// each catches the light for itself, as strings of hair side by side. (All in step, a hank
/// was one ribbon three or four centimetres wide with one broad highlight across it, where
/// the GTA VI stills' hair is strings half a centimetre wide, each with its own.)
const LOCK_OUT_OF_STEP: f32 = 1.1;

/// The wave of one hanging lock: which way and how far (m) it swings, where in the wave it
/// starts (rad) and how many waves it has down its full length; and which way is `out` from
/// the head at its root.
struct LockWave {
    dir: Vec3,
    out: Vec3,
    amp: f32,
    phase: f32,
    waves: f32,
}

impl LockWave {
    /// Waves the lock `pts`, `length` m long at its full length, as much of the wave at a
    /// point as it hangs `free` there (0 held on the head .. 1).
    fn over(
        &self,
        pts: &mut [Vec3],
        length: f32,
        free: impl Fn(Vec3) -> f32,
        beside: impl Fn(Vec3) -> f32,
    ) {
        let last = pts.len() - 1;
        for (k, p) in pts.iter_mut().enumerate() {
            let t = k as f32 / last as f32;
            // (About where the lock settled, in and out by turns: with the wave's first
            // value taken off, a hank lay centimetres farther in or out than its neighbors
            // all the way down, and the hair shaded in soft blotches a hank wide.)
            let wave = (self.phase + t * self.waves * std::f32::consts::TAU).sin();
            // `beside` the head (0 clear of it .. 1) it waves sideways, along the head, and
            // away from the head only its outward half and [`LIFTS_OFF_HEAD`] of that: the
            // lock stands a little off the head by turns and comes back to it. (Standing
            // off its whole swing, two and a half centimetres, a lock from the back of the
            // head came out through the hair lying over it from the crown, hair by hair,
            // along a saw's edge.)
            let beside = beside(*p);
            let off = self.dir.dot(self.out);
            let lifted = LIFTS_OFF_HEAD * 0.5 * (1.0 + wave);
            let swing = (self.dir - self.out * off) * wave
                + self.out * (off * (wave + beside * (lifted - wave)));
            // (Coming in over the lock's first hand's width, however long it is: over
            // half its length, the locks from the nape, which the hem cuts to half of
            // theirs, ended before their waves were full, and the hair fanned out below
            // the shoulders as straight as a broom.)
            let begun = (t * length / 0.1).min(1.0);
            *p += swing * (self.amp * begun * free(*p));
        }
    }
}

/// How much more or less than along its length a hank draws together `t` of the way down
/// it, `above` the hem (m; none: hair without one), at `full` [`fullness`].
fn hank_end(t: f32, above: Option<f32>, full: f32) -> f32 {
    match above {
        Some(above) => 1.0 + HANK_POINTS * full * (1.0 - smoothstep(0.0, HANK_POINTS_OVER, above)),
        None => 1.0 - 0.3 * smoothstep(0.8, 1.0, t),
    }
}

/// How pointed (0 loose .. 1 a point) a lock ends that would end `loose` on straight hair.
fn lock_point(loose: f32, full: f32) -> f32 {
    loose + (1.0 - loose) * LOCK_POINTS * full
}
/// How far whole hanks of it lean to a side of their own by their ends, either way, m.
const FULL_LEANS: f32 = 0.035;
/// How far the ends of its locks turn out of the hair over their last third (m, the most.
/// gta-hair-sim's tip flick is 2.5 to 4 cm; with that, and the hair 7 cm deep and still
/// fanning out at its ends, it stood out behind the back like a broom).
const TIP_FLICK: f32 = 0.015;

/// How much of [`FULL_DEPTH`] hair of curl `curl` (0..1) fills: none straight, all of it from
/// just under half curly up, and most of it ([`FULL_WAVED`]) as soon as it waves at all.
/// (Filling out with its curl alone, hair that waves a little, a fifth curly, hung as
/// straight hair does: a strip narrower than the head with the ears bare beside it, ending
/// in a tail. The hair of the GTA VI stills waves no more than that and is a full body.)
fn fullness(curl: f32) -> f32 {
    let curl = curl.clamp(0.0, 1.0);
    smoothstep(0.1, 0.45, curl).max(FULL_WAVED * smoothstep(0.02, 0.2, curl))
}
const FULL_WAVED: f32 = 0.75;

/// Fills a settled lock that hangs behind the shoulders out into the body of the hair: from
/// well above the ear ([`FULL_FROM`]) down it fans out, as far across the hair's width
/// ([`FULL_HALF`]; `beside` the head, m, where it begins) as it left the head across the
/// width such hair `grows` over ([`grows_across`]), and `lean` (-1..1) of [`FULL_LEANS`] its
/// own way, and moves out from the neck's axis, `place` (0 against the back .. 1 outermost)
/// of the hair's depth ([`FULL_DEPTH`]). Both come in down to a hand and a half under the
/// jaw, to the shoulders, and from there the hair hangs down; beside the head and the neck a
/// lock only ever moves out, and not over its first centimetres from its root. `full` (0..1)
/// is how much of that the hair has.
fn fill_out(
    pts: &mut [Vec3],
    full: f32,
    (grows, beside): (f32, f32),
    place: f32,
    lean: f32,
    collider: &SkinCollider,
    lm: &Landmarks,
) {
    let top = lm.head.y + FULL_FROM;
    let jaw = lm.head.y + ON_HEAD_ABOVE;
    let Some(start) = pts.iter().position(|p| p.y < top) else {
        return;
    };
    if full <= 0.0 {
        return;
    }
    let across = ((pts[start].x - lm.head.x) / grows).clamp(-1.0, 1.0);
    let mut arc = 0.0;
    for k in 1..pts.len() {
        arc += pts[k].distance(pts[k - 1]);
        if k < start.max(2) {
            continue;
        }
        let p = &mut pts[k];
        let flare = smoothstep(0.0, top - jaw + 0.15, top - p.y);
        let grown = smoothstep(0.0, FULL_ROOT, arc);
        let half = beside + (FULL_HALF - beside) * flare;
        let x = lm.head.x + across * half + lean * FULL_LEANS * flare;
        // (Under the jaw a lock takes its place in the hair whichever way that is.)
        let outward = (x - p.x) * (p.x - lm.head.x) > 0.0;
        let share = if outward {
            grown
        } else {
            smoothstep(0.0, 0.08, jaw - p.y)
        };
        p.x += (x - p.x) * full * share;
        let out = Vec3::new(p.x - lm.head.x, 0.0, p.z - lm.head.z).normalize_or(Vec3::NEG_Z);
        *p += out * (FULL_DEPTH * place * full * flare * grown);
        *p = collider.push_out(*p, 0.004);
    }
}

/// How far to a side of the head's middle (m, the widest of them; [`NAPE_HALF`] at the most)
/// the hair grows that will hang behind the shoulders: across the whole back of the head, or,
/// in a style that gathers the upper hair, across the narrower lower back of it only.
fn grows_across(sampler: &Sampler, head: Vec3, seed: u64) -> f32 {
    let mut r = Rng::new(seed ^ 0xF177);
    let mut aside: Vec<f32> = (0..600)
        .filter_map(|_| sampler.sample(&mut r))
        .filter(|sp| falls_front(sp.rest - head, hash01(sp.rest)) < 0.0)
        .map(|sp| (sp.rest.x - head.x).abs())
        .collect();
    aside.sort_by(f32::total_cmp);
    match aside.len() {
        0 => NAPE_HALF,
        n => aside[(n - 1) * 19 / 20].clamp(0.03, NAPE_HALF),
    }
}

/// Hanging hair is cut to a hemline: the height (model space) that two in five of the locks
/// behind the shoulders hang below at their full length, which those are cut to; the rest end
/// above it, as layered hair does. (Every hair as long as the next, the hair from the nape
/// hung its roots' 15 cm lower than the hair from the crown, and the hair ended in a thin
/// tail. Cut where most locks reach, long hair ended at the shoulders and a bob at the ears:
/// the locks from the top of the head spend their length on the way down it.)
fn hemline(guides: &[(SkinPoint, Vec<Vec3>)], head: Vec3) -> Option<f32> {
    let mut ends: Vec<f32> = guides
        .iter()
        .filter(|(sp, _)| falls_front(sp.rest - head, hash01(sp.rest)) < 0.0)
        .filter_map(|(_, pts)| pts.last().map(|p| p.y))
        .collect();
    if ends.len() < 8 {
        return None;
    }
    ends.sort_by(f32::total_cmp);
    Some(ends[(ends.len() - 1) * 2 / 5])
}

/// The hem is this much higher at the sides and in front than at the middle of the back, m
/// (gta-hair-sim tapers its cascade to a V), and locks end up to this share of the hair's
/// length above it, as hair cut in layers does.
const HEM_SIDES: f32 = 0.05;
const HEM_LAYERS: f32 = 0.6;
/// On long hair that waves ([`fullness`]) the hem is this much higher again at the sides, a V as
/// that of the GTA VI stills, and its layers this share less deep: with its hanks ending
/// together ([`HANKS_END_TOGETHER`]) at any height in seven centimetres, the lowest of them
/// hung alone under the hem as spikes.
const HEM_SIDES_FULL: f32 = 0.04;
const HEM_LAYERS_FULL: f32 = 0.5;

/// How much of where a lock of long hair that waves ends in its layer ([`HEM_LAYERS`]) it shares
/// with its hank. (Each lock for itself, the hem was a fringe: lock ends at every height over
/// its last hand's width, none of them beside another.)
const HANKS_END_TOGETHER: f32 = 0.7;

/// The shortest a hair grows, as a share of the length of its hair: by a third less on short
/// hair, where it breaks up the even pile of a fur hat, a fifth on hanging hair, whose tips
/// thin out, and half of that on hanging hair at `full` [`fullness`]. (The hairs of a wavy
/// lock ending anywhere in its last fifth, ten centimetres of long hair, its hem was a haze
/// of single hairs with the back showing through, where the hair of the GTA VI stills is
/// as thick at its hem as above it and ends in solid points.)
/// And less again by [`SHORTEST_CUT`] on hair `cut` to a hem (long hair that waves): the hairs
/// of a lock cut at one length end within a finger's width of each other. (Ending anywhere
/// in the lock's last eighth, five centimetres of long hair, on top of its layers, hair
/// ended at every height over a hand's width at any place along the hem: a fringe that deep,
/// where the hem of the GTA VI stills is solid down to teeth two or three centimetres long.)
fn shortest(hanging: bool, full: f32, cut: f32) -> f32 {
    if hanging {
        0.78 + 0.11 * full + SHORTEST_CUT * cut
    } else {
        0.7
    }
}
const SHORTEST_CUT: f32 = 0.08;

/// How far along a lock (0 root .. 1 tip, as [`along`] counts) it first hangs below `level`.
fn reach_to(pts: &[Vec3], level: f32) -> f32 {
    let last = (pts.len() - 1).max(1) as f32;
    for k in 1..pts.len() {
        if pts[k].y < level {
            let f = (pts[k - 1].y - level) / (pts[k - 1].y - pts[k].y).max(1e-6);
            return ((k - 1) as f32 + f.clamp(0.0, 1.0)) / last;
        }
    }
    1.0
}

/// Which side of the shoulder hair rooted `d` from the head's center (rest space) falls on:
/// 1 in front of it, -1 behind. Hair growing ahead of the ear falls forward.
fn falls_front(d: Vec3, jitter: f32) -> f32 {
    if d.z > FALLS_FRONT_Z + (jitter - 0.5) * 0.024 {
        1.0
    } else {
        -1.0
    }
}

/// Lays the part of a hanging hair under the ears down its side of the shoulder (`front` 1 or
/// -1), `clear(k)` off the skin at its point `k`.
///
/// The grown guess follows the skin outward along the shoulder and down the raised arm of the
/// pose people are built in, and settling it left it there: with the arms down, a lock lying
/// out sideways on the shoulder. So under the ears it is laid again, straight down from where
/// it hangs, turning to its side of the shoulder only as far as the body is in the way (as
/// water would run), never outward along it. In front, where the locks are seen side by side
/// on the chest, each also drifts a little toward its middle (`random` 0..1 says how far):
/// all hanging from the same few centimetres beside the head, they lay on top of each other
/// in a rope.
fn lay_off_shoulder(
    pts: &mut [Vec3],
    front: f32,
    random: f32,
    clear: impl Fn(usize) -> f32,
    collider: &SkinCollider,
    lm: &Landmarks,
) {
    let Some(start) = pts.iter().position(|p| p.y < lm.head.y + DRAPES_BELOW) else {
        return;
    };
    // (Toward the chest only: a lock that drifted outward lay down on top of the shoulder.)
    let drift = if front > 0.0 {
        -(pts[start].x - lm.head.x).signum() * random * FRONT_SPREAD
    } else {
        0.0
    };
    let lengths: Vec<f32> = pts.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let mut laid = 0.0;
    for k in start.max(2)..pts.len() {
        let from = pts[k - 1];
        let seg = lengths[k - 1];
        // (From under the jaw: drifting from the ears, it crossed the cheek, was held back off
        // the face, and folded up beside it.)
        let mut aside = 0.0;
        if from.y < lm.head.y + ON_HEAD_ABOVE {
            aside = drift * (smoothstep(0.0, 0.15, laid + seg) - smoothstep(0.0, 0.15, laid));
            laid += seg;
        }
        for turn in 0..=6 {
            let a = turn as f32 * (std::f32::consts::FRAC_PI_2 / 6.0);
            let dir = Vec3::new(aside / seg.max(1e-6), -a.cos(), front * a.sin());
            let to = from + dir.normalize() * seg;
            pts[k] = collider.push_out(to, clear(k));
            if pts[k] == to {
                break;
            }
        }
    }
}

/// The guide whose root is nearest `p`, searching all of them.
fn nearest_guide(p: Vec3, guides: &[(SkinPoint, Vec<Vec3>)]) -> Option<usize> {
    guides
        .iter()
        .enumerate()
        .min_by(|a, b| {
            (a.1.0.p - p)
                .length_squared()
                .total_cmp(&(b.1.0.p - p).length_squared())
        })
        .map(|(i, _)| i)
}

/// The part of long hair: on the character's left, 2.5 cm off center.
pub(crate) const PART_X: f32 = 0.025;
/// The part runs back from the hairline to here (rest z from the head's center, m); behind it
/// the hair falls straight down.
const PART_END_Z: f32 = -0.03;

/// Hair that would hang in front of the face is moved aside to frame it: easing out over the
/// forehead (so a hair bends aside instead of jumping), then beside the eyes and cheeks and back
/// into the side curtain rather than in front of the face. A hair goes aside on one side
/// (`side`, kept from point to point, picked where it first needs moving if not given), so it
/// never jumps across; `jitter` (0..1) spreads the hairs that were moved so they don't line up.
/// Over the forehead hair stays up at the hairline (swept to the side along it, then down past
/// the temple): a lock lying across the brow reads as a band, not a fringe. For hair already
/// grown (lifting while growing would send it out sideways).
/// Whether `p` hangs in front of the forehead, below where swept hair lies on it (the floor of
/// `keep_off_forehead`).
fn over_forehead(p: Vec3, lm: &Landmarks) -> bool {
    let d = p - lm.head;
    d.z > 0.06 && d.x.abs() < 0.04 && d.y > -0.01 && d.y < 0.05
}

fn keep_off_forehead(p: Vec3, jitter: f32, lm: &Landmarks) -> Vec3 {
    let d = p - lm.head;
    let floor = 0.05 + 0.006 * jitter;
    if d.z > 0.06 && d.x.abs() < 0.06 && d.y > -0.01 && d.y < floor {
        let t = 1.0 - ((d.x.abs() - 0.045) / 0.015).clamp(0.0, 1.0);
        return Vec3::new(p.x, lm.head.y + d.y + (floor - d.y) * t, p.z);
    }
    p
}

fn keep_off_face(
    p: Vec3,
    side: &mut Option<f32>,
    jitter: f32,
    root: Vec3,
    lm: &Landmarks,
    down_to: f32,
) -> Vec3 {
    let d = p - lm.head;
    // In front of the ears, from the forehead down to `down_to` (fading out over 6 cm).
    if d.y > 0.06 || d.y < down_to || d.z < 0.025 {
        return p;
    }
    let t = ((0.06 - d.y) / 0.06).clamp(0.0, 1.0);
    let below = ((d.y - down_to) / 0.06).clamp(0.0, 1.0);
    let fade = t * t * (3.0 - 2.0 * t) * below;
    // (Beside the cheekbone, which is 65 to 70 mm from the middle of the face: at 83 to 97 the
    // hair beside the face hung two or three centimetres out from the temple, in the air.)
    let half = (0.072 + 0.012 * jitter) * fade;
    let s = *side.get_or_insert(if d.x < 0.0 { -1.0 } else { 1.0 });
    // Fading out over a centimetre beside the face: a point pulled back while its neighbours
    // just outside weren't kinked the hair into a spike (rungs of a ladder down the cheek).
    let near = ((half + 0.012 - d.x * s) / 0.012).clamp(0.0, 1.0);
    if near <= 0.0 {
        return p;
    }
    // Also back toward the ears, onto the side of the head.
    // (All the way down from the forehead, not only below the eyes: the head is narrower in
    // front, so hair held this far aside but still forward of the temple touched nothing.)
    // (Coming in over the hair's first three centimetres: hair rooted at the temple, a
    // centimetre forward of where the rest is taken back to, had its first points pressed
    // onto that line a millimetre apart, and came out as a crumpled tuft in front of the ear,
    // 180 hairs of it on a long groom.)
    let back = fade * near * smoothstep(0.0, 0.03, p.distance(root));
    let z = p.z.min(lm.head.z + 0.035 + 0.03 * jitter);
    let x = if d.x * s < half {
        lm.head.x + s * half
    } else {
        p.x
    };
    Vec3::new(x, p.y, p.z + (z - p.z) * back)
}

/// A lock is kept aside of the face while it is grown and settled down to here under the
/// head's center (the chest), m.
const FACE_TO_CHEST: f32 = -0.26;
/// And a hair of it only down to here (the collarbone): below the jaw its lock places it.
/// (Kept aside down to the chest as well, every hair in front of a shoulder was held 7 to 8 cm
/// out and back at the ear's depth, whatever its lock did: ten thousand hairs in a rope
/// 2 cm wide from the jaw to the chest.)
const FACE_TO_COLLAR: f32 = -0.17;

/// The band behind the hairline over which hair turns from growing back off the face to its
/// style's flow (m up the head).
const HAIRLINE_BAND: f32 = 0.02;

/// How freely hair hangs at `p` (0..1): over the head, down to the eyes, it lies combed on the
/// scalp and the hair under it; from the jaw down it hangs free. Waves, chunks and each
/// hair's own wander belong to the free lengths: on the head they lifted locks off it and
/// crossed the hairs.
fn hangs_free(p: Vec3, lm: &Landmarks) -> f32 {
    hangs_under(p.y - lm.head.y)
}

/// [`hangs_free`] at `above` (m) the head's center.
fn hangs_under(above: f32) -> f32 {
    1.0 - smoothstep(-0.08, 0.0, above)
}

/// How freely (0 not at all .. 1) hair at `p` waves, at `full` [`fullness`]. Hair that waves
/// does from where the back of the head stands upright, [`WAVES_FROM`] above the head's
/// center: it hangs beside the head there, not on it. Over the temples and the ears it lies
/// on the head, and waves as far as it hangs free; so does hair that is nearly straight.
/// (Waving only from the head's center down, complete at the jaw, the hair behind a half-up
/// knot hung its first twelve centimetres as straight slats, a sunlit board above the waves.)
/// Hair left `loose` under a knot has no hair lying over it, and waves from as high beside
/// the head as behind it. (Waving only behind the head, the loose hair behind the ear hung
/// to the jaw as a flat curtain.)
fn waves_free(p: Vec3, full: f32, loose: bool, lm: &Landmarks) -> f32 {
    waves_about(p - lm.head, full, loose)
}

/// [`waves_free`] at `d` from the head's center.
fn waves_about(d: Vec3, full: f32, loose: bool) -> f32 {
    let low = hangs_under(d.y);
    let high = 1.0 - smoothstep(WAVES_FROM - 0.07, WAVES_FROM, d.y);
    let behind = if loose {
        1.0
    } else {
        smoothstep(0.0, 0.04, -d.z)
    };
    low + (high - low) * behind * full
}

/// A hanging hair's place beside its lock at `center`, from the offset `own` it has there. A
/// hair rooted beyond its lock the way the lock falls keeps that offset all the way down, where
/// it points out of the hair: `share` of that part is taken off (a hair in the lock keeps some,
/// the hair's depth; a loose hair none, it has its own lift). Over the top of the head out is
/// away from the head's center, below it away from the neck's axis. (Kept, the farthest of them
/// hung up to two centimetres outside the hair's outline from the crown to the shoulder, a wire
/// beside the head.)
fn beside_lock(own: Vec3, center: Vec3, share: f32, lm: &Landmarks) -> Vec3 {
    let from_head = center - lm.head;
    let out = from_head.with_y(from_head.y.max(0.0)).normalize_or_zero();
    own - out * (own.dot(out).max(0.0) * share)
}

/// The length of a polyline.
fn len_of(pts: &[Vec3]) -> f32 {
    pts.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

/// A stable 0..1 value from a position (so a hair's guide pass and final pass agree).
/// How much of its style's length a hair at `d` (from the head's center, rest) has: short hair
/// is cut, not grown evenly, shorter over the sides and nape (graduated up to the weight at the
/// back of the head) and longest on top and at the front, as a barber's cut. Other styles are
/// even.
fn cut_length(g: &Groom, d: Vec3) -> f32 {
    if g.style != HairStyle::Short {
        return 1.0;
    }
    let top = smoothstep(-0.03, 0.08, d.y);
    (0.45 + 0.55 * top) * (1.0 + 0.1 * smoothstep(0.0, 0.08, d.z))
}

/// How far the hair at `d` (from the head's center, rest) stands off the scalp. Short hair is
/// set to a shape, full on top and close over the sides and nape, its surface wandering a
/// little over a few centimetres (curly hair has more volume); a constant height everywhere
/// reads as a helmet or a fur hat. Other styles stand off evenly.
fn loft_at(a: &Appearance, g: &Groom, d: Vec3) -> f32 {
    if g.style != HairStyle::Short {
        return g.loft;
    }
    let curl = a.hair.curl.clamp(0.0, 1.0);
    let top = smoothstep(-0.02, 0.09, d.y);
    let wander = 1.0
        + 0.1
            * ((d.x * 140.0 + 1.3).sin() * (d.z * 120.0 + 0.7).sin()
                + 0.5 * (d.y * 170.0 + 2.1).sin());
    g.loft * (1.0 + curl) * (0.3 + 0.7 * top) * wander
}

/// Short hair's tips tuck in under the hair beyond them, as shingles lie (the hair's surface
/// is its mid-lengths, not a pile of tips).
fn tuck(g: &Groom, t: f32) -> f32 {
    if g.style == HairStyle::Short {
        1.0 - 0.35 * smoothstep(0.7, 1.0, t)
    } else {
        1.0
    }
}

/// Where the strand of the hair rooted at `rest` gathers: the nearest of points jittered
/// about a grid of `cell` (so strands are irregular patches about a cell across).
fn strand_center(rest: Vec3, cell: f32) -> Vec3 {
    let c = (rest / cell).floor();
    let mut best = (f32::MAX, rest);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let k = c + Vec3::new(dx as f32, dy as f32, dz as f32);
                let jitter = Vec3::new(
                    hash01(k + Vec3::new(0.13, 0.0, 0.0)),
                    hash01(k + Vec3::new(0.0, 0.29, 0.0)),
                    hash01(k + Vec3::new(0.0, 0.0, 0.47)),
                );
                let q = (k + 0.15 + 0.7 * jitter) * cell;
                let d = q.distance_squared(rest);
                if d < best.0 {
                    best = (d, q);
                }
            }
        }
    }
    best.1
}

/// The point at `u` (0 root .. 1 tip) along a hair, between its points.
fn along(pts: &[Vec3], u: f32) -> Vec3 {
    let x = u.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
    let k = (x as usize).min(pts.len() - 2);
    pts[k].lerp(pts[k + 1], x - k as f32)
}

fn hash01(p: Vec3) -> f32 {
    ((p.x * 12.9898 + p.y * 78.233 + p.z * 37.719).sin() * 43758.547)
        .fract()
        .abs()
}

fn smooth_bump(d: f32, r: f32) -> f32 {
    let x = (1.0 - d / r).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Grow one hair from its root, following the style's flow, gravity and the head's shape.
#[allow(clippy::too_many_arguments)]
fn grow_hair(
    a: &Appearance,
    g: &Groom,
    sp: SkinPoint,
    collider: &SkinCollider,
    lm: &Landmarks,
    rest: &Landmarks,
    r: &mut Rng,
    length_scale: f32,
    inland: f32,
) -> Vec<Vec3> {
    let n = g.points as usize;
    let d = sp.rest - rest.head;
    let side = if d.x > PART_X { 1.0 } else { -1.0 };
    let crown = Vec3::new(0.012, 0.085, -0.055);
    let flow = match g.style {
        HairStyle::Buzz | HairStyle::Short => {
            // Away from the crown whorl, front hair swept back and toward the part's far side.
            let from_crown = Vec3::new(d.x - crown.x, 0.0, d.z - crown.z);
            let front = ((d.z - 0.0) / 0.06).clamp(0.0, 1.0);
            let sweep = Vec3::new(-0.6, 0.15, -1.0).normalize();
            // Over the sides and back the hair lies down the head.
            let down = ((0.07 - d.y) / 0.05).clamp(0.0, 1.0) * 0.8;
            from_crown.normalize_or(Vec3::NEG_Z) * (1.0 - front)
                + sweep * front
                + Vec3::NEG_Y * down
        }
        HairStyle::Medium | HairStyle::Long => {
            // Swept back from the face and away from the part at the front and over the top;
            // straight down behind the crown (the part ends there).
            let front = ((d.z - PART_END_Z) / 0.07).clamp(0.0, 1.0);
            // On the part's narrow side, hairline hair goes more to the side than back, so the
            // front of the part stays covered (the wide side would sweep across the forehead).
            let hairline = ((d.z - 0.02) / 0.04).clamp(0.0, 1.0) * f32::max(side, 0.0);
            let swept =
                Vec3::new(side * 0.9, -0.2, -0.65).lerp(Vec3::new(side, -0.3, -0.3), hairline);
            // At the hairline itself hair grows up and back, away from the face, before it
            // turns aside: growing along the hairline, its hairs lay across the bare forehead
            // below it like the teeth of a comb, and the line was drawn by tips, not roots.
            let at_line = (1.0 - inland) * ((d.z - 0.0) / 0.04).clamp(0.0, 1.0);
            let swept = swept.lerp(Vec3::new(side * 0.45, 0.3, -0.85), at_line);
            let down = Vec3::new(d.x * 3.0, -1.0, -0.35);
            // Sideburn hair, low in front of the ear, grows down, not back toward the ear.
            let sideburn = ((0.035 - d.y) / 0.03).clamp(0.0, 1.0);
            (swept * front + down * (1.0 - front)).lerp(Vec3::new(0.0, -1.0, -0.25), sideburn)
        }
        HairStyle::Bun => {
            // Pulled toward the bun at the back of the head.
            (g.bun - d).normalize_or(Vec3::NEG_Z)
        }
        HairStyle::Bald | HairStyle::HalfUp | HairStyle::Ponytail => Vec3::NEG_Y,
    };
    let len = g.length * length_scale * cut_length(g, d);
    let seg = len / (n - 1) as f32;
    let mut pts = Vec::with_capacity(n);
    pts.push(sp.p);
    // Out of the scalp at a low angle along the flow (long hair lies flatter, so a part stays
    // a thin line).
    // Next to the part, hair lifts off the scalp before falling over it, so the part stays
    // narrow instead of opening into a bare strip.
    let near_part = if g.parted {
        (1.0 - ((d.x - PART_X).abs() / 0.025)).clamp(0.0, 1.0)
            * ((d.y - 0.03) / 0.03).clamp(0.0, 1.0)
            // Not at the front hairline, where lifted hair would fall onto the forehead.
            * ((0.045 - d.z) / 0.035).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let curl = a.hair.curl.clamp(0.0, 1.0);
    // Long hair lifts off the crown a little before it falls (volume at the roots).
    let mut rise = if g.gravity > 0.5 { 0.26 } else { 0.24 } + 0.4 * near_part;
    let mut along = tangent(flow, sp.n);
    if matches!(g.style, HairStyle::Buzz | HairStyle::Short) {
        // Coily hair isn't combed flat: it stands up and points every way. Short hair that is
        // only wavy or curly is still combed and set (each hair pointing its own way made a
        // frizz like fur), lifting more on top, where a set cut has its volume.
        let coily = if g.style == HairStyle::Buzz {
            curl
        } else {
            smoothstep(0.6, 1.0, curl)
        };
        let any = tangent(Vec3::new(r.normal(), r.normal(), r.normal()), sp.n);
        along = (along * (1.0 - 0.85 * coily) + any * coily).normalize_or(along);
        rise += 0.5 * coily + 0.3 * (curl - coily) * smoothstep(-0.02, 0.09, d.y);
    }
    let mut dir = (along + sp.n * rise).normalize();
    let bun_center = lm.head + g.bun;
    // Hair is moved off the face toward the side it is combed to.
    let mut face_side = Some(side);
    let jitter = hash01(sp.rest);
    // Hanging hair wanders smoothly (a random walk of its direction) rather than kinking at
    // every point, which made long hair look frizzy.
    let mut drift = Vec3::ZERO;
    // How far this hair stands off the head (one value per hair: a new one at every point
    // pushed hanging hair in and out into a crimp).
    // (Short hair lies on its set shape: nearly the same height for every hair.)
    // (Hanging hair in a band of heights: from 0.4 the hairs lay at depths a centimetre apart,
    // and seen down the curve of the head the layers crossed each other like straw.)
    let lift = if g.style == HairStyle::Short {
        r.range(0.85, 1.0)
    } else if g.gravity > 0.5 {
        // (...and in the order of their roots: hair from the top of the head lies over hair
        // rooted lower, as it falls on a real head. Heights drawn at random wove the hairs
        // through each other, and the top of the head showed short pieces of many hairs, a
        // hatching, instead of long combed ones.)
        let layer = ((d.y + 0.04) / 0.14).clamp(0.0, 1.0);
        0.7 + 0.26 * layer + r.range(0.0, 0.04)
    } else {
        r.range(0.4, 1.0)
    };
    let loft = loft_at(a, g, d);
    for k in 1..n {
        let t = k as f32 / (n - 1) as f32;
        let p_prev = pts[k - 1];
        let next_dir;
        if g.style == HairStyle::Bun {
            // Along the scalp toward the bun, then wound around it.
            let to_bun = bun_center - p_prev;
            if to_bun.length() < 0.045 {
                let axis = Vec3::Z;
                let around = axis.cross(p_prev - bun_center).normalize_or(Vec3::X);
                next_dir = (around + (bun_center - p_prev).normalize_or(Vec3::Z) * 0.3).normalize();
            } else {
                next_dir = (dir * 0.6 + to_bun.normalize() * 0.4).normalize();
            }
        } else {
            // Gravity pulls down more as the hair leaves the scalp.
            let pull = Vec3::NEG_Y * (g.gravity * (0.15 + 0.6 * t));
            let kick = Vec3::new(r.normal(), r.normal(), r.normal());
            // (Short hair too: a new kick at every point zigzagged each hair, and a head of
            // zigzagging hairs reads as wool.)
            let wander = if g.gravity > 0.5 {
                drift = drift * 0.85 + kick * 0.012;
                drift
            } else if g.points > 5 {
                drift = drift * 0.8 + kick * 0.012;
                drift
            } else {
                kick * (0.015 + 0.025 * g.gravity)
            };
            next_dir = (dir + pull + flow.normalize_or(Vec3::NEG_Y) * 0.05 + wander).normalize();
        }
        let mut p = p_prev + next_dir * seg;
        if g.gravity > 0.5 {
            p = keep_off_face(p, &mut face_side, jitter, pts[0], lm, FACE_TO_CHEST);
        }
        let offset = 0.0008 + loft * (t / 0.4).min(1.0) * lift * tuck(g, t);
        p = collider.push_out(p, offset);
        // Hair that fell past the shoulders hangs straight on.
        dir = (p - p_prev).normalize_or(next_dir);
        pts.push(p);
    }
    pts
}

/// Where the knot of a half-up style sits, as a direction from the head's center (rest): on
/// the upper back of the crown, as gta-hair-sim's topknot does.
const KNOT_TOWARD: Vec3 = Vec3::new(0.0, 0.9, -0.43);
/// How far along the way to the tie the hairs of the hairline reach at least, and the share
/// of gathered hairs that are short ones growing back, standing a little off the rest.
const GATHERED_HAIRLINE: f32 = 0.45;
const GATHERED_SHORT: f32 = 0.03;
/// The band along a gathered style's hairline over which the hair comes to its full density
/// and its hairs to their full length and width (m), and the share of the hairs at its very
/// edge that are baby hairs: too short to reach the tie, they lie on the skin in curls of
/// their own. Without them the combed hair draws its hairline across the skin as a ruled
/// edge, as a wig's.
const GATHERED_EDGE: f32 = 0.013;
const GATHERED_BABY: f32 = 0.7;

/// Where gathered hair is tied (model space).
struct Tie {
    /// The scalp under the tie.
    seat: Vec3,
    /// Out of the head there, across the head, and back along it (orthonormal).
    up: Vec3,
    right: Vec3,
    back: Vec3,
}

impl Tie {
    /// The tie on the scalp where `toward` (from the head's center, rest) leaves the head.
    fn new(skin: &SkinMesh, lm: &Landmarks, rest: &Landmarks, toward: Vec3) -> Option<Self> {
        let toward = toward.normalize();
        let scalp = Mask::Scalp as usize;
        let (i, _) = skin
            .rest
            .iter()
            .enumerate()
            .filter(|(i, _)| skin.masks[i * MASKS + scalp] > 0.5)
            .map(|(i, r)| (i, (*r - rest.head).normalize_or(Vec3::NEG_Y).dot(toward)))
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        let seat = skin.positions[i];
        // (Between the skin's normal and the way out from the head's center: one vertex's
        // normal alone tips the whole knot with a bump of the skull.)
        let up = (skin.normals[i] + (seat - lm.head).normalize_or(Vec3::Y)).normalize_or(Vec3::Y);
        let right = (Vec3::X - up * up.x).normalize_or(Vec3::X);
        Some(Self {
            seat,
            up,
            right,
            back: up.cross(right),
        })
    }
}

/// `n` points evenly along the first `share` of the length of `path`.
fn resample(path: &[Vec3], share: f32, n: usize) -> Vec<Vec3> {
    let len = len_of(path) * share.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(n);
    let (mut k, mut walked) = (0, 0.0);
    for i in 0..n {
        let want = len * i as f32 / (n - 1).max(1) as f32;
        while k + 2 < path.len() && walked + (path[k + 1] - path[k]).length() < want {
            walked += (path[k + 1] - path[k]).length();
            k += 1;
        }
        let seg = (path[k + 1] - path[k]).length().max(1e-6);
        out.push(path[k].lerp(path[k + 1], ((want - walked) / seg).clamp(0.0, 1.0)));
    }
    out
}

/// A hair combed flat over the head from `root` to the tie: along the scalp toward it, a
/// little higher off the scalp the nearer it comes (the hair from farther off lies under it),
/// then up off the scalp and into the tie's middle, `enter` to the side of it.
fn comb_to(tie: &Tie, root: Vec3, enter: Vec3, collider: &SkinCollider) -> Vec<Vec3> {
    const STEP: f32 = 0.004;
    let edge = tie.seat + tie.up * 0.004 + enter;
    let core = tie.seat + tie.up * 0.021 + enter * 0.55;
    let from = (edge - root).length().max(STEP);
    let mut path = vec![root];
    let (mut p, mut n) = collider.lay(root, 0.0008);
    for _ in 0..(3.0 * from / STEP) as usize + 8 {
        let to = edge - p;
        let dist = to.length();
        if dist < 2.5 * STEP {
            break;
        }
        let u = 1.0 - dist / from;
        let loft = 0.0008 + 0.0042 * smoothstep(0.18, 0.92, u).powi(2);
        (p, n) = collider.lay(p + tangent(to, n) * STEP, loft);
        path.push(p);
    }
    path.push(edge);
    path.push(core);
    path
}

/// A baby hair of `n` points at `root`: a centimetre or two long, it starts the way the hair
/// is combed (`toward`) or off to a side of it, lies on the skin and curls.
fn baby_hair(
    toward: Vec3,
    root: Vec3,
    n: usize,
    collider: &SkinCollider,
    r: &mut Rng,
) -> Vec<Vec3> {
    let step = r.range(0.005, 0.018) / (n - 1) as f32;
    let lift = r.range(0.0004, 0.003);
    let (mut p, mut normal) = collider.lay(root, 0.0003);
    let turned = r.range(-1.0, 1.0) * r.range(0.4, 2.0);
    let mut dir = Quat::from_axis_angle(normal, turned) * tangent(toward - p, normal);
    // (Radians a metre: curls 6 to 20 mm across, either way.)
    let curl = r.range(-1.0, 1.0) / r.range(0.006, 0.02);
    let mut pts = vec![root];
    for k in 1..n {
        dir = Quat::from_axis_angle(normal, curl * step) * dir;
        let height = 0.0003 + lift * k as f32 / (n - 1) as f32;
        (p, normal) = collider.lay(p + tangent(dir, normal) * step, height);
        pts.push(p);
    }
    pts
}

/// Hair gathered sleek to a tie: every hair of `region` combed flat over the scalp from its
/// root into the tie, as gta-hair-sim lays the crown of its pulled-back styles. It holds its
/// shape: no guides, and it follows none of the set's.
fn grow_gathered(
    set: &mut StrandSet,
    a: &Appearance,
    tie: &Tie,
    region: Region,
    skin: &SkinMesh,
    collider: &SkinCollider,
    rest: &Landmarks,
) {
    let head = rest.head;
    let ragged = RaggedHairline::new(a.seed, a.hair.recession.clamp(0.0, 1.0));
    let sampler = Sampler::new(skin, Mask::Scalp, |rest, m| {
        let d = rest - head;
        let edge = (ragged.inside(d) / GATHERED_EDGE).clamp(0.0, 1.0);
        m * m * edge * region.share(d)
    });
    let total = (sampler.total() * 1e4 * BUNCHED_DENSITY * 190.0) as usize;
    let n = set.points_per as usize;
    let follows = !set.follow.is_empty();
    let mut r = Rng::new(a.seed ^ 0x71ED);
    for _ in 0..total {
        let Some(sp) = sampler.sample(&mut r) else {
            break;
        };
        let d = sp.rest - head;
        let fine = (ragged.inside(d) / GATHERED_EDGE).clamp(0.0, 1.0);
        if r.f32() < GATHERED_BABY * (1.0 - fine) {
            let pts = baby_hair(tie.seat, sp.p, n, collider, &mut r);
            let radius = BUNCHED_RADIUS * HAIR_WIDTH * r.range(0.22, 0.34);
            set.push_sleek(&pts, radius, r.f32(), 0.2, true);
            let at = set.attrs.len();
            for attr in &mut set.attrs[at - n..] {
                attr[3] = 1.0;
            }
            if follows {
                set.follow.push(Follow::NONE);
            }
            continue;
        }
        let aside = sp.p - tie.seat;
        let aside = (aside - tie.up * aside.dot(tie.up)).normalize_or(tie.right);
        let path = comb_to(tie, sp.p, aside * r.range(0.004, 0.016), collider);
        // The hairs of the hairline are short and fine and end on the way, and a few
        // everywhere are short ones growing back, which stand a little off the combed hair.
        let short = fine >= 1.0 && r.f32() < GATHERED_SHORT;
        let share = if short {
            r.range(0.15, 0.5)
        } else if fine < 1.0 {
            (GATHERED_HAIRLINE + (1.0 - GATHERED_HAIRLINE) * fine) * r.range(0.8, 1.0)
        } else {
            1.0
        };
        let mut pts = resample(&path, share, n);
        let last = n - 1;
        // No two hairs lie quite alike: each wanders a millimetre off its line.
        let side = (pts[last] - pts[0]).cross(sp.n).normalize_or(Vec3::X);
        let (wander, phase) = (r.range(0.0004, 0.0012), r.range(0.0, std::f32::consts::TAU));
        let lift = if short { r.range(0.002, 0.006) } else { 0.0 };
        for (k, p) in pts.iter_mut().enumerate().skip(1) {
            let t = k as f32 / last as f32;
            *p += side * (wander * (phase + t * 9.0).sin() * (t * 4.0).min(1.0))
                + sp.n * (lift * t * t);
        }
        for _ in 0..SMOOTH_PASSES {
            let before = pts.clone();
            for k in 1..last {
                pts[k] = before[k] * 0.5 + (before[k - 1] + before[k + 1]) * 0.25;
            }
        }
        for p in pts.iter_mut().skip(1) {
            *p = collider.push_out(*p, 0.0006);
        }
        // (Finer at the hairline than hanging hair's: lying back flat from the forehead, hairs
        // half as wide as the rest stood along it like the bristles of a brush.)
        let thin = 0.3 + 0.7 * fine;
        let wide = r.range(1.0 - BUNCHED_VARIES, 1.0 + BUNCHED_VARIES);
        let end = if share < 1.0 { 0.25 } else { 0.7 };
        let radius = BUNCHED_RADIUS * HAIR_WIDTH * thin * wide * if short { 0.6 } else { 1.0 };
        set.push_sleek(&pts, radius, r.f32(), end, true);
        let at = set.attrs.len();
        for attr in &mut set.attrs[at - n..] {
            attr[3] = 1.0 - fine;
        }
        if follows {
            set.follow.push(Follow::NONE);
        }
    }
}

/// How wide the rope of a half-up style's knot is at its thickest (its radius, m), the radius
/// of the ring it is coiled in, how many times it goes round and how many times it is twisted
/// on the way.
const KNOT_ROPE: f32 = 0.0125;
const KNOT_RING: f32 = 0.0205;
const KNOT_TURNS: f32 = 1.6;
const KNOT_TWISTS: f32 = 3.4;
/// The strands the rope is twisted of, the drawn strands of each, and the share of those
/// that end on the way and stand out of the knot.
const KNOT_PLIES: usize = 3;
const KNOT_PLY_HAIRS: usize = 1300;
const KNOT_ENDS: f32 = 0.08;

/// The middle line of the rope a knot is coiled of at `s` (0 where it comes up from the tie
/// .. 1 its tucked end), and the rope's radius there: out from the tie, once round it on the
/// head, then in over that first turn and down into the middle.
fn knot_rope(tie: &Tie, s: f32) -> (Vec3, f32) {
    use std::f32::consts::TAU;
    let around = 0.9 - s * KNOT_TURNS * TAU;
    let ring = 0.005 + (KNOT_RING - 0.005) * smoothstep(0.0, 0.1, s)
        - (KNOT_RING - 0.0055) * smoothstep(0.6, 0.97, s);
    let height = 0.006 + 0.006 * smoothstep(0.0, 0.1, s) + 0.015 * smoothstep(0.52, 0.84, s)
        - 0.009 * smoothstep(0.9, 1.0, s);
    let radius = KNOT_ROPE * (1.0 - 0.3 * s) * (0.6 + 0.4 * smoothstep(0.0, 0.08, s));
    let at = tie.seat
        + tie.up * height
        + tie.right * (around.cos() * ring)
        + tie.back * (around.sin() * ring * 0.93);
    (at, radius)
}

/// The knot gathered hair is wound into, on the tie: the hair twisted into a rope, the rope
/// coiled once round the tie and its end wound in over the coil and tucked down the middle,
/// as hair is put up by hand. It is lumpy, has a hollow on top, and hairs that end on the
/// way stand out of it.
///
/// (gta-hair-sim's topknot, a band and ribbons combed round a dome 9 cm wide, stood on the
/// head as wide as the head itself and as smooth as a turned bowl. The knot of the GTA VI
/// stills is under half the head's width.)
fn grow_knot(set: &mut StrandSet, a: &Appearance, tie: &Tie, collider: &SkinCollider) {
    use std::f32::consts::TAU;
    const SAMPLES: usize = 120;
    let n = set.points_per as usize;
    let follows = !set.follow.is_empty();
    let mut r = Rng::new(a.seed ^ 0xB0A7);
    let axis = |s: f32| tie.seat + tie.up * (knot_rope(tie, s).0 - tie.seat).dot(tie.up);
    // The rope's middle line, its radius and two directions across it (out from the knot's
    // axis, and the third) at each sample.
    let rope: Vec<(Vec3, f32, Vec3, Vec3)> = (0..=SAMPLES)
        .map(|k| {
            let s = k as f32 / SAMPLES as f32;
            let (at, radius) = knot_rope(tie, s);
            let along =
                (knot_rope(tie, s + 0.004).0 - knot_rope(tie, s - 0.004).0).normalize_or(tie.right);
            let out = at - axis(s);
            let out = (out - along * out.dot(along)).normalize_or(tie.up);
            (at, radius, out, along.cross(out))
        })
        .collect();
    for ply in 0..KNOT_PLIES {
        let ply_phase = ply as f32 / KNOT_PLIES as f32 * TAU;
        // (No two strands of a rope twisted by hand are as thick.)
        let ply_wide = r.range(0.85, 1.15);
        for _ in 0..KNOT_PLY_HAIRS {
            // Where in its strand the hair lies (most of the hair is drawn at the strand's
            // surface, where it shows), and how it wanders there.
            let deep = r.f32().powf(0.4);
            let turn = r.range(0.0, TAU);
            let swirl = r.range(-0.6, 0.6);
            let (wander, phase) = (r.range(0.0003, 0.0011), r.range(0.0, TAU));
            // A loop of it pulled loose somewhere.
            let loose = if r.f32() < 0.22 {
                r.range(0.001, 0.0045)
            } else {
                0.0
            };
            let (loose_at, loose_over) = (r.range(0.1, 0.95), r.range(0.04, 0.1));
            // A hair that ends on the way leaves the knot there and stands out of it, a few
            // of them far.
            let ends = r.f32() < KNOT_ENDS;
            let last = if ends {
                (r.range(0.2, 0.92) * SAMPLES as f32) as usize
            } else {
                SAMPLES
            };
            let mut path = Vec::with_capacity(last + 12);
            let mut shade = 1.0;
            for (k, (at, radius, out, third)) in rope.iter().enumerate().take(last + 1) {
                let s = k as f32 / SAMPLES as f32;
                let twist = ply_phase + s * KNOT_TWISTS * TAU;
                let own = turn + s * swirl * TAU;
                let (x, y) = (
                    0.38 * twist.cos() + 0.66 * ply_wide * deep * own.cos(),
                    0.38 * twist.sin() + 0.66 * ply_wide * deep * own.sin(),
                );
                let from_middle = (*out * x + *third * y) * *radius;
                let lifted = loose * (1.0 - ((s - loose_at) / loose_over).powi(2)).max(0.0);
                let p = *at
                    + from_middle
                    + from_middle.normalize_or(*out) * (lifted + wander * (phase + s * 23.0).sin())
                    + out.cross(*third) * (wander * (phase * 1.7 + s * 17.0).cos());
                path.push(p);
                if k == last / 2 {
                    shade = (x.hypot(y) / 1.06).clamp(0.0, 1.0);
                }
            }
            if ends {
                let far = r.f32() < 0.05;
                let reach = if far {
                    r.range(0.025, 0.055)
                } else {
                    r.range(0.004, 0.016)
                };
                let (at, _, out, third) = rope[last];
                let tip = path[last];
                let off = (tip - at).normalize_or(out);
                let along = out.cross(third);
                // (It was going the rope's way: it leaves it at a slant, not on end as a
                // pin in a cushion.)
                let mut dir = (along * r.range(0.8, 1.4)
                    + off * r.range(0.2, 0.9)
                    + (tip - axis(last as f32 / SAMPLES as f32)).normalize_or(out)
                        * r.range(0.0, 0.6))
                .normalize_or(off);
                // (A long end bends over under its own weight.)
                let droop = if far { r.range(10.0, 30.0) } else { 0.0 };
                let bend = Vec3::new(r.normal(), r.normal(), r.normal()) * 25.0;
                let step = reach / 10.0;
                let mut p = tip;
                for _ in 0..10 {
                    dir = (dir + (bend + Vec3::NEG_Y * droop) * step).normalize_or(dir);
                    p += dir * step;
                    path.push(p);
                }
                shade = 1.0;
            }
            let mut pts = resample(&path, 1.0, n);
            for p in &mut pts {
                *p = collider.push_out(*p, 0.002);
            }
            let wide = r.range(1.0 - BUNCHED_VARIES, 1.0 + BUNCHED_VARIES);
            let (thin, end) = if ends { (0.7, 0.15) } else { (1.0, 0.5) };
            set.push_sleek(
                &pts,
                BUNCHED_RADIUS * HAIR_WIDTH * wide * thin,
                r.f32(),
                end,
                false,
            );
            let at = set.attrs.len();
            for attr in &mut set.attrs[at - n..] {
                // (No root to sit in the shadow of; the knot's inside is dark.)
                attr[0] = 0.55 + 0.45 * shade;
                attr[3] = 1.0;
            }
            if follows {
                set.follow.push(Follow::NONE);
            }
        }
    }
}

/// Where a ponytail is tied, as a direction from the head's center (rest): high on the back
/// of the crown, a little lower than a topknot (gta-hair-sim's high ponytail).
const TAIL_TOWARD: Vec3 = Vec3::new(0.0, 0.84, -0.54);
/// Guides of a ponytail's tail (the simulation moves them) and its drawn strands.
const TAIL_GUIDES: usize = 48;
const TAIL_STRANDS: f32 = 30_000.0 * BUNCHED_DENSITY;

/// The tail of a ponytail: hair leaving the tie in a round bundle, arching up and back out of
/// it and falling behind the head, fanning out and waving as it goes (gta-hair-sim's curve:
/// 5 cm up and 9.5 cm back; two thirds of its fan, which spread the tail as wide as the
/// back). It moves: its guides are the set's.
fn grow_tail(set: &mut StrandSet, a: &Appearance, tie: &Tie, collider: &SkinCollider) {
    use std::f32::consts::{PI, TAU};
    let n = set.points_per as usize;
    let last = (n - 1) as f32;
    let length = 0.42 * a.hair.length.clamp(0.5, 1.5);
    let curl = a.hair.curl.clamp(0.0, 1.0);
    let from = tie.seat + tie.up * 0.02;
    let mut r = Rng::new(a.seed ^ 0x7A11);
    // A lock of the tail from where it leaves the tie (an angle round it and a distance
    // from its middle).
    let lock = |angle: f32, ring: f32, r: &mut Rng| -> Vec<Vec3> {
        let root = from + tie.right * (angle.cos() * ring) + tie.back * (angle.sin() * ring);
        let len = length * r.range(0.85, 1.1);
        let spread = r.range(0.012, 0.04) * ring / 0.018;
        let wave = (0.004 + 0.02 * curl) * r.range(0.7, 1.3);
        let phase = angle * 1.7 + r.range(-0.25, 0.25);
        let raw: Vec<Vec3> = (0..=40)
            .map(|k| {
                let t = k as f32 / 40.0;
                let turn = t * 2.1 * TAU + phase;
                let swell = smoothstep(0.2, 0.9, t);
                let p = root
                    + Vec3::new(
                        angle.cos() * spread * smoothstep(0.08, 0.85, t)
                            + turn.sin() * wave * swell,
                        0.052 * (t * PI * 0.72).sin() - len * t.powf(1.3),
                        -0.095 * t.powf(0.62) - 0.03 * angle.sin() * smoothstep(0.0, 0.7, t)
                            + turn.cos() * wave * 0.5 * swell,
                    );
                if k == 0 {
                    p
                } else {
                    collider.push_out(p, 0.008)
                }
            })
            .collect();
        resample(&raw, 1.0, n)
    };
    let mut guides: Vec<(SkinPoint, Vec<Vec3>)> = Vec::with_capacity(TAIL_GUIDES);
    for g in 0..TAIL_GUIDES {
        let angle = g as f32 * 2.399_963 + r.range(-0.1, 0.1);
        let ring = 0.017 * ((g as f32 + 0.5) / TAIL_GUIDES as f32).sqrt();
        let pts = lock(angle, ring, &mut r);
        let root = SkinPoint {
            p: pts[0],
            n: tie.up,
            rest: pts[0],
            mask: 1.0,
        };
        guides.push((root, pts));
    }
    let grid = GuideGrid::new(&guides);
    for _ in 0..TAIL_STRANDS as usize {
        let angle = r.range(0.0, TAU);
        let ring = 0.018 * r.f32().sqrt();
        let root = from + tie.right * (angle.cos() * ring) + tie.back * (angle.sin() * ring);
        let follow = grid.follow(root, &guides, |_| true);
        // The hair lies with the locks it moves with, as far from them as it is rooted and
        // farther toward its end, where the tail fans out.
        let loose = r.f32() < STRAYS;
        let own = r.range(0.75, 1.0);
        let off = {
            let mut at = Vec3::ZERO;
            for (g, w) in follow.guides.iter().zip(follow.weights) {
                if *g != u32::MAX {
                    at += guides[*g as usize].1[0] * w;
                }
            }
            root - at
        };
        let end =
            Vec3::new(r.normal(), r.normal() * 0.3, r.normal()) * if loose { 0.016 } else { 0.008 };
        let across = Vec3::new(r.normal(), 0.0, r.normal()).normalize_or(Vec3::X);
        let (wave, waves, phase) = (
            CHILD_WAVE * r.range(0.6, 1.4) * if loose { r.range(1.35, 2.25) } else { 1.0 },
            2.35 * r.range(0.85, 1.2),
            r.range(0.0, TAU),
        );
        let mut pts = Vec::with_capacity(n);
        for k in 0..n {
            let t = k as f32 / last;
            let mut center = Vec3::ZERO;
            for (g, w) in follow.guides.iter().zip(follow.weights) {
                if *g != u32::MAX {
                    center += along(&guides[*g as usize].1, t * own) * w;
                }
            }
            let p = center
                + off * (1.0 + 0.8 * smoothstep(0.1, 0.9, t))
                + end * smoothstep(0.5, 1.0, t)
                + across * (wave * smoothstep(0.1, 0.45, t) * (phase + t * waves * TAU).sin());
            pts.push(if k == 0 {
                p
            } else {
                collider.push_out(p, 0.004)
            });
        }
        let wide = if loose {
            r.range(0.52, 0.78)
        } else {
            r.range(1.0 - BUNCHED_VARIES, 1.0 + BUNCHED_VARIES)
        };
        set.push_bunched_from(
            &pts,
            BUNCHED_RADIUS * HAIR_WIDTH * wide,
            r.f32(),
            false,
            0.0,
        );
        let at = set.attrs.len();
        for attr in &mut set.attrs[at - n..] {
            // (No scalp at its start to sit in the shadow of.)
            attr[3] = 1.0;
        }
        set.follow.push(follow);
    }
    // (One tie: the simulation keeps its guides together.)
    set.tied = vec![1; guides.len()];
    set.guides = guides.into_iter().flat_map(|(_, pts)| pts).collect();
}

/// The band a ponytail is tied with: hair wrapped round the tail where it leaves the head
/// (gta-hair-sim's: 48 locks, about 4 cm across).
fn grow_band(set: &mut StrandSet, a: &Appearance, tie: &Tie, collider: &SkinCollider) {
    use std::f32::consts::TAU;
    const HAIRS: usize = 14;
    let n = set.points_per as usize;
    let last = (n - 1) as f32;
    let follows = !set.follow.is_empty();
    let center = tie.seat + tie.up * 0.014;
    let mut r = Rng::new(a.seed ^ 0xBA2D);
    for g in 0..48 {
        let start = g as f32 / 48.0 * TAU + r.range(-0.06, 0.06);
        let turns = r.range(1.1, 1.4);
        let h0 = r.range(-0.008, 0.010);
        let ring = r.range(0.019, 0.023);
        for _ in 0..HAIRS {
            let (out, up) = (r.normal() * 0.001, r.normal() * 0.0025);
            let pts: Vec<Vec3> = (0..n)
                .map(|k| {
                    let t = k as f32 / last;
                    let around = start + t * turns * TAU;
                    let radial = tie.right * around.cos() + tie.back * around.sin();
                    collider.push_out(
                        center + tie.up * (h0 + 0.004 * t + up) + radial * (ring + out),
                        0.002,
                    )
                })
                .collect();
            let wide = r.range(1.0 - BUNCHED_VARIES, 1.0 + BUNCHED_VARIES);
            set.push_sleek(
                &pts,
                BUNCHED_RADIUS * HAIR_WIDTH * wide,
                r.f32(),
                0.5,
                false,
            );
            let at = set.attrs.len();
            for attr in &mut set.attrs[at - n..] {
                attr[3] = 1.0;
            }
            if follows {
                set.follow.push(Follow::NONE);
            }
        }
    }
}

/// Where a bun sits (from the head's center, rest space): on the back of the skull, high on
/// the occiput, pinned against it as a real one is, not floating behind the head.
fn bun_seat(skin: &SkinMesh, head: Vec3) -> Vec3 {
    const HEIGHT: f32 = 0.05;
    let back = skin
        .rest
        .iter()
        .map(|r| *r - head)
        .filter(|d| d.x.abs() < 0.012 && (d.y - HEIGHT).abs() < 0.012 && d.z < 0.0)
        .map(|d| d.z)
        .fold(f32::MAX, f32::min);
    let back = if back == f32::MAX { -0.1 } else { back };
    Vec3::new(0.0, HEIGHT, back - 0.018)
}

/// A coarse grid of guide roots for nearest-guide lookups.
struct GuideGrid {
    cells: HashMap<[i32; 3], Vec<u32>>,
}

impl GuideGrid {
    const CELL: f32 = 0.02;

    fn new(guides: &[(SkinPoint, Vec<Vec3>)]) -> Self {
        let mut cells: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, (sp, _)) in guides.iter().enumerate() {
            cells.entry(Self::key(sp.p)).or_default().push(i as u32);
        }
        Self { cells }
    }

    fn key(p: Vec3) -> [i32; 3] {
        (p / Self::CELL).floor().as_ivec3().to_array()
    }

    /// The three guides nearest a root, weighted by closeness: a hair at a guide's root
    /// takes nearly all its motion, one between guides takes their average.
    fn follow(
        &self,
        p: Vec3,
        guides: &[(SkinPoint, Vec<Vec3>)],
        allowed: impl Fn(usize) -> bool,
    ) -> Follow {
        /// Within this distance of a root (m), the root's guide dominates.
        const NEAR: f32 = 0.004;
        let k = Self::key(p);
        let mut best = [(u32::MAX, f32::MAX); 3];
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = self.cells.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else {
                        continue;
                    };
                    for &i in list.iter().filter(|&&i| allowed(i as usize)) {
                        let d = (guides[i as usize].0.p - p).length_squared();
                        if d < best[2].1 {
                            best[2] = (i, d);
                            best.sort_by(|a, b| a.1.total_cmp(&b.1));
                        }
                    }
                }
            }
        }
        if best[0].0 == u32::MAX {
            return match nearest_guide(p, guides) {
                Some(i) => Follow {
                    guides: [i as u32, u32::MAX, u32::MAX],
                    weights: [1.0, 0.0, 0.0],
                },
                None => Follow::NONE,
            };
        }
        let w = best.map(|(i, d)| {
            if i == u32::MAX {
                0.0
            } else {
                1.0 / (d + NEAR * NEAR)
            }
        });
        let sum: f32 = w.iter().sum();
        Follow {
            guides: best.map(|(i, _)| i),
            weights: w.map(|w| w / sum),
        }
    }

    fn nearest(
        &self,
        p: Vec3,
        guides: &[(SkinPoint, Vec<Vec3>)],
        allowed: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let k = Self::key(p);
        let mut best: Option<(usize, f32)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = self.cells.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else {
                        continue;
                    };
                    for &i in list.iter().filter(|&&i| allowed(i as usize)) {
                        let d = (guides[i as usize].0.p - p).length_squared();
                        if best.is_none_or(|(_, b)| d < b) {
                            best = Some((i as usize, d));
                        }
                    }
                }
            }
        }
        best.map(|(i, _)| i)
    }
}

/// Occlusion of every point from the hair around it: a density grid (3 mm cells) of all
/// points, summed along the way out from the head center (light into a hairdo comes mostly
/// from outside it). `weight`: how much hair a point stands for, against the point counts the
/// densities below were set with (wavy hair has more points along the same hair).
fn occlude(set: &mut StrandSet, head: Vec3, weight: f32) {
    const CELL: f32 = 0.0025;
    let mut density: HashMap<[i32; 3], f32> = HashMap::new();
    let key = |p: Vec3| (p / CELL).floor().as_ivec3().to_array();
    for p in &set.points {
        let w = p[3] / 0.00005 * weight;
        *density.entry(key(Vec3::new(p[0], p[1], p[2]))).or_default() += w;
    }
    let per_cell = match set.kind {
        StrandKind::Scalp => 0.17,
        StrandKind::Beard => 0.15,
        _ => 0.05,
    };
    for (p, attr) in set.points.iter().zip(set.attrs.iter_mut()) {
        let p = Vec3::new(p[0], p[1], p[2]);
        let out = (p - head).normalize_or(Vec3::Y);
        let mut sum = 0.0;
        for step in 1..12 {
            let q = p + out * (CELL * step as f32);
            sum += density.get(&key(q)).copied().unwrap_or(0.0);
        }
        // Near the root the scalp itself shadows too.
        let t = attr[2];
        let root = 0.55 + 0.45 * ((t / 0.25).min(1.0)).max(attr[3]);
        // (Times the shade the strand was grown with: the gaps between locks.)
        attr[0] *= (-sum * per_cell).exp().max(0.08) * root;
    }
}

/// Grid cell of the hair shadow density (m). 3 mm, with the reach below, keeps the 6 cm march
/// of the 2.5 mm grid in a little over half the cells (long hair's grid was 28 MB at 2.5 mm).
const SHADOW_CELL: f32 = 0.003;
/// How far the shader marches toward a light (cells); the grid keeps this margin around the
/// hair.
pub const SHADOW_REACH: usize = 20;
/// Optical depth of one cell inside the skin (the body is opaque); the most a cell holds.
pub const BODY_TAU: f32 = 4.0;
/// Hair is more opaque than its fibers' bare cross-section: drawn hairs are still a little fewer
/// than real ones (see `HAIR_WIDTH`), and light crossing a fiber is mostly turned away.
const HAIR_OPACITY: f32 = 2.2;

/// How much hair and body fills the space around the hair: per 3 mm cell, the optical depth
/// of crossing its hair and of crossing its body, each as a share of [`BODY_TAU`] in a byte
/// (two bytes a cell, x fastest, then y, then z). Uploaded as a 3D texture; the strand shader
/// marches each light through both, the skin shader through the hair only (the skin shades
/// itself).
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowGrid {
    /// The grid's low corner (model space, m).
    pub lo: Vec3,
    pub cell: f32,
    pub dims: [u32; 3],
    pub density: Vec<u8>,
}

impl ShadowGrid {
    /// Where the grid sits, for the shaders: low corner and cell size, then cells along x, y,
    /// z (`GpuCharacter::hair_grid`).
    pub fn placement(&self) -> [[f32; 4]; 2] {
        let [x, y, z] = self.dims.map(|d| d as f32);
        [[self.lo.x, self.lo.y, self.lo.z, self.cell], [x, y, z, 0.0]]
    }

    /// Optical depth from `p` toward `dir` (unit), marched as the shader does (from a cell out,
    /// one cell a step, nearest cell).
    pub fn depth_toward(&self, p: Vec3, dir: Vec3) -> f32 {
        let mut tau = 0.0;
        for step in 1..=SHADOW_REACH {
            let q = (p + dir * (self.cell * step as f32) - self.lo) / self.cell;
            let c = q.floor();
            if c.cmplt(Vec3::ZERO).any() || c.cmpge(UVec3::from(self.dims).as_vec3()).any() {
                break;
            }
            let [x, y, z] = [c.x as usize, c.y as usize, c.z as usize];
            let [nx, ny, _] = self.dims.map(|d| d as usize);
            let at = 2 * (x + nx * (y + ny * z));
            tau += (self.density[at] as f32 + self.density[at + 1] as f32) / 255.0 * BODY_TAU;
        }
        tau
    }
}

/// The density of the scalp hair and beard (their fibers splatted into 3 mm cells) and of the
/// body (the skin as a 2 cm opaque shell), around the hair with a margin of the shader's reach.
/// `None` without hair that shades itself. Like the deep opacity maps of Unreal's grooms, but
/// one grid serves every light, in any direction.
pub fn shadow_grid(sets: &[StrandSet], skin: &SkinMesh) -> Option<ShadowGrid> {
    let casts = |s: &&StrandSet| matches!(s.kind, StrandKind::Scalp | StrandKind::Beard);
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for p in sets.iter().filter(casts).flat_map(|s| &s.points) {
        let p = Vec3::new(p[0], p[1], p[2]);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    if lo.x > hi.x {
        return None;
    }
    let margin = SHADOW_CELL * (SHADOW_REACH + 1) as f32;
    lo -= Vec3::splat(margin);
    hi += Vec3::splat(margin);
    let dims = ((hi - lo) / SHADOW_CELL).ceil().as_uvec3().max(UVec3::ONE);
    let [nx, ny, nz] = dims.to_array().map(|d| d as usize);
    let at = |c: [usize; 3]| c[0] + nx * (c[1] + ny * c[2]);
    let cell = |p: Vec3| -> Option<[usize; 3]> {
        let c = ((p - lo) / SHADOW_CELL).floor();
        (c.cmpge(Vec3::ZERO).all() && c.cmplt(dims.as_vec3()).all()).then_some([
            c.x as usize,
            c.y as usize,
            c.z as usize,
        ])
    };
    let mut density = vec![0.0f32; nx * ny * nz];
    let mut body = vec![false; nx * ny * nz];
    // Fibers: a hair of radius r crossing a cell along length l blocks about 2 r l of the
    // cell's face.
    let per_area = HAIR_OPACITY / (SHADOW_CELL * SHADOW_CELL);
    for set in sets.iter().filter(casts) {
        let n = set.points_per.max(1) as usize;
        for hair in set.points.chunks_exact(n) {
            for w in hair.windows(2) {
                let a = Vec3::new(w[0][0], w[0][1], w[0][2]);
                let b = Vec3::new(w[1][0], w[1][1], w[1][2]);
                let len = a.distance(b);
                let steps = (len / (SHADOW_CELL * 0.5)).ceil().max(1.0) as usize;
                let r = (w[0][3] + w[1][3]) * 0.5;
                let tau = 2.0 * r * (len / steps as f32) * per_area;
                for k in 0..steps {
                    let q = a.lerp(b, (k as f32 + 0.5) / steps as f32);
                    if let Some(c) = cell(q) {
                        density[at(c)] += tau;
                    }
                }
            }
        }
    }
    // The body: a shell under the skin, from a cell below it (roots sit just above) to 2 cm in,
    // over every triangle near the hair, sampled finer than the cells so it has no holes.
    let near = |p: Vec3| p.cmpge(lo).all() && p.cmple(hi).all();
    let mut shell = |p: Vec3, n: Vec3| {
        let mut depth = SHADOW_CELL;
        while depth <= 0.02 {
            if let Some(c) = cell(p - n * depth) {
                body[at(c)] = true;
            }
            depth += SHADOW_CELL * 0.5;
        }
    };
    for t in skin.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| i as usize);
        let (Some(pa), Some(pb), Some(pc)) = (
            skin.positions.get(a),
            skin.positions.get(b),
            skin.positions.get(c),
        ) else {
            continue;
        };
        if !(near(*pa) || near(*pb) || near(*pc)) {
            continue;
        }
        let n = (skin.normals[a] + skin.normals[b] + skin.normals[c]).normalize_or_zero();
        let edge = pa.distance(*pb).max(pb.distance(*pc)).max(pc.distance(*pa));
        let k = (edge / (SHADOW_CELL * 0.5)).ceil().max(1.0) as usize;
        for i in 0..=k {
            for j in 0..=k - i {
                let (u, v) = (i as f32 / k as f32, j as f32 / k as f32);
                shell(*pa + (*pb - *pa) * u + (*pc - *pa) * v, n);
            }
        }
    }
    Some(ShadowGrid {
        lo,
        cell: SHADOW_CELL,
        dims: dims.to_array(),
        density: density
            .into_iter()
            .zip(body)
            .flat_map(|(t, body)| {
                [
                    ((t / BODY_TAU).clamp(0.0, 1.0) * 255.0).round() as u8,
                    if body { 255 } else { 0 },
                ]
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rope of a knot goes once round the tie, lying on the head, and its end comes in
    /// over that turn and down the knot's middle: a knot under 8 cm wide with a hollow on
    /// top, where gta-hair-sim's dome was 9 cm and stood on a band wider still.
    #[test]
    fn a_knots_rope_goes_round_the_tie_and_ends_in_its_middle_over_the_first_turn() {
        let tie = Tie {
            seat: Vec3::new(0.0, 1.7, -0.05),
            up: Vec3::Y,
            right: Vec3::X,
            back: Vec3::NEG_Z,
        };
        let rope: Vec<(Vec3, f32)> = (0..=200)
            .map(|k| knot_rope(&tie, k as f32 / 200.0))
            .collect();
        let off = |p: Vec3| (p - tie.seat).with_y(0.0).length();
        let high = |p: Vec3| (p - tie.seat).y;
        // How far the knot reaches from the tie, and how far up.
        let reach = rope.iter().map(|(p, r)| off(*p) + r).fold(0.0, f32::max);
        let top = rope.iter().map(|(p, r)| high(*p) + r).fold(0.0, f32::max);
        assert!((0.028..0.04).contains(&reach), "reaches {reach} m");
        assert!((0.03..0.045).contains(&top), "stands {top} m");
        // Once round on the head: for three quarters of its first turn it lies on the scalp,
        // then climbs onto where it began.
        let angle = |p: Vec3| (p - tie.seat).z.atan2((p - tie.seat).x);
        let mut turned = 0.0;
        let mut first_turn = 0;
        for k in 1..rope.len() {
            let step = angle(rope[k].0) - angle(rope[k - 1].0);
            turned += (step + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            if first_turn == 0 && turned.abs() >= std::f32::consts::TAU {
                first_turn = k;
            }
        }
        assert!(
            (1.3..2.0).contains(&(turned.abs() / std::f32::consts::TAU)),
            "{turned} rad round"
        );
        assert!(first_turn > 0);
        for (p, r) in &rope[20..first_turn * 3 / 4] {
            assert!(high(*p) - r < 0.003, "the first turn lies on the head");
        }
        // Its end: inside the ring, above the first turn's middle, lower than the knot's top.
        let (end, end_r) = rope[200];
        assert!(off(end) < 0.5 * KNOT_RING, "ends {} m off", off(end));
        assert!(high(end) > high(rope[first_turn / 2].0) + 0.004);
        assert!(high(end) + end_r < top - 0.004, "no hollow on top");
        // And nowhere does the rope turn sharper than it is thick, as a kink would.
        for k in 1..rope.len() {
            assert!(rope[k].0.distance(rope[k - 1].0) < 0.004);
        }
    }

    #[test]
    fn hairs_blend_their_nearest_guides() {
        let guide = |x: f32| {
            let p = Vec3::new(x, 0.7, 0.0);
            (
                SkinPoint {
                    p,
                    n: Vec3::Y,
                    rest: p,
                    mask: 1.0,
                },
                vec![p],
            )
        };
        let guides = vec![guide(0.0), guide(0.01), guide(0.02), guide(0.2)];
        let grid = GuideGrid::new(&guides);
        // At a guide's root: nearly all of its motion.
        let at = grid.follow(Vec3::new(0.0, 0.7, 0.0), &guides, |_| true);
        assert_eq!(at.guides[0], 0);
        assert!(at.weights[0] > 0.7, "{at:?}");
        // Halfway between two guides: an even share of both, and the weights sum to 1.
        let mid = grid.follow(Vec3::new(0.005, 0.7, 0.0), &guides, |_| true);
        assert!((mid.weights[0] - mid.weights[1]).abs() < 1e-4, "{mid:?}");
        assert!((mid.weights.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        // Far from every guide but one: that one alone.
        let far = grid.follow(Vec3::new(0.3, 0.7, 0.0), &guides, |_| true);
        assert_eq!(far.guides[0], 3);
        assert!((far.weights[0] - 1.0).abs() < 1e-5, "{far:?}");
    }

    /// Triangles over an n × n grid of vertices (row-major).
    fn grid_triangles(n: u32) -> Vec<u32> {
        let mut out = Vec::new();
        for y in 0..n - 1 {
            for z in 0..n - 1 {
                let i = y * n + z;
                out.extend([i, i + 1, i + n, i + 1, i + n + 1, i + n]);
            }
        }
        out
    }

    fn wall() -> SkinMesh {
        // A patch of skin at x = 10 cm facing -X (toward the hair).
        SkinMesh {
            positions: (0..20)
                .flat_map(|y| {
                    (0..20).map(move |z| Vec3::new(0.1, y as f32 * 0.005, z as f32 * 0.005))
                })
                .collect(),
            normals: vec![-Vec3::X; 400],
            indices: grid_triangles(20),
            ..Default::default()
        }
    }

    #[test]
    fn hair_shades_the_hair_behind_it_and_the_body_shades_all() {
        // A 4 cm slab of vertical hairs (x 0..4 cm, z 0..4 cm), 1 mm apart, 10 cm long.
        let mut s = StrandSet::new(StrandKind::Scalp, 3);
        for i in 0..40 {
            for j in 0..40 {
                let (x, z) = (i as f32 * 0.001, j as f32 * 0.001);
                let pts = [0.0, 0.05, 0.1].map(|y| Vec3::new(x, y, z));
                s.push(&pts, 0.00005, 0.00005, 0.5);
            }
        }
        let grid = shadow_grid(&[s], &wall()).unwrap();
        let at = |x: f32| Vec3::new(x, 0.05, 0.02);
        // On the -X face, light from -X is barely dimmed; from +X it crosses the slab.
        let open = grid.depth_toward(at(0.0), -Vec3::X);
        let through = grid.depth_toward(at(0.0), Vec3::X);
        assert!(open < 0.1 && through > 2.0, "{open} {through}");
        // Deeper in, more hair lies toward -X; from above, little.
        assert!(grid.depth_toward(at(0.03), -Vec3::X) > grid.depth_toward(at(0.01), -Vec3::X));
        assert!(grid.depth_toward(Vec3::new(0.02, 0.098, 0.02), Vec3::Y) < 0.5);
        // Brows alone cast nothing.
        let mut brows = StrandSet::new(StrandKind::Brows, 3);
        brows.push(&[Vec3::ZERO, Vec3::X, Vec3::Y], 1.0, 0.0, 0.5);
        assert!(shadow_grid(&[brows], &wall()).is_none());
        // The shader marches the same reach and scale.
        let shader = include_str!("shaders/common.wgsl");
        assert!(shader.contains(&format!("const SHADOW_REACH: u32 = {SHADOW_REACH}u;")));
        assert!(shader.contains(&format!("const SHADOW_BODY_TAU: f32 = {BODY_TAU:?};")));
    }

    #[test]
    fn hair_near_the_body_is_shaded_by_it() {
        let mut s = StrandSet::new(StrandKind::Scalp, 2);
        s.push(
            &[Vec3::new(0.09, 0.05, 0.05), Vec3::new(0.09, 0.06, 0.05)],
            0.00005,
            0.00005,
            0.5,
        );
        let grid = shadow_grid(&[s], &wall()).unwrap();
        let p = Vec3::new(0.09, 0.055, 0.05);
        // Light from +X is behind the skin; from -X open.
        assert!(grid.depth_toward(p, Vec3::X) > 4.0);
        assert!(grid.depth_toward(p, -Vec3::X) < 0.1);
    }

    #[test]
    fn wavy_hair_is_crimped_straight_hair_is_not_and_ringlets_less() {
        assert_eq!(crimp(0.0), 0.0);
        assert_eq!(crimp(0.1), 0.0);
        assert!((crimp(0.35) - CRIMP).abs() < 1e-6);
        assert!((crimp(0.5) - CRIMP).abs() < 1e-6);
        assert!(crimp(0.9) < 0.5 * CRIMP && crimp(0.9) > 0.0);
    }

    #[test]
    fn only_hair_that_waves_fills_out() {
        assert_eq!(fullness(0.0), 0.0);
        // Hair that waves a little has most of the body of hair that waves a lot.
        assert!(fullness(0.1) > 0.25 && fullness(0.1) < 0.5);
        assert!((fullness(0.2) - FULL_WAVED).abs() < 1e-6);
        for c in 0..100 {
            let (a, b) = (fullness(c as f32 / 100.0), fullness((c + 1) as f32 / 100.0));
            assert!(b >= a && b - a < 0.08, "{a} to {b} at {c}%");
        }
        assert!(fullness(0.35) > FULL_WAVED && fullness(0.35) < 1.0);
        assert_eq!(fullness(0.5), 1.0);
        assert_eq!(fullness(1.0), 1.0);
    }

    #[test]
    fn hair_that_waves_draws_to_points_at_its_hem() {
        // A hank of it draws together the more the nearer the hem, and not above it.
        let full = fullness(0.35);
        assert_eq!(hank_end(0.5, Some(HANK_POINTS_OVER + 0.05), full), 1.0);
        let near = Some(0.5 * HANK_POINTS_OVER);
        assert!(hank_end(0.9, near, full) > 1.1);
        assert!(hank_end(1.0, Some(0.0), full) > hank_end(0.9, near, full));
        assert!(hank_end(1.0, Some(-0.03), full) > 1.3);
        // Hair with a hem that doesn't wave holds as along its length; hair without one
        // loosens by its end.
        assert_eq!(hank_end(1.0, Some(0.0), 0.0), 1.0);
        assert!(hank_end(1.0, None, full) < 0.75);
        assert_eq!(hank_end(0.7, None, full), 1.0);
        // Its loose locks end mostly in points; straight hair's stay as they were.
        assert!(lock_point(0.0, full) > 0.5 && lock_point(0.0, full) < 0.75);
        assert_eq!(lock_point(1.0, full), 1.0);
        assert_eq!(lock_point(0.3, 0.0), 0.3);
    }

    #[test]
    fn a_lock_waves_about_where_it_hangs_and_parts_from_one_out_of_step() {
        let lock: Vec<Vec3> = (0..=40)
            .map(|k| Vec3::new(0.0, -0.01 * k as f32, 0.0))
            .collect();
        let wave = |phase| LockWave {
            dir: Vec3::X,
            out: Vec3::X,
            amp: 0.02,
            phase,
            waves: 3.0,
        };
        let (mut a, mut b) = (lock.clone(), lock.clone());
        wave(0.0).over(&mut a, 0.4, |_| 1.0, |_| 0.0);
        wave(1.0).over(&mut b, 0.4, |_| 1.0, |_| 0.0);
        // Beside the head it swings outward only, and less far; sideways as it does.
        let mut on_head = lock.clone();
        wave(0.0).over(&mut on_head, 0.4, |_| 1.0, |_| 1.0);
        assert!(on_head.iter().all(|p| p.x >= 0.0));
        let out = on_head.iter().map(|p| p.x).fold(0.0, f32::max);
        assert!(
            (out - 0.02 * LIFTS_OFF_HEAD).abs() < 0.001,
            "stands {out} m off the head"
        );
        let mut along = lock.clone();
        LockWave {
            out: Vec3::Z,
            ..wave(0.0)
        }
        .over(&mut along, 0.4, |_| 1.0, |_| 1.0);
        assert_eq!(along, a);
        // It swings its full width either way, coming in over the first hand from its root.
        assert_eq!(a[0], lock[0]);
        assert!(a[2].x.abs() < 0.005, "{} m at 2 cm", a[2].x);
        let swing = a.iter().map(|p| p.x.abs()).fold(0.0, f32::max);
        assert!((swing - 0.02).abs() < 0.002, "swings {swing} m");
        assert!(a.iter().zip(&lock).all(|(p, was)| p.y == was.y));
        // A lock a radian out of step with it is its swing away where they part most.
        let apart = a
            .iter()
            .zip(&b)
            .map(|(p, q)| (p.x - q.x).abs())
            .fold(0.0, f32::max);
        assert!(apart > 0.015 && apart < 0.025, "{apart} m apart");
        // Held on the head a lock does not wave.
        let mut held = lock.clone();
        wave(0.0).over(&mut held, 0.4, |_| 0.0, |_| 1.0);
        assert_eq!(held, lock);
    }

    #[test]
    fn hair_behind_the_head_waves_from_above_its_center() {
        let full = fullness(0.5);
        // Not on the upper back of the head, where it lies on it; all of it by 2 cm under
        // the center, where hair beside the face has only begun.
        assert_eq!(
            waves_about(Vec3::new(0.0, WAVES_FROM, -0.09), full, false),
            0.0
        );
        assert_eq!(waves_about(Vec3::new(0.02, 0.09, -0.06), full, false), 0.0);
        let level = waves_about(Vec3::new(0.0, 0.0, -0.09), full, false);
        assert!(level > 0.7 && level < 1.0, "{level} level with the center");
        assert_eq!(waves_about(Vec3::new(0.03, -0.02, -0.09), full, false), 1.0);
        let beside = waves_about(Vec3::new(0.07, -0.02, 0.03), full, false);
        assert!(beside > 0.1 && beside < 0.2, "{beside} beside the face");
        // Hair over the ears and the temples lies on the head, and hair that is straight
        // hangs free, as they did.
        assert_eq!(waves_about(Vec3::new(0.08, 0.0, 0.0), full, false), 0.0);
        // But not hair left loose under a knot: nothing lies over it beside the head.
        let loose = waves_about(Vec3::new(0.08, 0.0, 0.0), full, true);
        assert!(loose > 0.7, "{loose} loose behind the ear");
        for d in [Vec3::new(0.0, 0.0, -0.09), Vec3::new(0.03, -0.04, -0.09)] {
            assert_eq!(waves_about(d, 0.0, false), hangs_under(d.y));
        }
    }

    #[test]
    fn a_strand_cut_to_a_hem_keeps_its_width_and_ends_in_a_point() {
        let pts: Vec<Vec3> = (0..=40)
            .map(|k| Vec3::new(0.0, -0.01 * k as f32, 0.0))
            .collect();
        let width = |blunt: f32, k: usize| {
            let mut s = StrandSet::new(StrandKind::Scalp, 41);
            s.push_bunched(&pts, 1e-4, 0.5, blunt);
            s.points[k][3] / 1e-4
        };
        // Grown out, it thins all the way down: under half its width four fifths down.
        assert!(width(0.0, 32) < 0.5, "{}", width(0.0, 32));
        // Cut, it is two thirds as wide there, and a point at its end, no blunt stick.
        assert!(width(1.0, 32) > 0.62, "{}", width(1.0, 32));
        assert!(width(1.0, 40) < 0.12, "{}", width(1.0, 40));
        assert!(width(1.0, 40) < width(0.0, 40) + 0.01);
        // Much the same by the root.
        assert!((width(1.0, 4) - width(0.0, 4)).abs() < 0.03);
    }

    #[test]
    fn the_hairs_of_hair_that_waves_end_nearer_their_locks_end() {
        assert_eq!(shortest(false, 0.0, 0.0), 0.7);
        assert_eq!(shortest(false, 1.0, 1.0), 0.7);
        assert_eq!(shortest(true, 0.0, 0.0), 0.78);
        let wavy = shortest(true, fullness(0.35), 0.0);
        assert!(wavy > 0.85 && wavy < 0.89, "{wavy}");
        // Cut to a hem, they end nearer still.
        let cut = shortest(true, fullness(0.35), fullness(0.35));
        assert!(cut > 0.92 && cut < 0.96, "{cut}");
    }

    #[test]
    fn a_lock_reaches_a_level_where_it_first_hangs_below_it() {
        let lock: Vec<Vec3> = (0..=10)
            .map(|k| Vec3::new(0.0, 1.0 - 0.1 * k as f32, 0.0))
            .collect();
        assert!((reach_to(&lock, 0.75) - 0.25).abs() < 1e-5);
        assert!((reach_to(&lock, 0.3) - 0.7).abs() < 1e-5);
        // A lock that ends above the level keeps its whole length.
        assert_eq!(reach_to(&lock, -0.5), 1.0);
        assert!((along(&lock, reach_to(&lock, 0.42)).y - 0.42).abs() < 1e-5);
    }

    #[test]
    fn sets_count_their_strands() {
        let mut s = StrandSet::new(StrandKind::Brows, 3);
        s.push(&[Vec3::ZERO, Vec3::X, Vec3::Y], 1.0, 0.0, 0.5);
        assert_eq!(s.strand_count(), 1);
        assert_eq!(s.points[2][3], 0.0);
        assert_eq!(s.attrs[1][2], 0.5);
    }

    #[test]
    fn cut_hair_keeps_its_width_until_its_last_stretch() {
        let pts: Vec<Vec3> = (0..11).map(|k| Vec3::Y * -(k as f32 * 0.01)).collect();
        let mut s = StrandSet::new(StrandKind::Scalp, 11);
        s.push_cut(&pts, 1e-4, 4e-5, 0.5, 0.8);
        s.push(&pts, 1e-4, 4e-5, 0.5);
        let (cut, grown) = (&s.points[..11], &s.points[11..]);
        // Full width at mid-length and at four fifths, then down to the tip's.
        assert_eq!(cut[5][3], 1e-4);
        assert_eq!(cut[8][3], 1e-4);
        assert!((cut[10][3] - 4e-5).abs() < 1e-9);
        assert!(cut[9][3] < 1e-4 && cut[9][3] > 4e-5);
        // A grown hair tapers all along.
        assert!(grown[5][3] < 0.8e-4);
    }

    #[test]
    fn packing_keeps_points_and_attributes() {
        let mut s = StrandSet::new(StrandKind::Scalp, 2);
        s.push(
            &[Vec3::new(-0.1, 0.2, 0.05), Vec3::new(0.15, 0.4, -0.1)],
            1e-4,
            4e-5,
            0.25,
        );
        s.attrs[1][0] = 0.5;
        let p = s.packed();
        let unpack = |v: u32| [(v & 0xffff) as f32 / 65535.0, (v >> 16) as f32 / 65535.0];
        for (i, q) in p.points.iter().enumerate() {
            let [x, y] = unpack(q[0]);
            let [z, r] = unpack(q[1]);
            let at =
                Vec3::from_slice(&p.box_min) + Vec3::new(x, y, z) * Vec3::from_slice(&p.box_size);
            let want = Vec3::new(s.points[i][0], s.points[i][1], s.points[i][2]);
            assert!(at.distance(want) < 1e-5, "{at} {want}");
            assert!((r * p.box_min[3] - s.points[i][3]).abs() < 1e-8);
        }
        let [occ, random] = unpack(p.attrs[1]);
        assert!((occ - 0.5).abs() < 1e-4 && (random - 0.25).abs() < 1e-4);
        assert_eq!(unpack(p.attrs[0])[0], 1.0);
    }

    #[test]
    fn tangents_lie_in_the_plane() {
        let n = Vec3::new(0.0, 0.0, 1.0);
        let t = tangent(Vec3::new(1.0, 1.0, 5.0), n);
        assert!(t.dot(n).abs() < 1e-6);
        assert!((t.length() - 1.0).abs() < 1e-5);
        let any = tangent(n, n);
        assert!(any.dot(n).abs() < 1e-6);
    }
}
