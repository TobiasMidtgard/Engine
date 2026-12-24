//! The numbers a designer works from, worked out from the placed parts.
//!
//! Every craft: mass (dry and wet), centre of mass, inertia, size, centre of thrust. Then by
//! kind:
//!
//! - Rockets and missiles: per-stage delta-v at sea level and in vacuum, thrust-to-weight and
//!   burn time from `rocket::stage_stats` (the numbers rocket flight flies), and the
//!   Barrowman centre of pressure with the stability margin in calibers.
//! - Planes: wing area and loading, centre of lift and the neutral point (tail surfaces
//!   count with downwash), static margin in mean chords, stall speed clean and with flaps,
//!   thrust-to-weight and the speed where thrust meets drag.
//! - Cars: weight distribution, wheelbase and track, centre-of-mass height and the
//!   rollover threshold, power to weight, an estimated 0–100 km/h and top speed.
//! - Boats: draft and freeboard from the hull's real sections, metacentric height (GM =
//!   KB + BM − KG), hull speed and an estimated top speed (Crouch's planing formula).
//! - Airships: gas volume, gross and net lift, the pressure height and top speed.

use std::f32::consts::PI;

use engine_core::math::{Mat3, Vec3};

use super::catalog::PartKind;
use super::engine;
use super::geometry::{BodyShape, Form, HullShape};
use super::physics::{self, G0, SEA_LEVEL_RHO};
use super::resolve::{Placed, bounds};
use super::{CraftDesign, CraftKind};

/// Mass, centre of mass and inertia of a set of placed parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProps {
    pub mass: f32,
    pub dry: f32,
    pub propellant: f32,
    /// Craft frame.
    pub com: Vec3,
    /// The inertia tensor about the centre of mass, craft axes.
    pub tensor: Mat3,
}

impl MassProps {
    /// Principal moments along the craft's axes (the tensor's diagonal).
    pub fn inertia(&self) -> Vec3 {
        Vec3::new(
            self.tensor.x_axis.x,
            self.tensor.y_axis.y,
            self.tensor.z_axis.z,
        )
        .max(Vec3::splat(1e-3))
    }
}

/// Sum the parts.
pub fn mass_props(placed: &[Placed]) -> MassProps {
    let mut parts = Vec::with_capacity(placed.len());
    let (mut m, mut dry, mut prop, mut moment) = (0.0, 0.0, 0.0, Vec3::ZERO);
    for p in placed {
        let mi = physics::mass(p.kind, &p.params);
        let total = mi.dry_kg + mi.propellant_kg;
        let c = p.to_craft(mi.com);
        m += total;
        dry += mi.dry_kg;
        prop += mi.propellant_kg;
        moment += c * total;
        parts.push((total, c, mi.inertia, p.rotation));
    }
    let com = if m > 0.0 { moment / m } else { Vec3::ZERO };
    let mut t = Mat3::ZERO;
    for (mass, c, i, rot) in parts {
        let r = Mat3::from_quat(rot);
        let local = Mat3::from_diagonal(i);
        let rotated = r * local * r.transpose();
        let d = c - com;
        let pa = Mat3::from_diagonal(Vec3::splat(d.length_squared()))
            - Mat3::from_cols(d * d.x, d * d.y, d * d.z);
        t += rotated + pa * mass;
    }
    MassProps {
        mass: m,
        dry,
        propellant: prop,
        com,
        tensor: t,
    }
}

/// One stage's line.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StageLine {
    pub name: String,
    pub delta_v_sl: f32,
    pub delta_v_vac: f32,
    pub twr_sl: f32,
    pub burn_s: f32,
    pub mass_start: f32,
}

/// The readouts.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CraftStats {
    pub parts: usize,
    pub mass_kg: f32,
    pub dry_kg: f32,
    pub propellant_kg: f32,
    pub com: Vec3,
    pub inertia: Vec3,
    pub size: Vec3,
    /// Centre of lift (planes: wings and tail; rockets: Barrowman centre of pressure).
    pub col: Option<Vec3>,
    /// Centre of thrust of the engines that run first.
    pub cot: Option<Vec3>,
    /// Thrust of the engines that run first, sea level, N.
    pub thrust_n: f32,
    pub stages: Vec<StageLine>,
    /// Sum of the stages, m/s.
    pub delta_v_vac: f32,
    pub delta_v_sl: f32,
    /// Label and value lines for the craft's kind, in display order.
    pub lines: Vec<(String, String)>,
    /// What looks wrong, as sentences.
    pub warnings: Vec<String>,
    /// Kind-specific numbers (for tests and tools).
    pub numbers: Vec<(&'static str, f32)>,
}

