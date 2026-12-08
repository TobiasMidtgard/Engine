//! Plants for other worlds. An alien plant here is an earthly form passed through a few
//! rules, as the botanist Jodie Holt worked on Avatar's flora: the world shapes the form
//! (gravity, the star's light), each plant keeps a credible basis, and has one strange thing
//! about it (a hook). Sources: engine-design/foliage-research.md, round 89.

use engine_core::math::Rng;
use engine_core::prelude::*;

use super::genome::{Cap, FlowerOrgan, Form, Genome, Glow, Inflorescence, LeafOrgan};

/// The star a world's plants grew under. Photosynthetic pigments follow the light on offer
/// (Kiang et al. 2007; Lehmer et al. 2021): under a hot blue-white star plants screen the
/// blue and look blue-teal; under a sun like ours green to gold; under an orange dwarf the
/// useful light sits in the red, and we draw them wine-red and violet (the literature has
/// them near Earth's green: this one is our choice, for worlds that read apart); under a red
/// dwarf they take everything they can get and look near black.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Star {
    /// Blue-white, hotter than the Sun.
    F,
    /// Sun-like: gold and olive foliage.
    G,
    /// Orange dwarf.
    #[default]
    K,
    /// Red dwarf: black plants, and a great deal of glow.
    M,
}

/// What an alien world does to its plants.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlienWorld {
    pub star: Star,
    /// Surface gravity in Earth's (0.4: tall and slender; 2: squat and stiff).
    pub gravity: f32,
    /// How dim the days are, 0..1: the dimmer, the more plants shine to be found by what
    /// pollinates them.
    pub dusk: f32,
    pub seed: u64,
}

impl Default for AlienWorld {
    fn default() -> Self {
        Self {
            star: Star::K,
            gravity: 0.8,
            dusk: 0.5,
            seed: 7,
        }
    }
}

struct Palette {
    foliage: [[f32; 3]; 3],
    blooms: [[f32; 3]; 3],
    glows: [[f32; 3]; 3],
    stem: [f32; 3],
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

impl AlienWorld {
    fn palette(&self) -> Palette {
        match self.star {
            Star::F => Palette {
                foliage: [[0.02, 0.1, 0.17], [0.03, 0.14, 0.13], [0.05, 0.08, 0.2]],
                blooms: [[0.85, 0.4, 0.05], [0.85, 0.75, 0.3], [0.8, 0.8, 0.85]],
                glows: [[1.0, 0.6, 0.2], [0.95, 0.9, 0.5], [1.0, 0.4, 0.3]],
                stem: [0.1, 0.14, 0.2],
            },
            Star::G => Palette {
                foliage: [[0.2, 0.14, 0.02], [0.14, 0.16, 0.03], [0.22, 0.09, 0.02]],
                blooms: [[0.2, 0.25, 0.7], [0.45, 0.2, 0.65], [0.85, 0.85, 0.9]],
                glows: [[0.3, 0.6, 1.0], [0.6, 0.4, 1.0], [0.3, 0.9, 0.9]],
                stem: [0.22, 0.16, 0.08],
            },
            Star::K => Palette {
                foliage: [[0.16, 0.03, 0.06], [0.11, 0.03, 0.13], [0.2, 0.05, 0.03]],
                blooms: [[0.3, 0.75, 0.75], [0.85, 0.8, 0.6], [0.75, 0.3, 0.6]],
                glows: [[0.2, 0.9, 0.8], [0.4, 0.7, 1.0], [0.9, 0.9, 0.4]],
                stem: [0.14, 0.07, 0.1],
            },
            Star::M => Palette {
                foliage: [
                    [0.025, 0.022, 0.03],
                    [0.03, 0.02, 0.035],
                    [0.02, 0.03, 0.03],
                ],
                blooms: [[0.3, 0.1, 0.35], [0.1, 0.25, 0.3], [0.4, 0.38, 0.4]],
                glows: [[0.2, 0.9, 0.7], [0.6, 0.3, 1.0], [1.0, 0.3, 0.6]],
                stem: [0.05, 0.04, 0.06],
            },
        }
    }

