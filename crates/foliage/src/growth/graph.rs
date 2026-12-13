//! The growth graph: a plant described as generators (stems, leaves, flowers, fruit), each
//! growing organs on its parent over time. Plain data (serde), so it is saved, edited and sent
//! through the API as JSON or RON.

use std::collections::BTreeMap;

use engine_core::prelude::*;

/// A plant as a graph of generators: `root` grows first, and every generator names the
/// generators that grow on what it makes. See the [module docs](super).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlantGraph {
    pub name: String,
    /// The generator that grows from the seed.
    pub root: String,
    /// Days the plant is grown for (a skeleton covers this much of its life).
    pub life_days: f32,
    /// Material looks: a species from the plant library whose bark the stems wear (trees), or
    /// none for green stems in the vertex colors.
    pub bark_species: Option<String>,
    /// What a climber grows up ([`AxisKind::Vine`]); none: it creeps over the ground.
    pub support: Option<Support>,
    /// Color the plant's glowing parts shine in (linear RGB; generators with `glow` set),
    /// and how bright (cd/m²-like: 20 shows at dusk, 400 in shade by day).
    pub glow_color: [f32; 3],
    pub glow_strength: f32,
    pub nodes: BTreeMap<String, Node>,
}

impl Default for PlantGraph {
    fn default() -> Self {
        Self {
            name: "plant".into(),
            root: "stem".into(),
            life_days: 120.0,
            bark_species: None,
            support: None,
            glow_color: [0.2, 0.9, 0.7],
            glow_strength: 60.0,
            nodes: BTreeMap::new(),
        }
    }
}

/// An upright trunk or post a climber grows up: a cylinder standing on the plant's origin.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Support {
    pub radius_m: f32,
    pub height_m: f32,
}

impl Default for Support {
    fn default() -> Self {
        Self {
            radius_m: 0.25,
            height_m: 6.0,
        }
    }
}

/// One generator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Node {
    Axis(Axis),
    Leaf(Leaf),
    Flower(Flower),
    Fruit(Fruit),
    /// A woody plant grown for years from its buds, shaped by the light it finds (the root
    /// only; see [`Tree`]).
    Tree(Tree),
    /// A fern's frond: a stalk and a blade cut into pinnae, unrolling from a crozier.
    Frond(Frond),
    /// A solid of revolution: a mushroom's cap, a cactus, a bulb, a pitcher, a pod.
    Body(Body),
    /// A flower head of many florets (daisies, sunflowers, thistles).
    Head(Head),
}

/// How an axis runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AxisKind {
    /// Upright or leaning shoot: trunks, branches, flower stalks.
    #[default]
    Stem,
    /// A crown with no length to speak of: leaves and stalks fan out of one point.
    Rosette,
    /// A runner: arches out and lies along the ground.
    Stolon,
    /// A climber: grows up the graph's [`Support`], winding round it by `twine`; with no
    /// support, or past its top, it trails.
    Vine,
    /// Hangs straight down under its own weight: aerial roots, lianas, tassels.
    Hanging,
    /// A root over the ground: runs out from the plant's foot half sunk, then dives under.
    Root,
}

/// A stem made of nodes (where children grow) and the internodes between them. Node `k` is
/// laid down `k x plastochron_days` after the axis is born, and its internode then lengthens
/// over `internode_days`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Axis {
    pub kind: AxisKind,
    pub plastochron_days: f32,
    pub max_nodes: u32,
    /// Full length of an internode, meters (low, high: each picks its own).
    pub internode_m: (f32, f32),
    /// Internodes shorten toward the tip by this fraction at the last node.
    pub taper_length: f32,
    pub internode_days: f32,
    /// Radius at the tip, and how much each node grown above a point thickens it (meters per
    /// node to the power 0.7, a stand-in for the pipe model: wood carries what grows above).
    pub tip_radius_m: f32,
    pub thickening_m: f32,
    /// Bending toward the sky per meter (negative: toward the ground).
    pub gravitropism: f32,
    /// Turning toward horizontal per meter (runners, spreading branches).
    pub plagiotropism: f32,
    /// Random bending per node, degrees.
    pub wander_deg: f32,
    /// Bends down under the weight of what grows on it (leaves, flowers and fruit at full
    /// size), radians at full load.
    pub sag: f32,
    /// Stem color (linear RGB) when green, and when woody (old internodes darken to it).
    pub color: [f32; 3],
    pub wood_color: [f32; 3],
    /// Days an internode takes to turn woody (0: never).
    pub lignify_days: f32,
    /// The axis dies (and is dropped) this many days after it is born (0: lives on).
    pub life_days: f32,
    pub children: Vec<Child>,
    /// A generator grown at the tip once the last node is laid down (a flower on a stalk).
    pub apex: Option<String>,
    /// A climber's winding: 0 climbs straight up its support (ivy, held by rootlets), 1 winds
    /// round it at 45 degrees (honeysuckle, bindweed). Negative winds the other way.
    pub twine: f32,
    /// Shines ([`PlantGraph::glow_color`]).
    pub glow: bool,
}