impl CraftStats {
    pub fn number(&self, key: &str) -> Option<f32> {
        self.numbers
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
    }

    fn line(&mut self, label: &str, value: String) {
        self.lines.push((label.to_string(), value));
    }

    fn num(&mut self, key: &'static str, v: f32) {
        self.numbers.push((key, v));
    }
}

pub fn fmt_mass(kg: f32) -> String {
    if kg >= 10_000.0 {
        format!("{:.1} t", kg / 1000.0)
    } else if kg >= 1000.0 {
        format!("{:.2} t", kg / 1000.0)
    } else {
        format!("{kg:.0} kg")
    }
}

pub fn fmt_force(n: f32) -> String {
    if n >= 1.0e6 {
        format!("{:.2} MN", n / 1.0e6)
    } else if n >= 1000.0 {
        format!("{:.1} kN", n / 1000.0)
    } else {
        format!("{n:.0} N")
    }
}

/// Work out every readout for `design`.
pub fn stats(design: &CraftDesign) -> CraftStats {
    let placed = super::resolve(design);
    stats_of(design, &placed)
}

pub fn stats_of(design: &CraftDesign, placed: &[Placed]) -> CraftStats {
    let mp = mass_props(placed);
    let (lo, hi) = bounds(placed);
    let mut s = CraftStats {
        parts: placed.len(),
        mass_kg: mp.mass,
        dry_kg: mp.dry,
        propellant_kg: mp.propellant,
        com: mp.com,
        inertia: mp.inertia(),
        size: hi - lo,
        ..Default::default()
    };
    for problem in design.problems() {
        s.warnings.push(format!("Design: {problem}."));
    }
    s.line("Parts", format!("{}", placed.len()));
    s.line("Mass", fmt_mass(mp.mass));
    if mp.propellant > 0.0 {
        s.line("Dry mass", fmt_mass(mp.dry));
    }
    s.line(
        "Size",
        format!("{:.1} × {:.1} × {:.1} m", s.size.x, s.size.y, s.size.z),
    );
    match design.kind {
        CraftKind::Rocket | CraftKind::Missile | CraftKind::Spaceship => {
            rocket_stats(design, placed, &mut s)
        }
        CraftKind::Plane => plane_stats(placed, &mut s),
        CraftKind::Car => car_stats(placed, &mut s),
        CraftKind::Boat => boat_stats(placed, &mut s),
        CraftKind::Airship => airship_stats(placed, &mut s),
    }
    s
}

// ---------------------------------------------------------------- rockets

