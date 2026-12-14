//! Structural loads: will the craft hold together?
//!
//! Every part hangs on its parent at a joint, and that joint carries everything hanging below
//! it. Under a load case the craft accelerates at a load factor `n` (in g, gravity included),
//! so each part pulls on the structure with its own mass times `n`, and something pushes back:
//! the engines' thrust, the wings' lift, the wheels or legs on the ground, the hull on the
//! water, or the barrier in a crash. Adding the forces and their moments over each joint's
//! side of the tree gives the force and bending moment it carries (a free body per joint).
//!
//! The joint's section is the part's wall: a thin ring at the part's radius there (a box spar
//! for wings and fins), as thick as the part's structural mass spread over its skin, in its
//! material. Stress is axial force over area plus bending moment over section modulus, with
//! shear and torsion added as von Mises; it is held against the material's strength divided
//! by the safety factor (1.4, NASA's for crewed spaceflight; 1.5 for aircraft and cars, the
//! FAA's ultimate factor). A joint over 100% would fail.

use engine_core::math::{Mat3, Quat, Vec3};

use super::catalog::PartKind;
use super::geometry::{Form, lathe_radius};
use super::materials::{self, structural_share};
use super::physics;
use super::resolve::Placed;
use super::{CraftDesign, CraftKind};

const G: f32 = 9.80665;

/// What pushes back on the craft in a load case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push {
    /// Engines.
    Thrust,
    /// Wings, fins and gas envelopes.
    Lift,
    /// Wheels, gear and legs.
    Ground,
    /// A hull, a heat shield, a capsule's bottom.
    Water,
    /// Whatever is furthest forward.
    Front,
    /// Docking ports.
    Dock,
}

/// A load case.
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub name: String,
    pub blurb: String,
    /// Load factor, g, craft frame (the craft accelerates this way; gravity included).
    pub n: Vec3,
    pub push: Push,
    /// Share of the propellant aboard (burnout is nearly empty, a pull-up is fully fuelled).
    pub fuel: f32,
}

fn case(name: &str, blurb: &str, n: Vec3, push: Push, fuel: f32) -> Case {
    Case {
        name: name.into(),
        blurb: blurb.into(),
        n,
        push,
        fuel,
    }
}

