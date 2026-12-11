//! Engine mount plates: a stage's bottom split into rings of engine mounts (one, a ring, a
//! centre engine and a ring, or three rings), the way modern launchers carry 9 or 33
//! engines under one stage.
//!
//! The plate ([`PartKind::EngineMount`]) has a `top` node that meets the stage and one node
//! per ring (`ring0`, `ring1`, ...) on its underside. A part attached to a ring node is
//! placed on every mount of that ring ([`super::resolve::effective_symmetry`]), so changing
//! the plate's layout moves the engines with it. [`subdivide`] puts a plate under a stage
//! and fills its rings with engines sized to fit their mounts.

use std::f32::consts::PI;

use super::catalog::PartKind;
use super::{Attach, CraftDesign, Params, Part, Symmetry, geometry, physics};

/// Mount layouts: a name and the engines on each ring, innermost first (a ring of one is
/// the centre engine).
pub const LAYOUTS: [(&str, &[u8]); 10] = [
    ("1", &[1]),
    ("2", &[2]),
    ("3", &[3]),
    ("4", &[4]),
    ("5 · 1+4", &[1, 4]),
    ("7 · 1+6", &[1, 6]),
    ("9 · 1+8", &[1, 8]),
    ("13 · 1+12", &[1, 12]),
    ("30 · 6+24", &[6, 24]),
    ("33 · 3+10+20", &[3, 10, 20]),
];

/// Layout names for the catalogue's choice.
pub const LAYOUT_NAMES: [&str; 10] = [
    "1",
    "2",
    "3",
    "4",
    "5 · 1+4",
    "7 · 1+6",
    "9 · 1+8",
    "13 · 1+12",
    "30 · 6+24",
    "33 · 3+10+20",
];

/// Ring node names (a layout has at most three rings).
pub const RING_NODES: [&str; 3] = ["ring0", "ring1", "ring2"];

/// One ring of mounts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MountRing {
    /// Mounts on it.
    pub count: u8,
    /// Its radius, metres (0: the centre).
    pub radius: f32,
    /// The widest engine that fits a mount (radius, metres).
    pub slot: f32,
}

/// The ring a node name stands for (`ring1` → 1).
pub fn ring_index(node: &str) -> Option<usize> {
    node.strip_prefix("ring")?.parse().ok()
}

/// The plate's rings for its params (`radius`, `layout`, `spread`).
pub fn rings(p: &Params) -> Vec<MountRing> {
    let big_r = p.get("radius").max(0.05);
    let layout = LAYOUTS[p.choice("layout").min(LAYOUTS.len() - 1)].1;
    let outer = big_r * p.get("spread").clamp(0.3, 0.95);
    let n = layout.len();
    let radii: Vec<f32> = if n == 1 {
        let c = layout[0];
        if c == 1 {
            vec![0.0]
        } else {
            // The ring that leaves the most room per engine: as far from its neighbours
            // as from the edge.
            vec![(big_r / (1.0 + (PI / c as f32).sin())).min(outer)]
        }
    } else if layout[0] == 1 {
        (0..n).map(|i| outer * i as f32 / (n - 1) as f32).collect()
    } else {
        (0..n).map(|i| outer * (i + 1) as f32 / n as f32).collect()
    };
    (0..n)
        .map(|i| {
            let (c, r) = (layout[i], radii[i]);
            let mut slot = big_r - r;
            if c > 1 {
                slot = slot.min(r * (PI / c as f32).sin());
            }
            if i > 0 {
                slot = slot.min((r - radii[i - 1]) * 0.5);
            }
            if i + 1 < n {
                slot = slot.min((radii[i + 1] - r) * 0.5);
            }
            MountRing {
                count: c,
                radius: r,
                slot: slot.max(0.05) * 0.94,
            }
        })
        .collect()
}