fn rocket_stats(design: &CraftDesign, placed: &[Placed], s: &mut CraftStats) {
    let rd = super::compile::rocket_design(design, placed);
    for problem in rd.check() {
        s.warnings.push(problem);
    }
    let sl = crate::rocket::stage_stats(&rd, G0, physics::SEA_LEVEL_PA);
    let vac = crate::rocket::stage_stats(&rd, G0, 0.0);
    let seq = rd.sequence();
    for (k, st) in sl.iter().enumerate() {
        let v = vac
            .get(k)
            .map(|v| v.delta_v_vac_mps)
            .unwrap_or(st.delta_v_vac_mps);
        if st.delta_v_mps <= 0.5 && v <= 0.5 {
            continue;
        }
        s.stages.push(StageLine {
            name: seq
                .get(st.stage)
                .map(|e| e.name.clone())
                .unwrap_or_else(|| format!("Stage {}", k + 1)),
            delta_v_sl: st.delta_v_mps,
            delta_v_vac: v,
            twr_sl: st.twr_start,
            burn_s: st.burn_time_s,
            mass_start: st.mass_start_kg,
        });
    }
    // (An empty sum is minus zero.)
    s.delta_v_vac = s.stages.iter().map(|l| l.delta_v_vac).sum::<f32>() + 0.0;
    // Atmosphere for the first burning stage, vacuum above.
    s.delta_v_sl = s
        .stages
        .iter()
        .enumerate()
        .map(|(i, l)| if i == 0 { l.delta_v_sl } else { l.delta_v_vac })
        .sum::<f32>()
        + 0.0;
    if let Some(first) = s.stages.first().cloned() {
        s.thrust_n = first.twr_sl * first.mass_start * G0;
        s.line("Lift-off TWR", format!("{:.2}", first.twr_sl));
        if first.twr_sl < 1.0 {
            s.warnings
                .push("Lift-off thrust is less than the weight: it will not leave the pad.".into());
        }
    } else if design.kind != CraftKind::Spaceship {
        let engine = placed
            .iter()
            .any(|p| matches!(p.kind, PartKind::RocketEngine | PartKind::Booster));
        s.warnings.push(if engine {
            "The engine has no propellant: put a tank above it.".into()
        } else {
            "No engine: it stays on the ground.".into()
        });
    }
    s.line("Delta-v (vacuum)", format!("{:.0} m/s", s.delta_v_vac));
    s.line("Delta-v (from the pad)", format!("{:.0} m/s", s.delta_v_sl));
    s.num("delta_v_vac", s.delta_v_vac);
    s.num("delta_v_pad", s.delta_v_sl);
    // Centre of thrust: engines firing in the first stage.
    let first_stage = placed
        .iter()
        .filter(|p| p.kind.is_engine())
        .filter_map(|p| p.stage)
        .min();
    let mut cot = (Vec3::ZERO, 0.0);
    for p in placed.iter().filter(|p| {
        matches!(p.kind, PartKind::RocketEngine | PartKind::Booster) && p.stage == first_stage
    }) {
        let (pos, t) = match p.kind {
            PartKind::RocketEngine => {
                let e = physics::rocket_engine(&p.params);
                (
                    p.to_craft(Vec3::new(0.0, -e.length * 0.6, 0.0)),
                    e.thrust_sl_n * e.count as f32,
                )
            }
            _ => (
                p.to_craft(Vec3::new(0.0, -p.params.get("length") * 0.5, 0.0)),
                p.params.get("thrust_kn") * 1000.0,
            ),
        };
        cot.0 += pos * t;
        cot.1 += t;
    }
    if cot.1 > 0.0 {
        s.cot = Some(cot.0 / cot.1);
    }
    // Barrowman centre of pressure: the nose and the fins (bodies and shoulders add little).
    let mut cp = (Vec3::ZERO, 0.0f32);
    let body_r = placed
        .iter()
        .filter(|p| matches!(p.kind, PartKind::Tank | PartKind::Tube | PartKind::Booster))
        .map(|p| match p.form() {
            Form::Lathe { stations, .. } => stations.iter().map(|s| s.1).fold(0.0, f32::max),
            _ => 0.0,
        })
        .fold(0.0, f32::max);
    for p in placed {
        match p.kind {
            PartKind::Nose | PartKind::Seeker | PartKind::Capsule => {
                // Only the top-most nose counts: the one with nothing above it.
                let (lo, hi) = p.craft_bounds();
                let l = hi.y - lo.y;
                cp.0 += Vec3::new(0.0, hi.y - 0.466 * l, 0.0) * 2.0;
                cp.1 += 2.0;
            }
            PartKind::Fin => {
                let f = p.form();
                if let Form::Panel {
                    span, root, tip, ..
                } = f
                {
                    let d = (2.0 * body_r).max(0.1);
                    let c = f.panel_corners();
                    let mid_chord = ((c[0] + c[1]) * 0.5 - (c[2] + c[3]) * 0.5).length();
                    let cna = (4.0 * (span / d).powi(2))
                        / (1.0 + (1.0 + (2.0 * mid_chord / (root + tip).max(1e-3)).powi(2)).sqrt())
                        * (1.0 + body_r / (span + body_r));
                    // Fins in a ring of n: two of them work against a sideways flow, the rest
                    // add half as much.
                    let at = p.to_craft(f.centroid());
                    cp.0 += Vec3::new(0.0, at.y, 0.0) * cna;
                    cp.1 += cna;
                }
            }
            _ => {}
        }
    }
    if cp.1 > 0.0 && body_r > 0.0 {
        let c = cp.0 / cp.1;
        s.col = Some(Vec3::new(0.0, c.y, 0.0));
        let margin = (s.com.y - c.y) / (2.0 * body_r);
        let steered = placed
            .iter()
            .any(|p| p.kind == PartKind::RocketEngine && p.params.get("gimbal_deg") > 0.0);
        let held = margin < 0.0 && steered;
        s.line(
            "Stability margin",
            format!(
                "{margin:.1} calibers{}",
                if held { ", engines hold it" } else { "" }
            ),
        );
        s.num("stability_calibers", margin);
        if margin < 0.0 && !steered && s.thrust_n > 0.0 {
            s.warnings.push(
                "Unstable: it will tumble. Add fins at the tail or an engine that swivels.".into(),
            );
        }
        if design_has_fins(placed) && margin < 1.0 {
            s.warnings.push(
                "The centre of pressure is less than one caliber behind the centre of mass: \
                 fins further aft or bigger."
                    .into(),
            );
        }
    }
    for (i, st) in s.stages.clone().iter().enumerate() {
        s.line(
            &format!("  {}", st.name),
            format!(
                "{:.0} / {:.0} m/s, TWR {:.2}, {:.0} s",
                st.delta_v_sl, st.delta_v_vac, st.twr_sl, st.burn_s
            ),
        );
        let _ = i;
    }
}