impl Default for Axis {
    fn default() -> Self {
        Self {
            kind: AxisKind::Stem,
            plastochron_days: 5.0,
            max_nodes: 8,
            internode_m: (0.05, 0.08),
            taper_length: 0.3,
            internode_days: 8.0,
            tip_radius_m: 0.002,
            thickening_m: 0.0005,
            gravitropism: 0.4,
            plagiotropism: 0.0,
            wander_deg: 6.0,
            sag: 0.0,
            color: [0.16, 0.30, 0.07],
            wood_color: [0.20, 0.15, 0.10],
            lignify_days: 0.0,
            life_days: 0.0,
            children: Vec::new(),
            apex: None,
            twine: 0.0,
            glow: false,
        }
    }
}

/// A tree (or a big shrub) grown year by year from its buds, as in Palubicki et al.,
/// "Self-organizing tree models for image synthesis" (SIGGRAPH 2009): each spring every bud
/// gets light from a shadow grid the crown casts, the light is summed down the branches and
/// handed back up as vigor (apical control decides how much the leader keeps), and a bud with
/// vigor `v` grows a shoot of `v` metamers toward the light. Branches that no longer pay
/// their way in light are shed, and wood thickens by the pipe model (every shoot tip needs
/// its pipe down to the roots). Leaves come out on young shoots each spring and fall each
/// autumn. Sources: engine-design/foliage-research.md, sections 1.1 and 10.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tree {
    /// Growing seasons simulated (it stands as it is after them).
    pub years: u32,
    /// Day of the year shoots start growing, and the days a spring flush takes.
    pub flush_day: f32,
    pub flush_days: f32,
    /// Days an internode takes to reach its length.
    pub internode_days: f32,
    /// A metamer's length on the trunk, meters (shorter with each branching order).
    pub internode_m: f32,
    /// Length kept with each branching order (shoots get shorter out in the crown).
    pub order_length: f32,
    /// Length kept from each year to the next (1: a shoot grows as long in its last year as
    /// in its first; less: the tree slows as it ages, its youngest joints the shortest).
    pub year_length: f32,
    /// Most metamers one shoot adds in a year.
    pub max_shoot: u32,
    /// Angle of a new branch out of its parent, degrees, and the turn from bud to bud.
    pub branch_angle_deg: f32,
    pub phyllotaxis: Phyllotaxis,
    /// Apical control: above 0.5 the leader keeps more vigor than the branches (one trunk).
    pub apical_control: f32,
    /// Vigor per unit of light reaching the crown.
    pub vigor: f32,
    /// How strongly a growing shoot turns toward the light, and up.
    pub light_seeking: f32,
    pub gravitropism: f32,
    /// How strongly limbs (not the leader) turn out toward the level.
    pub plagiotropism: f32,
    /// How strongly the shoots on the limbs hang as they lengthen (a weeping willow's): each
    /// metamer of one turns this much further down than the one before it.
    pub weep: f32,
    /// A shoot that grows on past a bud at its tip turns this far away from that bud,
    /// degrees: with a limb from the bud, the two stand as an even fork (a dragon tree's).
    pub fork_deg: f32,
    /// Random turn of each metamer, degrees.
    pub wander_deg: f32,
    /// The trunk carries no limbs below this height, meters: a clear bole under the crown.
    pub bole_m: f32,
    /// The trunk's foot flares out to this many times its width more (1: twice as wide at
    /// the ground), over `flare_m` of height: a root flare, or buttresses with more.
    pub flare: f32,
    pub flare_m: f32,
    /// Shadow grid: cell size (m), the shadow one bud casts, how fast it falls off with
    /// depth (`shadow * falloff^-q`), and how many cells deep it reaches.
    pub voxel_m: f32,
    pub shadow: f32,
    pub falloff: f32,
    pub shadow_depth: u32,
    /// Cells the shadow widens for each cell it falls (1: a 45 degree pyramid).
    pub shadow_spread: f32,
    /// A branch is shed when the light per bud it carries falls below this.
    pub shed_light: f32,
    /// Years a lateral bud waits to break before it dies.
    pub bud_years: f32,
    /// A bud with less vigor than one metamer but at least this much still breaks into a
    /// short shoot (a spur) of one short metamer: the leafy short shoots that fill an oak's
    /// crown on older wood. Above 1: such buds stay dormant.
    pub spur_vigor: f32,
    /// A bud in at least this much light (1: open sky) breaks into a spur whatever its vigor,
    /// as lateral buds flush by light in Stava et al. 2014. Above 1: never.
    pub spur_light: f32,
    /// Only the buds of the last this-many metamers of each year's shoot can break (oaks
    /// branch from the cluster of buds at a shoot's tip, so their limbs come in tiers); 0: all.
    pub distal_buds: u32,
    /// Most metamers in the whole tree (growth stops there).
    pub max_metamers: u32,
    /// Most leaves it carries: over that, every node keeps the same share of its own.
    pub max_leaves: u32,
    /// Radius of a shoot tip, meters, and the pipe model's exponent (2: a branch's cross
    /// section is the sum of those it carries).
    pub tip_radius_m: f32,
    pub pipe_exponent: f32,
    pub color: [f32; 3],
    pub wood_color: [f32; 3],
    /// Days a shoot takes to turn woody.
    pub lignify_days: f32,
    /// The leaf generator, leaves at a node, their angle out of the shoot, and how many
    /// years a node keeps leafing (1: only the current year's shoots; more stands for the
    /// short leafy spurs older wood puts out, which a metamer this coarse leaves out).
    pub leaf: Option<String>,
    pub leaves_per_node: u32,
    pub leaf_angle_deg: f32,
    pub leaf_years: u32,
    /// How far back from a node its leaves stand along the metamer below it, as a share of
    /// it (0.85: spread along the shoot; near 0: a tuft at the node).
    pub leaf_span: f32,
    /// Day of the year the leaves come out.
    pub leaf_day: f32,
    /// Leaves each spray card stands for (the species' twig sprays, as the library trees and
    /// SpeedTree draw crowns); 0 draws each leaf.
    pub leaf_sprays: u32,
    /// What its youngest wood carries besides leaves, in its last year: the generator of its
    /// blossom, catkins or fruit (any node but a tree; an axis brings its own flowers).
    pub bloom: Option<String>,
    /// Share of the nodes of its last year's growth that carry one, and how many stand at
    /// such a node.
    pub bloom_share: f32,
    pub blooms_per_node: u32,
    /// How many years' growth carries them (1: only the youngest wood).
    pub bloom_years: u32,
    /// Most the whole tree carries: over that, every twig keeps the same share of its own.
    pub max_blooms: u32,
    /// Only at the tips of its shoots, standing straight on from them (a yucca's panicles).
    pub bloom_at_tips: bool,
    /// Their angle out of the shoot, degrees (elsewhere than at tips).
    pub bloom_angle_deg: f32,
    /// Day of the year the first ones start, and the days until the last ones do: a crown
    /// part in bud, part in flower, part already in fruit.
    pub bloom_day: f32,
    pub bloom_days: f32,
    /// Each one grown this many times its size: a crown's hundred thousand flowers drawn
    /// as a few thousand, each standing for the cluster round it.
    pub bloom_scale: f32,
    /// The roots it shows above the ground.
    pub roots: TreeRoots,
}

