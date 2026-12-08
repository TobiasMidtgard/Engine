//! The plant generator: any number of plant kinds, earthly and alien, from a genome of a few
//! dozen numbers.
//!
//! A [`Genome`] says what kind of plant something is (its form, sizes, arrangement, organs,
//! colors); [`Genome::graph`] unfolds it into a [growth graph](crate::growth), which grows
//! each individual from a seed, day by day, into meshes. Eight forms share the same organs:
//! ferns (and tree ferns), fungi, climbers, flowering herbs, succulents, cacti, rooted
//! trunks (palms, cycads, stilt roots) and trees.
//!
//! - [`library::terrestrial`]: kinds after real species, with where they live.
//! - [`library::alien`]: an alien flora for an [`AlienWorld`] (its star colors the plants,
//!   its gravity sizes them), each kind an earthly form with one strange thing about it.
//! - [`Genome::random`] and [`alienize`]: new kinds without end.
//!
//! ```no_run
//! use engine_foliage::flora::{AlienWorld, Form, Genome, alienize};
//! use engine_foliage::growth::GrowingPlant;
//!
//! let fern = Genome::random(Form::Fern, 42);
//! let strange = alienize(&fern, &AlienWorld::default(), 1);
//! let plant = GrowingPlant {
//!     graph: Some(strange.graph()),
//!     age_days: strange.mature_days(),
//!     ..Default::default()
//! };
//! ```

pub mod alien;
pub mod genome;
pub mod library;
pub mod scatter;

pub use alien::{AlienWorld, Star, alienize};
pub use genome::{Cap, FlowerOrgan, Form, Genome, Glow, Habit, Inflorescence, LeafOrgan};
pub use library::{Pattern, Species};
pub use scatter::{FloraState, WildFlora};

use crate::growth::{GrownMeshes, Skeleton, grow_meshes};