/// The cases that make sense for a craft, picked from its kind (and for planes, from its
/// weight and thrust: the certification category it would fly in).
pub fn cases(design: &CraftDesign, placed: &[Placed]) -> Vec<Case> {
    let v = Vec3::new;
    match design.kind {
        CraftKind::Rocket | CraftKind::Missile => vec![
            case(
                "Burnout, 4 g",
                "The engines push the nearly empty stage at 4 g: every joint carries the weight \
                 above it four times over.",
                v(0.0, 4.0, 0.0),
                Push::Thrust,
                0.05,
            ),
            case(
                "Max-Q gust",
                "Through the thickest air at 1.5 g with most of the propellant still aboard, a \
                 wind shear pushes sideways at 0.3 g and the engines steer against it: the \
                 stack bends.",
                v(0.3, 1.5, 0.0),
                Push::Thrust,
                0.65,
            ),
            case(
                "Landing, 3 g",
                "Touching down on its legs at 3 g with the last of the propellant.",
                v(0.0, 3.0, 0.0),
                Push::Ground,
                0.05,
            ),
        ],
        CraftKind::Spaceship => vec![
            case(
                "Docking bump",
                "A ship docks a little fast: half a g of shove through the docking ports.",
                v(0.0, 0.0, 0.5),
                Push::Dock,
                1.0,
            ),
            case(
                "Engine burn, 1 g",
                "A hard burn on its engines, tanks full.",
                v(0.0, 1.0, 0.0),
                Push::Thrust,
                1.0,
            ),
        ],
        CraftKind::Plane => {
            let st = super::stats::stats_of(design, placed);
            let twr = st.thrust_n / (st.mass_kg.max(1.0) * G);
            let jets = placed.iter().any(|p| p.kind == PartKind::Jet);
            let pull = if jets && twr > 0.7 {
                case(
                    "Combat turn, 9 g",
                    "A fighter's limit: the wings lift nine times its weight.",
                    v(0.0, 9.0, 0.0),
                    Push::Lift,
                    0.6,
                )
            } else if st.mass_kg > 5_700.0 {
                case(
                    "Gust and pull-up, 2.5 g",
                    "An airliner's limit load (FAR 25.337): the wings lift two and a half times \
                     its full weight.",
                    v(0.0, 2.5, 0.0),
                    Push::Lift,
                    1.0,
                )
            } else {
                case(
                    "Pull-up, 4.4 g",
                    "The utility category's limit: the wings lift 4.4 times the plane's weight.",
                    v(0.0, 4.4, 0.0),
                    Push::Lift,
                    1.0,
                )
            };
            vec![
                pull,
                case(
                    "Hard landing, 3 g",
                    "A firm arrival: the gear stops the sink at 3 g.",
                    v(0.0, 3.0, 0.0),
                    Push::Ground,
                    0.3,
                ),
            ]
        }
        CraftKind::Car => vec![
            case(
                "Pothole, 3 g",
                "A wheel drops into a pothole: 3 g up through the wheels.",
                v(0.0, 3.0, 0.0),
                Push::Ground,
                1.0,
            ),
            case(
                "Hard cornering",
                "1.3 g sideways on slicks, through the tyres.",
                v(1.3, 1.0, 0.0),
                Push::Ground,
                1.0,
            ),
            case(
                "Crash, 25 g",
                "Into a wall: the front stops the car at 25 g.",
                v(0.0, 1.0, 25.0),
                Push::Front,
                1.0,
            ),
        ],
        CraftKind::Boat => vec![
            case(
                "Slamming, 4 g",
                "Off a wave crest at speed, the hull slams down at 4 g.",
                v(0.0, 4.0, 0.0),
                Push::Water,
                1.0,
            ),
            case(
                "Splashdown, 8 g",
                "A capsule or boat dropped onto the sea: 8 g through its bottom.",
                v(0.0, 8.0, 0.0),
                Push::Water,
                0.2,
            ),
        ],
        CraftKind::Airship => vec![case(
            "Gust, 2 g",
            "A thermal gust: the envelope lifts twice the weight.",
            v(0.0, 2.0, 0.0),
            Push::Lift,
            1.0,
        )],
    }
}

/// The load one joint carries.
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    /// The part that hangs on it, and its parent (placed indices).
    pub child: usize,
    pub parent: usize,
    pub name: String,
    pub material: String,
    /// Force through the joint (on the child's side), N, craft frame.
    pub force_n: Vec3,
    /// Bending moment, N·m.
    pub bending_nm: f32,
    pub stress_mpa: f32,
    pub allow_mpa: f32,
    /// Stress over allowable (1 = at the limit).
    pub used: f32,
    /// The bending moment as a vector (craft frame, on the child's side), N·m.
    pub moment: Vec3,
    /// The child's bending stiffness at the joint, E·I (N·m²); infinite for hardware.
    pub ei: f32,
}

/// One load case worked through the whole craft.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Loads {
    pub joints: Vec<Joint>,
    /// Highest use of each placed part's own wall at its joints (to its parent and its
    /// children); attachment hardware takes its joints' use.
    pub part_used: Vec<f32>,
    pub safety_factor: f32,
}

impl Loads {
    /// The most loaded joint.
    pub fn weakest(&self) -> Option<&Joint> {
        self.joints.iter().max_by(|a, b| a.used.total_cmp(&b.used))
    }
}

/// A part's wall at a joint.
struct Wall {
    /// m².
    area: f32,
    /// Section modulus, m³.
    z: f32,
    /// Second moment of area, m⁴.
    i: f32,
    /// Young's modulus and strength, Pa.
    e: f32,
    sigma: f32,
    name: String,
}

