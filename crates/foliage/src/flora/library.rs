//! The plant kinds that come with the engine, as genomes: a terrestrial set after real
//! species (proportions from the floras cited in engine-design/foliage-research.md, round
//! 89), and an alien set built on the same forms with one strange thing each.

use engine_world::Biome;

use super::alien::{AlienWorld, alienize};
use super::genome::{Cap, FlowerOrgan, Form, Genome, Glow, Habit, Inflorescence, LeafOrgan};

/// How a kind stands on the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pattern {
    /// Singly, anywhere.
    Scattered,
    /// Patches of several to dozens (ferns from one rhizome, bluebells).
    Clumps,
    /// Loose troops under trees (most mushrooms).
    Troops,
    /// Rings (fairy rings: the mycelium grows outward and fruits at its edge).
    Rings,
    /// On tree trunks: climbers.
    Trunks,
    /// Singly, along where water meets land: on the bank's lip or a few steps out into the
    /// water, as deep as the kind wades ([`Genome::wade_m`]). Its density is over a strip
    /// 24 m wide along the shore. Nowhere in a world that tells of no water.
    Shore,
}

/// A plant kind and where it lives.
#[derive(Debug, Clone)]
pub struct Species {
    pub genome: Genome,
    /// Biomes it grows in.
    pub habitat: &'static [Biome],
    pub pattern: Pattern,
    /// Under trees (1), in the open (-1), or either (0).
    pub shade: f32,
    /// Plants per 100 m² where it does well.
    pub density: f32,
}

use Biome::*;
const WOODS: &[Biome] = &[Temperate, Foothills, OldForest, MarshWood];
const DAMP_WOODS: &[Biome] = &[OldForest, MarshWood, Temperate];
const COOL: &[Biome] = &[Foothills, Alpine, Moorland, Temperate];
const OPEN: &[Biome] = &[Temperate, Downland, Farmland, Foothills, Steppe];
const WET: &[Biome] = &[MarshWood, Delta];
const DRY: &[Biome] = &[DryHills, Mediterranean, Desert];
const HOT: &[Biome] = &[Mediterranean, Desert, Delta];
const DESERT: &[Biome] = &[Desert];
const EVERYWHERE: &[Biome] = &Biome::ALL;

fn sp(
    genome: Genome,
    habitat: &'static [Biome],
    pattern: Pattern,
    shade: f32,
    density: f32,
) -> Species {
    Species {
        genome,
        habitat,
        pattern,
        shade,
        density,
    }
}