/// Roots a tree shows above the ground (drawn from the tree as it stands; see
/// `growth::roots`). Every count of 0 leaves that kind out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TreeRoots {
    /// Stilt roots: arches out of the trunk into the ground (a red mangrove's, a screw
    /// pine's props). The highest leaves the trunk at `stilt_height_m`.
    pub stilts: u32,
    pub stilt_height_m: f32,
    /// How far out one lands, per meter of the height it leaves at.
    pub stilt_reach: f32,
    /// 0: a straight prop. 1: it leaves the trunk level and comes down in a high arch.
    pub stilt_arch: f32,
    /// Times a stilt sends a further arch out on its way down.
    pub stilt_forks: u32,
    /// Its width where it leaves, as a share of the trunk's there.
    pub stilt_radius: f32,
    /// The trunk under the stilts narrows to this share of its width at the ground (1:
    /// not at all): an old mangrove stands on its roots alone.
    pub foot: f32,
    /// Curtains of root cords hanging from the limbs: one for every this many meters of
    /// limb thicker than `hanging_limb_m` (0: none), each of `strands` cords, hanging
    /// between these shares of the way to the ground.
    pub hanging_every_m: f32,
    pub hanging_limb_m: f32,
    pub strands: u32,
    pub hanging_reach: (f32, f32),
    /// The share of curtains that reached the ground long ago and thickened into a
    /// pillar (a banyan's), as wide as this share of the limb it holds up.
    pub pillars: f32,
    pub pillar_radius: f32,
    /// Pegs standing out of the ground round the tree (a grey mangrove's breathing
    /// roots, a swamp cypress's knees): how many, how tall, how thick at the ground and
    /// how far out they come up.
    pub pegs: u32,
    pub peg_m: (f32, f32),
    pub peg_radius_m: f32,
    pub peg_reach_m: f32,
    /// Roots running out over the ground from the trunk's foot before they dive under,
    /// and how far.
    pub surface: u32,
    pub surface_m: f32,
    /// Their bark: the tree's own wood color mixed this far toward `color`.
    pub color: [f32; 3],
    pub color_mix: f32,
    /// Hanging cords glow (an alien tree's).
    pub glow: bool,
}