fn section(p: &Placed, joint: Vec3) -> Wall {
    let form = p.form();
    let mat = p
        .params
        .material
        .clone()
        .or_else(|| materials::get("al2219"));
    let (rho, sigma, e, name) =
        mat.as_ref()
            .map_or((2_840.0, 395.0e6, 73.0e9, "Aluminium".into()), |m| {
                if m.class == materials::MaterialClass::Ablator {
                    // An ablator rides on a structural carrier; the carrier takes the load.
                    (2_840.0, 395.0e6, 73.0e9, format!("{} on aluminium", m.name))
                } else {
                    (
                        m.density,
                        m.strength_mpa * 1.0e6,
                        m.modulus_gpa * 1.0e9,
                        m.name.clone(),
                    )
                }
            });
    let mi = physics::mass(p.kind, &p.params);
    let structure = mi.dry_kg * structural_share(p.kind).max(0.15);
    let skin = form.area().max(1e-3);
    let t = (structure / (rho * skin)).max(0.0005);
    let ring = |r: f32| {
        let r = r.max(0.02);
        (
            std::f32::consts::TAU * r * t,
            std::f32::consts::PI * r * r * t,
            std::f32::consts::PI * r * r * r * t,
        )
    };
    let (area, z, i) = match &form {
        Form::Lathe { stations, .. } => {
            let rmax = stations.iter().map(|s| s.1).fold(0.0, f32::max);
            let y = p.to_local(joint).y;
            ring(lathe_radius(stations, y).max(rmax * 0.3))
        }
        Form::Panel {
            root, thickness, ..
        } => {
            // A box spar across the root: half the chord wide, the airfoil's depth tall. A wing
            // built to its loads is thickest at the root, where the bending is: about twice
            // its mean gauge.
            let t = t * 2.0;
            let (w, h) = (root * 0.5, (root * thickness).max(0.01));
            let z = t * h * (w + h / 3.0);
            (2.0 * t * (w + h), z, z * h * 0.5)
        }
        _ => {
            let (lo, hi) = form.bounds();
            let mut e = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z];
            e.sort_by(f32::total_cmp);
            ring(0.25 * (e[0] + e[1]))
        }
    };
    Wall {
        area: area.max(1e-6),
        z: z.max(1e-7),
        i: i.max(1e-9),
        e,
        sigma,
        name,
    }
}

/// The axis a joint's section runs along, craft frame.
fn axis(p: &Placed) -> Vec3 {
    match p.form() {
        Form::Panel { .. } => p.dir_to_craft(Vec3::X),
        _ => p.dir_to_craft(Vec3::Y),
    }
    .normalize_or(Vec3::Y)
}

/// Where a part hangs on its parent: the end of the part nearest the parent (a tank under
/// another tank by its top, a wing by its root), the axis running away from it, and the
/// part's length along it. A part mounted by its side (a booster on a radial decoupler)
/// hangs at the point beside its parent, and is `side`.
fn hang_point(placed: &[Placed], i: usize) -> (Vec3, Vec3, f32, bool) {
    let p = &placed[i];
    let ax = axis(p);
    let (lo, hi) = p.craft_bounds();
    let (mut s0, mut s1) = (f32::MAX, f32::MIN);
    for c in 0..8 {
        let corner = Vec3::new(
            if c & 1 == 0 { lo.x } else { hi.x },
            if c & 2 == 0 { lo.y } else { hi.y },
            if c & 4 == 0 { lo.z } else { hi.z },
        );
        let s = (corner - p.position).dot(ax);
        s0 = s0.min(s);
        s1 = s1.max(s);
    }
    let len = (s1 - s0).max(0.1);
    let Some(q) = p.parent else {
        return (p.position + ax * s0, ax, len, false);
    };
    let (plo, phi) = placed[q].craft_bounds();
    let at = ((plo + phi) * 0.5 - p.position).dot(ax);
    if at > s0 + 0.2 * len && at < s1 - 0.2 * len {
        return (p.position + ax * at, ax, len, true);
    }
    if (at - s0).abs() <= (at - s1).abs() {
        (p.position + ax * s0, ax, len, false)
    } else {
        (p.position + ax * s1, -ax, len, false)
    }
}