fn design_has_fins(placed: &[Placed]) -> bool {
    placed.iter().any(|p| p.kind == PartKind::Fin)
}

// ---------------------------------------------------------------- planes

/// A lifting panel's numbers in the craft frame.
#[derive(Debug, Clone, Copy)]
pub struct PanelAero {
    pub area: f32,
    /// Mean aerodynamic chord, m.
    pub mac: f32,
    /// Quarter chord of the mean chord, craft frame.
    pub ac: Vec3,
    /// Lift direction (craft frame).
    pub normal: Vec3,
    pub span: f32,
    pub sweep: f32,
}

pub fn panel_aero(p: &Placed) -> Option<PanelAero> {
    let f = p.form();
    let Form::Panel {
        span, root, tip, ..
    } = f
    else {
        return None;
    };
    let c = f.panel_corners();
    let lambda = tip / root.max(1e-3);
    let mac = 2.0 / 3.0 * root * (1.0 + lambda + lambda * lambda) / (1.0 + lambda);
    // Span station of the mean chord.
    let y_mac = span / 3.0 * (1.0 + 2.0 * lambda) / (1.0 + lambda);
    let t = (y_mac / span.max(1e-3)).clamp(0.0, 1.0);
    let le = c[0].lerp(c[3], t);
    let te = c[1].lerp(c[2], t);
    let ac_local = le.lerp(te, 0.25);
    let chord_dir = (le - te).normalize_or(Vec3::NEG_Z);
    let span_dir = (c[3] - c[0]).normalize_or(Vec3::X);
    let mut n = chord_dir.cross(span_dir).normalize_or(Vec3::Y);
    if n.y < 0.0 {
        n = -n;
    }
    let mut normal = p.dir_to_craft(n);
    if normal.y < -0.3 {
        normal = -normal;
    }
    let sweep = match f {
        Form::Panel { sweep, .. } => sweep,
        _ => 0.0,
    };
    Some(PanelAero {
        area: span * (root + tip) * 0.5,
        mac,
        ac: p.to_craft(ac_local),
        normal,
        span,
        sweep,
    })
}