impl Default for TreeRoots {
    fn default() -> Self {
        Self {
            stilts: 0,
            stilt_height_m: 2.0,
            stilt_reach: 0.8,
            stilt_arch: 0.6,
            stilt_forks: 1,
            stilt_radius: 0.3,
            foot: 1.0,
            hanging_every_m: 0.0,
            hanging_limb_m: 0.05,
            strands: 5,
            hanging_reach: (0.2, 0.9),
            pillars: 0.0,
            pillar_radius: 0.5,
            pegs: 0,
            peg_m: (0.15, 0.3),
            peg_radius_m: 0.006,
            peg_reach_m: 4.0,
            surface: 0,
            surface_m: 3.0,
            color: [0.2, 0.15, 0.1],
            color_mix: 0.0,
            glow: false,
        }
    }
}

impl TreeRoots {
    /// Whether it draws anything.
    pub fn any(&self) -> bool {
        self.stilts > 0 || self.hanging_every_m > 0.0 || self.pegs > 0 || self.surface > 0
    }
}

impl Default for Tree {
    fn default() -> Self {
        Self {
            years: 20,
            flush_day: 110.0,
            flush_days: 35.0,
            internode_days: 20.0,
            internode_m: 0.14,
            order_length: 0.9,
            year_length: 1.0,
            max_shoot: 4,
            branch_angle_deg: 50.0,
            phyllotaxis: Phyllotaxis::Spiral(144.0),
            apical_control: 0.5,
            vigor: 4.5,
            light_seeking: 0.1,
            gravitropism: 0.12,
            plagiotropism: 0.0,
            weep: 0.0,
            fork_deg: 0.0,
            wander_deg: 8.0,
            bole_m: 0.0,
            flare: 0.0,
            flare_m: 1.0,
            voxel_m: 0.4,
            shadow: 0.05,
            falloff: 1.8,
            shadow_depth: 8,
            shadow_spread: 0.35,
            shed_light: 0.05,
            bud_years: 3.0,
            spur_vigor: 0.3,
            spur_light: 2.0,
            distal_buds: 0,
            max_metamers: 40_000,
            max_leaves: super::tree::MAX_LEAVES as u32,
            tip_radius_m: 0.003,
            pipe_exponent: 2.4,
            color: [0.20, 0.26, 0.07],
            wood_color: [0.26, 0.21, 0.16],
            lignify_days: 60.0,
            leaf: None,
            leaves_per_node: 5,
            leaf_angle_deg: 50.0,
            leaf_years: 4,
            leaf_span: 0.85,
            leaf_day: 118.0,
            leaf_sprays: 0,
            bloom: None,
            bloom_share: 0.3,
            blooms_per_node: 1,
            bloom_years: 1,
            max_blooms: 400,
            bloom_at_tips: false,
            bloom_angle_deg: 45.0,
            bloom_day: 130.0,
            bloom_days: 20.0,
            bloom_scale: 1.0,
            roots: TreeRoots::default(),
        }
    }
}

/// How children are turned around their parent axis from node to node.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Phyllotaxis {
    /// Each node turned on by this many degrees (137.5, the golden angle, packs leaves best).
    Spiral(f32),
    /// Two at a node, facing each other; pairs turned 90 degrees from node to node.
    Opposite,
    /// `n` at a node, evenly around, each whorl turned half a step from the last.
    Whorl(u32),
    /// One at a node, alternating sides in one plane.
    Alternate,
}

impl Default for Phyllotaxis {
    fn default() -> Self {
        Self::Spiral(137.5)
    }
}

impl Phyllotaxis {
    /// How many children grow at one node.
    pub fn per_node(self) -> u32 {
        match self {
            Self::Spiral(_) | Self::Alternate => 1,
            Self::Opposite => 2,
            Self::Whorl(n) => n.max(1),
        }
    }