/// Earth's trees the generator grows whole, each by its own architecture: the ones no wood
/// is planted with, standing alone in open country.
fn trees() -> Vec<Species> {
    use Pattern::*;
    let tree = |name: &str| Genome::of(Form::Tree, name);
    vec![
        sp(
            // Adansonia digitata: 10-20 m, a trunk 3-7 m through holding water, stubby
            // limbs like roots in the air, leaves of five to seven fingers.
            Genome {
                habit: Habit::Bottle,
                height_m: 13.0,
                count: 34,
                trunk_m: 4.5,
                spread: 0.7,
                arch: 0.6,
                leaf_m: 0.16,
                leaf_width: 0.9,
                division: 2,
                pinnae: 5,
                foliage: [0.07, 0.17, 0.04],
                stem: [0.21, 0.17, 0.15],
                // Flowers a hand across hang on long stalks and open for one night; the
                // pods, velvet grey-green and the size of a forearm, hang on through the year.
                inflorescence: Inflorescence::Solitary,
                petals: 5,
                petal_m: 0.08,
                petal_width: 0.8,
                ruffle: 0.5,
                nod: 1.0,
                cup: 0.2,
                flower: [0.86, 0.85, 0.78],
                accent: [0.8, 0.74, 0.45],
                blossom: 0.3,
                hang_m: 0.35,
                fruit_m: 0.24,
                fruit_width: 0.42,
                fruit_point: 0.06,
                fruit_color: [0.3, 0.28, 0.15],
                in_fruit: 0.7,
                ..tree("baobab")
            },
            &[DryHills, Steppe],
            Scattered,
            -1.0,
            0.025,
        ),
        sp(
            // Dracaena draco: a bare grey trunk that forks each time it flowers, every
            // dozen years, into an umbrella of sword-leaf rosettes; 8-12 m.
            Genome {
                habit: Habit::Forked,
                height_m: 8.0,
                count: 8,
                spread: 0.5,
                arch: 0.3,
                leaf_m: 0.55,
                leaf_width: 0.07,
                leaf_widest: 0.25,
                pinnae: 46,
                foliage: [0.05, 0.13, 0.07],
                stem: [0.2, 0.18, 0.16],
                // Panicles of small greenish-white flowers at the tips, then orange berries.
                inflorescence: Inflorescence::Panicle,
                flowers: 18,
                petals: 6,
                petal_m: 0.014,
                petal_width: 0.4,
                flower: [0.8, 0.82, 0.68],
                blossom: 0.5,
                blossom_tips: true,
                blossom_m: 0.5,
                fruit_m: 0.035,
                fruit_width: 1.0,
                fruit_point: 0.0,
                fruit_color: [0.82, 0.3, 0.03],
                in_fruit: 0.75,
                ..tree("dragon tree")
            },
            &[Mediterranean, DryHills],
            Scattered,
            -1.0,
            0.04,
        ),
        sp(
            // Yucca brevifolia: 5-9 m, crooked forks, dagger leaves 20-35 cm in tufts, the
            // dead ones shagging the limbs below.
            Genome {
                habit: Habit::Forked,
                height_m: 6.5,
                count: 8,
                spread: 1.2,
                arch: 1.5,
                leaf_m: 0.36,
                leaf_width: 0.06,
                leaf_widest: 0.2,
                pinnae: 60,
                foliage: [0.07, 0.14, 0.05],
                stem: [0.18, 0.13, 0.09],
                // A dense head of waxy cream bells at the tip of a limb that will fork there;
                // then pale green pods.
                inflorescence: Inflorescence::Panicle,
                flowers: 22,
                petals: 6,
                petal_m: 0.035,
                petal_width: 0.5,
                cup: 0.9,
                flower: [0.86, 0.85, 0.7],
                accent: [0.6, 0.65, 0.35],
                blossom: 0.4,
                blossom_tips: true,
                blossom_m: 0.38,
                fruit_m: 0.075,
                fruit_width: 0.55,
                fruit_point: 0.25,
                fruit_color: [0.4, 0.45, 0.22],
                in_fruit: 0.3,
                ..tree("joshua tree")
            },
            DESERT,
            Scattered,
            -1.0,
            0.07,
        ),
        sp(
            // Aloidendron dichotomum: a smooth golden trunk, forks in twos, a rosette of
            // fleshy blue-green leaves at each tip; 5-7 m.
            Genome {
                habit: Habit::Forked,
                height_m: 5.0,
                count: 7,
                spread: 0.7,
                arch: 0.2,
                leaf_m: 0.3,
                leaf_width: 0.16,
                leaf_widest: 0.2,
                fleshy: 0.25,
                pinnae: 24,
                foliage: [0.09, 0.17, 0.11],
                stem: [0.36, 0.28, 0.14],
                // Spikes of canary-yellow tubes above the rosettes.
                inflorescence: Inflorescence::Raceme,
                flowers: 30,
                petals: 6,
                petal_m: 0.045,
                petal_width: 0.45,
                tube: 0.8,
                flower: [0.9, 0.66, 0.03],
                accent: [0.85, 0.4, 0.05],
                blossom: 0.6,
                blossom_tips: true,
                blossom_m: 0.3,
                ..tree("quiver tree")
            },
            &[Desert, DryHills],
            Scattered,
            -1.0,
            0.04,
        ),
        sp(
            // Salix babylonica: 10-15 m, limbs rising to a round crown whose shoots hang to
            // the ground in curtains of narrow leaves.
            Genome {
                habit: Habit::Weeping,
                height_m: 13.0,
                count: 26,
                trunk_m: 3.4,
                spread: 0.9,
                arch: 1.2,
                leaf_m: 0.12,
                leaf_width: 0.16,
                leaf_widest: 0.4,
                foliage: [0.1, 0.2, 0.05],
                stem: [0.15, 0.13, 0.1],
                surface_roots: 5,
                ..tree("weeping willow")
            },
            &[MarshWood, Delta, Farmland],
            Scattered,
            -1.0,
            0.035,
        ),
        sp(
            // Populus nigra 'Italica': a column 20-30 m tall and 3-4 m through, every limb
            // turned up beside the trunk; triangular leaves that flicker.
            Genome {
                habit: Habit::Columnar,
                height_m: 22.0,
                count: 30,
                trunk_m: 1.0,
                spread: 0.3,
                arch: 0.2,
                leaf_m: 0.08,
                leaf_width: 0.95,
                leaf_widest: 0.25,
                teeth: 8,
                foliage: [0.06, 0.17, 0.04],
                stem: [0.14, 0.13, 0.11],
                ..tree("lombardy poplar")
            },
            &[Farmland, Downland, Mediterranean],
            Scattered,
            -1.0,
            0.035,
        ),
        sp(
            // Ceiba pentandra: 25 m and more on plank buttresses, limbs in level tiers.
            Genome {
                habit: Habit::Tiered,
                height_m: 24.0,
                count: 32,
                trunk_m: 9.0,
                spread: 0.8,
                arch: 0.3,
                buttress: 0.8,
                leaf_m: 0.2,
                leaf_width: 0.4,
                foliage: [0.05, 0.16, 0.04],
                stem: [0.2, 0.19, 0.16],
                // The pods, a hand and a half long, hang in clusters and split to let the
                // floss go.
                inflorescence: Inflorescence::Umbel,
                flowers: 4,
                petals: 5,
                petal_m: 0.03,
                flower: [0.85, 0.8, 0.7],
                blossom: 0.12,
                hang_m: 0.08,
                fruit_m: 0.16,
                fruit_width: 0.3,
                fruit_point: 0.5,
                fruit_color: [0.3, 0.22, 0.12],
                in_fruit: 1.0,
                surface_roots: 6,
                ..tree("kapok")
            },
            &[Delta],
            Scattered,
            -1.0,
            0.022,
        ),
        sp(
            // Samanea saman: a short trunk under a dome wider than it is tall, small leaflets
            // that fold at night.
            Genome {
                habit: Habit::Umbrella,
                height_m: 14.0,
                count: 30,
                trunk_m: 3.0,
                spread: 1.2,
                arch: 0.5,
                leaf_m: 0.09,
                leaf_width: 0.5,
                foliage: [0.05, 0.15, 0.03],
                stem: [0.13, 0.11, 0.09],
                // Pink powder puffs stand all over the top of the crown; flat dark pods after.
                inflorescence: Inflorescence::Solitary,
                petals: 26,
                whorls: 2,
                petal_m: 0.045,
                petal_width: 0.07,
                cup: 0.7,
                flower: [0.8, 0.3, 0.45],
                accent: [0.85, 0.8, 0.7],
                blossom: 0.5,
                fruit_m: 0.16,
                fruit_width: 0.14,
                fruit_point: 0.2,
                fruit_color: [0.1, 0.07, 0.05],
                in_fruit: 0.25,
                blossom_cover: 0.22,
                surface_roots: 7,
                ..tree("rain tree")
            },
            &[Delta, Steppe],
            Scattered,
            -1.0,
            0.03,
        ),
        sp(
            // Prunus serrulata: a low wide crown lost in pale pink blossom before the
            // leaves are out; small dark cherries after.
            Genome {
                habit: Habit::Rounded,
                height_m: 7.0,
                count: 22,
                trunk_m: 1.5,
                spread: 0.6,
                leaf_m: 0.1,
                leaf_width: 0.5,
                teeth: 20,
                foliage: [0.12, 0.16, 0.05],
                stem: [0.16, 0.1, 0.09],
                inflorescence: Inflorescence::Umbel,
                flowers: 4,
                petals: 5,
                whorls: 2,
                petal_m: 0.03,
                petal_width: 0.75,
                flower: [0.9, 0.62, 0.68],
                accent: [0.75, 0.25, 0.35],
                blossom: 1.0,
                in_leaf: 0.12,
                blossom_cover: 0.6,
                ..tree("cherry")
            },
            &[Temperate, Farmland, Foothills],
            Scattered,
            -1.0,
            0.03,
        ),
        sp(
            // Malus domestica: an old orchard tree, broader than tall, hung with red apples.
            Genome {
                habit: Habit::Rounded,
                height_m: 6.0,
                count: 22,
                trunk_m: 1.3,
                spread: 0.7,
                arch: 0.8,
                leaf_m: 0.09,
                leaf_width: 0.6,
                foliage: [0.06, 0.15, 0.04],
                stem: [0.17, 0.14, 0.12],
                inflorescence: Inflorescence::Solitary,
                petals: 5,
                petal_m: 0.02,
                flower: [0.9, 0.82, 0.8],
                blossom: 0.3,
                fruit_m: 0.07,
                fruit_width: 1.05,
                fruit_point: 0.1,
                fruit_color: [0.62, 0.05, 0.03],
                in_fruit: 1.0,
                ..tree("apple tree")
            },
            &[Farmland, Temperate, Downland],
            Scattered,
            -1.0,
            0.03,
        ),
        sp(
            // Citrus sinensis: a dense dark ball of a tree carrying white blossom and
            // ripe oranges at once.
            Genome {
                habit: Habit::Rounded,
                height_m: 5.0,
                count: 20,
                trunk_m: 0.9,
                spread: 0.6,
                leaf_m: 0.1,
                leaf_width: 0.5,
                foliage: [0.03, 0.11, 0.03],
                stem: [0.2, 0.17, 0.12],
                inflorescence: Inflorescence::Solitary,
                petals: 5,
                petal_m: 0.022,
                petal_width: 0.5,
                flower: [0.9, 0.9, 0.85],
                accent: [0.85, 0.7, 0.1],
                blossom: 0.35,
                fruit_m: 0.075,
                fruit_width: 1.0,
                fruit_point: 0.0,
                fruit_color: [0.9, 0.36, 0.02],
                in_fruit: 0.7,
                ..tree("orange tree")
            },
            &[Mediterranean, Farmland],
            Scattered,
            -1.0,
            0.04,
        ),
        sp(
            // Jacaranda mimosifolia: an open spreading crown that turns violet-blue all
            // over, the flowers out ahead of the ferny leaves.
            Genome {
                habit: Habit::Rounded,
                height_m: 11.0,
                count: 22,
                trunk_m: 3.0,
                spread: 0.6,
                leaf_m: 0.08,
                leaf_width: 0.4,
                foliage: [0.07, 0.17, 0.04],
                stem: [0.2, 0.17, 0.14],
                inflorescence: Inflorescence::Panicle,
                flowers: 10,
                petals: 5,
                petal_m: 0.045,
                petal_width: 0.5,
                tube: 0.7,
                flower: [0.3, 0.22, 0.75],
                accent: [0.8, 0.8, 0.85],
                blossom: 0.9,
                blossom_m: 0.25,
                in_leaf: 0.2,
                blossom_cover: 0.65,
                ..tree("jacaranda")
            },
            &[Mediterranean, DryHills, Steppe],
            Scattered,
            -1.0,
            0.03,
        ),
        sp(
            // Delonix regia: a flat wide parasol, scarlet from end to end when it flowers,
            // with sword-long dark pods hanging under it.
            Genome {
                habit: Habit::Umbrella,
                height_m: 7.5,
                count: 20,
                trunk_m: 2.5,
                spread: 1.2,
                leaf_m: 0.09,
                leaf_width: 0.4,
                buttress: 0.3,
                foliage: [0.06, 0.18, 0.04],
                stem: [0.22, 0.2, 0.17],
                inflorescence: Inflorescence::Umbel,
                flowers: 5,
                petals: 5,
                petal_m: 0.055,
                petal_width: 0.7,
                ruffle: 0.6,
                flower: [0.85, 0.07, 0.02],
                accent: [0.9, 0.6, 0.1],
                blossom: 0.9,
                in_leaf: 0.6,
                fruit_m: 0.4,
                fruit_width: 0.1,
                fruit_point: 0.1,
                fruit_color: [0.08, 0.05, 0.04],
                in_fruit: 0.04,
                arch: 0.5,
                blossom_cover: 0.5,
                ..tree("flame tree")
            },
            &[Delta, Steppe, Desert],
            Scattered,
            -1.0,
            0.02,
        ),
        sp(
            // Laburnum anagyroides: a small tree hung with yellow chains the length of a
            // forearm.
            Genome {
                habit: Habit::Rounded,
                height_m: 5.0,
                count: 14,
                trunk_m: 1.6,
                spread: 0.6,
                arch: 0.9,
                leaf_m: 0.07,
                leaf_width: 0.45,
                foliage: [0.08, 0.17, 0.05],
                stem: [0.14, 0.16, 0.1],
                inflorescence: Inflorescence::Raceme,
                flowers: 26,
                petals: 5,
                lip: 0.5,
                petal_m: 0.02,
                petal_width: 0.7,
                flower: [0.9, 0.72, 0.03],
                blossom: 0.9,
                blossom_m: 0.3,
                hang_m: 0.03,
                in_leaf: 0.6,
                blossom_cover: 0.4,
                ..tree("laburnum")
            },
            &[Foothills, Temperate, Alpine],
            Scattered,
            -1.0,
            0.025,
        ),
        sp(
            // Rhizophora mangle: 5-10 m at the water's edge, standing on arches of stilt
            // roots that leave the trunk up to 3 m high and stride out, each sending
            // further arches on; leathery leaves at the twig ends, and seedlings a hand
            // and a half long hanging like green pencils until they drop.
            Genome {
                habit: Habit::Rounded,
                height_m: 7.0,
                count: 22,
                trunk_m: 2.2,
                spread: 0.8,
                leaf_m: 0.11,
                leaf_width: 0.45,
                leaf_widest: 0.5,
                foliage: [0.04, 0.13, 0.035],
                stem: [0.2, 0.15, 0.12],
                stilt_roots: 22,
                stilt_m: 2.8,
                stilt_arch: 0.85,
                inflorescence: Inflorescence::Umbel,
                flowers: 2,
                petals: 4,
                petal_m: 0.012,
                flower: [0.85, 0.8, 0.5],
                blossom: 0.35,
                hang_m: 0.04,
                fruit_m: 0.28,
                fruit_width: 0.07,
                fruit_point: 0.6,
                fruit_color: [0.2, 0.26, 0.07],
                in_fruit: 0.9,
                ..tree("red mangrove")
            },
            &[Delta],
            Shore,
            -1.0,
            0.8,
        ),
        sp(
            // Avicennia marina: a low grey-leaved tree whose roots run out under the mud
            // and send up breathing pegs, pencil-thin and a hand high, in their hundreds.
            Genome {
                habit: Habit::Rounded,
                height_m: 7.0,
                count: 22,
                trunk_m: 1.2,
                spread: 0.7,
                leaf_m: 0.08,
                leaf_width: 0.4,
                foliage: [0.09, 0.15, 0.08],
                stem: [0.3, 0.29, 0.26],
                root_pegs: 520,
                root_peg_m: 0.22,
                ..tree("grey mangrove")
            },
            &[Delta],
            Shore,
            -1.0,
            0.3,
        ),
        sp(
            // Ficus benghalensis: a crown far wider than tall on level limbs, which let down
            // cords of root; those that reach the ground thicken into pillars, and the tree
            // walks outward on them. Large leathery leaves, figs the size of a cherry.
            Genome {
                habit: Habit::Umbrella,
                height_m: 13.0,
                count: 34,
                trunk_m: 3.5,
                spread: 1.3,
                arch: 0.2,
                stout: 1.3,
                buttress: 0.3,
                leaf_m: 0.18,
                leaf_width: 0.6,
                foliage: [0.04, 0.13, 0.03],
                stem: [0.21, 0.195, 0.17],
                root_curtains: 0.5,
                root_pillars: 0.5,
                surface_roots: 7,
                // Its flowers are inside the figs: only the figs show.
                inflorescence: Inflorescence::Solitary,
                petals: 3,
                petal_m: 0.004,
                blossom: 0.25,
                fruit_m: 0.02,
                fruit_width: 1.0,
                fruit_point: 0.0,
                fruit_color: [0.7, 0.13, 0.03],
                in_fruit: 1.0,
                ..tree("banyan")
            },
            &[Delta, Steppe],
            Scattered,
            -1.0,
            0.014,
        ),
        sp(
            // Taxodium distichum: a spire on a fluted, flared foot in standing water, with
            // knees, woody cones knee to waist high, standing out of the mud round it.
            Genome {
                habit: Habit::Spire,
                height_m: 20.0,
                count: 22,
                trunk_m: 5.0,
                spread: 0.35,
                buttress: 0.7,
                leaf_m: 0.09,
                leaf_width: 0.25,
                foliage: [0.09, 0.2, 0.05],
                stem: [0.2, 0.14, 0.1],
                root_pegs: 26,
                root_peg_m: 0.7,
                ..tree("swamp cypress")
            },
            &[MarshWood, Delta],
            Scattered,
            -1.0,
            0.03,
        ),
    ]
}