fn plane_stats(placed: &[Placed], s: &mut CraftStats) {
    let panels: Vec<(PanelAero, f32)> = placed
        .iter()
        .filter(|p| matches!(p.kind, PartKind::Wing | PartKind::Fin))
        .filter_map(|p| {
            panel_aero(p).map(|a| {
                // Flaps, and ailerons that droop as flaperons.
                let flap = if p.kind == PartKind::Wing
                    && matches!(p.params.choice("control"), 1 | 4 | 5)
                {
                    p.params.get("flap")
                } else {
                    0.0
                };
                (a, flap)
            })
        })
        .collect();
    let horizontal: Vec<&(PanelAero, f32)> = panels
        .iter()
        .filter(|(a, _)| a.normal.y.abs() > 0.7)
        .collect();
    let main = horizontal
        .iter()
        .max_by(|a, b| a.0.area.total_cmp(&b.0.area))
        .map(|a| a.0);
    let area = horizontal.iter().map(|a| a.0.area).sum::<f32>() + 0.0;
    let w = s.mass_kg * G0;
    s.line("Wing area", format!("{area:.1} m²"));
    s.num("wing_area", area);
    if let Some(main) = main {
        // Lift slope per panel (half wings: aspect from twice the span), tails behind the
        // main wing work in its downwash.
        let mut sum = (Vec3::ZERO, 0.0);
        let mut lift = (Vec3::ZERO, 0.0);
        for (a, _) in &horizontal {
            let ar = 2.0 * a.span * a.span / a.area.max(1e-3);
            let slope = 2.0 * PI * ar / (ar + 2.0) * a.sweep.cos();
            let tail = a.ac.z > main.ac.z + main.mac * 0.8;
            let eff = if tail { 0.55 } else { 1.0 };
            sum.0 += a.ac * slope * a.area * eff;
            sum.1 += slope * a.area * eff;
            if !tail {
                lift.0 += a.ac * a.area;
                lift.1 += a.area;
            }
        }
        let np = sum.0 / sum.1.max(1e-3);
        s.col = Some(if lift.1 > 0.0 { lift.0 / lift.1 } else { np });
        let margin = (np.z - s.com.z) / main.mac.max(1e-3);
        s.line("Static margin", format!("{:.0} % MAC", margin * 100.0));
        s.num("static_margin", margin);
        if margin < 0.0 {
            // Elevators or elevons.
            let tail = placed
                .iter()
                .any(|p| p.kind == PartKind::Wing && matches!(p.params.choice("control"), 2 | 4));
            s.warnings.push(
                if tail {
                    "It will pitch up and flip: move the wings back or weight forward."
                } else {
                    "It will pitch up and flip: put a second wing at the tail."
                }
                .into(),
            );
        } else if margin > 0.4 {
            s.warnings
                .push("Very nose heavy: slow to lift its nose. Move the wings forward.".into());
        }
        let flap: f32 = horizontal.iter().map(|a| a.1).fold(0.0, f32::max);
        let clmax = 1.35;
        let stall = (2.0 * w / (SEA_LEVEL_RHO * area.max(0.1) * clmax)).sqrt();
        let stall_flaps = (2.0 * w / (SEA_LEVEL_RHO * area.max(0.1) * (clmax + 2.0 * flap))).sqrt();
        s.line(
            "Stall speed",
            format!(
                "{:.0} km/h ({:.0} with flaps)",
                stall * 3.6,
                stall_flaps * 3.6
            ),
        );
        s.num("stall_mps", stall);
        s.line(
            "Wing loading",
            format!("{:.0} kg/m²", s.mass_kg / area.max(0.1)),
        );
    } else {
        s.warnings.push("No wings: it will not fly.".into());
    }
    // Engines.
    let (mut thrust, mut moment, mut props) = (0.0, Vec3::ZERO, Vec::new());
    for p in placed {
        match p.kind {
            PartKind::Jet => {
                let j = physics::jet(&p.params);
                thrust += j.thrust_n;
                moment += p.position * j.thrust_n;
                props.push((j.thrust_n, f32::INFINITY));
            }
            PartKind::Propeller => {
                let (t, v0) = physics::screw_thrust(
                    engine::model(p.kind, &p.params).peak_power_w,
                    p.params.get("diameter"),
                    SEA_LEVEL_RHO,
                );
                thrust += t;
                moment += p.position * t;
                props.push((t, v0));
            }
            PartKind::RocketEngine => {
                let e = physics::rocket_engine(&p.params);
                let t = e.thrust_sl_n * e.count as f32;
                thrust += t;
                moment += p.position * t;
                props.push((t, f32::INFINITY));
            }
            _ => {}
        }
    }
    s.thrust_n = thrust;
    if thrust > 0.0 {
        s.cot = Some(moment / thrust);
    } else {
        s.warnings.push("No engine: it can only glide.".into());
    }
    if !placed.iter().any(|p| {
        matches!(
            p.kind,
            PartKind::Gear | PartKind::Wheel | PartKind::Float | PartKind::Hull
        )
    }) {
        s.warnings
            .push("No landing gear: it cannot roll down the runway.".into());
    }
    s.line(
        "Thrust",
        format!("{} (TWR {:.2})", fmt_force(thrust), thrust / w.max(1.0)),
    );
    // Top speed at sea level: thrust(v) = parasite + induced drag.
    let wetted: f32 = placed
        .iter()
        .filter(|p| !matches!(p.kind, PartKind::Wheel | PartKind::Gear))
        .map(|p| p.form().area())
        .sum();
    let gear_drag = placed
        .iter()
        .filter(|p| matches!(p.kind, PartKind::Gear | PartKind::Wheel))
        .count() as f32
        * 0.05;
    let f = wetted * 0.0055 + gear_drag;
    let ar = main
        .map(|m| 2.0 * m.span * m.span / m.area.max(1e-3))
        .unwrap_or(6.0);
    let mut top: f32 = 0.0;
    for k in 1..600 {
        let v = k as f32;
        let q = 0.5 * SEA_LEVEL_RHO * v * v;
        let cl = w / (q * area.max(0.1));
        // Transonic drag rise past the drag-divergence Mach number.
        let mach = v / 340.0;
        let wave = 1.0 + 25.0 * (mach - 0.72).max(0.0).powi(2) * area.max(1.0) / f.max(0.01) * 0.02;
        let d = q * (f * wave + area * cl * cl / (PI * 0.8 * ar));
        let t: f32 = props
            .iter()
            .map(|(t0, v0)| t0 * (1.0 - v / v0).max(0.0))
            .sum();
        if t >= d {
            top = v;
        } else if v > 20.0 {
            break;
        }
    }
    if top > 0.0 {
        s.line("Top speed (sea level)", format!("{:.0} km/h", top * 3.6));
        s.num("top_speed_mps", top);
    }
}