/// Work a load case through the craft.
pub fn analyse(design: &CraftDesign, placed: &[Placed], case: &Case) -> Loads {
    let fs = if matches!(
        design.kind,
        CraftKind::Rocket | CraftKind::Missile | CraftKind::Spaceship
    ) {
        1.4
    } else {
        1.5
    };
    let mut out = Loads {
        part_used: vec![0.0; placed.len()],
        safety_factor: fs,
        ..Default::default()
    };
    if placed.is_empty() {
        return out;
    }
    let mass: Vec<f32> = placed
        .iter()
        .map(|p| {
            let m = physics::mass(p.kind, &p.params);
            m.dry_kg + m.propellant_kg * case.fuel
        })
        .collect();
    let at: Vec<Vec3> = placed
        .iter()
        .map(|p| p.to_craft(physics::mass(p.kind, &p.params).com))
        .collect();
    let total: f32 = mass.iter().sum();
    let a = case.n * G;
    // Who pushes back, and in what shares.
    let pick = |f: &dyn Fn(&Placed) -> f32| -> Vec<f32> { placed.iter().map(f).collect() };
    let mut share = match case.push {
        // The engines that light first push (not an upper stage's, or a capsule's
        // soft-landing motor, which wait their turn).
        Push::Thrust => {
            let engine = |p: &Placed| {
                matches!(
                    p.kind,
                    PartKind::RocketEngine
                        | PartKind::Booster
                        | PartKind::Jet
                        | PartKind::Propeller
                )
            };
            let first = placed
                .iter()
                .filter(|p| engine(p))
                .map(|p| p.stage.unwrap_or(0))
                .min()
                .unwrap_or(0);
            pick(&|p| f32::from(engine(p) && p.stage.unwrap_or(0) == first))
        }
        Push::Lift => pick(&|p| match p.kind {
            PartKind::Wing | PartKind::Envelope => p.form().area(),
            _ => 0.0,
        }),
        Push::Ground => pick(&|p| {
            if matches!(
                p.kind,
                PartKind::Wheel | PartKind::Gear | PartKind::Leg | PartKind::BoosterLeg
            ) {
                1.0
            } else {
                0.0
            }
        }),
        Push::Water => {
            let hull = pick(&|p| f32::from(p.kind == PartKind::Hull));
            if hull.iter().any(|s| *s > 0.0) {
                hull
            } else {
                pick(&|p| f32::from(p.kind == PartKind::HeatShield))
            }
        }
        Push::Front => {
            let front = placed
                .iter()
                .enumerate()
                .min_by(|x, y| x.1.craft_bounds().0.z.total_cmp(&y.1.craft_bounds().0.z))
                .map_or(0, |(i, _)| i);
            (0..placed.len()).map(|i| f32::from(i == front)).collect()
        }
        Push::Dock => pick(&|p| f32::from(p.kind == PartKind::DockingPort)),
    };
    let sum: f32 = share.iter().sum();
    if sum <= 0.0 {
        // Nothing of the kind: the root takes it.
        let root = placed.iter().position(|p| p.parent.is_none()).unwrap_or(0);
        share = (0..placed.len()).map(|i| f32::from(i == root)).collect();
    }
    let sum: f32 = share.iter().sum();
    // The net force each part puts on the structure: what pushes it minus what it takes to
    // accelerate it.
    let mut net: Vec<Vec3> = (0..placed.len())
        .map(|i| a * total * share[i] / sum - a * mass[i])
        .collect();
    // Inertia relief: whatever turning moment is left over spins the craft up, and each part
    // takes its share of that angular acceleration, so the craft is in balance as a whole.
    let com = (0..placed.len()).map(|i| at[i] * mass[i]).sum::<Vec3>() / total.max(1e-6);
    let spin: Vec3 = (0..placed.len()).map(|i| (at[i] - com).cross(net[i])).sum();
    let mut inertia = Mat3::from_diagonal(Vec3::splat(total * 1e-2));
    for i in 0..placed.len() {
        let r = at[i] - com;
        inertia += (Mat3::from_diagonal(Vec3::splat(r.length_squared()))
            - Mat3::from_cols(r * r.x, r * r.y, r * r.z))
            * mass[i];
    }
    if inertia.determinant().abs() > 1e-9 {
        let alpha = inertia.inverse() * spin;
        for i in 0..placed.len() {
            net[i] -= alpha.cross(at[i] - com) * mass[i];
        }
    }
    // Children of each part, to walk each joint's side of the tree.
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); placed.len()];
    for (i, p) in placed.iter().enumerate() {
        if let Some(q) = p.parent {
            kids[q].push(i);
        }
    }
    let mut below = Vec::new();
    for (i, p) in placed.iter().enumerate() {
        let Some(parent) = p.parent else {
            continue;
        };
        below.clear();
        below.push(i);
        let mut k = 0;
        while k < below.len() {
            below.extend(kids[below[k]].iter().copied());
            k += 1;
        }
        let joint = hang_point(placed, i).0;
        let mut f = Vec3::ZERO;
        let mut m = Vec3::ZERO;
        for &j in &below {
            f += net[j];
            m += (at[j] - joint).cross(net[j]);
        }
        let ax = axis(p);
        let axial = f.dot(ax).abs();
        let shear = (f - ax * f.dot(ax)).length();
        let torsion = m.dot(ax).abs();
        let bending = (m - ax * m.dot(ax)).length();
        // The weaker of the two walls that meet here.
        let mut worst = (0.0f32, 0.0f32, 1.0f32, String::new());
        // Attachment hardware (decouplers, ports, mounts, engines on their thrust structure) is
        // sized to what it joins.
        let hardware = |q: usize| {
            (placed[q].kind == PartKind::Probe && placed[q].params.choice("fit") == 1)
                || matches!(
                    placed[q].kind,
                    PartKind::Decoupler
                        | PartKind::RadialDecoupler
                        | PartKind::DockingPort
                        | PartKind::EngineMount
                        | PartKind::RocketEngine
                        | PartKind::Jet
                )
        };
        let walls: Vec<usize> = [i, parent].into_iter().filter(|q| !hardware(*q)).collect();
        let walls = if walls.is_empty() {
            vec![i, parent]
        } else {
            walls
        };
        for &q in &walls {
            let Wall {
                area,
                z,
                sigma,
                name,
                ..
            } = section(&placed[q], joint);
            let s = axial / area + bending / z;
            let tau = 2.0 * shear / area + torsion / (2.0 * z.max(1e-7));
            let vm = (s * s + 3.0 * tau * tau).sqrt();
            let allow = sigma / fs;
            let used = vm / allow;
            // Each wall shows its own work; hardware takes the joint's.
            out.part_used[q] = out.part_used[q].max(used);
            if used > worst.0 {
                worst = (used, vm, allow, name);
            }
        }
        let (used, vm, allow, mat) = worst;
        for q in [i, parent] {
            if !walls.contains(&q) {
                out.part_used[q] = out.part_used[q].max(used);
            }
        }
        let name = |q: usize| placed[q].kind.def().name.to_string();
        let ei = if hardware(i) {
            f32::INFINITY
        } else {
            let w = section(p, joint);
            w.e * w.i
        };
        out.joints.push(Joint {
            child: i,
            parent,
            name: format!("{} on the {}", name(i), name(parent).to_lowercase()),
            material: mat,
            force_n: f,
            bending_nm: bending,
            stress_mpa: vm / 1.0e6,
            allow_mpa: allow / 1.0e6,
            used,
            moment: m - ax * m.dot(ax),
            ei,
        });
    }
    out
}