/// Alien trees: the same architectures, each with one strange thing.
fn alien_trees() -> Vec<Species> {
    use Pattern::*;
    let tree = |name: &str| Genome::of(Form::Tree, name);
    vec![
        sp(
            // A weeping tree whose curtains shine.
            Genome {
                habit: Habit::Weeping,
                height_m: 11.0,
                count: 24,
                trunk_m: 2.5,
                spread: 0.9,
                arch: 2.0,
                leaf_m: 0.14,
                leaf_width: 0.12,
                glow: Glow::Foliage,
                // Tens of thousands of leaves shine together: each one dimly.
                glow_strength: 14.0,
                stem: [0.1, 0.1, 0.14],
                ..tree("lantern willow")
            },
            EVERYWHERE,
            Scattered,
            -1.0,
            0.04,
        ),
        sp(
            // A water tank of a tree, its few leaves round plates.
            Genome {
                habit: Habit::Bottle,
                height_m: 9.0,
                count: 30,
                trunk_m: 3.0,
                spread: 0.5,
                leaf_m: 0.3,
                leaf_width: 1.0,
                leaf_widest: 0.5,
                fleshy: 0.08,
                stem: [0.3, 0.2, 0.26],
                ..tree("tank tree")
            },
            EVERYWHERE,
            Scattered,
            -1.0,
            0.03,
        ),
        sp(
            // Forks in threes of bare coral limbs, a rosette of blades at each tip.
            Genome {
                habit: Habit::Forked,
                height_m: 7.0,
                count: 7,
                spread: 0.9,
                arch: 0.4,
                divergence_deg: 120.0,
                leaf_m: 0.45,
                leaf_width: 0.12,
                fleshy: 0.2,
                pinnae: 30,
                glow: Glow::Foliage,
                stem: [0.45, 0.2, 0.2],
                ..tree("coral fork")
            },
            EVERYWHERE,
            Scattered,
            -1.0,
            0.06,
        ),
        sp(
            // A spire of level whorls, leaves like hands.
            Genome {
                habit: Habit::Tiered,
                height_m: 18.0,
                count: 30,
                trunk_m: 5.0,
                spread: 0.6,
                leaf_m: 0.3,
                leaf_width: 0.9,
                lobes: 5,
                lobe_depth: 0.5,
                stem: [0.12, 0.14, 0.2],
                // Lanterns hang under every tier and shine at dusk.
                inflorescence: Inflorescence::Solitary,
                flower_organ: FlowerOrgan::Bulb,
                petal_m: 0.16,
                ribs: 6,
                flower: [0.75, 0.5, 0.15],
                accent: [0.9, 0.75, 0.3],
                glow: Glow::Accents,
                glow_color: [1.0, 0.7, 0.25],
                glow_strength: 40.0,
                blossom: 0.2,
                hang_m: 0.45,
                ..tree("pagoda tree")
            },
            EVERYWHERE,
            Scattered,
            -1.0,
            0.03,
        ),
        sp(
            // A parasol on a tall bare pole.
            Genome {
                habit: Habit::Umbrella,
                height_m: 12.0,
                count: 28,
                trunk_m: 6.0,
                spread: 1.2,
                leaf_m: 0.2,
                leaf_width: 0.3,
                stem: [0.2, 0.16, 0.22],
                // Violet stars, then blue-green fruit the size of a fist hanging under
                // the canopy.
                inflorescence: Inflorescence::Solitary,
                petals: 6,
                petal_m: 0.05,
                petal_width: 0.35,
                flower: [0.5, 0.2, 0.7],
                accent: [0.9, 0.9, 0.5],
                blossom: 0.3,
                hang_m: 0.3,
                fruit_m: 0.1,
                fruit_width: 0.9,
                fruit_point: 0.1,
                fruit_color: [0.08, 0.5, 0.6],
                in_fruit: 0.75,
                ..tree("parasol tree")
            },
            EVERYWHERE,
            Scattered,
            -1.0,
            0.04,
        ),
        sp(
            // A round crown carried high on a few tall arches, with no trunk under it.
            Genome {
                habit: Habit::Rounded,
                height_m: 12.0,
                count: 24,
                trunk_m: 5.5,
                spread: 0.8,
                leaf_m: 0.12,
                leaf_width: 0.7,
                stem: [0.16, 0.14, 0.2],
                stilt_roots: 7,
                stilt_m: 5.5,
                stilt_arch: 1.0,
                ..tree("strider tree")
            },
            EVERYWHERE,
            Scattered,
            -1.0,
            0.03,
        ),
        sp(
            // A wide low crown on pillars, hung with cords of root that shine.
            Genome {
                habit: Habit::Umbrella,
                height_m: 11.0,
                count: 30,
                trunk_m: 2.5,
                spread: 1.3,
                arch: 0.4,
                leaf_m: 0.14,
                leaf_width: 0.5,
                stem: [0.13, 0.13, 0.17],
                glow_color: [0.2, 0.9, 0.8],
                glow_strength: 40.0,
                stout: 1.3,
                root_curtains: 0.7,
                root_pillars: 0.4,
                root_glow: true,
                ..tree("harp tree")
            },
            EVERYWHERE,
            Scattered,
            -1.0,
            0.03,
        ),
    ]
}