// ---------------------------------------------------------------- cars

fn car_stats(placed: &[Placed], s: &mut CraftStats) {
    let wheels: Vec<(Vec3, f32, bool)> = placed
        .iter()
        .filter(|p| p.kind == PartKind::Wheel)
        .map(|p| {
            (
                p.to_craft(Vec3::new(p.params.get("width") * 0.5, 0.0, 0.0)),
                p.params.get("radius"),
                p.params.flag("drive"),
            )
        })
        .collect();
    if wheels.len() < 3 {
        s.warnings.push("A car needs at least three wheels.".into());
        return;
    }
    if !placed
        .iter()
        .any(|p| p.kind == PartKind::Wheel && p.params.flag("steer"))
    {
        s.warnings
            .push("No wheel steers: turn Steers on for the front ones.".into());
    }
    let ground = wheels
        .iter()
        .map(|(c, r, _)| c.y - r)
        .fold(f32::MAX, f32::min);
    let zf = wheels.iter().map(|w| w.0.z).fold(f32::MAX, f32::min);
    let zr = wheels.iter().map(|w| w.0.z).fold(f32::MIN, f32::max);
    let wb = (zr - zf).max(0.1);
    let front = ((zr - s.com.z) / wb).clamp(0.0, 1.0);
    let track = wheels.iter().map(|w| w.0.x.abs() * 2.0).fold(0.0, f32::max);
    let h = s.com.y - ground;
    s.line(
        "Weight front / rear",
        format!("{:.0} / {:.0} %", front * 100.0, (1.0 - front) * 100.0),
    );
    s.num("front_share", front);
    s.line("Wheelbase / track", format!("{wb:.2} / {track:.2} m"));
    s.line("Centre of mass height", format!("{h:.2} m"));
    let rollover = track / (2.0 * h.max(0.05));
    s.line("Rollover threshold", format!("{rollover:.2} g"));
    s.num("rollover_g", rollover);
    if rollover < 0.9 {
        s.warnings
            .push("Tall and narrow: it will roll over before its tyres slide.".into());
    }
    let power: f32 = placed
        .iter()
        .filter(|p| p.kind == PartKind::Motor)
        .map(|p| engine::model(p.kind, &p.params).peak_power_w)
        .sum();
    if power <= 0.0 {
        s.warnings
            .push("No powertrain: add a Car powertrain.".into());
        return;
    }
    let driven = wheels.iter().filter(|w| w.2).count();
    if driven == 0 {
        s.warnings.push("No wheel is driven.".into());
    }
    let layout = {
        let df = wheels.iter().any(|w| w.2 && w.0.z < s.com.z);
        let dr = wheels.iter().any(|w| w.2 && w.0.z >= s.com.z);
        match (df, dr) {
            (true, true) => "all-wheel drive",
            (true, false) => "front-wheel drive",
            _ => "rear-wheel drive",
        }
    };
    s.line(
        "Power",
        format!(
            "{:.0} kW ({:.0} hp), {:.0} kW/t, {layout}",
            power / 1000.0,
            power / 745.7,
            power / s.mass_kg.max(1.0)
        ),
    );
    // Drag area from the body.
    let cda = placed
        .iter()
        .find(|p| p.kind == PartKind::CarBody)
        .map(|p| {
            let b = BodyShape::of(&p.params);
            let cd = [0.31, 0.29, 0.42, 0.36, 0.62][b.style.min(4)];
            cd * b.width * b.height * 0.85
        })
        .unwrap_or(0.8);
    let crr = 0.013;
    let m = s.mass_kg;
    let eta = 0.88;
    let mut top = 0.0;
    for k in 1..200 {
        let v = k as f32;
        if power * eta >= (0.5 * SEA_LEVEL_RHO * cda * v * v + crr * m * G0) * v {
            top = v;
        }
    }
    // 0–100 km/h: traction-limited, then power-limited; gear changes cost a moment each.
    let driven_share = if layout == "all-wheel drive" {
        1.0
    } else if layout == "front-wheel drive" {
        front * 0.9
    } else {
        (1.0 - front) * 1.1
    };
    let mu = 1.05;
    // Under power the load moves to the rear axle (m a h / wheelbase); in the gears the
    // engine makes about three quarters of its peak power on average.
    let (mut v, mut t) = (0.0f32, 0.0f32);
    let mut a = 0.0f32;
    while v < 27.78 && t < 60.0 {
        let transfer = a * h / wb;
        let share = match layout {
            "all-wheel drive" => 1.0,
            "front-wheel drive" => (front - transfer / G0).clamp(0.05, 1.0),
            _ => ((1.0 - front) + transfer / G0).clamp(0.05, 1.0),
        };
        let traction = mu * m * G0 * share;
        let f = traction.min(power * 0.75 / v.max(1.0))
            - 0.5 * SEA_LEVEL_RHO * cda * v * v
            - crr * m * G0;
        if f <= 0.0 {
            t = 99.0;
            break;
        }
        a = f / m;
        v += a * 0.01;
        t += 0.01;
    }
    let _ = driven_share;
    let gears = placed
        .iter()
        .find(|p| p.kind == PartKind::Motor)
        .map(|p| p.params.get("gears"))
        .unwrap_or(1.0);
    if gears > 1.0 {
        t += 0.25 * (gears.min(4.0) - 1.0).max(0.0) * 0.6;
    }
    s.line("0–100 km/h (estimate)", format!("{t:.1} s"));
    s.num("zero_to_100_s", t);
    s.line("Top speed (estimate)", format!("{:.0} km/h", top * 3.6));
    s.num("top_speed_mps", top);
}