    /// Roll around the axis of child `i` at node `k`, radians.
    pub fn roll(self, k: u32, i: u32) -> f32 {
        use std::f32::consts::{PI, TAU};
        match self {
            Self::Spiral(deg) => (k as f32 * deg).to_radians(),
            Self::Alternate => k as f32 * PI,
            Self::Opposite => k as f32 * 0.5 * PI + i as f32 * PI,
            Self::Whorl(n) => {
                let n = n.max(1) as f32;
                (i as f32 + 0.5 * (k % 2) as f32) * TAU / n
            }
        }
    }
}

/// A rule growing generator `spawn` at the nodes of an axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Child {
    pub spawn: String,
    /// First node it grows at (0 = the base), then every `every` nodes, at most `count` times
    /// (0: no limit).
    pub from_node: u32,
    pub every: u32,
    pub count: u32,
    /// Nodes skipped (a runner's first node stays dormant).
    pub dormant: Vec<u32>,
    pub phyllotaxis: Phyllotaxis,
    /// Angle from the parent axis, degrees (0: carries straight on, 90: straight out).
    pub angle_deg: f32,
    /// Days after its node is laid down that it starts growing.
    pub delay_days: f32,
    /// Size of what it grows (lengths, radii) relative to the generator's own.
    pub scale: f32,
    /// Stand up straight (a daughter plant on a runner) instead of leaning out of the parent.
    pub upright: bool,
    /// Stop recursing this deep (a generator that grows itself, or a runner's daughter that
    /// grows runners).
    pub max_depth: u32,
    /// Grow it again every this many days while the parent lives (365: a deciduous tree's
    /// leaves coming back each spring from the buds along last year's shoots); 0 once.
    pub repeat_days: f32,
}

impl Default for Child {
    fn default() -> Self {
        Self {
            spawn: String::new(),
            from_node: 0,
            every: 1,
            count: 0,
            dormant: Vec::new(),
            phyllotaxis: Phyllotaxis::default(),
            angle_deg: 45.0,
            delay_days: 0.0,
            scale: 1.0,
            upright: false,
            max_depth: 6,
            repeat_days: 0.0,
        }
    }
}

/// Leaf blade outline.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LeafKind {
    /// One blade.
    Simple,
    /// Three leaflets at the petiole's tip (strawberry, clover).
    Trifoliate,
    /// `n` leaflets fanned from the tip (horse chestnut, lupin).
    Palmate(u32),
    /// `n` pairs of leaflets along a rachis, and one at the end (ash, rose).
    Pinnate(u32),
}

/// A leaf: a petiole and its blade or leaflets, unfolding as it grows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Leaf {
    pub kind: LeafKind,
    pub petiole_m: (f32, f32),
    pub petiole_radius_m: f32,
    /// Blade (or leaflet) length, meters, and its width as a fraction of the length.
    pub blade_m: (f32, f32),
    pub width: f32,
    /// Where the blade is widest, 0 (base) .. 1 (tip).
    pub widest: f32,
    /// Teeth along the edge: how many per side, and how deep (fraction of the width).
    pub teeth: u32,
    pub tooth_depth: f32,
    /// How far the petiole arches over, and the blade droops at its tip.
    pub droop: f32,
    /// Days to full size; the blade unfolds about its midrib over the first `unfold` of it.
    pub grow_days: f32,
    pub unfold: f32,
    /// Days after birth it starts to yellow, days it takes, then it drops (0: keeps).
    pub senesce_days: f32,
    pub fade_days: f32,
    pub color: [f32; 3],
    pub old_color: [f32; 3],
    /// Lobes cut into each side of the blade (oak, maple, monstera), and how deep (share of
    /// the half width).
    pub lobes: u32,
    pub lobe_depth: f32,
    /// Lobed like a hand instead (ivy, maple): five pointed lobes running out from where the
    /// stalk meets the blade, `width` spreading the side ones; `lobes` is then unused.
    pub palmate_lobes: bool,
    /// A fleshy leaf: thick as this share of its width (aloe, stonecrop); 0 a thin blade.
    pub thickness: f32,
    /// Shines ([`PlantGraph::glow_color`]).
    pub glow: bool,
}

impl Default for Leaf {
    fn default() -> Self {
        Self {
            kind: LeafKind::Simple,
            petiole_m: (0.02, 0.04),
            petiole_radius_m: 0.0012,
            blade_m: (0.05, 0.07),
            width: 0.5,
            widest: 0.4,
            teeth: 0,
            tooth_depth: 0.0,
            droop: 0.3,
            grow_days: 12.0,
            unfold: 0.35,
            senesce_days: 0.0,
            fade_days: 8.0,
            color: [0.07, 0.19, 0.03],
            old_color: [0.42, 0.30, 0.05],
            lobes: 0,
            lobe_depth: 0.0,
            palmate_lobes: false,
            thickness: 0.0,
            glow: false,
        }
    }
}