/// Earth's plants: ferns, fungi, climbers, flowering herbs, succulents, cacti, palms and
/// trees.
pub fn terrestrial() -> Vec<Species> {
    let mut all = small();
    all.extend(trees());
    // New kinds go last: an alien world draws its counterpart of each kind by its place here.
    all.extend(old_wood());
    all
}

/// The understory and the floor of an old wood.
fn old_wood() -> Vec<Species> {
    use Pattern::*;
    let herb = |name: &str| Genome::of(Form::Herb, name);
    vec![
        sp(
            // Ilex aquifolium: the old wood's evergreen understory, a dense dark cone of
            // glossy spined leaves, red berries on it from autumn.
            Genome {
                habit: Habit::Spire,
                height_m: 4.6,
                count: 26,
                trunk_m: 0.5,
                spread: 0.55,
                leaf_m: 0.065,
                leaf_width: 0.55,
                teeth: 7,
                foliage: [0.02, 0.075, 0.025],
                stem: [0.2, 0.22, 0.17],
                inflorescence: Inflorescence::Umbel,
                flowers: 3,
                petals: 4,
                petal_m: 0.004,
                flower: [0.9, 0.9, 0.85],
                blossom: 0.08,
                fruit_m: 0.009,
                fruit_width: 1.0,
                fruit_color: [0.62, 0.03, 0.02],
                in_fruit: 0.5,
                ..Genome::of(Form::Tree, "holly")
            },
            &[OldForest],
            Scattered,
            1.0,
            0.3,
        ),
        sp(
            // Allium ursinum: broad soft leaves carpeting a damp old wood in spring, a white
            // star-burst of flowers over each pair.
            Genome {
                height_m: 0.32,
                count: 1,
                leaf_m: 0.22,
                leaf_width: 0.3,
                arch: 0.9,
                foliage: [0.07, 0.24, 0.05],
                inflorescence: Inflorescence::Umbel,
                flowers: 14,
                petals: 6,
                petal_m: 0.009,
                petal_width: 0.35,
                flower: [0.92, 0.93, 0.88],
                accent: [0.5, 0.7, 0.3],
                basal: 3,
                ..herb("ramsons")
            },
            &[OldForest],
            Clumps,
            1.0,
            7.0,
        ),
    ]
}