/// One plant of a kind, grown from `seed` to its prime, as meshes (`detail` 1: full).
pub fn grow(genome: &Genome, seed: u64, detail: f32) -> GrownMeshes {
    let graph = genome.graph();
    let sk = Skeleton::develop(&graph, seed);
    grow_meshes(&graph, &sk, genome.mature_days(), detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangles(g: &Genome, seed: u64, detail: f32) -> usize {
        grow(g, seed, detail).triangles()
    }

    #[test]
    fn every_kind_in_the_library_grows() {
        let world = AlienWorld::default();
        let all: Vec<Species> = library::terrestrial()
            .into_iter()
            .chain(library::alien(&world))
            .collect();
        assert!(all.len() >= 100, "{} kinds", all.len());
        for s in &all {
            let graph = s.genome.graph();
            graph
                .validate()
                .unwrap_or_else(|e| panic!("{}: {e}", s.genome.name));
            let n = triangles(&s.genome, 3, 1.0);
            assert!(n > 40, "{} grew only {n} triangles", s.genome.name);
            assert!(n < 900_000, "{} grew {n} triangles", s.genome.name);
            assert!(!s.habitat.is_empty());
            // A tree seen whole from far off is light: hundreds of them stand in view.
            if s.genome.form == Form::Tree {
                let far = triangles(&s.genome, 3, 0.04);
                assert!(far < 4_000, "{} far off: {far} triangles", s.genome.name);
            }
        }
    }

    #[test]
    fn trees_carry_their_blossom_and_fruit_and_keep_a_little_of_it_far_off() {
        let grown = |name: &str, detail: f32| {
            let kinds = library::terrestrial();
            let kind = kinds.iter().find(|s| s.genome.name == name);
            let g = grow(&kind.unwrap().genome, 3, detail);
            let (h, _) = stands(&g);
            // Where its blossom hangs, as a share of its height.
            let ys = g.petals.vertices.iter().chain(&g.fruit.vertices);
            let low = ys.map(|v| v.position[1]).fold(f32::MAX, f32::min) / h;
            (g.petals.indices.len() / 3, g.fruit.indices.len() / 3, low)
        };
        // A cherry lost in blossom; an apple tree in fruit; an orange tree carrying both.
        let (petals, fruit, low) = grown("cherry", 0.8);
        assert!(petals > 10_000 && fruit == 0, "{petals} {fruit}");
        assert!(low > 0.1, "blossom down the trunk at {low} of its height");
        let (petals, fruit, _) = grown("apple tree", 0.8);
        assert!(petals == 0 && fruit > 5_000, "{petals} {fruit}");
        let (petals, fruit, _) = grown("orange tree", 0.8);
        assert!(petals > 100 && fruit > 5_000, "{petals} {fruit}");
        // A poplar in summer has neither.
        assert_eq!(
            grown("lombardy poplar", 0.8).0 + grown("lombardy poplar", 0.8).1,
            0
        );
        // From the middle distance a few hundred flowers, from far a couple of dozen: color
        // in the crown for a few hundred triangles.
        let (near, _, _) = grown("cherry", 0.8);
        let (mid, _, _) = grown("cherry", 0.16);
        let (far, _, _) = grown("cherry", 0.04);
        assert!(mid > 300 && mid < near / 8, "{mid} of {near}");
        assert!(far > 30 && far <= 40 * 6, "{far}");
        let (_, far_fruit, _) = grown("apple tree", 0.04);
        assert!(far_fruit > 30 && far_fruit <= 40 * 12, "{far_fruit}");
    }

    #[test]
    fn trees_stand_on_their_roots_and_keep_the_thick_ones_far_off() {
        let kinds = library::terrestrial();
        let genome = |name: &str| {
            let kind = kinds.iter().find(|s| s.genome.name == name);
            kind.unwrap().genome.clone()
        };
        // The wood of a kind as it is and with its roots taken away: triangles, and how far
        // under the ground it goes.
        let wood = |g: &Genome, detail: f32| {
            let m = grow(g, 3, detail);
            let low = m.stems.vertices.iter().map(|v| v.position[1]);
            (m.stems.indices.len() / 3, low.fold(f32::MAX, f32::min))
        };
        let bare = |g: &Genome| Genome {
            stilt_roots: 0,
            root_curtains: 0.0,
            root_pegs: 0,
            surface_roots: 0,
            ..g.clone()
        };
        // A red mangrove's stilts go into the ground, and are still there from far.
        let mangrove = genome("red mangrove");
        let (with, low) = wood(&mangrove, 0.8);
        let (without, _) = wood(&bare(&mangrove), 0.8);
        assert!(
            with > without + 3_000 && low < -0.4,
            "{with} {without} {low}"
        );
        let (far, far_low) = wood(&mangrove, 0.04);
        let (far_bare, _) = wood(&bare(&mangrove), 0.04);
        assert!(
            far > far_bare + 100 && far < far_bare + 1_200,
            "{far} {far_bare}"
        );
        assert!(far_low < -0.4, "{far_low}");
        // A banyan's pillars stand in the ground under its limbs; its cords are only drawn
        // near.
        let banyan = genome("banyan");
        let (with, low) = wood(&banyan, 0.8);
        let (without, _) = wood(&bare(&banyan), 0.8);
        assert!(
            with > without + 8_000 && low < -1.0,
            "{with} {without} {low}"
        );
        let (mid, _) = wood(&banyan, 0.16);
        let (mid_bare, _) = wood(&bare(&banyan), 0.16);
        assert!(mid > mid_bare && mid < mid_bare + 2_500, "{mid} {mid_bare}");
        // A grey mangrove's breathing pegs: hundreds near, none from far.
        let grey = genome("grey mangrove");
        let (with, _) = wood(&grey, 0.8);
        let (without, _) = wood(&bare(&grey), 0.8);
        assert!(with > without + 4_000, "{with} {without}");
        assert_eq!(wood(&grey, 0.04).0, wood(&bare(&grey), 0.04).0);
        // What stands out round a tree wants level ground: the banyan's pillars most.
        assert!(banyan.level_ground() > grey.level_ground());
        assert!(grey.level_ground() > mangrove.level_ground());
        assert!(mangrove.level_ground() > 0.9);
        assert_eq!(genome("lombardy poplar").level_ground(), 0.0);
        // An alien tree's cords shine.
        let world = AlienWorld::default();
        let alien = library::alien(&world);
        let harp = alien.iter().find(|s| s.genome.name == "harp tree").unwrap();
        assert!(grow(&harp.genome, 3, 0.8).glow.indices.len() / 3 > 2_000);
    }

    /// `cargo test -p engine_foliage --lib flora::tests::print -- --ignored --nocapture`
    #[test]
    #[ignore = "prints each kind's triangle counts"]
    fn print_triangles() {
        let world = AlienWorld::default();
        for s in library::terrestrial()
            .into_iter()
            .chain(library::alien(&world))
        {
            if s.genome.form == Form::Tree {
                continue;
            }
            let t = std::time::Instant::now();
            let near = triangles(&s.genome, 3, 0.8);
            let ms = t.elapsed().as_secs_f32() * 1000.0;
            let mid = triangles(&s.genome, 3, 0.35);
            let at = std::env::var("FLORA_AT").ok().and_then(|v| v.parse().ok());
            let far = grow(&s.genome, 3, at.unwrap_or(0.14));
            println!(
                "{:28} {:>9} near {:>8} mid {:>8} far {:>7.1} ms   far stems {} leaves {} petals {} fruit {} glow {}",
                s.genome.name,
                near,
                mid,
                far.triangles(),
                ms,
                far.stems.indices.len() / 3,
                far.leaves.indices.len() / 3,
                far.petals.indices.len() / 3,
                far.fruit.indices.len() / 3,
                far.glow.indices.len() / 3,
            );
        }
    }

    /// How a grown plant stands: its height, and its width through the widest of x and z.
    fn stands(g: &GrownMeshes) -> (f32, f32) {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in g.stems.vertices.iter().chain(&g.leaves.vertices) {
            for a in 0..3 {
                lo[a] = lo[a].min(v.position[a]);
                hi[a] = hi[a].max(v.position[a]);
            }
        }
        (hi[1] - lo[1].min(0.0), (hi[0] - lo[0]).max(hi[2] - lo[2]))
    }

    #[test]
    fn each_habit_builds_its_own_crown() {
        let of = |habit: Habit| {
            let g = Genome {
                habit,
                height_m: 12.0,
                count: if habit == Habit::Forked { 8 } else { 24 },
                ..Genome::of(Form::Tree, "tree")
            };
            let graph = g.graph();
            graph
                .validate()
                .unwrap_or_else(|e| panic!("{habit:?}: {e}"));
            let sk = Skeleton::develop(&graph, 3);
            let grown = grow_meshes(&graph, &sk, g.mature_days(), 0.8);
            assert!(
                !grown.leaves.vertices.is_empty(),
                "{habit:?} stands bare in midsummer"
            );
            // The trunk's width a little over the ground.
            let trunk = grown
                .stems
                .vertices
                .iter()
                .filter(|v| v.position[1] > 0.02 && v.position[1] < 1.0)
                .map(|v| v.position[0].hypot(v.position[2]))
                .fold(0.0, f32::max);
            let (h, w) = stands(&grown);
            (h, w, trunk, sk.organs.len())
        };
        let all: Vec<_> = Habit::ALL.iter().map(|&h| (h, of(h))).collect();
        for (habit, (h, w, _, _)) in &all {
            // Each ends near the height its genome asks for.
            assert!((7.0..18.0).contains(h), "{habit:?} stands {h} m tall");
            assert!(*w > 2.0, "{habit:?} is {w} m wide");
        }
        let get = |habit: Habit| all.iter().find(|(h, _)| *h == habit).unwrap().1;
        let (column, umbrella) = (get(Habit::Columnar), get(Habit::Umbrella));
        assert!(column.1 / column.0 < 0.6, "a column: {column:?}");
        assert!(umbrella.1 / umbrella.0 > 1.0, "an umbrella: {umbrella:?}");
        // A bottle tree's trunk is several times a round tree's of the same height.
        let (bottle, round) = (get(Habit::Bottle), get(Habit::Rounded));
        assert!(bottle.2 > 2.5 * round.2, "{bottle:?} against {round:?}");
        // A forking tree is a few thick limbs and its tufts, not a crown of twigs.
        assert!(get(Habit::Forked).3 * 3 < round.3);
    }

    /// `cargo test -p engine_foliage --lib flora::tests::print_trees -- --ignored --nocapture`
    /// (`FLORA_KIND=baobab` for one kind): how each tree kind stands and what it costs.
    #[test]
    #[ignore = "prints each tree kind's size and triangle counts"]
    fn print_trees() {
        let only = std::env::var("FLORA_KIND").ok();
        let world = AlienWorld::default();
        let mut kinds: Vec<Genome> = library::terrestrial()
            .into_iter()
            .chain(library::alien(&world))
            .map(|s| s.genome)
            .filter(|g| g.form == Form::Tree)
            .collect();
        if kinds.is_empty() || only.as_deref() == Some("habits") {
            kinds = Habit::ALL
                .iter()
                .map(|&habit| Genome {
                    habit,
                    name: format!("{habit:?}").to_lowercase(),
                    count: if habit == Habit::Forked { 7 } else { 22 },
                    ..Genome::of(Form::Tree, "tree")
                })
                .collect();
        }
        for g in kinds {
            if only
                .as_deref()
                .is_some_and(|o| o != "habits" && o != g.name)
            {
                continue;
            }
            let graph = g.graph();
            let t = std::time::Instant::now();
            let sk = Skeleton::develop(&graph, 3);
            let grown = grow_meshes(&graph, &sk, g.mature_days(), 0.8);
            let ms = t.elapsed().as_secs_f32() * 1000.0;
            let (h, w) = stands(&grown);
            let trunk = grown
                .stems
                .vertices
                .iter()
                .filter(|v| v.position[1] > 0.3 && v.position[1] < 0.5)
                .map(|v| v.position[0].hypot(v.position[2]))
                .fold(0.0, f32::max);
            println!(
                "{:22} wants {:>5.1} m: {:>5.1} m tall {:>5.1} m wide, trunk {:.2} m  organs {:>6}  near {:>8} (stems {:>7} leaves {:>7} petals {:>6} fruit {:>6}) mid {:>7} far {:>6} at 0.04 {:>6}  {:>6.0} ms",
                g.name,
                g.height_m,
                h,
                w,
                trunk,
                sk.organs.len(),
                grown.triangles(),
                grown.stems.indices.len() / 3,
                grown.leaves.indices.len() / 3,
                grown.petals.indices.len() / 3,
                grown.fruit.indices.len() / 3,
                triangles(&g, 3, 0.16),
                triangles(&g, 3, 0.14),
                triangles(&g, 3, 0.04),
                ms,
            );
        }
    }

    /// `FLORA_KIND=ivy cargo test -p engine_foliage --lib flora::tests::organs -- --ignored --nocapture`
    #[test]
    #[ignore = "prints one kind's organs by node"]
    fn organs_of_a_kind() {
        let name = std::env::var("FLORA_KIND").unwrap_or_else(|_| "ivy".into());
        let world = AlienWorld::default();
        let Some(s) = library::terrestrial()
            .into_iter()
            .chain(library::alien(&world))
            .find(|s| s.genome.name == name)
        else {
            panic!("no kind named {name}");
        };
        let graph = s.genome.graph();
        let sk = Skeleton::develop(&graph, 3);
        let mut count: std::collections::BTreeMap<&str, usize> = Default::default();
        for o in &sk.organs {
            *count.entry(sk.names[o.node].as_str()).or_default() += 1;
        }
        println!("{name}: {count:?}");
        for (what, g) in [
            ("as is", s.genome.clone()),
            (
                "no flowers",
                Genome {
                    flowers: 0,
                    inflorescence: Inflorescence::Solitary,
                    ..s.genome.clone()
                },
            ),
            (
                "one stem",
                Genome {
                    count: 1,
                    ..s.genome.clone()
                },
            ),
        ] {
            for detail in [0.8, 0.35, 0.14] {
                let m = grow(&g, 3, detail);
                println!(
                    "  {what:10} at {detail}: stems {} leaves {} petals {} fruit {} glow {}",
                    m.stems.indices.len() / 3,
                    m.leaves.indices.len() / 3,
                    m.petals.indices.len() / 3,
                    m.fruit.indices.len() / 3,
                    m.glow.indices.len() / 3
                );
            }
        }
    }

    #[test]
    fn names_are_unique() {
        let mut names: Vec<String> = library::terrestrial()
            .into_iter()
            .chain(library::alien(&AlienWorld::default()))
            .map(|s| s.genome.name)
            .collect();
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n);
    }

    #[test]
    fn random_kinds_of_every_form_grow() {
        for form in Form::ALL {
            for seed in 0..6 {
                let g = Genome::random(form, seed);
                g.graph()
                    .validate()
                    .unwrap_or_else(|e| panic!("{}: {e}", g.name));
                assert!(triangles(&g, seed, 0.6) > 20, "{} is empty", g.name);
                let a = alienize(&g, &AlienWorld::default(), seed);
                a.graph()
                    .validate()
                    .unwrap_or_else(|e| panic!("alien {}: {e}", a.name));
                assert!(triangles(&a, seed, 0.6) > 20, "alien {} is empty", a.name);
            }
        }
    }

    #[test]
    fn a_seed_grows_the_same_plant_twice_and_seeds_differ() {
        let g = Genome::random(Form::Herb, 5);
        let a = grow(&g, 11, 1.0);
        let b = grow(&g, 11, 1.0);
        assert_eq!(a.triangles(), b.triangles());
        assert_eq!(a.leaves.vertices.len(), b.leaves.vertices.len());
        let kinds: std::collections::BTreeSet<usize> = (0..8)
            .map(|s| triangles(&Genome::random(Form::Herb, s), 1, 1.0))
            .collect();
        assert!(kinds.len() >= 6, "random herbs look alike: {kinds:?}");
    }

    #[test]
    fn a_star_colors_its_plants_and_gravity_sizes_them() {
        let fern = Genome::of(Form::Fern, "fern");
        let red = AlienWorld {
            star: Star::M,
            ..Default::default()
        };
        let dark = red.color(&fern, 0);
        let lum = |c: [f32; 3]| c[0] + c[1] + c[2];
        assert!(lum(dark.foliage) < 0.4 * lum(fern.foliage));
        let light = AlienWorld {
            gravity: 0.3,
            ..Default::default()
        };
        let heavy = AlienWorld {
            gravity: 2.5,
            ..Default::default()
        };
        assert!(light.color(&fern, 0).height_m > 1.3 * fern.height_m);
        assert!(heavy.color(&fern, 0).height_m < 0.8 * fern.height_m);
    }

    #[test]
    fn far_plants_are_drawn_lighter() {
        for s in library::terrestrial().iter().take(12) {
            let near = triangles(&s.genome, 2, 1.0);
            let far = triangles(&s.genome, 2, 0.12);
            assert!(far < near, "{}: {far} far, {near} near", s.genome.name);
        }
    }

    #[test]
    fn a_glowing_kind_has_glowing_parts() {
        let world = AlienWorld::default();
        let glowing = library::alien(&world)
            .into_iter()
            .filter(|s| s.genome.glow != Glow::None && s.genome.form != Form::Tree)
            .take(10)
            .collect::<Vec<_>>();
        assert!(glowing.len() >= 8);
        for s in glowing {
            let m = grow(&s.genome, 4, 1.0);
            assert!(!m.glow.is_empty(), "{} has nothing glowing", s.genome.name);
        }
    }
}