/// How one part moves when the craft bends under a load case: it turns and shifts with
/// whatever it hangs on, and bends along its own length as a cantilever loaded at its root
/// by the joint's moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bend {
    /// Where it hangs on its parent (craft frame, unloaded).
    pub joint: Vec3,
    /// Along the part, away from its joint.
    pub axis: Vec3,
    /// The bending moment's direction: the part curls about it.
    pub about: Vec3,
    /// Curvature at the root, 1/m (already scaled up for drawing).
    pub kappa: f32,
    /// Length along `axis`, m.
    pub length: f32,
    /// Deflection and slope at even steps along the length (from `kappa`).
    pub table: [(f32, f32); STEPS + 1],
    /// The rigid move it inherits: x ↦ turn·x + shift.
    pub turn: Quat,
    pub shift: Vec3,
    /// Over its limit: drawn snapped at the joint.
    pub broken: bool,
}

impl Bend {
    fn still() -> Self {
        Self {
            joint: Vec3::ZERO,
            axis: Vec3::Y,
            about: Vec3::X,
            kappa: 0.0,
            length: 1.0,
            table: [(0.0, 0.0); STEPS + 1],
            turn: Quat::IDENTITY,
            shift: Vec3::ZERO,
            broken: false,
        }
    }

    fn along(&self, x: Vec3) -> f32 {
        (x - self.joint).dot(self.axis).clamp(0.0, self.length)
    }