/// Earth's plants under the trees: ferns, fungi, climbers, flowering herbs, succulents,
/// cacti and palms.
fn small() -> Vec<Species> {
    use Pattern::*;
    let fern = |name: &str| Genome::of(Form::Fern, name);
    let fungus = |name: &str| Genome::of(Form::Fungus, name);
    let climber = |name: &str| Genome::of(Form::Climber, name);
    let herb = |name: &str| Genome::of(Form::Herb, name);
    vec![
        // ---- ferns ----
        sp(
            // Dryopteris filix-mas: 50-150 cm, 20-35 pinna pairs, widest at mid blade.
            Genome {
                height_m: 0.95,
                spread: 0.3,
                count: 16,
                pinnae: 28,
                division: 2,
                leaf_widest: 0.5,
                leaf_width: 0.24,
                arch: 0.9,
                ..fern("male fern")
            },
            WOODS,
            Clumps,
            1.0,
            3.0,
        ),
        sp(
            // Athyrium filix-femina: lacier, paler, more arching.
            Genome {
                height_m: 0.8,
                spread: 0.34,
                count: 18,
                pinnae: 24,
                division: 3,
                leaf_widest: 0.45,
                leaf_width: 0.3,
                arch: 1.4,
                foliage: [0.09, 0.22, 0.05],
                ..fern("lady fern")
            },
            DAMP_WOODS,
            Clumps,
            1.0,
            2.5,
        ),
        sp(
            // Pteridium aquilinum: single fronds, stalk as long as the blade, a broad
            // triangle held level.
            Genome {
                height_m: 1.3,
                spread: 0.8,
                count: 4,
                pinnae: 10,
                division: 3,
                leaf_widest: 0.2,
                leaf_width: 0.42,
                arch: 1.5,
                foliage: [0.08, 0.18, 0.03],
                ..fern("bracken")
            },
            COOL,
            Clumps,
            0.0,
            4.0,
        ),
        sp(
            // Asplenium scolopendrium: glossy uncut straps.
            Genome {
                height_m: 0.42,
                spread: 0.17,
                count: 12,
                division: 0,
                arch: 1.1,
                foliage: [0.05, 0.2, 0.03],
                ..fern("hart's tongue")
            },
            DAMP_WOODS,
            Clumps,
            1.0,
            1.5,
        ),
        sp(
            // Polypodium vulgare: small, once cut, leathery.
            Genome {
                height_m: 0.26,
                spread: 0.24,
                count: 11,
                pinnae: 16,
                division: 1,
                leaf_widest: 0.4,
                leaf_width: 0.3,
                arch: 1.0,
                ..fern("polypody")
            },
            WOODS,
            Clumps,
            1.0,
            2.0,
        ),
        sp(
            // Dicksonia: 20-40 fronds of 2-4 m on a fibrous trunk.
            Genome {
                height_m: 2.6,
                trunk_m: 2.4,
                spread: 0.3,
                count: 24,
                pinnae: 32,
                division: 2,
                leaf_widest: 0.45,
                arch: 1.3,
                stem: [0.2, 0.12, 0.06],
                ..fern("tree fern")
            },
            &[OldForest, MarshWood, Delta],
            Scattered,
            0.5,
            0.25,
        ),
        // ---- fungi ----
        sp(
            // Amanita muscaria: cap 7-21 cm, stem 7-18 cm, skirt, veil warts.
            Genome {
                height_m: 0.14,
                spread: 0.48,
                cap: Cap::Convex,
                ring: true,
                warts: 70,
                gills: 60,
                flower: [0.62, 0.035, 0.02],
                accent: [0.86, 0.84, 0.76],
                stem: [0.85, 0.83, 0.76],
                ..fungus("fly agaric")
            },
            &[Foothills, Temperate, OldForest, Alpine],
            Troops,
            1.0,
            1.2,
        ),
        sp(
            // Boletus edulis: fat stalk, bun cap, pores not gills.
            Genome {
                height_m: 0.11,
                spread: 0.6,
                cap: Cap::Convex,
                gills: 0,
                flower: [0.36, 0.2, 0.08],
                accent: [0.7, 0.65, 0.35],
                stem: [0.72, 0.62, 0.45],
                ..fungus("penny bun")
            },
            WOODS,
            Troops,
            1.0,
            0.8,
        ),
        sp(
            Genome {
                height_m: 0.07,
                spread: 0.5,
                cap: Cap::Funnel,
                count: 4,
                gills: 40,
                flower: [0.8, 0.45, 0.04],
                accent: [0.85, 0.55, 0.1],
                stem: [0.82, 0.5, 0.08],
                ..fungus("chanterelle")
            },
            WOODS,
            Troops,
            1.0,
            1.5,
        ),
        sp(
            // Macrolepiota procera: tall, flat scaly cap, a loose ring.
            Genome {
                height_m: 0.28,
                spread: 0.4,
                cap: Cap::Flat,
                ring: true,
                warts: 50,
                gills: 80,
                flower: [0.7, 0.6, 0.45],
                accent: [0.9, 0.87, 0.8],
                stem: [0.6, 0.5, 0.38],
                ..fungus("parasol")
            },
            OPEN,
            Rings,
            -0.5,
            0.6,
        ),
        sp(
            // Hypholoma fasciculare: dense tufts on stumps.
            Genome {
                height_m: 0.07,
                spread: 0.3,
                cap: Cap::Convex,
                count: 14,
                arch: 1.2,
                gills: 30,
                flower: [0.8, 0.55, 0.08],
                accent: [0.45, 0.45, 0.2],
                stem: [0.8, 0.65, 0.3],
                ..fungus("sulphur tuft")
            },
            WOODS,
            Troops,
            1.0,
            1.0,
        ),
        sp(
            // Mycena: little bells on hair stalks.
            Genome {
                height_m: 0.06,
                spread: 0.16,
                cap: Cap::Bell,
                count: 9,
                arch: 0.8,
                gills: 24,
                flower: [0.42, 0.34, 0.28],
                accent: [0.8, 0.78, 0.72],
                stem: [0.5, 0.42, 0.36],
                ..fungus("bonnet")
            },
            DAMP_WOODS,
            Troops,
            1.0,
            2.0,
        ),
        sp(
            // Coprinus comatus: a tall shaggy white cone.
            Genome {
                height_m: 0.12,
                spread: 0.2,
                cap: Cap::Conical,
                count: 3,
                warts: 40,
                gills: 50,
                flower: [0.85, 0.83, 0.78],
                accent: [0.25, 0.2, 0.2],
                ..fungus("shaggy ink cap")
            },
            OPEN,
            Troops,
            -1.0,
            0.6,
        ),
        sp(
            Genome {
                height_m: 0.06,
                spread: 0.5,
                cap: Cap::Ball,
                count: 3,
                warts: 60,
                flower: [0.84, 0.8, 0.7],
                ..fungus("puffball")
            },
            OPEN,
            Rings,
            -0.5,
            0.8,
        ),
        // ---- climbers ----
        sp(
            // Hedera helix: clings by rootlets, three- to five-lobed leaves.
            Genome {
                height_m: 6.0,
                // Juvenile leaves on a trunk: 4 to 10 cm, five-pointed, as wide as long.
                leaf_m: 0.085,
                leaf_width: 0.95,
                lobes: 2,
                lobe_depth: 0.4,
                palmate_lobes: true,
                // A mantle over the bark: many stems, leaves in pairs.
                count: 9,
                whorl: 2,
                twine: 0.0,
                // Dark, leathery evergreen, a little blue: much deeper than a spring leaf.
                foliage: [0.026, 0.056, 0.022],
                // Grey-brown stems, half hidden under the leaves.
                stem: [0.1, 0.08, 0.06],
                ..climber("ivy")
            },
            WOODS,
            Trunks,
            1.0,
            2.0,
        ),
        sp(
            // Lonicera periclymenum: twines clockwise, cream trumpets with a lip.
            Genome {
                height_m: 4.5,
                leaf_m: 0.055,
                leaf_width: 0.5,
                lobes: 0,
                whorl: 2,
                count: 3,
                twine: 1.0,
                inflorescence: Inflorescence::Umbel,
                flowers: 7,
                petals: 5,
                petal_m: 0.035,
                petal_width: 0.3,
                tube: 0.7,
                lip: 0.6,
                flower: [0.85, 0.78, 0.5],
                accent: [0.7, 0.3, 0.3],
                ..climber("honeysuckle")
            },
            &[Temperate, Foothills, Downland, Farmland],
            Trunks,
            0.5,
            0.6,
        ),
        sp(
            // Calystegia: white trumpets, arrow leaves, winds anticlockwise.
            Genome {
                height_m: 3.0,
                leaf_m: 0.07,
                leaf_width: 0.7,
                leaf_widest: 0.2,
                lobes: 1,
                lobe_depth: 0.3,
                count: 3,
                twine: -1.2,
                inflorescence: Inflorescence::Solitary,
                petals: 5,
                petal_m: 0.05,
                petal_width: 0.9,
                tube: 0.85,
                flower: [0.88, 0.87, 0.85],
                ..climber("bindweed")
            },
            &[Farmland, Temperate, Delta],
            Trunks,
            -0.5,
            0.5,
        ),
        sp(
            // A tropical liana: long, big heart leaves, winds loosely.
            Genome {
                height_m: 7.0,
                leaf_m: 0.16,
                leaf_width: 0.8,
                leaf_widest: 0.3,
                lobes: 0,
                count: 3,
                twine: 0.6,
                arch: 1.6,
                foliage: [0.04, 0.16, 0.03],
                ..climber("liana")
            },
            &[MarshWood, Delta, OldForest],
            Trunks,
            1.0,
            1.2,
        ),
        // ---- flowering herbs ----
        sp(
            Genome {
                height_m: 0.55,
                count: 9,
                leaf_m: 0.06,
                leaf_width: 0.3,
                teeth: 6,
                flower_organ: FlowerOrgan::Head,
                petals: 21,
                petal_m: 0.02,
                petal_width: 0.25,
                cup: 0.5,
                basal: 9,
                stems: 4,
                ..herb("oxeye daisy")
            },
            OPEN,
            Clumps,
            -1.0,
            6.0,
        ),
        sp(
            Genome {
                height_m: 1.9,
                count: 14,
                leaf_m: 0.28,
                leaf_width: 0.75,
                leaf_widest: 0.3,
                teeth: 8,
                arch: 0.5,
                flower_organ: FlowerOrgan::Head,
                petals: 34,
                petal_m: 0.09,
                petal_width: 0.28,
                cup: 0.3,
                flower: [0.85, 0.6, 0.02],
                accent: [0.25, 0.14, 0.05],
                ..herb("sunflower")
            },
            &[Farmland, Steppe],
            Clumps,
            -1.0,
            1.5,
        ),
        sp(
            // Digitalis purpurea: a one-sided spire of nodding thimbles.
            Genome {
                height_m: 1.0,
                count: 8,
                leaf_m: 0.22,
                leaf_width: 0.4,
                teeth: 10,
                inflorescence: Inflorescence::Raceme,
                flowers: 38,
                petals: 5,
                petal_m: 0.045,
                petal_width: 0.5,
                tube: 0.82,
                nod: 0.75,
                flower: [0.5, 0.1, 0.38],
                accent: [0.8, 0.7, 0.75],
                basal: 8,
                ..herb("foxglove")
            },
            &[Foothills, Temperate, Moorland, OldForest],
            Clumps,
            0.3,
            1.5,
        ),
        sp(
            Genome {
                height_m: 0.28,
                count: 2,
                leaf_m: 0.25,
                leaf_width: 0.07,
                arch: 1.2,
                inflorescence: Inflorescence::Raceme,
                flowers: 10,
                petals: 6,
                petal_m: 0.018,
                petal_width: 0.4,
                tube: 0.7,
                nod: 1.0,
                flower: [0.16, 0.14, 0.55],
                accent: [0.8, 0.8, 0.7],
                basal: 5,
                ..herb("bluebell")
            },
            &[Temperate, OldForest, Foothills],
            Clumps,
            1.0,
            14.0,
        ),
        sp(
            // Papaver rhoeas: four crumpled petals on a hairy stalk.
            Genome {
                height_m: 0.55,
                count: 7,
                leaf_m: 0.1,
                leaf_width: 0.35,
                division: 1,
                pinnae: 4,
                teeth: 5,
                petals: 4,
                petal_m: 0.045,
                petal_width: 1.05,
                ruffle: 0.9,
                cup: 0.45,
                flower: [0.72, 0.05, 0.03],
                accent: [0.05, 0.04, 0.05],
                basal: 6,
                stems: 3,
                ..herb("poppy")
            },
            &[Farmland, Downland, Mediterranean, DryHills],
            Clumps,
            -1.0,
            5.0,
        ),
        sp(
            // Anthriscus sylvestris: lace umbels over ferny leaves.
            Genome {
                height_m: 1.0,
                count: 4,
                leaf_m: 0.3,
                leaf_organ: LeafOrgan::Frond,
                spread: 0.7,
                division: 2,
                pinnae: 7,
                leaf_widest: 0.2,
                arch: 0.7,
                inflorescence: Inflorescence::Umbel,
                flowers: 110,
                petals: 5,
                petal_m: 0.0044,
                petal_width: 0.8,
                basal: 4,
                stems: 3,
                ..herb("cow parsley")
            },
            &[Temperate, Farmland, Foothills, Downland],
            Clumps,
            0.0,
            5.0,
        ),
        sp(
            Genome {
                height_m: 0.75,
                count: 9,
                leaf_m: 0.1,
                leaf_width: 0.22,
                division: 2,
                pinnae: 8,
                inflorescence: Inflorescence::Spike,
                flowers: 80,
                whorl: 5,
                petals: 4,
                petal_m: 0.014,
                petal_width: 0.75,
                lip: 0.5,
                cup: 0.7,
                flower: [0.2, 0.16, 0.6],
                accent: [0.8, 0.8, 0.85],
                basal: 6,
                stems: 3,
                ..herb("lupin")
            },
            &[Foothills, Alpine, Temperate],
            Clumps,
            -1.0,
            3.0,
        ),
        sp(
            Genome {
                height_m: 0.9,
                count: 9,
                leaf_m: 0.16,
                leaf_width: 0.3,
                lobes: 4,
                lobe_depth: 0.5,
                teeth: 12,
                inflorescence: Inflorescence::Panicle,
                flowers: 8,
                flower_organ: FlowerOrgan::Head,
                petals: 0,
                petal_m: 0.03,
                tube: 1.0,
                cup: 1.2,
                flower: [0.45, 0.12, 0.5],
                accent: [0.5, 0.14, 0.52],
                foliage: [0.09, 0.17, 0.08],
                basal: 7,
                ..herb("thistle")
            },
            &[Downland, Steppe, DryHills, Farmland, Moorland],
            Scattered,
            -1.0,
            1.5,
        ),
        sp(
            // Dactylorhiza: a dense spike of lipped flowers, spotted strap leaves.
            Genome {
                height_m: 0.32,
                count: 3,
                leaf_m: 0.12,
                leaf_width: 0.18,
                inflorescence: Inflorescence::Spike,
                flowers: 30,
                petals: 5,
                petal_m: 0.012,
                petal_width: 0.6,
                lip: 0.9,
                flower: [0.5, 0.1, 0.42],
                accent: [0.75, 0.6, 0.7],
                basal: 4,
                ..herb("marsh orchid")
            },
            &[MarshWood, Delta, Downland, Moorland],
            Clumps,
            -0.5,
            3.0,
        ),
        sp(
            // Lilium: whorled leaves, a few great nodding turk's caps.
            Genome {
                height_m: 1.0,
                count: 30,
                whorl: 6,
                leaf_m: 0.09,
                leaf_width: 0.22,
                inflorescence: Inflorescence::Raceme,
                flowers: 6,
                petals: 6,
                petal_m: 0.07,
                petal_width: 0.32,
                nod: 0.8,
                cup: -0.6,
                flower: [0.8, 0.3, 0.03],
                accent: [0.35, 0.1, 0.03],
                ..herb("tiger lily")
            },
            &[Foothills, Alpine, OldForest],
            Clumps,
            0.0,
            1.2,
        ),
        sp(
            Genome {
                height_m: 0.6,
                count: 2,
                leaf_m: 0.3,
                leaf_width: 0.05,
                arch: 1.0,
                inflorescence: Inflorescence::Umbel,
                flowers: 40,
                petals: 6,
                petal_m: 0.008,
                petal_width: 0.5,
                flower: [0.42, 0.16, 0.55],
                accent: [0.6, 0.5, 0.7],
                basal: 5,
                stems: 2,
                ..herb("allium")
            },
            &[DryHills, Mediterranean, Steppe, Downland],
            Clumps,
            -1.0,
            3.0,
        ),
        sp(
            // Filipendula ulmaria: cream froth over pinnate leaves, wet ground.
            Genome {
                height_m: 1.1,
                count: 8,
                leaf_m: 0.2,
                leaf_width: 0.5,
                division: 1,
                pinnae: 4,
                teeth: 8,
                inflorescence: Inflorescence::Panicle,
                flowers: 90,
                petals: 5,
                petal_m: 0.004,
                flower: [0.86, 0.82, 0.66],
                basal: 5,
                stems: 2,
                ..herb("meadowsweet")
            },
            WET,
            Clumps,
            -0.3,
            4.0,
        ),
        sp(
            // Iris pseudacorus: sword leaves, three falls and three standards.
            Genome {
                height_m: 0.9,
                count: 3,
                whorl: 1,
                leaf_m: 0.7,
                leaf_width: 0.045,
                arch: 0.3,
                inflorescence: Inflorescence::Raceme,
                flowers: 3,
                petals: 3,
                whorls: 2,
                petal_m: 0.06,
                petal_width: 0.6,
                ruffle: 0.6,
                cup: -0.4,
                flower: [0.82, 0.66, 0.04],
                accent: [0.5, 0.3, 0.05],
                basal: 7,
                stems: 2,
                ..herb("yellow flag")
            },
            WET,
            Clumps,
            -1.0,
            3.0,
        ),
        // ---- succulents, cacti, palms ----
        sp(
            Genome {
                leaf_m: 0.7,
                height_m: 0.9,
                count: 30,
                leaf_width: 0.2,
                fleshy: 0.3,
                teeth: 12,
                arch: 0.25,
                foliage: [0.12, 0.2, 0.18],
                ..Genome::of(Form::Succulent, "agave")
            },
            DRY,
            Scattered,
            -1.0,
            0.5,
        ),
        sp(
            Genome {
                leaf_m: 0.35,
                height_m: 0.7,
                count: 22,
                leaf_width: 0.2,
                fleshy: 0.45,
                teeth: 9,
                arch: 0.55,
                inflorescence: Inflorescence::Raceme,
                flowers: 30,
                petals: 6,
                petal_m: 0.03,
                petal_width: 0.25,
                tube: 0.9,
                nod: 0.8,
                flower: [0.8, 0.25, 0.04],
                foliage: [0.09, 0.2, 0.1],
                ..Genome::of(Form::Succulent, "aloe")
            },
            DRY,
            Clumps,
            -1.0,
            0.8,
        ),
        sp(
            // Sempervivum: tight little rosettes in mats.
            Genome {
                leaf_m: 0.035,
                height_m: 0.05,
                count: 40,
                leaf_width: 0.5,
                leaf_widest: 0.6,
                fleshy: 0.4,
                arch: 0.2,
                foliage: [0.12, 0.2, 0.1],
                ..Genome::of(Form::Succulent, "houseleek")
            },
            &[Alpine, DryHills, Mediterranean],
            Clumps,
            -1.0,
            6.0,
        ),
        sp(
            // Carnegiea: a fluted column with upturned arms.
            Genome {
                height_m: 4.5,
                spread: 0.13,
                ribs: 18,
                count: 4,
                spines: 14,
                inflorescence: Inflorescence::Solitary,
                flowers: 5,
                petals: 13,
                whorls: 2,
                petal_m: 0.04,
                petal_width: 0.4,
                // Dusty grey-green: a saguaro's wax, not a houseplant's gloss.
                foliage: [0.115, 0.17, 0.1],
                ..Genome::of(Form::Cactus, "saguaro")
            },
            DESERT,
            Scattered,
            -1.0,
            0.1,
        ),
        sp(
            Genome {
                height_m: 0.45,
                spread: 0.95,
                ribs: 22,
                spines: 7,
                count: 0,
                inflorescence: Inflorescence::Solitary,
                flowers: 6,
                petals: 13,
                whorls: 2,
                petal_m: 0.03,
                petal_width: 0.35,
                flower: [0.85, 0.7, 0.05],
                accent: [0.75, 0.3, 0.1],
                ..Genome::of(Form::Cactus, "barrel cactus")
            },
            DESERT,
            Clumps,
            -1.0,
            0.6,
        ),
        sp(
            // A feather palm: ringed trunk, arching pinnate fronds.
            Genome {
                trunk_m: 6.0,
                height_m: 8.0,
                spread: 0.05,
                count: 26,
                leaf_m: 2.8,
                pinnae: 44,
                division: 1,
                leaf_width: 0.12,
                leaf_widest: 0.45,
                arch: 1.4,
                roots: 0,
                buttress: 0.15,
                stem: [0.28, 0.22, 0.15],
                ..Genome::of(Form::Rooted, "feather palm")
            },
            HOT,
            Scattered,
            -1.0,
            0.06,
        ),
        sp(
            // Cycas: a stout scaly trunk, a stiff crown of leathery fronds.
            Genome {
                trunk_m: 0.7,
                height_m: 1.8,
                spread: 0.3,
                count: 24,
                leaf_m: 1.2,
                pinnae: 50,
                division: 1,
                leaf_width: 0.07,
                leaf_widest: 0.5,
                arch: 0.5,
                roots: 0,
                buttress: 0.0,
                warts: 60,
                foliage: [0.03, 0.12, 0.03],
                stem: [0.2, 0.13, 0.07],
                ..Genome::of(Form::Rooted, "cycad")
            },
            &[Mediterranean, Delta, DryHills],
            Scattered,
            0.0,
            0.3,
        ),
        sp(
            // Pandanus-like: a trunk standing on stilt roots, aerial roots hanging.
            Genome {
                trunk_m: 3.0,
                height_m: 4.5,
                spread: 0.07,
                count: 40,
                leaf_organ: LeafOrgan::Blade,
                leaf_m: 1.1,
                leaf_width: 0.08,
                division: 0,
                teeth: 0,
                arch: 1.3,
                roots: 7,
                aerial_roots: 12,
                buttress: 0.8,
                ..Genome::of(Form::Rooted, "screw pine")
            },
            &[Delta, MarshWood],
            Scattered,
            0.0,
            0.3,
        ),
    ]
}