    /// `genome` in this world's colors and proportions, its form untouched: the star's
    /// pigments, a glow as bright as the days are dim, height and droop by the gravity.
    pub fn color(&self, genome: &Genome, salt: u64) -> Genome {
        let mut r = Rng::new(self.seed ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0xa11e);
        let p = self.palette();
        let pick = |r: &mut Rng| r.range(0.0, 3.0) as usize % 3;
        let mut g = genome.clone();
        g.foliage = p.foliage[pick(&mut r)];
        let bloom = p.blooms[pick(&mut r)];
        g.accent = mix(p.blooms[pick(&mut r)], [0.8, 0.8, 0.7], 0.3);
        match g.form {
            // A fungus keeps a pale stalk; its cap takes the bloom color, darkened.
            Form::Fungus => {
                g.stem = mix(p.stem, [0.7, 0.68, 0.7], 0.6);
                g.flower = mix(bloom, g.foliage, 0.35);
            }
            _ => {
                g.stem = mix(p.stem, g.foliage, 0.3);
                g.flower = bloom;
            }
        }
        g.glow_color = p.glows[pick(&mut r)];
        g.glow_strength = (12.0 + 90.0 * self.dusk) * if g.glow == Glow::All { 0.3 } else { 1.0 };
        // Elastic similarity: the height a stem can stand to goes with gravity^(-1/3).
        let tall = (1.0 / self.gravity.max(0.1)).powf(1.0 / 3.0);
        g.height_m *= tall;
        g.trunk_m *= tall;
        g.arch = (g.arch * self.gravity.clamp(0.5, 1.6)).min(2.0);
        g
    }
}

/// `genome` at `k` times its size.
fn scaled(genome: &Genome, k: f32) -> Genome {
    Genome {
        height_m: genome.height_m * k,
        trunk_m: genome.trunk_m * k,
        leaf_m: genome.leaf_m * k,
        petal_m: genome.petal_m * k,
        ..genome.clone()
    }
}

/// An alien cousin of `genome` for `world`: its colors and proportions
/// ([`AlienWorld::color`]), and one or two hooks drawn from `seed`: a divergence angle no
/// earthly plant uses, exact ranks, a glow, an organ borrowed from another family, a twist,
/// a size out of all proportion, an exaggeration of what it already does.
pub fn alienize(genome: &Genome, world: &AlienWorld, seed: u64) -> Genome {
    let mut r = Rng::new(world.seed ^ seed.wrapping_mul(0xd6e8_feb8_6659_fd93));
    let mut g = world.color(genome, seed);
    let hooks = 1 + (r.f32() < 0.6) as u32;
    let mut used = [false; 6];
    for _ in 0..hooks {
        let mut hook = r.range(0.0, 6.0) as usize % 6;
        while used[hook] {
            hook = (hook + 1) % 6;
        }
        used[hook] = true;
        match hook {
            // Spirals the eye does not know, or exact ranks like a crystal's.
            0 => {
                if r.f32() < 0.5 {
                    g.whorl = 0;
                    g.divergence_deg = [99.5, 77.96, 151.1][r.range(0.0, 3.0) as usize % 3];
                } else {
                    g.whorl = [3, 4, 5, 7][r.range(0.0, 4.0) as usize % 4];
                }
            }
            // Shining, to be found in the dim.
            1 => {
                g.glow = match g.form {
                    Form::Fern | Form::Succulent => Glow::Foliage,
                    Form::Fungus if g.cap == Cap::Ball => Glow::All,
                    _ => Glow::Accents,
                };
                if g.form == Form::Fungus && g.warts == 0 {
                    g.warts = 40;
                }
                g.glow_strength = (12.0 + 90.0 * world.dusk)
                    * match g.glow {
                        Glow::All => 0.3,
                        Glow::Foliage => 0.15,
                        _ => 1.0,
                    };
            }
            // An organ from another family.
            2 => match g.form {
                Form::Herb | Form::Climber | Form::Succulent => {
                    if g.inflorescence == Inflorescence::None {
                        g.inflorescence = Inflorescence::Raceme;
                        g.flowers = 9;
                        g.petal_m = (g.height_m * 0.04).clamp(0.01, 0.08);
                    }
                    g.flower_organ = if r.f32() < 0.5 {
                        g.nod = 1.0;
                        FlowerOrgan::Bulb
                    } else {
                        g.gills = 20;
                        FlowerOrgan::Cap
                    };
                    g.petal_m = g.petal_m.max(0.012) * 1.6;
                }
                Form::Rooted => {
                    g.leaf_organ = match g.leaf_organ {
                        LeafOrgan::Blade => LeafOrgan::Frond,
                        LeafOrgan::Frond => LeafOrgan::Blade,
                    };
                    if g.leaf_organ == LeafOrgan::Blade {
                        g.leaf_width = 0.3;
                        g.division = 0;
                    }
                }
                Form::Fern => g.division = 0,
                _ => g.warts = g.warts.max(50),
            },
            // Fluted and twisted.
            3 => {
                g.ribs = [3, 5, 7][r.range(0.0, 3.0) as usize % 3];
                g.twist = r.range(0.6, 1.6) * if r.f32() < 0.5 { -1.0 } else { 1.0 };
                g.twine = if g.twine == 0.0 { 1.0 } else { -g.twine };
            }
            // Out of all proportion.
            4 => {
                let k = match g.form {
                    Form::Fungus => r.range(4.0, 12.0),
                    Form::Herb | Form::Succulent => r.range(1.6, 3.0),
                    Form::Fern => r.range(1.4, 2.4),
                    _ => r.range(0.5, 0.8),
                };
                g = scaled(&g, k);
            }
            // More of what it already does.
            _ => {
                g.arch = (g.arch * 1.7).min(2.0);
                g.ruffle = (g.ruffle + 0.7).min(1.0);
                g.lip = (g.lip + 0.4).min(1.0);
                g.petal_m *= 1.5;
                g.lobe_depth = (g.lobe_depth + 0.25).min(0.75);
                g.lobes = g.lobes.max(2);
                g.spread *= 1.2;
            }
        }
    }
    g
}