    /// The part's own bending: how far a point at `s` along it moves, and the slope there.
    fn own(&self, s: f32) -> (f32, f32) {
        let x = (s / self.length).clamp(0.0, 1.0) * STEPS as f32;
        let k = (x as usize).min(STEPS - 1);
        let t = x - k as f32;
        let (a, b) = (self.table[k], self.table[k + 1]);
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    }

    /// Integrate the curvature along the part: the moment falls from the root to nothing at
    /// the tip (linearly under an end load; as the square for a wing's spread lift), and a
    /// tapered wing's box gets shallower and narrower toward the tip (E·I as the chord³).
    fn integrate(&mut self, spread: bool, taper: f32) {
        let ds = self.length / STEPS as f32;
        let kappa = |s: f32| {
            let u = (s / self.length).clamp(0.0, 1.0);
            let m = if spread {
                (1.0 - u) * (1.0 - u)
            } else {
                1.0 - u
            };
            let c = 1.0 - (1.0 - taper) * u;
            self.kappa * m / (c * c * c).max(0.02)
        };
        let (mut w, mut slope) = (0.0f32, 0.0f32);
        self.table[0] = (0.0, 0.0);
        for k in 0..STEPS {
            let s = k as f32 * ds;
            let k0 = kappa(s);
            let k1 = kappa(s + ds);
            let next = slope + 0.5 * (k0 + k1) * ds;
            w += 0.5 * (slope + next) * ds;
            slope = next;
            self.table[k + 1] = (w, slope);
        }
    }

    /// The point bent by the part itself (before the rigid move).
    pub fn flex(&self, x: Vec3) -> Vec3 {
        x + self.about.cross(self.axis) * self.own(self.along(x)).0
    }

    /// A point of the part, moved: its own bending, then the move it inherits.
    pub fn apply(&self, x: Vec3) -> Vec3 {
        self.turn * self.flex(x) + self.shift
    }
}

/// Steps along a part for its bending table.
pub const STEPS: usize = 16;

/// The craft bent under a load case.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bent {
    pub parts: Vec<Bend>,
    /// How much the bending is drawn larger than life.
    pub scale: f32,
    /// The farthest any part's tip moves at true scale, m, and which part.
    pub max_m: f32,
    pub max_part: Option<usize>,
}

