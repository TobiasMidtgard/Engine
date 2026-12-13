//! A plant's genome: a few dozen numbers that say what kind of plant it is, and the growth
//! graph they unfold into ([`Genome::graph`]).

use std::collections::BTreeMap;

use engine_core::math::Rng;
use engine_core::prelude::*;

use crate::growth::{
    Axis, AxisKind, Body, Child, Flower, Frond, Fruit, Head, Leaf, LeafKind, Node, Phyllotaxis,
    PlantGraph, Support, Tree, TreeRoots,
};

/// The body plan: which skeleton a genome grows on. Everything else (organs, arrangement,
/// colors, glow) is shared between forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// A crown of fronds unrolling from croziers; with a trunk, a tree fern.
    #[default]
    Fern,
    /// A stalk and a cap (or a ball), alone or in a clump.
    Fungus,
    /// A climber on a trunk or post, winding or clinging; creeps without one.
    Climber,
    /// A leafy stem carrying flowers.
    Herb,
    /// A rosette of fleshy leaves, with a flower spike.
    Succulent,
    /// A ribbed, spined column or barrel, with arms.
    Cactus,
    /// A trunk on buttresses and roots over the ground, aerial roots hanging from it, a
    /// crown of fronds or leaves on top: palms, cycads, stilt-rooted and alien trunks.
    Rooted,
    /// A branching tree grown year by year toward the light.
    Tree,
}

impl Form {
    pub const ALL: [Form; 8] = [
        Form::Fern,
        Form::Fungus,
        Form::Climber,
        Form::Herb,
        Form::Succulent,
        Form::Cactus,
        Form::Rooted,
        Form::Tree,
    ];
}

/// How flowers are carried (Prusinkiewicz and Lindenmayer, "The Algorithmic Beauty of
/// Plants", chapter 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Inflorescence {
    None,
    /// One flower at the tip.
    #[default]
    Solitary,
    /// Flowers on stalks up a spike, opening from the bottom (foxglove, bluebell).
    Raceme,
    /// As a raceme, the flowers sitting on the stem (plantain, lavender).
    Spike,
    /// Stalks from one point (cow parsley, allium); compound above 24 flowers.
    Umbel,
    /// A branched raceme (meadowsweet, lilac).
    Panicle,
}

/// What stands where a flower would.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowerOrgan {
    /// Petals round a center.
    #[default]
    Flower,
    /// A head of florets ringed by rays (daisies, sunflowers, thistles).
    Head,
    /// A little mushroom cap (alien: spore caps on a herb's stalks).
    Cap,
    /// A sac (alien: lanterns, floats).
    Bulb,
}

/// What stands where a leaf would.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeafOrgan {
    #[default]
    Blade,
    /// A fern's frond, coming out of a crozier.
    Frond,
}

/// A fungus's cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cap {
    #[default]
    Convex,
    Flat,
    /// A trumpet, gills running down the stalk (chanterelle).
    Funnel,
    Conical,
    /// A bell with a point (liberty cap, mycena).
    Bell,
    /// No stalk to speak of: a puffball.
    Ball,
}

/// How a tree builds its crown: the architecture it grows by, after the models botanists
/// sort trees into (Hallé, Oldeman and Tomlinson 1978).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Habit {
    /// Limbs sharing the light out into a round crown (oak, maple: Rauh's model).
    #[default]
    Rounded,
    /// One leader to the top, limbs level and shorter upward (alder, tulip tree: a spire).
    Spire,
    /// One leader, limbs in level tiers with bare trunk between (kapok, Indian almond:
    /// Aubréville's and Massart's pagodas).
    Tiered,
    /// Thick limbs forking in twos and threes, a tuft of long leaves at each tip (dragon
    /// tree, Joshua tree, quiver tree: Leeuwenberg's model).
    Forked,
    /// A clear trunk under a wide flat crown (umbrella thorn, rain tree: Troll's model).
    Umbrella,
    /// Limbs that arch out and hang in curtains (weeping willow).
    Weeping,
    /// Limbs held up close against the trunk (Lombardy poplar, cypress oak).
    Columnar,
    /// A vast trunk under a few stubby limbs (baobab, bottle tree).
    Bottle,
}

impl Habit {
    pub const ALL: [Habit; 8] = [
        Habit::Rounded,
        Habit::Spire,
        Habit::Tiered,
        Habit::Forked,
        Habit::Umbrella,
        Habit::Weeping,
        Habit::Columnar,
        Habit::Bottle,
    ];
}

/// Which parts shine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Glow {
    #[default]
    None,
    /// Flowers, florets, warts and spots.
    Accents,
    /// Leaves and fronds.
    Foliage,
    /// Bodies too.
    All,
}

/// A plant kind as numbers. Sizes are meters, colors linear RGB. One genome grows many
/// individuals: each seed gives its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Genome {
    pub name: String,
    pub form: Form,
    /// How tall it stands (a frond's length, a climber's reach, a trunk with its crown).
    pub height_m: f32,
    /// Width over height: a fern blade's or a cap's width, a cactus's girth.
    pub spread: f32,
    /// Its main parts: fronds in a crown, mushrooms in a clump, leaves up a stem, arms on a
    /// cactus.
    pub count: u32,
    /// The turn from each part to the next, degrees (137.5 packs best; other angles give
    /// spirals the eye does not know), or `whorl` parts at a level (0: a spiral; 1: two
    /// ranks; 2: pairs).
    pub divergence_deg: f32,
    pub whorl: u32,
    /// A herb's leaves at the ground, round the foot of its stems (a daisy's rosette, a
    /// foxglove's), and how many flowering stems rise from it (0: one).
    pub basal: u32,
    pub stems: u32,
    /// How far it arches and droops: 0 stiff, 1 arching, 2 weeping.
    pub arch: f32,
    /// A trunk under the crown (tree ferns, palms), meters.
    pub trunk_m: f32,
    /// A tree's architecture.
    pub habit: Habit,

    pub leaf_organ: LeafOrgan,
    /// A leaf's (or pinna's) length, its width over length, where it is widest.
    pub leaf_m: f32,
    pub leaf_width: f32,
    pub leaf_widest: f32,
    /// How finely it is cut: fronds 0 strap, 1 pinnae, 2 pinnules, 3 lobed pinnules; leaves
    /// 0 simple, 1 pinnate, 2 palmate, 3 trifoliate.
    pub division: u32,
    /// Pairs of pinnae or leaflets.
    pub pinnae: u32,
    pub lobes: u32,
    pub lobe_depth: f32,
    /// Lobed like a hand (ivy, maple) instead of along the midrib.
    pub palmate_lobes: bool,
    pub teeth: u32,
    /// Fleshy leaves: thickness over width.
    pub fleshy: f32,

    pub inflorescence: Inflorescence,
    pub flower_organ: FlowerOrgan,
    /// Flowers in the inflorescence.
    pub flowers: u32,
    pub petals: u32,
    /// Petal length, and width over length.
    pub petal_m: f32,
    pub petal_width: f32,
    /// Petals joined into a bell or trumpet for this share of their length.
    pub tube: f32,
    pub ruffle: f32,
    pub lip: f32,
    pub nod: f32,
    pub cup: f32,
    /// Rows of petals.
    pub whorls: u32,

    pub cap: Cap,
    /// Gills under a cap.
    pub gills: u32,
    /// A skirt round the stalk.
    pub ring: bool,
    /// Flecks on a cap, scales on a trunk.
    pub warts: u32,
    /// Ribs on a body, and how many turns they make.
    pub ribs: u32,
    pub twist: f32,
    /// Spine tufts per rib.
    pub spines: u32,

    /// Roots over the ground, roots hanging from the trunk, and how far the trunk's foot
    /// flares into buttresses (0..1).
    pub roots: u32,
    pub aerial_roots: u32,
    pub buttress: f32,
    /// A climber's winding: 0 clings and climbs straight, 1 winds at 45 degrees.
    pub twine: f32,

    pub foliage: [f32; 3],
    pub stem: [f32; 3],
    /// Petals, rays, a cap's skin.
    pub flower: [f32; 3],
    /// Flower centers, gills, warts, spines.
    pub accent: [f32; 3],
    pub glow: Glow,
    pub glow_color: [f32; 3],
    pub glow_strength: f32,

    /// A tree with an `inflorescence`: the share of its youngest twigs that carry one
    /// (0..1), and whether only its shoot tips do (a yucca's panicles, a dragon tree's).
    pub blossom: f32,
    pub blossom_tips: bool,
    /// A tree lost in blossom: the share of its crown's surface the flowers close (0: each
    /// flower at its true size and number; a real cherry carries a hundred thousand, drawn
    /// here as a few thousand that each stand for the cluster round it).
    pub blossom_cover: f32,
    /// Length of one whole spike, raceme or panicle of a tree, meters (0: as long as its
    /// flowers make it).
    pub blossom_m: f32,
    /// How far a tree is in leaf when it is seen: 1 in full leaf, near 0 its leaves only
    /// breaking (a cherry in blossom, a flame tree flowering on bare wood).
    pub in_leaf: f32,
    /// Its blossom hangs on a stalk this long, meters (catkins, a baobab's flowers and
    /// pods); 0: it stands on the twig.
    pub hang_m: f32,
    /// What a tree's flower turns into: the fruit's length, meters (0: none), its width as a
    /// share of that, how pointed it is (0 a ball .. 1 a spindle), and its ripe color.
    pub fruit_m: f32,
    pub fruit_width: f32,
    pub fruit_point: f32,
    pub fruit_color: [f32; 3],
    /// How far its season has run when it is seen: 0 in full flower, 0.5 half the blossom
    /// already fruit, 1 only fruit.
    pub in_fruit: f32,
    /// A tree's stilt roots (a mangrove's arches, a screw pine's props): how many, the
    /// height the highest leaves the trunk at (meters), and how far one bows (0: a straight
    /// prop, 1: a high arch).
    pub stilt_roots: u32,
    pub stilt_m: f32,
    pub stilt_arch: f32,
    /// Root cords hanging from a tree's limbs (0: none .. 1: a curtain every half meter of
    /// thick limb), and the share of them that reached the ground and became pillars.
    pub root_curtains: f32,
    pub root_pillars: f32,
    /// Pegs standing out of the ground round a tree, and how tall, meters: pencil-thin
    /// breathing roots when short, knees from 0.4 m.
    pub root_pegs: u32,
    pub root_peg_m: f32,
    /// Roots running out over the ground from a tree's foot.
    pub surface_roots: u32,
    /// Hanging roots glow in `glow_color`.
    pub root_glow: bool,
    /// How thick a tree's wood is for its size (1: as most; 2: twigs and limbs twice as
    /// wide, a fig's or a baobab's heavy limbs).
    pub stout: f32,
}