/// Every mount position on the plate's underside (part frame, `y` = the underside).
pub fn mount_points(p: &Params) -> Vec<(engine_core::math::Vec3, f32)> {
    let y = -p.get("depth") * 0.5;
    let mut out = Vec::new();
    for r in rings(p) {
        for k in 0..r.count {
            let a = k as f32 / r.count as f32 * std::f32::consts::TAU;
            out.push((
                engine_core::math::Vec3::new(a.cos() * r.radius, y, -a.sin() * r.radius),
                r.slot,
            ));
        }
    }
    out
}

/// Total mounts on the plate.
pub fn mount_count(p: &Params) -> usize {
    rings(p).iter().map(|r| r.count as usize).sum()
}

/// The rocket engine's thrust (kN) that makes it as wide as `slot` (its cluster radius),
/// keeping its cycle, propellant and expansion.
pub fn fit_thrust(engine: &Part, slot: f32) -> f32 {
    let mut p = engine.clone();
    p.set("count", 1.0);
    p.set("skirt", 0.0);
    let width = |t: f32, p: &mut Part| {
        p.set("thrust_kn", t);
        physics::rocket_engine(&p.all_params()).cluster_radius
    };
    let spec = PartKind::RocketEngine.def().param("thrust_kn");
    let (min, max) = spec.map_or((0.5, 5000.0), |s| (s.min, s.max));
    let (mut lo, mut hi) = (min.ln(), max.ln());
    if width(max, &mut p) <= slot {
        return max;
    }
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if width(mid.exp(), &mut p) > slot {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let t = lo.exp();
    // Round to the slider's step.
    let step = spec.map_or(5.0, |s| s.step);
    ((t / step).floor() * step).max(min)
}

/// Split `stage`'s bottom into mounts of layout `layout` ([`LAYOUTS`] index) and fill every
/// ring with engines. A plate already there gets the new layout; rocket engines hanging
/// from the stage's bottom become the template for the new ones (their cycle, propellant
/// and stage) and are replaced. Returns the plate, or `None` when the stage has no free
/// bottom node.
pub fn subdivide(d: &mut CraftDesign, stage: u32, layout: usize) -> Option<u32> {
    let s = d.part(stage)?.clone();
    let sp = s.all_params();
    let bottom = geometry::nodes(s.part, &sp)
        .into_iter()
        .find(|n| n.name == "bottom")?;
    let at_bottom: Vec<Part> = d
        .children(stage)
        .filter(|c| c.attach.node == "bottom")
        .cloned()
        .collect();
    let plate = match at_bottom.iter().find(|c| c.part == PartKind::EngineMount) {
        Some(p) => p.id,
        None => {
            if at_bottom.iter().any(|c| c.part != PartKind::RocketEngine) {
                return None;
            }
            let template = at_bottom.first().cloned();
            for e in &at_bottom {
                d.remove(e.id);
            }
            let mut plate = Part::new(PartKind::EngineMount);
            plate.attach = Attach::node("bottom");
            plate.set("radius", bottom.radius.max(0.2));
            plate.paint = s.paint;
            let id = d.add(plate, Some(stage));
            if let Some(mut t) = template {
                t.attach = Attach::node("ring0");
                t.symmetry = Symmetry::NONE;
                d.add(t, Some(id));
            }
            id
        }
    };
    if let Some(p) = d.part_mut(plate) {
        p.set("layout", layout.min(LAYOUTS.len() - 1) as f32);
    }
    refit(d, plate);
    Some(plate)
}

/// After a plate's layout changed: engines on rings it no longer has go, every ring gets
/// an engine (a copy of the first one found), and each is sized to its mounts.
pub fn refit(d: &mut CraftDesign, plate: u32) {
    let Some(pp) = d.part(plate).map(|p| p.all_params()) else {
        return;
    };
    let rings = rings(&pp);
    let kids: Vec<Part> = d.children(plate).cloned().collect();
    let template = kids
        .iter()
        .find(|k| k.part == PartKind::RocketEngine)
        .cloned()
        .unwrap_or_else(|| {
            let mut e = Part::new(PartKind::RocketEngine);
            e.stage = Some(d.last_stage().max(1));
            e
        });
    for k in &kids {
        if ring_index(&k.attach.node).is_some_and(|i| i >= rings.len()) {
            d.remove(k.id);
        }
    }
    for (i, r) in rings.iter().enumerate() {
        let node = RING_NODES[i];
        let on: Vec<u32> = d
            .children(plate)
            .filter(|c| c.attach.node == node && c.part == PartKind::RocketEngine)
            .map(|c| c.id)
            .collect();
        if on.is_empty() {
            let mut e = template.clone();
            e.attach = Attach::node(node);
            e.symmetry = Symmetry::NONE;
            let id = d.add(e, Some(plate));
            if let Some(e) = d.part_mut(id) {
                let t = fit_thrust(e, r.slot);
                e.set("thrust_kn", t);
                e.set("count", 1.0);
                e.set("skirt", 0.0);
            }
        } else {
            for id in on {
                if let Some(e) = d.part_mut(id) {
                    let t = fit_thrust(e, r.slot);
                    e.set("thrust_kn", t);
                    e.set("count", 1.0);
                    e.set("skirt", 0.0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{CraftKind, resolve};

    fn stage() -> (CraftDesign, u32) {
        let mut d = CraftDesign::new("t", CraftKind::Rocket);
        let tank = d.add(
            Part::new(PartKind::Tank)
                .with("length", 30.0)
                .with("radius", 1.85),
            None,
        );
        let mut eng = Part::new(PartKind::RocketEngine);
        eng.attach = Attach::node("bottom");
        eng.stage = Some(1);
        d.add(eng, Some(tank));
        (d, tank)
    }

    #[test]
    fn nine_engines_under_one_stage_fit_inside_it() {
        let (mut d, tank) = stage();
        let plate = subdivide(&mut d, tank, 6).expect("a plate");
        let placed = resolve::resolve(&d);
        let engines: Vec<_> = placed
            .iter()
            .filter(|p| p.kind == PartKind::RocketEngine)
            .collect();
        assert_eq!(engines.len(), 9);
        let pp = d.part(plate).unwrap().all_params();
        let big_r = pp.get("radius");
        for e in &engines {
            let w = physics::rocket_engine(&e.params).cluster_radius;
            let r = (e.position.x.powi(2) + e.position.z.powi(2)).sqrt();
            assert!(r + w <= big_r * 1.01, "engine at {r} + {w} over {big_r}");
            // They hang under the stage, nozzle down.
            assert!(e.dir_to_craft(engine_core::math::Vec3::NEG_Y).y < -0.99);
        }
        // No two engines overlap.
        for (i, a) in engines.iter().enumerate() {
            for b in &engines[i + 1..] {
                let wa = physics::rocket_engine(&a.params).cluster_radius;
                let wb = physics::rocket_engine(&b.params).cluster_radius;
                let gap = (a.position - b.position).length();
                assert!(gap >= (wa + wb) * 0.99, "{gap} < {wa} + {wb}");
            }
        }
        // One stage still fires them all.
        assert!(engines.iter().all(|e| e.stage == Some(1)));
    }

    #[test]
    fn changing_the_layout_moves_the_engines() {
        let (mut d, tank) = stage();
        let plate = subdivide(&mut d, tank, 9).unwrap();
        let n = |d: &CraftDesign| {
            resolve::resolve(d)
                .iter()
                .filter(|p| p.kind == PartKind::RocketEngine)
                .count()
        };
        assert_eq!(n(&d), 33);
        // Down to one ring: the outer rings' engines go.
        subdivide(&mut d, tank, 3).unwrap();
        assert_eq!(n(&d), 4);
        assert_eq!(d.children(plate).count(), 1);
        assert!(d.problems().is_empty());
    }

    #[test]
    fn a_taken_bottom_is_left_alone() {
        let (mut d, tank) = stage();
        let mut dec = Part::new(PartKind::Decoupler);
        dec.attach = Attach::node("bottom");
        d.add(dec, Some(tank));
        assert!(subdivide(&mut d, tank, 6).is_none());
    }
}