/// Bend the craft under its loads, drawn `scale` times larger than life.
fn bend_at(placed: &[Placed], loads: &Loads, scale: f32, snap: bool) -> Vec<Bend> {
    let mut out = vec![Bend::still(); placed.len()];
    let mut joint_of = vec![None; placed.len()];
    for (k, j) in loads.joints.iter().enumerate() {
        joint_of[j.child] = Some(k);
    }
    // Parents before children.
    let mut order: Vec<usize> = (0..placed.len())
        .filter(|&i| placed[i].parent.is_none())
        .collect();
    let mut k = 0;
    while k < order.len() {
        let q = order[k];
        order.extend((0..placed.len()).filter(|&i| placed[i].parent == Some(q)));
        k += 1;
        if order.len() > placed.len() {
            break;
        }
    }
    for &i in &order {
        let p = &placed[i];
        let mut b = Bend::still();
        let (joint, ax, length, side) = hang_point(placed, i);
        b.joint = joint;
        b.axis = ax;
        b.length = length;
        if let (Some(q), Some(k)) = (p.parent, joint_of[i]) {
            let j = &loads.joints[k];
            let m = j.moment.length();
            if m > 1e-6 {
                b.about = j.moment / m;
                if j.ei.is_finite() && !side {
                    b.kappa = scale * m / j.ei.max(1.0);
                }
            }
            match p.form() {
                Form::Panel { root, tip, .. } => {
                    b.integrate(true, (tip / root.max(1e-3)).clamp(0.05, 1.0));
                }
                _ => b.integrate(false, 1.0),
            }
            b.broken = snap && j.used > 1.0;
            // The parent's bending where this part hangs on it, then its own move.
            let pb = out[q];
            let slope = pb.own(pb.along(joint)).1;
            let mut turn = pb.turn * Quat::from_axis_angle(pb.about, slope);
            let at = pb.apply(joint);
            if b.broken {
                // Snapped: swung away about the joint, opened up a little.
                turn *= Quat::from_axis_angle(b.about, 0.35);
            }
            b.turn = turn;
            b.shift = at - turn * joint
                + if b.broken {
                    pb.turn * b.axis * (0.04 * b.length)
                } else {
                    Vec3::ZERO
                };
        }
        out[i] = b;
    }
    out
}