/// A flower: a bud that swells, opens its petals, then drops them and sets fruit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flower {
    pub petals: u32,
    /// Petal length and width, meters.
    pub petal_m: (f32, f32),
    pub petal_color: [f32; 3],
    pub center_color: [f32; 3],
    pub sepals: u32,
    pub sepal_color: [f32; 3],
    /// Stamens ringing the center.
    pub stamens: u32,
    /// Days from bud to opening, days it takes to open, days it stays open.
    pub bud_days: f32,
    pub open_days: f32,
    pub bloom_days: f32,
    /// How far open petals cup (0 flat .. 1 a bowl).
    pub cup: f32,
    /// Grows when the petals drop (a fruit generator).
    pub then: Option<String>,
    /// The fruit starts this share of `bloom_days` before the petals fall (0: only once they
    /// have).
    pub fruit_overlap: f32,
    /// Share of the petals' length joined into a tube (0: free petals; 0.6: a bell or
    /// trumpet with `petals` lobes round its mouth), and the tube's width at its throat as a
    /// share of the petal width.
    pub tube: f32,
    pub throat: f32,
    /// Rows of petals (2 and up: double flowers, water lilies; inner rows smaller, more upright).
    pub whorls: u32,
    /// Waves along the petals' edges (0 smooth .. 1 ruffled like a poppy or iris).
    pub ruffle: f32,
    /// Lopsided: the lowest petal this much longer, the upper ones shorter (orchids, violets).
    pub lip: f32,
    /// Hangs its face down (0 looks up .. 1 nods like a bluebell or snowdrop).
    pub nod: f32,
    /// Shines ([`PlantGraph::glow_color`]).
    pub glow: bool,
}

impl Default for Flower {
    fn default() -> Self {
        Self {
            petals: 5,
            petal_m: (0.012, 0.011),
            petal_color: [0.86, 0.85, 0.80],
            center_color: [0.75, 0.62, 0.08],
            sepals: 5,
            sepal_color: [0.08, 0.20, 0.04],
            stamens: 16,
            bud_days: 14.0,
            open_days: 1.5,
            bloom_days: 4.0,
            cup: 0.25,
            then: None,
            fruit_overlap: 0.5,
            tube: 0.0,
            throat: 0.35,
            whorls: 1,
            ruffle: 0.0,
            lip: 0.0,
            nod: 0.0,
            glow: false,
        }
    }
}

/// A fern's frond: a bare stalk (stipe), then a blade of pinnae in pairs along the rachis,
/// each pinna cut again into pinnules (`division` 2) and those lobed (3). It comes up rolled
/// as a crozier and unrolls from the base as it grows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Frond {
    /// Full length, stalk and blade, meters.
    pub length_m: (f32, f32),
    /// Share of the length that is bare stalk (lady fern 0.25, bracken 0.5, hart's tongue 0.2).
    pub stipe: f32,
    /// Pairs of pinnae.
    pub pinnae: u32,
    /// The blade's width over its length, and where along the blade it is widest (0.15: a
    /// triangle like bracken's; 0.5: a lance like male fern's).
    pub width: f32,
    pub widest: f32,
    /// 0: an uncut strap (hart's tongue); 1: pinnae with plain edges (polypody, sword fern);
    /// 2: pinnae cut into pinnules (male fern); 3: those lobed again (lady fern, bracken).
    pub division: u32,
    /// Angle of the pinnae out of the rachis, degrees, and a pinna's width over its length.
    pub pinna_angle_deg: f32,
    pub pinna_width: f32,
    /// How far the frond arches over from base to tip, radians.
    pub arch: f32,
    /// Days it takes to unroll and reach full size.
    pub grow_days: f32,
    /// Days after birth it starts to brown, days that takes, then it drops (0: keeps).
    pub senesce_days: f32,
    pub fade_days: f32,
    pub color: [f32; 3],
    pub old_color: [f32; 3],
    /// The stalk and rachis (often dark, scaly).
    pub stipe_color: [f32; 3],
    pub stipe_radius_m: f32,
    /// Shines ([`PlantGraph::glow_color`]).
    pub glow: bool,
}

impl Default for Frond {
    fn default() -> Self {
        Self {
            length_m: (0.6, 0.9),
            stipe: 0.25,
            pinnae: 22,
            width: 0.28,
            widest: 0.45,
            division: 2,
            pinna_angle_deg: 72.0,
            pinna_width: 0.22,
            arch: 1.0,
            grow_days: 24.0,
            senesce_days: 0.0,
            fade_days: 20.0,
            color: [0.06, 0.17, 0.035],
            old_color: [0.30, 0.17, 0.06],
            stipe_color: [0.16, 0.12, 0.05],
            stipe_radius_m: 0.003,
            glow: false,
        }
    }
}