/// Plants of another world: the same forms, each with one strange thing (a hook), colored
/// for the star they grow under. Then an alien cousin of every terrestrial kind, so an alien
/// country has as many kinds as an earthly one.
pub fn alien(world: &AlienWorld) -> Vec<Species> {
    use Pattern::*;
    let base = vec![
        sp(
            // Giant umbrella fungi with shining gills: a forest's canopy.
            Genome {
                height_m: 2.6,
                spread: 0.5,
                cap: Cap::Flat,
                gills: 90,
                ring: true,
                warts: 40,
                glow: Glow::Accents,
                flower: [0.3, 0.1, 0.4],
                accent: [0.5, 0.9, 0.8],
                stem: [0.55, 0.5, 0.6],
                ..Genome::of(Form::Fungus, "umbrella tower")
            },
            EVERYWHERE,
            Troops,
            0.0,
            0.5,
        ),
        sp(
            // Clumps of tall bells, veil flecks shining.
            Genome {
                height_m: 0.9,
                spread: 0.22,
                cap: Cap::Bell,
                count: 7,
                arch: 0.9,
                warts: 50,
                gills: 40,
                glow: Glow::Accents,
                flower: [0.1, 0.2, 0.4],
                accent: [0.6, 0.8, 0.9],
                stem: [0.4, 0.5, 0.6],
                ..Genome::of(Form::Fungus, "bell choir")
            },
            EVERYWHERE,
            Troops,
            0.5,
            1.5,
        ),
        sp(
            // Shining puffballs: the whole body glows.
            Genome {
                height_m: 0.25,
                spread: 0.6,
                cap: Cap::Ball,
                count: 5,
                glow: Glow::All,
                glow_strength: 25.0,
                flower: [0.5, 0.7, 0.6],
                ..Genome::of(Form::Fungus, "moon pearls")
            },
            EVERYWHERE,
            Rings,
            0.0,
            1.2,
        ),
        sp(
            // Trumpets a meter tall, frilled, collecting rain.
            Genome {
                height_m: 1.1,
                spread: 0.45,
                cap: Cap::Funnel,
                count: 3,
                gills: 70,
                flower: [0.7, 0.3, 0.1],
                accent: [0.85, 0.6, 0.2],
                stem: [0.7, 0.4, 0.15],
                ..Genome::of(Form::Fungus, "rain trumpet")
            },
            EVERYWHERE,
            Troops,
            0.0,
            0.8,
        ),
        sp(
            // A reed hung with lanterns instead of flowers.
            Genome {
                height_m: 1.7,
                count: 8,
                whorl: 1,
                leaf_m: 0.8,
                leaf_width: 0.04,
                arch: 0.8,
                inflorescence: Inflorescence::Raceme,
                flower_organ: FlowerOrgan::Bulb,
                flowers: 11,
                petal_m: 0.05,
                nod: 1.0,
                ribs: 6,
                glow: Glow::Accents,
                ..Genome::of(Form::Herb, "lantern reed")
            },
            EVERYWHERE,
            Clumps,
            -0.5,
            3.0,
        ),
        sp(
            // Leaves in fives, a head of long shining florets.
            Genome {
                height_m: 0.8,
                count: 25,
                whorl: 5,
                leaf_m: 0.14,
                leaf_width: 0.3,
                lobes: 3,
                lobe_depth: 0.6,
                flower_organ: FlowerOrgan::Head,
                petals: 13,
                petal_m: 0.07,
                petal_width: 0.12,
                tube: 0.9,
                cup: 1.0,
                nod: 0.6,
                glow: Glow::Accents,
                ..Genome::of(Form::Herb, "star anemone")
            },
            EVERYWHERE,
            Clumps,
            0.0,
            4.0,
        ),
        sp(
            // A herb whose stalks carry spore caps.
            Genome {
                height_m: 0.6,
                count: 9,
                divergence_deg: 99.5,
                leaf_m: 0.12,
                leaf_width: 0.9,
                leaf_widest: 0.5,
                fleshy: 0.15,
                inflorescence: Inflorescence::Umbel,
                flower_organ: FlowerOrgan::Cap,
                flowers: 9,
                petal_m: 0.025,
                cap: Cap::Convex,
                gills: 24,
                warts: 12,
                glow: Glow::Accents,
                flower: [0.6, 0.15, 0.3],
                ..Genome::of(Form::Herb, "cap bloom")
            },
            EVERYWHERE,
            Clumps,
            0.5,
            4.0,
        ),
        sp(
            // Ruffled trumpets as big as a head, on a short stem.
            Genome {
                height_m: 0.45,
                count: 6,
                leaf_m: 0.2,
                leaf_width: 0.6,
                petals: 7,
                petal_m: 0.12,
                petal_width: 0.7,
                tube: 0.55,
                ruffle: 1.0,
                lip: 0.5,
                whorls: 2,
                glow: Glow::Accents,
                glow_strength: 20.0,
                flower: [0.5, 0.1, 0.5],
                ..Genome::of(Form::Herb, "frill trumpet")
            },
            EVERYWHERE,
            Clumps,
            0.0,
            2.5,
        ),
        sp(
            // A fern whose fronds weep to the ground and shine.
            Genome {
                height_m: 1.6,
                spread: 0.2,
                count: 16,
                divergence_deg: 151.1,
                division: 2,
                pinnae: 40,
                arch: 2.0,
                glow: Glow::Foliage,
                glow_strength: 12.0,
                ..Genome::of(Form::Fern, "weeping glowfern")
            },
            EVERYWHERE,
            Clumps,
            0.5,
            2.0,
        ),
        sp(
            // Sail fronds: uncut blades in four exact ranks.
            Genome {
                height_m: 1.2,
                spread: 0.45,
                count: 12,
                whorl: 4,
                division: 0,
                arch: 0.5,
                ..Genome::of(Form::Fern, "sail fern")
            },
            EVERYWHERE,
            Clumps,
            0.0,
            2.5,
        ),
        sp(
            // A fluted, twisted trunk with a crown of croziers and shining scars.
            Genome {
                trunk_m: 5.0,
                height_m: 7.0,
                spread: 0.07,
                count: 14,
                divergence_deg: 77.96,
                leaf_m: 2.4,
                division: 2,
                pinnae: 30,
                arch: 1.6,
                roots: 5,
                buttress: 1.0,
                aerial_roots: 12,
                twist: 0.7,
                warts: 80,
                glow: Glow::Accents,
                ..Genome::of(Form::Rooted, "crozier tree")
            },
            EVERYWHERE,
            Scattered,
            0.0,
            0.3,
        ),
        sp(
            // A bottle trunk on stilts, sword leaves, hanging lantern trusses.
            Genome {
                trunk_m: 2.2,
                height_m: 3.6,
                spread: 0.2,
                count: 30,
                whorl: 3,
                leaf_organ: LeafOrgan::Blade,
                leaf_m: 0.9,
                leaf_width: 0.12,
                fleshy: 0.2,
                division: 0,
                arch: 0.7,
                roots: 7,
                buttress: 0.6,
                inflorescence: Inflorescence::Raceme,
                flower_organ: FlowerOrgan::Bulb,
                flowers: 9,
                petal_m: 0.07,
                nod: 1.0,
                glow: Glow::Accents,
                ..Genome::of(Form::Rooted, "bottle lantern")
            },
            EVERYWHERE,
            Scattered,
            -0.5,
            0.3,
        ),
        sp(
            // A column cactus in a spiral, five-ribbed, flowers shining at its top.
            Genome {
                height_m: 2.4,
                spread: 0.2,
                ribs: 5,
                twist: 1.4,
                spines: 10,
                count: 2,
                whorl: 5,
                inflorescence: Inflorescence::Solitary,
                flowers: 5,
                petals: 8,
                petal_m: 0.06,
                petal_width: 0.3,
                glow: Glow::Accents,
                ..Genome::of(Form::Cactus, "spiral column")
            },
            EVERYWHERE,
            Scattered,
            -1.0,
            0.4,
        ),
        sp(
            // Fat fleshy leaves in five ranks, a spike of caps.
            Genome {
                leaf_m: 0.3,
                height_m: 0.8,
                count: 30,
                whorl: 5,
                leaf_width: 0.45,
                leaf_widest: 0.6,
                fleshy: 0.8,
                arch: 0.3,
                inflorescence: Inflorescence::Spike,
                flower_organ: FlowerOrgan::Cap,
                flowers: 30,
                petal_m: 0.02,
                cap: Cap::Bell,
                gills: 16,
                glow: Glow::Accents,
                ..Genome::of(Form::Succulent, "pillow rosette")
            },
            EVERYWHERE,
            Clumps,
            -1.0,
            1.5,
        ),
        sp(
            // A winder with leaves in threes and shining trumpets.
            Genome {
                height_m: 6.0,
                leaf_m: 0.12,
                leaf_width: 0.7,
                division: 2,
                pinnae: 5,
                whorl: 3,
                count: 3,
                twine: 1.2,
                inflorescence: Inflorescence::Solitary,
                petals: 5,
                petal_m: 0.06,
                petal_width: 0.8,
                tube: 0.8,
                ruffle: 0.5,
                glow: Glow::Accents,
                ..Genome::of(Form::Climber, "star creeper")
            },
            EVERYWHERE,
            Trunks,
            0.5,
            1.0,
        ),
    ];
    let mut out: Vec<Species> = base
        .into_iter()
        .chain(alien_trees())
        .enumerate()
        .map(|(i, s)| Species {
            genome: world.color(&s.genome, i as u64),
            ..s
        })
        .collect();
    for (i, s) in terrestrial().into_iter().enumerate() {
        let mut genome = alienize(&s.genome, world, 0x51de + i as u64);
        genome.name = format!("{} (alien)", s.genome.name);
        out.push(Species {
            genome,
            habitat: EVERYWHERE,
            ..s
        });
    }
    out
}