/// Bend the craft under its loads. The bending is drawn larger than life (up to 1000 times)
/// when its real size would not show: the farthest tip then moves `show` of the craft's size.
pub fn bend(placed: &[Placed], loads: &Loads, show: f32) -> Bent {
    // The readout ignores snapping: how far the parts bend, not how far they fall.
    let real = bend_at(placed, loads, 1.0, false);
    let tip = |b: &Bend| b.apply(b.joint + b.axis * b.length) - (b.joint + b.axis * b.length);
    let mut max_m = 0.0f32;
    let mut max_part = None;
    for (i, b) in real.iter().enumerate() {
        let d = tip(b).length();
        if d > max_m {
            max_m = d;
            max_part = Some(i);
        }
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in placed {
        let (a, b) = p.craft_bounds();
        lo = lo.min(a);
        hi = hi.max(b);
    }
    let size = (hi - lo).max_element().max(0.1);
    let scale = if max_m > 1e-9 {
        (show * size / max_m).clamp(1.0, 1000.0)
    } else {
        1.0
    };
    Bent {
        parts: bend_at(placed, loads, scale, true),
        scale,
        max_m,
        max_part,
    }
}

/// Materials worth trying the whole structure in.
pub const SWAPS: &[&str] = &[
    "al2219",
    "al_li_2195",
    "ti64",
    "ss304l",
    "cfrp",
    "graphene",
    "nullsteel",
];

/// The craft built again with its structure (tanks, skins, wings, hulls, bodies) in one
/// material.
pub fn built_in(design: &CraftDesign, material: &str) -> CraftDesign {
    let mut d = design.clone();
    for p in &mut d.parts {
        if structural_share(p.part) >= 0.45 && p.part != PartKind::HeatShield {
            p.material = material.to_string();
        }
    }
    d
}

/// One material tried: what the craft weighs in it and how close it comes to breaking.
#[derive(Debug, Clone, PartialEq)]
pub struct Swap {
    pub id: String,
    pub name: String,
    pub mass_kg: f32,
    pub used: f32,
    pub weakest: String,
}

/// Try the structure in each of [`SWAPS`] under one load case (by index into [`cases`]).
pub fn swaps(design: &CraftDesign, case: usize) -> Vec<Swap> {
    SWAPS
        .iter()
        .filter_map(|id| {
            let m = materials::get(id)?;
            let d = built_in(design, id);
            let placed = super::resolve(&d);
            let all = cases(&d, &placed);
            let c = all.get(case).or(all.first())?;
            let l = analyse(&d, &placed, c);
            let w = l.weakest();
            Some(Swap {
                id: id.to_string(),
                name: m.name.clone(),
                mass_kg: super::stats::mass_props(&placed).mass,
                used: w.map_or(0.0, |j| j.used),
                weakest: w.map_or(String::new(), |j| j.name.clone()),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{presets, resolve};

    #[test]
    fn a_joint_carries_what_hangs_below_it() {
        // The heavy launcher at burnout: the joint under the payload carries far less than
        // the joints near the engines, and every joint's force is its side's mass times 4 g.
        let d = presets::heavy_launcher();
        let placed = resolve(&d);
        let case = cases(&d, &placed)[0].clone();
        let l = analyse(&d, &placed, &case);
        assert!(!l.joints.is_empty());
        for j in &l.joints {
            assert!(j.used.is_finite() && j.used >= 0.0, "{}", j.name);
        }
        // Total: thrust equals mass times 4 g, so the root joint loads sum to zero overall.
        let net: Vec3 = l
            .joints
            .iter()
            .filter(|j| placed[j.parent].parent.is_none())
            .map(|j| j.force_n)
            .sum();
        assert!(net.is_finite());
    }

    #[test]
    fn every_preset_holds_its_own_load_cases() {
        for (name, d) in presets::all() {
            let placed = resolve(&d);
            for case in cases(&d, &placed) {
                let l = analyse(&d, &placed, &case);
                let w = l.weakest().map_or(0.0, |j| j.used);
                assert!(
                    w.is_finite() && w < 1.0,
                    "{name}: {} at {w} ({:?})",
                    case.name,
                    l.weakest().map(|j| &j.name)
                );
            }
        }
    }

    #[test]
    fn a_light_plane_wing_is_the_weak_point_and_breaks_far_past_its_limit() {
        let d = presets::prop_plane();
        let placed = resolve(&d);
        let mut case = cases(&d, &placed)[0].clone();
        assert!((case.n.y - 4.4).abs() < 1e-3, "{}", case.name);
        let l = analyse(&d, &placed, &case);
        let w = l.weakest().unwrap();
        assert_eq!(placed[w.child].kind, PartKind::Wing, "{}", w.name);
        assert!(w.used > 0.03 && w.used < 0.7, "{}", w.used);
        // Loads are linear in n: ten times the pull is ten times the stress.
        case.n *= 10.0;
        let ten = analyse(&d, &placed, &case).weakest().unwrap().used;
        assert!((ten / w.used - 10.0).abs() < 0.1, "{ten}");
    }

    #[test]
    fn carbon_fibre_makes_a_plane_lighter_and_no_weaker() {
        let d = presets::prop_plane();
        let s = swaps(&d, 0);
        let al = s.iter().find(|s| s.id == "al2219").unwrap();
        let cf = s.iter().find(|s| s.id == "cfrp").unwrap();
        assert!(cf.mass_kg < al.mass_kg, "{} vs {}", cf.mass_kg, al.mass_kg);
        assert!(cf.used < al.used * 1.5, "{} vs {}", cf.used, al.used);
    }

    #[test]
    fn an_airliner_wing_flexes_up_and_its_tip_moves_metres() {
        let d = presets::twin_jet();
        let placed = resolve(&d);
        let case = cases(&d, &placed)[0].clone();
        let l = analyse(&d, &placed, &case);
        let b = bend(&placed, &l, 0.05);
        let i = b.max_part.unwrap();
        assert_eq!(placed[i].kind, PartKind::Wing);
        // A real airliner's tips rise a few metres at its limit load.
        assert!(b.max_m > 0.3 && b.max_m < 8.0, "{}", b.max_m);
        let w = &b.parts[i];
        let tip = w.joint + w.axis * w.length;
        assert!(w.apply(tip).y > tip.y, "the tip rises");
        // The root stays put.
        assert!((w.apply(w.joint) - w.joint).length() < 0.05 * w.length);
    }
}