/// A solid of revolution about its own axis, drawn from a profile: a mushroom's cap (with
/// gills pleated under it), a barrel cactus (with ribs and spines), a bulb, a pitcher or a
/// tube (open at the top), a puffball, an alien sac. Children grow at its sample levels as on
/// an axis's nodes (8 levels, node 0 the base), standing out of its skin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Body {
    /// Height along its axis and greatest radius, meters.
    pub height_m: (f32, f32),
    pub radius_m: (f32, f32),
    /// The outline from base to top: (height 0..1, radius 0..1). Height may run back down (a
    /// cap's underside goes out to the rim, then the top comes back over to the center).
    pub profile: Vec<(f32, f32)>,
    /// The outline it starts from (a button) and opens out of over `grow_days`; empty: it
    /// swells in its final shape.
    pub young_profile: Vec<(f32, f32)>,
    pub grow_days: f32,
    /// Ribs round it and how deep (share of the radius): cacti, melons, pumpkins, fluted alien
    /// trunks.
    pub ribs: u32,
    pub rib_depth: f32,
    /// Turns the ribs make from base to top.
    pub twist: f32,
    /// Leans over as it rises, radians at the top.
    pub lean: f32,
    /// Turns up as it rises, however it left its parent (0: straight on; 1: upright at its
    /// top): a mushroom's stalk curving so its cap sits level.
    pub upright: f32,
    /// How soon it makes that turn: 0 over its whole length, 1 in an elbow near its base (a
    /// cactus arm).
    pub elbow: f32,
    /// Hollow, open at the top (pitchers, tubes, cups): the inside is drawn too.
    pub open: bool,
    /// Gills pleated into the outline from its start up to this share of it (a cap's
    /// underside), and how many.
    pub gills: u32,
    pub gill_to: f32,
    pub gill_color: [f32; 3],
    /// Colors up the outline: (share of the outline 0..1, linear RGB).
    pub colors: Vec<(f32, [f32; 3])>,
    /// Warts or scales scattered over the outline's last `wart_from..1` (fly agaric), their
    /// size and color.
    pub warts: u32,
    pub wart_from: f32,
    pub wart_m: f32,
    pub wart_color: [f32; 3],
    /// Warts shine rather than the skin.
    pub wart_glow: bool,
    /// Spines in tufts along the ribs (per rib), their length and color.
    pub spines: u32,
    pub spine_m: f32,
    pub spine_color: [f32; 3],
    /// How glossy the skin is (0 matt .. 1 slimy); drawn as fruit above 0.5.
    pub gloss: f32,
    /// Days after birth it starts to decay, days that takes, then it is gone (0: stays).
    pub senesce_days: f32,
    pub fade_days: f32,
    pub children: Vec<Child>,
    pub apex: Option<String>,
    /// Shines ([`PlantGraph::glow_color`]).
    pub glow: bool,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            height_m: (0.05, 0.07),
            radius_m: (0.03, 0.04),
            profile: vec![(0.0, 0.3), (0.5, 1.0), (1.0, 0.0)],
            young_profile: Vec::new(),
            grow_days: 6.0,
            ribs: 0,
            rib_depth: 0.0,
            twist: 0.0,
            lean: 0.0,
            upright: 0.0,
            elbow: 0.0,
            open: false,
            gills: 0,
            gill_to: 0.0,
            gill_color: [0.75, 0.68, 0.55],
            colors: vec![(0.0, [0.5, 0.36, 0.2])],
            warts: 0,
            wart_from: 0.5,
            wart_m: 0.003,
            wart_color: [0.9, 0.88, 0.8],
            wart_glow: false,
            spines: 0,
            spine_m: 0.01,
            spine_color: [0.8, 0.75, 0.6],
            gloss: 0.3,
            senesce_days: 0.0,
            fade_days: 4.0,
            children: Vec::new(),
            apex: None,
            glow: false,
        }
    }
}

/// How many levels up a [`Body`] children can grow at (its "nodes").
pub const BODY_LEVELS: u32 = 8;