// ---------------------------------------------------------------- boats

/// Sea water, kg/m³.
pub const SEA_WATER: f32 = 1025.0;

fn boat_stats(placed: &[Placed], s: &mut CraftStats) {
    let Some(hull) = placed.iter().find(|p| p.kind == PartKind::Hull) else {
        // No hull: floats and a sealed capsule's own volume keep it up.
        let float: f32 = placed
            .iter()
            .map(|p| {
                let sys = super::systems::part_systems(p.kind, &p.params);
                sys.float_m3
                    + if p.kind == PartKind::Capsule {
                        p.form().volume()
                    } else {
                        0.0
                    }
            })
            .sum();
        if float * SEA_WATER > s.mass_kg {
            s.line(
                "Buoyancy",
                format!(
                    "{:.1} t ({:.0}% spare)",
                    float * SEA_WATER / 1000.0,
                    (float * SEA_WATER / s.mass_kg.max(1.0) - 1.0) * 100.0
                ),
            );
        } else {
            s.warnings.push("No hull: it will sink.".into());
        }
        return;
    };
    let h = HullShape::of(&hull.params);
    let m = s.mass_kg;
    let need = m / SEA_WATER;
    let (vmax, _, _) = h.displaced(h.depth);
    if vmax < need {
        s.warnings
            .push("Heavier than the water its hull can displace: it sinks.".into());
        s.num("draft", h.depth);
        return;
    }
    let (mut lo, mut hi) = (0.0, h.depth);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if h.displaced(mid).0 < need {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let wl = 0.5 * (lo + hi);
    let (v, cb, iwp) = h.displaced(wl);
    // The centre of mass in the hull's frame (keel at y = 0).
    let kg = hull.to_local(s.com).y;
    let bm = iwp / v.max(1e-6);
    let gm = cb.y + bm - kg;
    s.line(
        "Draft / freeboard",
        format!("{wl:.2} m / {:.2} m", h.depth - wl),
    );
    s.num("draft", wl);
    s.line("Displacement", format!("{:.1} m³", v));
    s.line("Metacentric height GM", format!("{gm:.2} m"));
    s.num("gm", gm);
    if gm < 0.15 {
        s.warnings.push(
            "Metacentric height is too small: it will capsize. Lower the weight or widen the hull."
                .into(),
        );
    }
    let power: f32 = placed
        .iter()
        .filter(|p| p.kind == PartKind::Screw)
        .map(|p| engine::model(p.kind, &p.params).peak_power_w * 1e-3)
        .sum();
    let hull_speed = 2.43 * (h.length * 0.95).sqrt() * 0.5144;
    s.line("Hull speed", format!("{:.0} kn", hull_speed / 0.5144));
    if power > 0.0 {
        let w_lb = m * 2.2046;
        let hp = power * 1.341;
        let crouch = if h.planing { 150.0 } else { 120.0 } / (w_lb / hp).sqrt();
        let v = if h.planing {
            crouch
        } else {
            crouch.min(hull_speed / 0.5144 * 1.15)
        };
        s.line("Power", format!("{power:.0} kW ({:.0} hp)", hp));
        s.line("Top speed (estimate)", format!("{v:.0} kn"));
        s.num("top_speed_kn", v);
    } else {
        s.warnings
            .push("No propeller: add a ship propeller under the stern.".into());
    }
}

// ---------------------------------------------------------------- airships

fn airship_stats(placed: &[Placed], s: &mut CraftStats) {
    let (mut volume, mut gross) = (0.0, 0.0);
    for p in placed.iter().filter(|p| p.kind == PartKind::Envelope) {
        let v = physics::envelope_volume(&p.params);
        volume += v;
        gross += v * physics::gas_lift_per_m3(p.params.choice("gas"));
    }
    // Exotic matter carries its share without any gas.
    let exotic: f32 = placed
        .iter()
        .map(|p| super::systems::antigravity_kg(p.kind, &p.params))
        .sum();
    if exotic > 0.0 {
        s.line(
            "Antigravity lift",
            format!(
                "{:.1} t ({:.0}% of the field holds it)",
                exotic / 1000.0,
                (s.mass_kg / exotic * 100.0).min(999.0)
            ),
        );
        if volume <= 0.0 {
            if exotic < s.mass_kg {
                s.warnings
                    .push("Its exotic lift is less than its weight: it cannot rise.".into());
            }
            return;
        }
    }
    if volume <= 0.0 {
        s.warnings.push("No gas envelope: it cannot float.".into());
        return;
    }
    if !placed.iter().any(|p| p.kind.is_engine()) {
        s.warnings
            .push("No engine: it drifts with the wind.".into());
    }
    let net = gross + exotic - s.mass_kg;
    s.line("Gas volume", format!("{volume:.0} m³"));
    s.line("Gross lift", fmt_mass(gross));
    s.line(
        "Net lift",
        if net >= 0.0 {
            format!("{} spare", fmt_mass(net))
        } else {
            format!("{} too heavy", fmt_mass(-net))
        },
    );
    s.num("net_lift_kg", net);
    s.num("gross_lift_kg", gross);
    if net < 0.0 {
        s.warnings
            .push("Heavier than the air it displaces: it needs a bigger envelope.".into());
    } else {
        // Where air thin enough makes gross lift equal the mass (scale height 8.4 km).
        let h = 8_400.0 * (gross / s.mass_kg.max(1.0)).ln();
        s.line("Pressure height (estimate)", format!("{:.0} m", h));
        s.num("ceiling_m", h);
    }
    let power: f32 = placed
        .iter()
        .filter(|p| p.kind == PartKind::Propeller)
        .map(|p| engine::model(p.kind, &p.params).peak_power_w)
        .sum();
    if power > 0.0 {
        // Airship drag: Cd 0.025 on the volume to the 2/3.
        let ref_area = volume.powf(2.0 / 3.0);
        let mut top = 0.0;
        for k in 1..200 {
            let v = k as f32 * 0.5;
            if power * 0.75 >= 0.5 * SEA_LEVEL_RHO * v * v * 0.025 * ref_area * v {
                top = v;
            }
        }
        s.line("Top speed (estimate)", format!("{:.0} km/h", top * 3.6));
        s.num("top_speed_mps", top);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::presets;

    #[test]
    fn mass_props_of_two_point_like_parts() {
        let mut d = CraftDesign::new("m", CraftKind::Rocket);
        let a = d.add(
            crate::craft::Part::new(PartKind::Warhead).with("mass_kg", 100.0),
            None,
        );
        let mut b = crate::craft::Part::new(PartKind::Warhead).with("mass_kg", 300.0);
        b.attach = crate::craft::Attach::node("top");
        d.add(b, Some(a));
        let placed = crate::craft::resolve(&d);
        let mp = mass_props(&placed);
        assert!((mp.mass - 400.0).abs() < 1e-3);
        // Both 0.9 m long: centres 0.9 m apart; the heavy one three quarters of the way.
        assert!((mp.com.y - 0.9 * 0.75).abs() < 1e-3, "{}", mp.com);
        // Parallel axis: Σ m d² about the CoM = 100·0.675² + 300·0.225² ≈ 60.75.
        let i = mp.inertia();
        assert!(i.x > 60.0 && i.x < 120.0, "{i}");
    }

    #[test]
    fn every_preset_has_sound_numbers() {
        for (name, d) in presets::all() {
            assert!(d.problems().is_empty(), "{name}: {:?}", d.problems());
            let s = stats(&d);
            assert!(s.mass_kg > 10.0, "{name}");
            assert!(s.com.is_finite(), "{name}");
            assert!(
                s.warnings.is_empty(),
                "{name}: {:?}\n{:?}",
                s.warnings,
                s.lines
            );
        }
    }
}

#[cfg(test)]
mod print {
    #[test]
    #[ignore]
    fn print_presets() {
        for (name, d) in crate::craft::presets::all() {
            let s = super::stats(&d);
            println!("== {name}");
            for (k, v) in &s.lines {
                println!("  {k}: {v}");
            }
            for w in &s.warnings {
                println!("  ! {w}");
            }
        }
    }
}