impl Default for Genome {
    fn default() -> Self {
        Self {
            name: "plant".into(),
            form: Form::Fern,
            height_m: 0.7,
            spread: 0.3,
            count: 9,
            divergence_deg: 137.5,
            whorl: 0,
            basal: 0,
            stems: 1,
            arch: 1.0,
            trunk_m: 0.0,
            habit: Habit::Rounded,
            leaf_organ: LeafOrgan::Blade,
            leaf_m: 0.08,
            leaf_width: 0.45,
            leaf_widest: 0.4,
            division: 2,
            pinnae: 22,
            lobes: 0,
            lobe_depth: 0.0,
            palmate_lobes: false,
            teeth: 0,
            fleshy: 0.0,
            inflorescence: Inflorescence::None,
            flower_organ: FlowerOrgan::Flower,
            flowers: 1,
            petals: 5,
            petal_m: 0.014,
            petal_width: 0.7,
            tube: 0.0,
            ruffle: 0.0,
            lip: 0.0,
            nod: 0.0,
            cup: 0.25,
            whorls: 1,
            cap: Cap::Convex,
            gills: 48,
            ring: false,
            warts: 0,
            ribs: 0,
            twist: 0.0,
            spines: 0,
            roots: 0,
            aerial_roots: 0,
            buttress: 0.0,
            twine: 0.0,
            foliage: [0.06, 0.17, 0.035],
            stem: [0.16, 0.28, 0.07],
            flower: [0.86, 0.85, 0.8],
            accent: [0.75, 0.62, 0.08],
            glow: Glow::None,
            glow_color: [0.2, 0.9, 0.7],
            glow_strength: 60.0,
            blossom: 0.25,
            blossom_tips: false,
            blossom_cover: 0.0,
            blossom_m: 0.0,
            in_leaf: 1.0,
            hang_m: 0.0,
            fruit_m: 0.0,
            fruit_width: 0.8,
            fruit_point: 0.3,
            fruit_color: [0.5, 0.05, 0.03],
            in_fruit: 0.0,
            stilt_roots: 0,
            stilt_m: 2.0,
            stilt_arch: 0.6,
            root_curtains: 0.0,
            root_pillars: 0.0,
            root_pegs: 0,
            root_peg_m: 0.2,
            surface_roots: 0,
            root_glow: false,
            stout: 1.0,
        }
    }
}

fn child(spawn: &str) -> Child {
    Child {
        spawn: spawn.into(),
        ..Default::default()
    }
}