/// A flower head: florets packed on a disk in Vogel's spiral (each turned 137.5 degrees from
/// the last, `r = c sqrt(n)`), ringed by ray florets, held in a cup of bracts. Opens from
/// the rim inward.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Head {
    /// The disk's radius, meters, and how domed it is (0 flat .. 1 a hemisphere, 2 a cone).
    pub radius_m: (f32, f32),
    pub dome: f32,
    /// Disk florets, their color in bud (the center) and open (the rim first).
    pub florets: u32,
    pub bud_color: [f32; 3],
    pub disk_color: [f32; 3],
    /// How far the florets stand out of the disk, as a share of its radius (thistles 1+).
    pub floret_length: f32,
    /// Ray florets round the rim: how many, their length and width in meters, and color.
    pub rays: u32,
    pub ray_m: (f32, f32),
    pub ray_color: [f32; 3],
    /// How far the rays turn back (0 flat .. 1 swept down like a coneflower).
    pub ray_droop: f32,
    /// How far a heavy head turns to face the morning sun instead of the sky (a sunflower: 1).
    pub tilt: f32,
    pub bracts: u32,
    pub bract_color: [f32; 3],
    pub bud_days: f32,
    pub open_days: f32,
    pub bloom_days: f32,
    /// Grows when the rays drop (a seed head: a fruit or body generator).
    pub then: Option<String>,
    /// Shines ([`PlantGraph::glow_color`]).
    pub glow: bool,
}

impl Default for Head {
    fn default() -> Self {
        Self {
            radius_m: (0.008, 0.01),
            dome: 0.4,
            florets: 90,
            bud_color: [0.35, 0.4, 0.08],
            disk_color: [0.8, 0.6, 0.05],
            floret_length: 0.12,
            rays: 21,
            ray_m: (0.016, 0.005),
            ray_color: [0.9, 0.9, 0.86],
            ray_droop: 0.0,
            tilt: 0.0,
            bracts: 13,
            bract_color: [0.1, 0.22, 0.05],
            bud_days: 12.0,
            open_days: 3.0,
            bloom_days: 14.0,
            then: None,
            glow: false,
        }
    }
}

/// A fruit swelling from a flower's center and ripening through its colors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fruit {
    /// Length (along its stalk) and width at full size, meters.
    pub length_m: f32,
    pub width_m: f32,
    /// How pointed it is (0 round .. 1 a cone).
    pub point: f32,
    /// How far it is a ball (an orange, a cherry) and not a hip with shoulders under its calyx
    /// and its widest part near the stalk (0 .. 1).
    pub round: f32,
    pub swell_days: f32,
    /// Colors over its life: (fraction of `ripe_days`, linear RGB). The tip runs ahead of the
    /// shoulders.
    pub colors: Vec<(f32, [f32; 3])>,
    pub ripe_days: f32,
    /// Seeds on the skin (a strawberry's achenes), and their color.
    pub seeds: u32,
    pub seed_color: [f32; 3],
    /// Days after ripe it drops (0: stays).
    pub drop_days: f32,
}

impl Default for Fruit {
    fn default() -> Self {
        Self {
            length_m: 0.03,
            width_m: 0.026,
            point: 0.5,
            round: 0.0,
            swell_days: 22.0,
            colors: vec![(0.0, [0.2, 0.35, 0.08]), (1.0, [0.5, 0.02, 0.02])],
            ripe_days: 30.0,
            seeds: 0,
            seed_color: [0.6, 0.45, 0.1],
            drop_days: 0.0,
        }
    }
}

impl PlantGraph {
    /// Checks every generator a child, apex or flower names exists, and the root does.
    pub fn validate(&self) -> Result<(), String> {
        let known = |n: &str, from: &str| {
            if self.nodes.contains_key(n) {
                Ok(())
            } else {
                Err(format!(
                    "\"{from}\" grows \"{n}\", which the graph doesn't have"
                ))
            }
        };
        known(&self.root, "root")?;
        for (name, node) in &self.nodes {
            match node {
                Node::Axis(a) => {
                    for c in &a.children {
                        known(&c.spawn, name)?;
                    }
                    if let Some(apex) = &a.apex {
                        known(apex, name)?;
                    }
                }
                Node::Flower(f) => {
                    if let Some(then) = &f.then {
                        known(then, name)?;
                    }
                }
                Node::Tree(t) => {
                    if *name != self.root {
                        return Err(format!("\"{name}\" is a tree: a tree can only be the root"));
                    }
                    if let Some(leaf) = &t.leaf {
                        known(leaf, name)?;
                    }
                }
                Node::Body(b) => {
                    for c in &b.children {
                        known(&c.spawn, name)?;
                    }
                    if let Some(apex) = &b.apex {
                        known(apex, name)?;
                    }
                    if b.profile.len() < 2 {
                        return Err(format!("\"{name}\": a body's profile needs two points"));
                    }
                }
                Node::Head(h) => {
                    if let Some(then) = &h.then {
                        known(then, name)?;
                    }
                }
                Node::Leaf(_) | Node::Fruit(_) | Node::Frond(_) => {}
            }
        }
        if self.life_days <= 0.0 {
            return Err("life_days must be above 0".into());
        }
        Ok(())
    }
}