fn scale(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Dead and dry: toward straw-brown.
fn withered(c: [f32; 3]) -> [f32; 3] {
    mix(c, [0.32, 0.2, 0.07], 0.8)
}

type Nodes = BTreeMap<String, Node>;

impl Genome {
    /// A genome of `form` with that form's usual numbers.
    pub fn of(form: Form, name: &str) -> Self {
        let base = Self {
            name: name.into(),
            form,
            ..Default::default()
        };
        match form {
            Form::Fern => base,
            Form::Fungus => Self {
                height_m: 0.1,
                spread: 0.45,
                count: 1,
                stem: [0.78, 0.74, 0.62],
                flower: [0.45, 0.28, 0.14],
                accent: [0.8, 0.74, 0.6],
                ..base
            },
            Form::Climber => Self {
                height_m: 5.0,
                count: 3,
                leaf_m: 0.07,
                leaf_width: 0.85,
                leaf_widest: 0.35,
                division: 0,
                lobes: 2,
                lobe_depth: 0.35,
                stem: [0.2, 0.16, 0.1],
                ..base
            },
            Form::Herb => Self {
                height_m: 0.5,
                count: 8,
                division: 0,
                arch: 0.4,
                inflorescence: Inflorescence::Solitary,
                ..base
            },
            Form::Succulent => Self {
                height_m: 0.35,
                count: 26,
                leaf_m: 0.3,
                leaf_width: 0.22,
                leaf_widest: 0.25,
                division: 0,
                fleshy: 0.35,
                foliage: [0.1, 0.2, 0.13],
                ..base
            },
            Form::Cactus => Self {
                height_m: 1.6,
                spread: 0.22,
                count: 0,
                ribs: 14,
                spines: 9,
                foliage: [0.08, 0.2, 0.1],
                accent: [0.85, 0.8, 0.6],
                ..base
            },
            Form::Rooted => Self {
                height_m: 5.0,
                trunk_m: 3.5,
                spread: 0.06,
                count: 16,
                leaf_organ: LeafOrgan::Frond,
                leaf_m: 2.2,
                division: 1,
                pinnae: 34,
                roots: 6,
                buttress: 0.5,
                stem: [0.2, 0.15, 0.1],
                ..base
            },
            Form::Tree => Self {
                height_m: 10.0,
                count: 22,
                spread: 0.5,
                trunk_m: 2.0,
                leaf_m: 0.14,
                leaf_width: 0.55,
                leaf_widest: 0.5,
                division: 0,
                stem: [0.16, 0.13, 0.1],
                ..base
            },
        }
    }

    fn phyllotaxis(&self) -> Phyllotaxis {
        match self.whorl {
            0 => Phyllotaxis::Spiral(self.divergence_deg),
            1 => Phyllotaxis::Alternate,
            2 => Phyllotaxis::Opposite,
            n => Phyllotaxis::Whorl(n),
        }
    }

    fn glows(&self, part: Glow) -> bool {
        match self.glow {
            Glow::None => false,
            Glow::All => true,
            g => g == part,
        }
    }

    /// Days from seed to its prime: grown, in flower, the youngest fronds still unrolling.
    pub fn mature_days(&self) -> f32 {
        match self.form {
            Form::Fern => {
                self.count as f32 * 1.5 + 22.0 + if self.trunk_m > 0.0 { 30.0 } else { 0.0 }
            }
            Form::Fungus => 16.0 + self.count as f32 * 0.7,
            Form::Climber => self.climber_nodes() as f32 * 1.2 + self.count as f32 * 4.0 + 34.0,
            Form::Herb => {
                self.count as f32 * 3.0
                    + self.flowers.min(60) as f32 * 0.8
                    + (self.basal + self.stems) as f32
                    + if matches!(
                        self.inflorescence,
                        Inflorescence::Umbel | Inflorescence::Panicle
                    ) {
                        52.0
                    } else {
                        36.0
                    }
            }
            Form::Succulent => self.count as f32 * 1.5 + 60.0,
            Form::Cactus => 120.0,
            Form::Rooted => 70.0 + self.count as f32 * 1.5,
            // Midsummer of its last growing season, in full leaf.
            Form::Tree => (self.tree_years() - 1) as f32 * 365.0 + 200.0,
        }
    }

    fn climber_nodes(&self) -> u32 {
        let internode = (self.leaf_m * 0.85).max(0.03);
        ((self.height_m * 1.15 / internode) as u32).clamp(12, 90)
    }

    /// The trunk or post a climber of this kind wants.
    pub fn support(&self) -> Option<Support> {
        (self.form == Form::Climber).then_some(Support {
            radius_m: 0.22,
            height_m: self.height_m,
        })
    }

    /// The growth graph this genome unfolds into.
    pub fn graph(&self) -> PlantGraph {
        let mut nodes = Nodes::new();
        let root = match self.form {
            Form::Fern => self.fern(&mut nodes),
            Form::Fungus => self.fungus(&mut nodes),
            Form::Climber => self.climber(&mut nodes),
            Form::Herb => self.herb(&mut nodes),
            Form::Succulent => self.succulent(&mut nodes),
            Form::Cactus => self.cactus(&mut nodes),
            Form::Rooted => self.rooted(&mut nodes),
            Form::Tree => self.tree(&mut nodes),
        };
        PlantGraph {
            name: self.name.clone(),
            root,
            life_days: self.mature_days() * 1.5 + 60.0,
            bark_species: (self.form == Form::Tree).then(|| "oak".to_string()),
            support: self.support(),
            glow_color: self.glow_color,
            glow_strength: self.glow_strength,
            nodes,
        }
    }

    // ---- organs shared between forms ----

    fn frond(&self, length: f32) -> Frond {
        Frond {
            length_m: (length * 0.85, length * 1.1),
            stipe: if self.division == 0 { 0.15 } else { 0.17 },
            pinnae: self.pinnae.max(3),
            width: self.spread.clamp(0.06, 1.2),
            widest: self.leaf_widest.clamp(0.1, 0.85),
            division: self.division.min(3),
            pinna_angle_deg: 74.0 - 10.0 * self.arch.min(2.0),
            pinna_width: self.leaf_width.clamp(0.08, 0.6),
            arch: 0.25 + 0.75 * self.arch,
            grow_days: 24.0,
            color: self.foliage,
            old_color: withered(self.foliage),
            stipe_color: mix(self.stem, [0.14, 0.1, 0.05], 0.5),
            stipe_radius_m: (0.0035 * length / 0.7).clamp(0.0012, 0.03),
            glow: self.glows(Glow::Foliage),
            ..Default::default()
        }
    }

    fn leaf(&self) -> Leaf {
        let kind = match self.division {
            1 => LeafKind::Pinnate(self.pinnae.clamp(2, 12)),
            2 => LeafKind::Palmate(self.pinnae.clamp(3, 9)),
            3 => LeafKind::Trifoliate,
            _ => LeafKind::Simple,
        };
        let stalk = if self.fleshy > 0.0 { 0.02 } else { 0.25 };
        Leaf {
            kind,
            petiole_m: (self.leaf_m * stalk * 0.7, self.leaf_m * stalk * 1.2),
            petiole_radius_m: (self.leaf_m * 0.015).clamp(0.0006, 0.01),
            blade_m: (self.leaf_m * 0.85, self.leaf_m * 1.15),
            width: self.leaf_width,
            widest: self.leaf_widest,
            teeth: self.teeth,
            tooth_depth: if self.teeth > 0 { 0.22 } else { 0.0 },
            droop: (0.15 + 0.3 * self.arch).min(0.9),
            grow_days: 12.0,
            color: self.foliage,
            old_color: withered(self.foliage),
            lobes: self.lobes,
            lobe_depth: self.lobe_depth,
            palmate_lobes: self.palmate_lobes,
            thickness: self.fleshy,
            glow: self.glows(Glow::Foliage),
            ..Default::default()
        }
    }

    /// A cap's outline, its button, the share of the outline under the rim (gills), and its
    /// height over its radius.
    #[allow(clippy::type_complexity)]
    fn cap_shape(&self) -> (Vec<(f32, f32)>, Vec<(f32, f32)>, f32, f32) {
        let button = vec![
            (0.0, 0.16),
            (0.2, 0.34),
            (0.5, 0.46),
            (0.8, 0.4),
            (0.95, 0.22),
            (1.0, 0.0),
        ];
        match self.cap {
            Cap::Convex => (
                vec![
                    (0.0, 0.14),
                    (0.02, 0.55),
                    (0.1, 1.0),
                    (0.42, 0.95),
                    (0.8, 0.62),
                    (0.97, 0.25),
                    (1.0, 0.0),
                ],
                button,
                2.0 / 6.0,
                0.68,
            ),
            Cap::Flat => (
                vec![
                    (0.0, 0.12),
                    (0.1, 0.55),
                    (0.3, 1.0),
                    (0.62, 0.92),
                    (0.9, 0.55),
                    (1.0, 0.2),
                    (1.0, 0.0),
                ],
                button,
                2.0 / 6.0,
                0.22,
            ),
            Cap::Funnel => (
                vec![
                    (0.0, 0.14),
                    (0.45, 0.42),
                    (0.9, 0.95),
                    (1.0, 1.0),
                    (0.97, 0.8),
                    (0.8, 0.4),
                    (0.66, 0.12),
                    (0.62, 0.0),
                ],
                vec![
                    (0.0, 0.14),
                    (0.4, 0.2),
                    (0.8, 0.34),
                    (0.95, 0.36),
                    (1.0, 0.3),
                    (1.0, 0.2),
                    (0.98, 0.1),
                    (0.97, 0.0),
                ],
                3.0 / 7.0,
                1.1,
            ),
            Cap::Conical => (
                vec![
                    (0.0, 0.1),
                    (0.0, 0.5),
                    (0.04, 1.0),
                    (0.3, 0.86),
                    (0.7, 0.46),
                    (0.95, 0.12),
                    (1.0, 0.0),
                ],
                button,
                2.0 / 6.0,
                1.2,
            ),
            Cap::Bell => (
                vec![
                    (0.0, 0.1),
                    (0.04, 0.55),
                    (0.0, 1.0),
                    (0.3, 0.9),
                    (0.7, 0.62),
                    (0.9, 0.3),
                    (1.0, 0.0),
                ],
                button,
                2.0 / 6.0,
                1.0,
            ),
            Cap::Ball => (
                vec![
                    (0.0, 0.3),
                    (0.12, 0.72),
                    (0.45, 1.0),
                    (0.8, 0.8),
                    (0.96, 0.35),
                    (1.0, 0.0),
                ],
                Vec::new(),
                0.0,
                1.7,
            ),
        }
    }

    /// A cap of `radius`, its skin in `self.flower`, gills and warts in `self.accent`.
    fn cap_body(&self, radius: f32) -> Body {
        let (profile, young_profile, gill_to, tall) = self.cap_shape();
        let gilled = self.gills > 0 && gill_to > 0.0;
        Body {
            height_m: (radius * tall * 0.9, radius * tall * 1.1),
            radius_m: (radius * 0.9, radius * 1.1),
            profile,
            young_profile,
            grow_days: 7.0,
            gills: if gilled { self.gills } else { 0 },
            gill_to: if gilled { gill_to } else { 0.0 },
            gill_color: self.accent,
            // Paler toward the rim, deepest at the center.
            colors: vec![
                (0.0, mix(self.flower, self.accent, 0.5)),
                (gill_to.max(0.05), mix(self.flower, [0.85, 0.8, 0.65], 0.25)),
                (0.75, self.flower),
                (1.0, scale(self.flower, 0.8)),
            ],
            warts: self.warts,
            wart_from: gill_to.max(0.3) + 0.08,
            wart_m: (radius * 0.055).max(0.0012),
            wart_color: if self.glows(Glow::Accents) {
                self.glow_color
            } else {
                [0.9, 0.88, 0.8]
            },
            wart_glow: self.glows(Glow::Accents),
            gloss: 0.35,
            glow: self.glow == Glow::All,
            ..Default::default()
        }
    }

    /// A sac: a lantern, a float, a seed pod.
    fn bulb_body(&self, radius: f32) -> Body {
        Body {
            height_m: (radius * 2.2, radius * 2.8),
            radius_m: (radius * 0.9, radius * 1.1),
            profile: vec![
                (0.0, 0.12),
                (0.15, 0.6),
                (0.45, 1.0),
                (0.75, 0.8),
                (0.95, 0.3),
                (1.0, 0.0),
            ],
            grow_days: 9.0,
            ribs: self.ribs.min(12),
            rib_depth: 0.18,
            twist: self.twist,
            colors: vec![(0.0, self.stem), (0.3, self.flower), (1.0, self.accent)],
            gloss: 0.7,
            glow: self.glows(Glow::Accents),
            ..Default::default()
        }
    }

    /// The generator standing where a flower would, added to `nodes`; its name.
    fn flower_node(&self, nodes: &mut Nodes) -> String {
        let glow = self.glows(Glow::Accents);
        let node = match self.flower_organ {
            FlowerOrgan::Flower => Node::Flower(Flower {
                petals: self.petals.max(1),
                petal_m: (self.petal_m, self.petal_m * self.petal_width),
                petal_color: self.flower,
                center_color: self.accent,
                sepals: self.petals.clamp(3, 6),
                sepal_color: scale(self.foliage, 1.1),
                stamens: if self.tube > 0.3 { 5 } else { 14 },
                bud_days: 10.0,
                open_days: 2.0,
                bloom_days: 90.0,
                cup: self.cup,
                tube: self.tube,
                throat: 0.45,
                whorls: self.whorls.max(1),
                ruffle: self.ruffle,
                lip: self.lip,
                nod: self.nod,
                glow,
                ..Default::default()
            }),
            FlowerOrgan::Head => {
                let r = self.petal_m * 0.42;
                Node::Head(Head {
                    radius_m: (r * 0.9, r * 1.1),
                    dome: self.cup,
                    florets: ((r / 0.0016).powi(2) as u32).clamp(20, 260),
                    bud_color: mix(self.accent, self.foliage, 0.6),
                    disk_color: self.accent,
                    floret_length: 0.1 + 0.9 * self.tube,
                    rays: self.petals,
                    ray_m: (self.petal_m, self.petal_m * self.petal_width),
                    ray_color: self.flower,
                    ray_droop: self.nod,
                    // Great heads are too heavy to look at the sky.
                    tilt: if self.petal_m > 0.06 { 0.9 } else { 0.0 },
                    bracts: 13,
                    bract_color: scale(self.foliage, 1.1),
                    bud_days: 10.0,
                    open_days: 3.0,
                    bloom_days: 90.0,
                    glow,
                    ..Default::default()
                })
            }
            FlowerOrgan::Cap => Node::Body(self.cap_body(self.petal_m)),
            FlowerOrgan::Bulb => Node::Body(self.bulb_body(self.petal_m * 0.6)),
        };
        nodes.insert("flower".into(), node);
        "flower".into()
    }

    fn pedicel(&self, length: f32, apex: &str) -> Axis {
        Axis {
            plastochron_days: 1.0,
            max_nodes: 2,
            internode_m: (length * 0.45, length * 0.55),
            internode_days: 5.0,
            tip_radius_m: (length * 0.02).clamp(0.0005, 0.004),
            thickening_m: 0.0002,
            gravitropism: 0.6 - 0.9 * self.nod,
            wander_deg: 6.0,
            sag: 0.5 * self.nod,
            color: self.stem,
            apex: Some(apex.into()),
            glow: self.glow == Glow::All,
            ..Default::default()
        }
    }

    /// The inflorescence, added to `nodes`: the generator to put at a stem's tip.
    fn inflorescence_node(&self, nodes: &mut Nodes) -> Option<String> {
        if self.inflorescence == Inflorescence::None {
            return None;
        }
        let flower = self.flower_node(nodes);
        let n = self.flowers.max(1);
        let stalk = (self.petal_m * 1.6).max(0.006);
        let rachis = |nodes_n: u32, gap: f32, children: Vec<Child>, apex: Option<String>| Axis {
            plastochron_days: 0.8,
            max_nodes: nodes_n,
            internode_m: (gap * 0.85, gap * 1.15),
            taper_length: 0.5,
            internode_days: 6.0,
            tip_radius_m: (self.height_m * 0.0025).clamp(0.0006, 0.006),
            thickening_m: 0.0002,
            gravitropism: 0.8 - 0.5 * self.arch,
            wander_deg: 3.0,
            sag: 0.25 * self.arch,
            color: self.stem,
            children,
            apex,
            ..Default::default()
        };
        let name = match self.inflorescence {
            Inflorescence::None => unreachable!(),
            Inflorescence::Solitary => return Some(flower),
            Inflorescence::Spike => {
                let gap = (self.petal_m * 0.55).max(0.003);
                let per = self.phyllotaxis();
                nodes.insert(
                    "spike".into(),
                    Node::Axis(rachis(
                        (n / per.per_node()).max(2),
                        gap,
                        vec![Child {
                            angle_deg: 62.0,
                            phyllotaxis: per,
                            ..child(&flower)
                        }],
                        None,
                    )),
                );
                "spike"
            }
            Inflorescence::Raceme => {
                nodes.insert("pedicel".into(), Node::Axis(self.pedicel(stalk, &flower)));
                let per = self.phyllotaxis();
                nodes.insert(
                    "raceme".into(),
                    Node::Axis(rachis(
                        (n / per.per_node()).max(2),
                        // The flowers take the top half of the plant, close set.
                        (self.height_m * 0.5 / n as f32)
                            .clamp(self.petal_m * 0.33, self.petal_m * 1.3)
                            .max(0.004),
                        vec![Child {
                            angle_deg: 55.0,
                            phyllotaxis: per,
                            ..child("pedicel")
                        }],
                        None,
                    )),
                );
                "raceme"
            }
            Inflorescence::Umbel => {
                let compound = n > 24;
                let rays = if compound {
                    (n as f32).sqrt().ceil() as u32 + 2
                } else {
                    n
                };
                let ray_len = if compound { stalk * 4.0 } else { stalk * 2.2 };
                let ray_apex = if compound {
                    nodes.insert(
                        "pedicel".into(),
                        Node::Axis(self.pedicel(stalk * 0.9, &flower)),
                    );
                    nodes.insert(
                        "umbellet".into(),
                        Node::Axis(Axis {
                            kind: AxisKind::Rosette,
                            plastochron_days: 0.3,
                            max_nodes: (n / rays).max(5),
                            internode_m: (0.0003, 0.0004),
                            tip_radius_m: 0.0006,
                            gravitropism: 0.0,
                            wander_deg: 0.0,
                            color: self.stem,
                            children: vec![Child {
                                angle_deg: 38.0,
                                ..child("pedicel")
                            }],
                            ..Default::default()
                        }),
                    );
                    "umbellet"
                } else {
                    flower.as_str()
                };
                let mut ray = self.pedicel(ray_len, ray_apex);
                ray.gravitropism = 0.2;
                nodes.insert("ray".into(), Node::Axis(ray));
                nodes.insert(
                    "umbel".into(),
                    Node::Axis(Axis {
                        kind: AxisKind::Rosette,
                        plastochron_days: 0.3,
                        max_nodes: rays.max(3),
                        internode_m: (0.0004, 0.0006),
                        tip_radius_m: 0.001,
                        gravitropism: 0.0,
                        wander_deg: 0.0,
                        color: self.stem,
                        children: vec![Child {
                            angle_deg: 34.0,
                            ..child("ray")
                        }],
                        ..Default::default()
                    }),
                );
                "umbel"
            }
            Inflorescence::Panicle => {
                nodes.insert("pedicel".into(), Node::Axis(self.pedicel(stalk, &flower)));
                let branches = ((n as f32 / 4.0).ceil() as u32).clamp(3, 24);
                let mut branch = rachis(
                    4,
                    stalk * 1.3,
                    vec![Child {
                        angle_deg: 50.0,
                        phyllotaxis: Phyllotaxis::Alternate,
                        ..child("pedicel")
                    }],
                    Some(flower.clone()),
                );
                branch.gravitropism = 0.3;
                nodes.insert("branchlet".into(), Node::Axis(branch));
                nodes.insert(
                    "panicle".into(),
                    Node::Axis(rachis(
                        branches,
                        stalk * 1.6,
                        vec![Child {
                            angle_deg: 48.0,
                            phyllotaxis: self.phyllotaxis(),
                            ..child("branchlet")
                        }],
                        Some(flower),
                    )),
                );
                "panicle"
            }
        };
        Some(name.into())
    }

    /// Days a tree's flower lasts from bud to petal fall, and the youngest it is seen at
    /// (just open).
    const BLOSSOM_DAYS: f32 = 40.0;
    const BLOSSOM_OPEN: f32 = 13.0;

    /// A tree's blossom, added to `nodes`: its inflorescence (on a hanging stalk with
    /// `hang_m`), each flower turning into a fruit with `fruit_m`. With it, the day of the
    /// year the first ones start and the days until the last do, so that at midsummer
    /// ([`Self::mature_days`]) the share `in_fruit` of them has gone over.
    fn blossom_node(&self, nodes: &mut Nodes) -> Option<(String, f32, f32)> {
        if self.blossom <= 0.0 {
            return None;
        }
        let top = self.inflorescence_node(nodes)?;
        let life = Self::BLOSSOM_DAYS;
        match nodes.get_mut("flower") {
            Some(Node::Flower(f)) => {
                f.bud_days = 9.0;
                f.open_days = 3.0;
                f.bloom_days = life - 12.0;
                // A crown shows blossom or fruit on a twig, not both.
                f.fruit_overlap = 0.0;
                if self.fruit_m > 0.0 {
                    f.then = Some("fruit".into());
                }
            }
            Some(Node::Head(h)) => {
                h.bud_days = 9.0;
                h.open_days = 3.0;
                h.bloom_days = life - 12.0;
                if self.fruit_m > 0.0 {
                    h.then = Some("fruit".into());
                }
            }
            // Lanterns and caps stay.
            _ => {}
        }
        if self.fruit_m > 0.0 {
            let unripe = mix(self.foliage, [0.25, 0.3, 0.1], 0.5);
            nodes.insert(
                "fruit".into(),
                Node::Fruit(Fruit {
                    length_m: self.fruit_m,
                    width_m: self.fruit_m * self.fruit_width,
                    point: self.fruit_point,
                    // Blunt at both ends: a ball, or an egg where it is longer than wide.
                    round: (1.0 - self.fruit_point / 0.2).clamp(0.0, 1.0),
                    swell_days: 14.0,
                    colors: vec![(0.0, unripe), (0.45, unripe), (1.0, self.fruit_color)],
                    ripe_days: 45.0,
                    seeds: 0,
                    drop_days: 0.0,
                    ..Default::default()
                }),
            );
        }
        // A tree's spike or panicle at its real length: the joints stretched to it, the
        // side branches by less.
        if self.blossom_m > 0.0 {
            let stretch = match nodes.get_mut(&top) {
                Some(Node::Axis(a)) => {
                    let now = a.max_nodes as f32 * 0.5 * (a.internode_m.0 + a.internode_m.1);
                    let k = (self.blossom_m / now.max(1e-4)).clamp(0.25, 20.0);
                    a.internode_m = (a.internode_m.0 * k, a.internode_m.1 * k);
                    a.tip_radius_m = (self.blossom_m * 0.012).clamp(0.0008, 0.01);
                    k
                }
                _ => 1.0,
            };
            if let Some(Node::Axis(a)) = nodes.get_mut("branchlet") {
                let k = stretch.sqrt();
                a.internode_m = (a.internode_m.0 * k, a.internode_m.1 * k);
            }
        }
        if self.hang_m > 0.0 {
            // A catkin or a golden chain hangs along its whole length.
            if let Some(Node::Axis(a)) = nodes.get_mut(&top) {
                a.kind = AxisKind::Hanging;
            }
        }
        let top = if self.hang_m > 0.0 {
            // A slack stalk that lets it hang clear of the twig.
            nodes.insert(
                "hanger".into(),
                Node::Axis(Axis {
                    kind: AxisKind::Hanging,
                    plastochron_days: 1.0,
                    max_nodes: 3,
                    internode_m: (self.hang_m * 0.3, self.hang_m * 0.36),
                    internode_days: 6.0,
                    tip_radius_m: (self.hang_m * 0.012).clamp(0.0008, 0.005),
                    thickening_m: 0.0002,
                    wander_deg: 5.0,
                    color: mix(self.stem, self.foliage, 0.4),
                    apex: Some(top),
                    ..Default::default()
                }),
            );
            "hanger".to_string()
        } else {
            top
        };
        // Their ages at midsummer run evenly from just open to `oldest`: the share past
        // petal fall is `in_fruit`.
        let f = self.in_fruit.clamp(0.0, 1.0);
        let (youngest, oldest) = if self.fruit_m <= 0.0 {
            (Self::BLOSSOM_OPEN, life - 6.0)
        } else if f >= 0.98 {
            (life + 25.0, life + 80.0)
        } else {
            let open = Self::BLOSSOM_OPEN;
            (open, ((life - open * f) / (1.0 - f)).min(life + 80.0))
        };
        Some((top, 200.0 - oldest, oldest - youngest))
    }

    // ---- forms ----

    fn fern(&self, nodes: &mut Nodes) -> String {
        nodes.insert("frond".into(), Node::Frond(self.frond(self.height_m)));
        let fronds = self.count.max(1);
        // Fronds leave the crown steeply and arch out; the youngest stand in the middle.
        let lean = 16.0 + 14.0 * self.arch.min(2.0);
        nodes.insert(
            "crown".into(),
            Node::Axis(Axis {
                kind: AxisKind::Rosette,
                plastochron_days: 1.5,
                max_nodes: fronds,
                internode_m: (0.0008, 0.0012),
                internode_days: 4.0,
                tip_radius_m: (self.height_m * 0.012).clamp(0.003, 0.05),
                thickening_m: 0.0003,
                gravitropism: 0.0,
                wander_deg: 0.0,
                color: mix(self.stem, [0.14, 0.1, 0.05], 0.6),
                wood_color: [0.14, 0.1, 0.05],
                children: vec![
                    Child {
                        angle_deg: lean + 14.0,
                        count: fronds / 2,
                        phyllotaxis: self.phyllotaxis(),
                        ..child("frond")
                    },
                    Child {
                        from_node: fronds / 2,
                        angle_deg: lean,
                        phyllotaxis: self.phyllotaxis(),
                        ..child("frond")
                    },
                ],
                ..Default::default()
            }),
        );
        if self.trunk_m <= 0.0 {
            return "crown".into();
        }
        self.trunk(nodes, "crown")
    }

    /// A trunk carrying `crown` at its top: fibrous, flared at the foot, scarred or scaled,
    /// with the roots and aerial roots the genome asks for. Its name.
    fn trunk(&self, nodes: &mut Nodes, crown: &str) -> String {
        // A fern's `spread` is its frond's width: its trunk is a slim fibrous column.
        let girth = if self.form == Form::Fern {
            0.11
        } else {
            self.spread.clamp(0.02, 0.5)
        };
        let r = (self.trunk_m * girth * 0.5).max(0.02);
        let flare = 1.0 + 2.2 * self.buttress;
        let mut children = Vec::new();
        if self.roots > 0 {
            let reach = (r * flare * 9.0).max(0.4);
            nodes.insert(
                "root".into(),
                Node::Axis(Axis {
                    kind: AxisKind::Root,
                    plastochron_days: 2.0,
                    max_nodes: 14,
                    internode_m: (reach / 14.0 * 0.8, reach / 14.0 * 1.2),
                    taper_length: 0.2,
                    internode_days: 6.0,
                    tip_radius_m: r * 0.05,
                    thickening_m: r * flare * 0.035,
                    gravitropism: 0.0,
                    wander_deg: 16.0,
                    color: scale(self.stem, 0.9),
                    wood_color: scale(self.stem, 0.8),
                    lignify_days: 20.0,
                    children: vec![Child {
                        from_node: 4,
                        every: 4,
                        count: 2,
                        angle_deg: 42.0,
                        phyllotaxis: Phyllotaxis::Alternate,
                        scale: 0.6,
                        max_depth: 1,
                        ..child("root")
                    }],
                    ..Default::default()
                }),
            );
            children.push(Child {
                from_node: 0,
                count: 1,
                angle_deg: 86.0,
                phyllotaxis: Phyllotaxis::Whorl(self.roots),
                ..child("root")
            });
        }
        if self.aerial_roots > 0 {
            let drop = self.trunk_m * 0.9;
            nodes.insert(
                "aerial_root".into(),
                Node::Axis(Axis {
                    kind: AxisKind::Hanging,
                    plastochron_days: 1.5,
                    max_nodes: 24,
                    internode_m: (drop / 24.0 * 0.7, drop / 24.0 * 1.3),
                    taper_length: 0.0,
                    internode_days: 6.0,
                    tip_radius_m: (r * 0.04).max(0.002),
                    thickening_m: r * 0.006,
                    gravitropism: -1.0,
                    wander_deg: 7.0,
                    color: mix(self.stem, self.accent, 0.25),
                    wood_color: scale(self.stem, 0.85),
                    lignify_days: 30.0,
                    glow: self.glow == Glow::All,
                    ..Default::default()
                }),
            );
            children.push(Child {
                from_node: 4,
                count: 4,
                angle_deg: 84.0,
                phyllotaxis: Phyllotaxis::Whorl((self.aerial_roots / 4).max(1)),
                ..child("aerial_root")
            });
        }
        nodes.insert(
            "trunk".into(),
            Node::Body(Body {
                height_m: (self.trunk_m * 0.9, self.trunk_m * 1.1),
                radius_m: (r * flare * 0.9, r * flare * 1.1),
                profile: vec![
                    (0.0, 1.0),
                    (0.05, 0.5 + 0.5 / flare),
                    (0.16, 1.05 / flare),
                    (0.5, 0.92 / flare),
                    (0.9, 0.85 / flare),
                    (1.0, 0.8 / flare),
                ],
                grow_days: 40.0,
                ribs: if self.buttress > 0.0 {
                    self.roots.clamp(3, 9)
                } else {
                    self.ribs
                },
                rib_depth: if self.buttress > 0.0 {
                    0.25 + 0.3 * self.buttress
                } else if self.ribs > 0 {
                    0.2
                } else {
                    0.0
                },
                twist: self.twist,
                lean: 0.04 * self.arch,
                colors: vec![
                    (0.0, scale(self.stem, 0.8)),
                    (0.5, self.stem),
                    (1.0, mix(self.stem, self.foliage, 0.3)),
                ],
                warts: self.warts,
                wart_from: 0.15,
                wart_m: r * 0.16,
                wart_color: if self.glows(Glow::Accents) {
                    self.glow_color
                } else {
                    scale(self.stem, 1.4)
                },
                wart_glow: self.glows(Glow::Accents),
                gloss: 0.1,
                children,
                apex: Some(crown.into()),
                glow: false,
                ..Default::default()
            }),
        );
        "trunk".into()
    }

    fn fungus(&self, nodes: &mut Nodes) -> String {
        let ball = self.cap == Cap::Ball;
        let cap_r = (self.height_m * self.spread).max(0.004);
        nodes.insert("cap".into(), Node::Body(self.cap_body(cap_r)));
        let stalk_h = if ball { cap_r * 0.3 } else { self.height_m };
        let stalk_r = if ball {
            cap_r * 0.35
        } else {
            (cap_r * 0.15).max(self.height_m * 0.03)
        };
        // A skirt is drawn into the stalk's own outline: out, down and back in.
        let (profile, widest) = if self.ring && !ball {
            (
                // A bulb in the soil, the stalk, a thin skirt hanging under the cap.
                vec![
                    (-0.03, 0.0),
                    (0.0, 0.72),
                    (0.07, 0.8),
                    (0.17, 0.52),
                    (0.4, 0.44),
                    (0.76, 0.42),
                    (0.775, 0.6),
                    (0.72, 0.92),
                    (0.68, 1.0),
                    (0.705, 0.9),
                    (0.775, 0.58),
                    (0.8, 0.42),
                    (1.0, 0.4),
                ],
                2.0,
            )
        } else {
            (
                vec![
                    (-0.03, 0.0),
                    (0.0, 0.88),
                    (0.08, 1.0),
                    (0.3, 0.72),
                    (0.7, 0.62),
                    (1.0, 0.58),
                ],
                1.0,
            )
        };
        nodes.insert(
            "stalk".into(),
            Node::Body(Body {
                height_m: (stalk_h * 0.85, stalk_h * 1.15),
                radius_m: (stalk_r * widest * 0.9, stalk_r * widest * 1.1),
                profile,
                grow_days: 6.0,
                lean: 0.06 * self.arch,
                upright: 0.9,
                colors: vec![
                    (0.0, scale(self.stem, 0.8)),
                    (0.4, self.stem),
                    (1.0, self.stem),
                ],
                gloss: 0.2,
                apex: Some("cap".into()),
                glow: self.glow == Glow::All,
                ..Default::default()
            }),
        );
        if self.count <= 1 {
            return "stalk".into();
        }
        // A clump from one base: the outer ones lean out and are older.
        nodes.insert(
            "clump".into(),
            Node::Axis(Axis {
                kind: AxisKind::Rosette,
                plastochron_days: 0.7,
                max_nodes: self.count,
                internode_m: (0.001, 0.002),
                internode_days: 2.0,
                // The base they share is in the soil.
                tip_radius_m: 0.0004,
                thickening_m: 0.0,
                gravitropism: 0.0,
                wander_deg: 0.0,
                color: [0.1, 0.075, 0.05],
                children: vec![
                    Child {
                        count: self.count / 2,
                        angle_deg: 20.0,
                        phyllotaxis: self.phyllotaxis(),
                        ..child("stalk")
                    },
                    Child {
                        from_node: self.count / 2,
                        angle_deg: 7.0,
                        scale: 0.75,
                        phyllotaxis: self.phyllotaxis(),
                        ..child("stalk")
                    },
                ],
                ..Default::default()
            }),
        );
        "clump".into()
    }

    fn climber(&self, nodes: &mut Nodes) -> String {
        nodes.insert("leaf".into(), Node::Leaf(self.leaf()));
        let n = self.climber_nodes();
        let internode = (self.height_m * 1.15 / n as f32).max(0.03);
        let mut children = vec![Child {
            angle_deg: 62.0,
            phyllotaxis: if self.whorl == 0 {
                Phyllotaxis::Alternate
            } else {
                self.phyllotaxis()
            },
            ..child("leaf")
        }];
        let leaves = children.clone();
        // Side shoots off each vine: a clinger branches all the way up and mantles its trunk,
        // a twiner puts its length into winding.
        let sides = if self.twine == 0.0 { 5 } else { 2 };
        children.push(Child {
            from_node: 5,
            every: (n / (sides + 1)).max(4),
            count: sides,
            angle_deg: 50.0,
            phyllotaxis: Phyllotaxis::Alternate,
            scale: 0.8,
            ..child("side vine")
        });
        let mut side_children = leaves;
        if let Some(flowers) = self.inflorescence_node(nodes) {
            nodes.insert(
                "spur".into(),
                Node::Axis(Axis {
                    max_nodes: 2,
                    plastochron_days: 1.0,
                    internode_m: (self.leaf_m * 0.3, self.leaf_m * 0.5),
                    internode_days: 5.0,
                    tip_radius_m: 0.0012,
                    gravitropism: 0.3,
                    color: self.stem,
                    apex: Some(flowers),
                    ..Default::default()
                }),
            );
            let spur = Child {
                from_node: 6,
                every: 8,
                angle_deg: 70.0,
                delay_days: 6.0,
                phyllotaxis: Phyllotaxis::Spiral(137.5),
                ..child("spur")
            };
            side_children.push(Child {
                from_node: 3,
                ..spur.clone()
            });
            children.push(spur);
        }
        let vine = |nodes_n: u32, children: Vec<Child>| Axis {
            kind: AxisKind::Vine,
            plastochron_days: 1.2,
            max_nodes: nodes_n,
            internode_m: (internode * 0.8, internode * 1.2),
            taper_length: 0.1,
            internode_days: 6.0,
            tip_radius_m: 0.0018,
            thickening_m: 0.0009,
            gravitropism: 0.5,
            // A clinger wanders over the bark; a twiner keeps to its winding.
            wander_deg: if self.twine == 0.0 { 30.0 } else { 14.0 },
            color: mix(self.stem, self.foliage, 0.5),
            wood_color: self.stem,
            lignify_days: 30.0,
            children,
            twine: self.twine,
            glow: self.glow == Glow::All,
            ..Default::default()
        };
        // Side shoots: shorter, and they do not branch again.
        nodes.insert(
            "side vine".into(),
            Node::Axis(vine((n / 3).max(6), side_children)),
        );
        nodes.insert("vine".into(), Node::Axis(vine(n, children)));
        let vines = self.count.max(1);
        if vines == 1 {
            return "vine".into();
        }
        // Several vines from one foot, each its own way up (or out over the ground).
        nodes.insert(
            "foot".into(),
            Node::Axis(Axis {
                kind: AxisKind::Rosette,
                plastochron_days: 4.0,
                max_nodes: vines,
                internode_m: (0.001, 0.002),
                internode_days: 2.0,
                tip_radius_m: 0.002,
                thickening_m: 0.0,
                gravitropism: 0.0,
                wander_deg: 0.0,
                color: self.stem,
                children: vec![Child {
                    angle_deg: 80.0,
                    phyllotaxis: Phyllotaxis::Spiral(137.5),
                    ..child("vine")
                }],
                ..Default::default()
            }),
        );
        "foot".into()
    }

    fn herb(&self, nodes: &mut Nodes) -> String {
        let leaf = match self.leaf_organ {
            LeafOrgan::Blade => Node::Leaf(self.leaf()),
            // A herb's divided leaves are out of their coils long before it flowers.
            LeafOrgan::Frond => Node::Frond(Frond {
                grow_days: 7.0,
                ..self.frond(self.leaf_m)
            }),
        };
        nodes.insert("leaf".into(), leaf);
        let apex = self.inflorescence_node(nodes);
        let n = self.count.max(2);
        let per = self.phyllotaxis();
        let levels = (n / per.per_node()).max(2);
        let gap = self.height_m / levels as f32;
        nodes.insert(
            "stem".into(),
            Node::Axis(Axis {
                plastochron_days: 3.0,
                max_nodes: levels,
                internode_m: (gap * 0.85, gap * 1.15),
                taper_length: 0.2,
                internode_days: 9.0,
                tip_radius_m: (self.height_m * 0.004).clamp(0.0008, 0.02),
                thickening_m: (self.height_m * 0.0012).min(0.004),
                gravitropism: 0.9 - 0.4 * self.arch,
                wander_deg: 4.0 + 6.0 * self.arch,
                sag: 0.35 * self.arch,
                color: self.stem,
                children: vec![
                    // Big leaves low down, smaller up the stem.
                    Child {
                        count: levels.div_ceil(2),
                        angle_deg: 62.0,
                        phyllotaxis: per,
                        ..child("leaf")
                    },
                    Child {
                        from_node: levels.div_ceil(2),
                        angle_deg: 48.0,
                        scale: 0.6,
                        phyllotaxis: per,
                        ..child("leaf")
                    },
                ],
                apex,
                glow: self.glow == Glow::All,
                ..Default::default()
            }),
        );
        let stems = self.stems.max(1);
        if stems == 1 && self.basal == 0 {
            return "stem".into();
        }
        // A tuft: leaves at the ground round the foot of its flowering stems.
        nodes.insert(
            "tuft".into(),
            Node::Axis(Axis {
                kind: AxisKind::Rosette,
                plastochron_days: 0.8,
                max_nodes: self.basal + stems,
                internode_m: (0.0006, 0.001),
                internode_days: 3.0,
                tip_radius_m: (self.height_m * 0.006).clamp(0.001, 0.01),
                thickening_m: 0.0,
                gravitropism: 0.0,
                wander_deg: 0.0,
                color: mix(self.stem, [0.12, 0.09, 0.05], 0.6),
                children: vec![
                    Child {
                        count: self.basal,
                        angle_deg: 66.0 - 14.0 * (1.0 - self.arch).clamp(0.0, 1.0),
                        phyllotaxis: Phyllotaxis::Spiral(137.5),
                        scale: 1.35,
                        ..child("leaf")
                    },
                    Child {
                        from_node: self.basal,
                        count: stems,
                        angle_deg: if stems == 1 {
                            2.0
                        } else {
                            9.0 + 9.0 * self.arch
                        },
                        phyllotaxis: Phyllotaxis::Spiral(137.5),
                        ..child("stem")
                    },
                ],
                ..Default::default()
            }),
        );
        "tuft".into()
    }

    fn succulent(&self, nodes: &mut Nodes) -> String {
        nodes.insert("leaf".into(), Node::Leaf(self.leaf()));
        let n = self.count.max(6);
        let third = n / 3;
        let mut children = vec![
            // Old leaves lie out flat, the young stand in the middle.
            Child {
                count: third,
                angle_deg: 38.0 + 36.0 * self.arch.min(1.0),
                phyllotaxis: self.phyllotaxis(),
                ..child("leaf")
            },
            Child {
                from_node: third,
                count: third,
                angle_deg: 0.68 * (38.0 + 36.0 * self.arch.min(1.0)),
                scale: 0.9,
                phyllotaxis: self.phyllotaxis(),
                ..child("leaf")
            },
            Child {
                from_node: 2 * third,
                angle_deg: 0.3 * (38.0 + 36.0 * self.arch.min(1.0)),
                scale: 0.7,
                phyllotaxis: self.phyllotaxis(),
                ..child("leaf")
            },
        ];
        if let Some(flowers) = self.inflorescence_node(nodes) {
            nodes.insert(
                "scape".into(),
                Node::Axis(Axis {
                    plastochron_days: 2.0,
                    max_nodes: 6,
                    internode_m: (self.height_m * 0.2, self.height_m * 0.26),
                    internode_days: 10.0,
                    tip_radius_m: (self.height_m * 0.008).max(0.0015),
                    thickening_m: 0.0006,
                    gravitropism: 1.2,
                    wander_deg: 3.0,
                    color: mix(self.stem, self.flower, 0.25),
                    apex: Some(flowers),
                    ..Default::default()
                }),
            );
            children.push(Child {
                from_node: n - 1,
                count: 1,
                angle_deg: 4.0,
                ..child("scape")
            });
        }
        nodes.insert(
            "crown".into(),
            Node::Axis(Axis {
                kind: AxisKind::Rosette,
                plastochron_days: 1.5,
                max_nodes: n,
                internode_m: (0.0012, 0.0018),
                internode_days: 4.0,
                tip_radius_m: (self.leaf_m * 0.06).max(0.004),
                thickening_m: 0.0004,
                gravitropism: 0.0,
                wander_deg: 0.0,
                color: scale(self.foliage, 0.8),
                children,
                ..Default::default()
            }),
        );
        "crown".into()
    }

    fn cactus(&self, nodes: &mut Nodes) -> String {
        let r = (self.height_m * self.spread * 0.5).max(0.02);
        let squat = self.spread > 0.6;
        let column = |h: f32, r: f32, arm: bool, children: Vec<Child>| Body {
            height_m: (h * 0.85, h * 1.15),
            radius_m: (r * 0.9, r * 1.1),
            profile: if squat {
                vec![
                    (0.0, 0.5),
                    (0.2, 0.9),
                    (0.55, 1.0),
                    (0.85, 0.8),
                    (0.97, 0.4),
                    (1.0, 0.0),
                ]
            } else {
                vec![
                    (0.0, 0.7),
                    (0.08, 0.95),
                    (0.5, 1.0),
                    (0.9, 0.92),
                    (0.98, 0.55),
                    (1.0, 0.0),
                ]
            },
            grow_days: 40.0,
            ribs: self.ribs.max(3),
            rib_depth: 0.2,
            twist: self.twist,
            lean: 0.03 * self.arch,
            // An arm leaves the trunk level and turns up in an elbow.
            upright: if arm { 1.0 } else { 0.0 },
            elbow: 0.75,
            colors: vec![
                (0.0, scale(self.foliage, 0.75)),
                (0.3, self.foliage),
                (1.0, scale(self.foliage, 1.2)),
            ],
            spines: self.spines,
            spine_m: (r * 0.35).clamp(0.006, 0.06),
            spine_color: self.accent,
            gloss: 0.3,
            children,
            glow: self.glow == Glow::All,
            ..Default::default()
        };
        let mut children = Vec::new();
        if self.count > 0 {
            nodes.insert(
                "arm".into(),
                Node::Body(column(self.height_m * 0.5, r * 0.8, true, Vec::new())),
            );
            children.push(Child {
                from_node: 3,
                every: 1,
                count: self.count,
                angle_deg: 82.0,
                phyllotaxis: self.phyllotaxis(),
                ..child("arm")
            });
        }
        if self.inflorescence != Inflorescence::None {
            let flower = self.flower_node(nodes);
            children.push(Child {
                from_node: 7,
                count: 1,
                angle_deg: 40.0,
                delay_days: 20.0,
                phyllotaxis: Phyllotaxis::Whorl(self.flowers.clamp(1, 9)),
                ..child(&flower)
            });
        }
        nodes.insert(
            "column".into(),
            Node::Body(column(self.height_m, r, false, children)),
        );
        "column".into()
    }

    fn rooted(&self, nodes: &mut Nodes) -> String {
        let leaf = match self.leaf_organ {
            LeafOrgan::Blade => Node::Leaf(self.leaf()),
            // `spread` is the trunk's girth here: a palm's frond is half as wide as long, its
            // leaflets narrow straps.
            LeafOrgan::Frond => Node::Frond(Frond {
                stipe: 0.12,
                width: 0.5,
                pinna_width: self.leaf_width.clamp(0.04, 0.3),
                pinna_angle_deg: 58.0,
                ..self.frond(self.leaf_m)
            }),
        };
        nodes.insert("leaf".into(), leaf);
        let n = self.count.max(3);
        let mut children = vec![
            Child {
                count: n / 2,
                angle_deg: 70.0 + 20.0 * self.arch.min(1.5),
                phyllotaxis: self.phyllotaxis(),
                ..child("leaf")
            },
            Child {
                from_node: n / 2,
                angle_deg: 34.0,
                phyllotaxis: self.phyllotaxis(),
                ..child("leaf")
            },
        ];
        if let Some(flowers) = self.inflorescence_node(nodes) {
            nodes.insert(
                "scape".into(),
                Node::Axis(Axis {
                    plastochron_days: 2.0,
                    max_nodes: 5,
                    internode_m: (self.leaf_m * 0.1, self.leaf_m * 0.14),
                    internode_days: 10.0,
                    tip_radius_m: 0.006,
                    thickening_m: 0.001,
                    gravitropism: 0.2,
                    sag: 0.8,
                    color: mix(self.stem, self.flower, 0.3),
                    apex: Some(flowers),
                    ..Default::default()
                }),
            );
            children.push(Child {
                from_node: 1,
                every: 3,
                count: 3,
                angle_deg: 75.0,
                phyllotaxis: Phyllotaxis::Spiral(137.5),
                ..child("scape")
            });
        }
        nodes.insert(
            "crown".into(),
            Node::Axis(Axis {
                kind: AxisKind::Rosette,
                plastochron_days: 1.5,
                max_nodes: n,
                internode_m: (0.002, 0.003),
                internode_days: 4.0,
                tip_radius_m: (self.trunk_m * self.spread * 0.3).max(0.01),
                thickening_m: 0.0005,
                gravitropism: 0.0,
                wander_deg: 0.0,
                color: mix(self.stem, self.foliage, 0.4),
                children,
                ..Default::default()
            }),
        );
        self.trunk(nodes, "crown")
    }

    /// Growing seasons a tree of this kind has behind it.
    fn tree_years(&self) -> u32 {
        if self.habit == Habit::Forked {
            // A forking tree counts its flowerings, not its years.
            self.count.clamp(2, 10)
        } else {
            self.count.clamp(3, 40)
        }
    }

    fn tree(&self, nodes: &mut Nodes) -> String {
        let years = self.tree_years();
        let tufted = self.habit == Habit::Forked;
        let mut leaf = self.leaf();
        // A crown of real leaves has hundreds of thousands. Drawn with tens of thousands,
        // each stands for several: as large as it takes to close the crown's shell.
        // The crown's surface, roughly: a dome as wide as its habit makes it.
        let r = self.height_m
            * match self.habit {
                Habit::Columnar => 0.22,
                Habit::Umbrella => 0.62,
                Habit::Spire | Habit::Tiered => 0.38,
                _ => 0.48,
            };
        let shell = std::f32::consts::PI * r * (r + (self.height_m - self.trunk_m).max(r));
        if !tufted && self.division == 0 && self.fleshy == 0.0 {
            let one = self.leaf_m * self.leaf_m * self.leaf_width.min(1.0) * 0.65;
            let grow = (1.5 * shell / (60_000.0 * one.max(1e-5)))
                .sqrt()
                .clamp(1.0, 2.5);
            leaf.blade_m = (leaf.blade_m.0 * grow, leaf.blade_m.1 * grow);
        }
        nodes.insert(
            "leaf".into(),
            Node::Leaf(Leaf {
                // Short stalks: among a crown's thousands of leaves none is seen.
                petiole_m: (
                    (self.leaf_m * 0.06).min(0.008),
                    (self.leaf_m * 0.12).min(0.011),
                ),
                // A tuft's leaves stay two years and hang as a skirt before they fall.
                senesce_days: if tufted { 620.0 } else { 175.0 },
                fade_days: if tufted { 90.0 } else { 20.0 },
                grow_days: 18.0,
                droop: if tufted {
                    0.1 + 0.2 * self.arch
                } else {
                    leaf.droop
                },
                ..leaf
            }),
        );
        let spread = self.spread.min(1.5);
        // Triangles one leaf takes drawn near, roughly: a crown gets as many leaves as keep
        // it within a tree's budget (cut leaves and thick ones cost several plain ones).
        let per_leaf = (5.0 + 30.0 * self.leaf_m)
            * match self.division {
                1 => 0.8 * (2 * self.pinnae.clamp(2, 12) + 1) as f32,
                2 => 1.1 * self.pinnae.clamp(3, 9) as f32,
                3 => 3.0,
                _ => 1.0,
            }
            * if self.fleshy > 0.0 { 2.5 } else { 1.0 };
        // Plain leaves in their tens of thousands are drawn as cards (`CROWDED_LEAVES`).
        let max_leaves = if self.division == 0 && self.fleshy == 0.0 {
            60_000
        } else {
            (190_000.0 / per_leaf).clamp(1_500.0, 20_000.0) as u32
        };
        // What every habit starts from: a round crown, wider with `spread`, filled with leafy
        // spurs on its older wood as the grown oak's is.
        let base = Tree {
            years,
            branch_angle_deg: 28.0 + 30.0 * spread,
            phyllotaxis: self.phyllotaxis(),
            // Narrow crowns keep one leader; wide ones share the light out.
            apical_control: (0.78 - 0.4 * self.spread).clamp(0.3, 0.9),
            plagiotropism: 0.05 + 0.12 * spread,
            gravitropism: 0.14 - 0.12 * self.arch.min(1.0),
            wander_deg: 8.0 + 6.0 * self.arch.min(1.5),
            max_metamers: 12_000,
            max_leaves,
            // A bigger tree's twigs are thicker, and its trunk with them.
            tip_radius_m: (self.height_m * 0.0003).clamp(0.002, 0.004) * self.stout.clamp(0.5, 3.0),
            pipe_exponent: 2.0,
            spur_vigor: 0.2,
            spur_light: 0.4,
            bud_years: 8.0,
            shadow: 0.03,
            color: mix(self.stem, self.foliage, 0.5),
            wood_color: self.stem,
            bole_m: self.trunk_m,
            flare: 0.5 + 2.5 * self.buttress,
            flare_m: 0.5 + 2.0 * self.buttress,
            leaf: Some("leaf".into()),
            leaves_per_node: 9,
            leaf_years: 8,
            leaf_sprays: 0,
            ..Default::default()
        };
        let tree = match self.habit {
            Habit::Rounded => base,
            Habit::Spire => Tree {
                apical_control: 0.86,
                branch_angle_deg: 62.0 + 14.0 * spread,
                plagiotropism: 0.22,
                gravitropism: 0.3,
                order_length: 0.72,
                wander_deg: 5.0,
                shadow_spread: 0.2,
                ..base
            },
            Habit::Tiered => Tree {
                apical_control: 0.82,
                // Limbs only from the buds at each year's tip: a tier a year, trunk between.
                distal_buds: 3,
                max_shoot: 8,
                phyllotaxis: Phyllotaxis::Spiral(self.divergence_deg),
                branch_angle_deg: 84.0,
                plagiotropism: 0.4,
                gravitropism: 0.3,
                order_length: 0.85,
                wander_deg: 4.0,
                bud_years: 2.0,
                spur_light: 0.6,
                ..base
            },
            Habit::Forked => Tree {
                // Even forks, few and thick, one long joint a year, a rosette at each tip. A
                // "year" here is the years between two flowerings: it forks when it flowers.
                bole_m: 0.0,
                apical_control: 0.5,
                distal_buds: 1,
                max_shoot: 1,
                phyllotaxis: Phyllotaxis::Spiral(self.divergence_deg),
                branch_angle_deg: 20.0 + 14.0 * spread,
                fork_deg: 20.0 + 14.0 * spread,
                plagiotropism: 0.0,
                gravitropism: 0.05,
                light_seeking: 0.04,
                order_length: 1.0,
                year_length: 0.78,
                wander_deg: 3.0 + 5.0 * self.arch.min(1.5),
                bud_years: 1.5,
                spur_vigor: 2.0,
                spur_light: 2.0,
                shed_light: 0.0,
                max_metamers: 1_400,
                tip_radius_m: (self.height_m * 0.004).clamp(0.01, 0.06),
                pipe_exponent: 2.2,
                leaves_per_node: self.pinnae.clamp(8, 64),
                leaf_angle_deg: 58.0,
                leaf_years: 1,
                leaf_span: 0.12,
                lignify_days: 20.0,
                ..base
            },
            Habit::Umbrella => Tree {
                apical_control: 0.34,
                branch_angle_deg: 52.0,
                plagiotropism: 0.34,
                gravitropism: 0.02,
                light_seeking: 0.16,
                // The shaded lower limbs go early: a clear trunk under the canopy.
                shed_light: 0.16,
                shadow_spread: 0.7,
                order_length: 0.95,
                leaf_years: 3,
                ..base
            },
            Habit::Weeping => Tree {
                apical_control: 0.5,
                branch_angle_deg: 48.0,
                plagiotropism: 0.1,
                gravitropism: 0.12,
                weep: 0.05 + 0.04 * self.arch.min(2.0),
                order_length: 1.0,
                max_shoot: 5,
                wander_deg: 6.0,
                shed_light: 0.02,
                max_metamers: 16_000,
                spur_vigor: 0.3,
                spur_light: 2.0,
                leaf_years: 3,
                ..base
            },
            Habit::Columnar => Tree {
                apical_control: 0.7,
                branch_angle_deg: 22.0 + 10.0 * spread,
                plagiotropism: 0.0,
                // Limbs turn up beside the leader.
                gravitropism: 0.4,
                light_seeking: 0.03,
                order_length: 0.8,
                wander_deg: 3.0,
                shed_light: 0.0,
                shadow: 0.02,
                max_metamers: 16_000,
                bole_m: self.trunk_m.min(0.8),
                ..base
            },
            Habit::Bottle => Tree {
                // The pipe model with a low exponent: every twig adds much to the trunk.
                apical_control: 0.42,
                max_shoot: 3,
                branch_angle_deg: 50.0,
                plagiotropism: 0.06,
                gravitropism: 0.16,
                order_length: 0.86,
                tip_radius_m: (self.height_m * 0.0007).clamp(0.003, 0.02),
                pipe_exponent: 1.62,
                wander_deg: 14.0,
                max_metamers: 5_000,
                leaf_years: 3,
                flare: 0.25,
                flare_m: 1.0,
                ..base
            },
        };
        // The leader lays about this many metamers a year, so the tree ends near its height.
        let a_year = match self.habit {
            // Its trunk is the long joint, each fork after it shorter.
            Habit::Forked => 3.3 / years as f32,
            Habit::Bottle => 0.5,
            Habit::Weeping => 1.55,
            Habit::Umbrella => 0.52,
            Habit::Tiered => 4.6,
            Habit::Rounded => 1.85,
            Habit::Spire => 3.8,
            Habit::Columnar => 1.6,
        };
        let mut tree = Tree {
            internode_m: (self.height_m / years as f32 / a_year).clamp(0.04, 6.0),
            ..tree
        };
        if let Some((bloom, day, days)) = self.blossom_node(nodes) {
            // A panicle or catkin is many flowers: fewer of them on a tree than single ones.
            let each = match self.inflorescence {
                Inflorescence::None | Inflorescence::Solitary => 1,
                _ => self.flowers.max(1),
            } * match self.flower_organ {
                // A lantern or a cap is a body of hundreds of triangles.
                FlowerOrgan::Bulb | FlowerOrgan::Cap => 24,
                _ if self.fruit_m > 0.0 => 2,
                _ => 1,
            } + 2;
            tree.bloom = Some(bloom);
            tree.bloom_share = self.blossom.clamp(0.0, 1.0);
            tree.bloom_at_tips = self.blossom_tips;
            tree.bloom_angle_deg = if self.hang_m > 0.0 { 80.0 } else { 50.0 };
            tree.max_blooms = (9_000 / each).clamp(12, 1_500);
            tree.bloom_day = day;
            tree.bloom_days = days;
            if self.blossom_cover > 0.0 {
                // Blossom all through the crown's outer wood, not only on this year's.
                tree.bloom_years = 3;
                tree.blooms_per_node = 2;
                // What its flowers cover at their true size, against what they should.
                let flowers = match self.inflorescence {
                    Inflorescence::None | Inflorescence::Solitary => 1,
                    _ => self.flowers.max(1),
                } as f32;
                let one = flowers * std::f32::consts::PI * self.petal_m * self.petal_m;
                let covered = tree.max_blooms as f32 * one;
                tree.bloom_scale = (self.blossom_cover * shell / covered.max(1e-4))
                    .sqrt()
                    .clamp(1.0, 3.0);
            }
        }
        // Its leaves out for 82 days by midsummer in full leaf, only breaking near 0.
        tree.leaf_day = 200.0 - 82.0 * self.in_leaf.clamp(0.03, 1.0);
        tree.roots = self.tree_roots();
        nodes.insert("tree".into(), Node::Tree(tree));
        "tree".into()
    }

    /// The roots a tree of this kind shows above the ground.
    fn tree_roots(&self) -> TreeRoots {
        let knees = self.root_peg_m >= 0.4;
        TreeRoots {
            stilts: self.stilt_roots,
            stilt_height_m: self.stilt_m,
            // Props stand close under the trunk; arches stride out.
            stilt_reach: 0.35 + 0.55 * self.stilt_arch,
            stilt_arch: self.stilt_arch,
            stilt_forks: if self.stilt_arch > 0.3 { 2 } else { 0 },
            stilt_radius: if self.stilt_arch > 0.3 { 0.3 } else { 0.22 },
            // A tree on high arches has all but lost its trunk's foot.
            foot: if self.stilt_roots > 0 {
                1.0 - 0.65 * self.stilt_arch.clamp(0.0, 1.0)
            } else {
                1.0
            },
            hanging_every_m: if self.root_curtains > 0.0 {
                0.5 / self.root_curtains.clamp(0.05, 1.0)
            } else {
                0.0
            },
            // Cords come from limbs an inch through and more.
            hanging_limb_m: 0.025,
            pillars: self.root_pillars,
            pegs: self.root_pegs,
            peg_m: (self.root_peg_m * 0.5, self.root_peg_m * 1.3),
            peg_radius_m: if knees {
                0.05 + 0.06 * self.root_peg_m
            } else {
                0.006
            },
            peg_reach_m: if knees {
                self.height_m * 0.3
            } else {
                self.height_m * 0.55
            },
            surface: self.surface_roots,
            surface_m: (self.height_m * 0.22).clamp(1.0, 3.5),
            color: if self.root_glow {
                self.glow_color
            } else {
                self.stem
            },
            color_mix: if self.root_glow { 1.0 } else { 0.0 },
            glow: self.root_glow,
            ..Default::default()
        }
    }

    /// How level the ground must be for this kind to stand on it (the least its normal may
    /// point up): roots that stand out from a tree are drawn for flat ground.
    pub fn level_ground(&self) -> f32 {
        if self.form != Form::Tree {
            return 0.0;
        }
        // Pillars stand furthest out, then pegs, roots over the ground, stilts.
        if self.root_curtains > 0.0 && self.root_pillars > 0.0 {
            0.997
        } else if self.root_pegs > 0 {
            0.995
        } else if self.surface_roots > 0 {
            0.992
        } else if self.stilt_roots > 0 {
            0.985
        } else {
            0.0
        }
    }

    /// How deep the water may stand where this kind grows, meters: a mangrove on stilts
    /// wades, a swamp cypress stands knee deep, most plants only take a puddle.
    pub fn wade_m(&self) -> f32 {
        if self.form != Form::Tree {
            0.05
        } else if self.stilt_roots > 0 {
            0.3 * self.stilt_m
        } else if self.root_pegs > 0 {
            // Knees and breathing roots stand clear of the water at high tide.
            (0.6 * self.root_peg_m).max(0.05)
        } else {
            0.05
        }
    }

    /// A new kind of `form` drawn from `seed`: its form's usual numbers, each pulled within
    /// what real plants of that form show.
    pub fn random(form: Form, seed: u64) -> Self {
        let mut r = Rng::new(seed ^ 0xf10a_a5ee_d000 ^ (form as u64) << 48);
        let mut g = Self::of(form, &format!("{form:?}-{seed}").to_lowercase());
        let greens = [
            [0.06, 0.17, 0.035],
            [0.04, 0.13, 0.04],
            [0.09, 0.2, 0.04],
            [0.07, 0.15, 0.07],
            [0.1, 0.17, 0.03],
        ];
        let blooms = [
            [0.86, 0.85, 0.8],
            [0.8, 0.62, 0.05],
            [0.55, 0.08, 0.3],
            [0.2, 0.18, 0.6],
            [0.7, 0.07, 0.05],
            [0.75, 0.35, 0.5],
            [0.35, 0.2, 0.55],
            [0.85, 0.4, 0.06],
        ];
        g.foliage = greens[r.range(0.0, greens.len() as f32) as usize % greens.len()];
        g.flower = blooms[r.range(0.0, blooms.len() as f32) as usize % blooms.len()];
        g.arch = r.range(0.3, 1.5);
        let pick = |r: &mut Rng, n: usize| r.range(0.0, n as f32) as usize % n;
        match form {
            Form::Fern => {
                g.height_m = r.range(0.25, 1.4);
                g.spread = r.range(0.14, 0.5);
                g.count = r.range(5.0, 14.0) as u32;
                g.division = pick(&mut r, 4) as u32;
                g.pinnae = r.range(10.0, 34.0) as u32;
                g.leaf_widest = r.range(0.15, 0.55);
                g.leaf_width = r.range(0.14, 0.34);
                if r.f32() < 0.15 {
                    g.trunk_m = r.range(1.0, 4.0);
                    g.height_m = r.range(1.6, 2.8);
                    g.spread = 0.3;
                    g.count = r.range(14.0, 26.0) as u32;
                }
            }
            Form::Fungus => {
                g.height_m = r.range(0.03, 0.2);
                g.spread = r.range(0.2, 0.7);
                g.cap = [
                    Cap::Convex,
                    Cap::Flat,
                    Cap::Funnel,
                    Cap::Conical,
                    Cap::Bell,
                    Cap::Ball,
                ][pick(&mut r, 6)];
                g.count = if r.f32() < 0.5 {
                    1
                } else {
                    r.range(3.0, 12.0) as u32
                };
                g.ring = r.f32() < 0.4;
                g.warts = if r.f32() < 0.3 {
                    r.range(20.0, 70.0) as u32
                } else {
                    0
                };
                let skins = [
                    [0.45, 0.28, 0.14],
                    [0.6, 0.05, 0.03],
                    [0.7, 0.45, 0.08],
                    [0.75, 0.7, 0.6],
                    [0.3, 0.2, 0.3],
                    [0.25, 0.14, 0.08],
                ];
                g.flower = skins[pick(&mut r, skins.len())];
            }
            Form::Climber => {
                g.height_m = r.range(3.0, 7.0);
                g.leaf_m = r.range(0.04, 0.14);
                g.leaf_width = r.range(0.5, 1.0);
                g.lobes = pick(&mut r, 4) as u32;
                g.lobe_depth = r.range(0.2, 0.6);
                g.twine = if r.f32() < 0.5 {
                    0.0
                } else {
                    r.range(0.5, 1.2)
                };
                g.count = r.range(1.0, 4.0) as u32;
                if r.f32() < 0.5 {
                    g.inflorescence = Inflorescence::Solitary;
                    g.petal_m = r.range(0.012, 0.04);
                    g.tube = r.range(0.0, 0.8);
                }
            }
            Form::Herb => {
                g.height_m = r.range(0.15, 1.4);
                g.count = r.range(4.0, 14.0) as u32;
                g.leaf_m = g.height_m * r.range(0.12, 0.35);
                g.leaf_width = r.range(0.15, 0.8);
                g.teeth = if r.f32() < 0.5 {
                    r.range(4.0, 12.0) as u32
                } else {
                    0
                };
                g.division = if r.f32() < 0.6 {
                    0
                } else {
                    1 + pick(&mut r, 3) as u32
                };
                g.pinnae = r.range(3.0, 8.0) as u32;
                g.basal = if r.f32() < 0.7 {
                    r.range(3.0, 9.0) as u32
                } else {
                    0
                };
                g.stems = r.range(1.0, 4.9) as u32;
                g.inflorescence = [
                    Inflorescence::Solitary,
                    Inflorescence::Raceme,
                    Inflorescence::Spike,
                    Inflorescence::Umbel,
                    Inflorescence::Panicle,
                ][pick(&mut r, 5)];
                g.flower_organ = if r.f32() < 0.3 {
                    FlowerOrgan::Head
                } else {
                    FlowerOrgan::Flower
                };
                let solitary = g.inflorescence == Inflorescence::Solitary;
                g.flowers = if solitary {
                    1
                } else {
                    r.range(8.0, 40.0) as u32
                };
                g.petal_m = if solitary {
                    r.range(0.015, 0.06)
                } else {
                    r.range(0.005, 0.02)
                };
                g.petals = if g.flower_organ == FlowerOrgan::Head {
                    [13, 21, 34][pick(&mut r, 3)]
                } else {
                    [3, 4, 5, 5, 6, 8][pick(&mut r, 6)]
                };
                g.petal_width = if g.flower_organ == FlowerOrgan::Head {
                    0.25
                } else {
                    r.range(0.4, 1.0)
                };
                g.tube = if r.f32() < 0.35 {
                    r.range(0.4, 0.85)
                } else {
                    0.0
                };
                g.nod = if g.tube > 0.0 { r.range(0.3, 1.0) } else { 0.0 };
                g.ruffle = if r.f32() < 0.25 {
                    r.range(0.4, 1.0)
                } else {
                    0.0
                };
            }
            Form::Succulent => {
                g.leaf_m = r.range(0.05, 0.6);
                g.height_m = g.leaf_m * 1.4;
                g.count = r.range(14.0, 40.0) as u32;
                g.leaf_width = r.range(0.14, 0.5);
                g.fleshy = r.range(0.2, 0.6);
                g.teeth = if r.f32() < 0.5 {
                    r.range(6.0, 14.0) as u32
                } else {
                    0
                };
                if r.f32() < 0.5 {
                    g.inflorescence = Inflorescence::Raceme;
                    g.flowers = r.range(12.0, 30.0) as u32;
                    g.tube = 0.8;
                    g.nod = 0.7;
                    g.petal_m = g.leaf_m * 0.1;
                }
            }
            Form::Cactus => {
                g.height_m = r.range(0.2, 4.0);
                g.spread = if g.height_m < 0.6 {
                    r.range(0.7, 1.1)
                } else {
                    r.range(0.12, 0.3)
                };
                g.ribs = r.range(8.0, 22.0) as u32;
                g.count = if g.height_m > 2.0 {
                    r.range(0.0, 5.0) as u32
                } else {
                    0
                };
                if r.f32() < 0.6 {
                    g.inflorescence = Inflorescence::Solitary;
                    g.flowers = r.range(1.0, 7.0) as u32;
                    g.petals = 13;
                    g.whorls = 2;
                    g.petal_m = (g.height_m * g.spread * 0.2).clamp(0.015, 0.06);
                    g.petal_width = 0.35;
                }
            }
            Form::Rooted => {
                g.trunk_m = r.range(1.5, 8.0);
                g.height_m = g.trunk_m + 1.5;
                g.spread = r.range(0.04, 0.1);
                g.count = r.range(10.0, 26.0) as u32;
                g.leaf_m = r.range(1.2, 3.2);
                g.roots = r.range(3.0, 9.0) as u32;
                g.buttress = r.range(0.0, 1.0);
                g.aerial_roots = if r.f32() < 0.4 {
                    r.range(4.0, 16.0) as u32
                } else {
                    0
                };
                g.spread = r.range(0.05, 0.1);
            }
            Form::Tree => {
                g.habit = Habit::ALL[pick(&mut r, Habit::ALL.len())];
                g.count = r.range(10.0, 22.0) as u32;
                g.height_m = r.range(5.0, 14.0);
                g.spread = r.range(0.15, 1.2);
                g.leaf_m = r.range(0.04, 0.16);
                g.lobes = pick(&mut r, 4) as u32;
                g.lobe_depth = r.range(0.2, 0.6);
                g.buttress = if r.f32() < 0.25 {
                    r.range(0.2, 0.8)
                } else {
                    0.0
                };
                if g.habit == Habit::Forked {
                    g.leaf_m = r.range(0.25, 0.7);
                    g.leaf_width = r.range(0.05, 0.12);
                    g.leaf_widest = 0.3;
                    g.lobes = 0;
                    g.pinnae = r.range(14.0, 30.0) as u32;
                    g.count = r.range(4.0, 9.0) as u32;
                }
            }
        }
        g
    }
}
