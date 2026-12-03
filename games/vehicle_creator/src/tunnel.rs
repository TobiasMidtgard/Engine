//! The Tunnel tab: measure the craft in a simulated wind tunnel (a boat's hull in a towing
//! tank) on its real shape, keep the result in the design, and show the flow: smoke lines
//! coloured by speed and the skin coloured by pressure.
//!
//! The run is a lattice Boltzmann flow (`engine_vehicles::fluid`) on a background thread; the
//! panel shows its progress. When it is done the measured map goes into the design
//! (`CraftDesign::aero`, undoable) and the craft flies on it until its shape changes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use engine::prelude::*;
use engine::render::{Mesh, NoMeshLod, NoVirtualGeometry, Vertex};
use engine_vehicles::aeromap::AeroMap;
use engine_vehicles::craft::mesh::CraftVisual;
use engine_vehicles::craft::tunnel::{self, Plan, Quality, Tunnel};
use engine_vehicles::craft::{self, CraftDesign, CraftKind};
use engine_vehicles::fluid::{FluidKind, Medium};

use crate::editor::Editor;

/// The run lengths offered, by name.
pub const QUALITIES: [(&str, Quality); 4] = [
    ("Quick", Quality::QUICK),
    ("Standard", Quality::STANDARD),
    ("Fine", Quality::FINE),
    ("Flight grade", Quality::FLIGHT),
];

/// A finished run: the map and what the flow looked like at the end.
pub struct Outcome {
    pub map: AeroMap,
    /// Smoke lines in the craft frame: points and the flow's speed there over the free
    /// stream's.
    pub lines: Vec<Vec<(Vec3, f32)>>,
    /// The skin: triangles (position, normal, pressure coefficient) in the craft frame.
    pub skin: Vec<[(Vec3, Vec3, f32); 3]>,
    pub cells: usize,
    pub secs: f32,
    /// Angle of attack and sideslip the pictures show, degrees.
    pub shown: (f32, f32),
    /// A towing-tank run: the skin is only the wetted hull, drawn over the paint.
    pub water: bool,
}

#[derive(Default)]
struct Shared {
    fraction: f32,
    points_done: usize,
    points: usize,
    cells: usize,
    stage: &'static str,
    backend: String,
    outcome: Option<Outcome>,
}

struct Job {
    shared: Arc<Mutex<Shared>>,
    cancel: Arc<AtomicBool>,
    hash: u64,
    started: Instant,
}

#[derive(Resource, Default)]
pub struct TunnelLab {
    /// Index into [`QUALITIES`].
    pub quality: usize,
    job: Option<Job>,
    /// The last run's flow pictures (for the shape it was measured on).
    pub last: Option<Outcome>,
    pub smoke: bool,
    pub pressure: bool,
    /// The progress line.
    pub line: String,
    /// Bumped when the overlays have to be redrawn.
    pub generation: u64,
    drawn: u64,
}

impl TunnelLab {
    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// Start measuring `design`.
    pub fn start(&mut self, design: &CraftDesign) {
        self.stop();
        let quality = QUALITIES[self.quality.min(QUALITIES.len() - 1)].1;
        let hash = tunnel::shape_hash(design);
        let design = design.clone();
        let shared = Arc::new(Mutex::new(Shared {
            stage: "Building the box",
            ..Default::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let (s, c) = (shared.clone(), cancel.clone());
        std::thread::Builder::new()
            .name("wind-tunnel".into())
            .spawn(move || {
                let out = run(&design, quality, |t: &Tunnel, stage| {
                    let p = t.progress();
                    if let Ok(mut sh) = s.lock() {
                        sh.fraction = p.fraction;
                        sh.points_done = p.points_done;
                        sh.points = p.points;
                        sh.cells = p.cells;
                        sh.stage = stage;
                        if sh.backend.is_empty() {
                            sh.backend = t.backend().to_string();
                        }
                    }
                    !c.load(Ordering::Relaxed)
                });
                if let (Some(o), Ok(mut sh)) = (out, s.lock()) {
                    sh.outcome = Some(o);
                }
            })
            .ok();
        self.job = Some(Job {
            shared,
            cancel,
            hash,
            started: Instant::now(),
        });
        self.line = "Building the box…".into();
    }

    pub fn stop(&mut self) {
        if let Some(j) = self.job.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
        self.line.clear();
    }

    /// Does the last run's picture belong to this shape?
    pub fn matches(&self, design: &CraftDesign) -> bool {
        self.last
            .as_ref()
            .is_some_and(|o| o.map.shape_hash == tunnel::shape_hash(design))
    }
}

/// The display angle for a craft's pictures: a cruise angle for aircraft, straight ahead
/// for the rest.
fn shown_angles(kind: CraftKind) -> (f32, f32) {
    match kind {
        CraftKind::Plane | CraftKind::Airship | CraftKind::Missile => (4.0, 0.0),
        _ => (0.0, 0.0),
    }
}

/// Measure `design` (blocking), reporting after each slice; `report` returns false to stop.
pub fn run(
    design: &CraftDesign,
    quality: Quality,
    mut report: impl FnMut(&Tunnel, &'static str) -> bool,
) -> Option<Outcome> {
    let t0 = Instant::now();
    let mut t = Tunnel::new(design, Plan::for_design(design, quality));
    if !report(&t, "Measuring") {
        return None;
    }
    while !t.done() {
        t.advance(60);
        if !report(&t, "Measuring") {
            return None;
        }
    }
    let map = t.map();
    // Settle the flow at a cruise angle for the pictures.
    let shown = shown_angles(design.kind);
    if !report(&t, "Drawing the flow") {
        return None;
    }
    t.show_flow(shown.0, shown.1, 0.7);
    if !report(&t, "Drawing the flow") {
        return None;
    }
    let cell = t.voxels.cell;
    let waterline = t.plan.waterline;
    let mut lines: Vec<Vec<(Vec3, f32)>> = Vec::new();
    for l in t.streamlines(7, 11) {
        // A double body's upper half is the mirror image: keep the water's half.
        let mut run = Vec::new();
        for p in l {
            if waterline.is_some_and(|wl| p.y > wl) {
                if run.len() > 4 {
                    lines.push(std::mem::take(&mut run));
                }
                run.clear();
                continue;
            }
            run.push((p, t.speed_at(p)));
        }
        if run.len() > 4 {
            lines.push(run);
        }
    }
    let placed = craft::resolve(design);
    let mut surface = tunnel::surface(&placed);
    if let Some(wl) = t.plan.waterline {
        // A boat: only the wetted hull felt the water.
        surface.retain(|tri| tri.iter().any(|(p, _)| p.y <= wl));
    }
    let skin = surface
        .into_iter()
        .map(|tri| {
            tri.map(|(p, n)| {
                let cp = t.pressure_at(p + n * cell * 0.7);
                (p, n, cp)
            })
        })
        .collect();
    let cells = t.progress().cells;
    Some(Outcome {
        map,
        lines,
        skin,
        cells,
        secs: t0.elapsed().as_secs_f32(),
        shown,
        water: waterline.is_some(),
    })
}

/// A blue-to-red ramp (cool = low, warm = high) for `x` in 0..1, linear RGB.
pub fn ramp(x: f32) -> Vec4 {
    const STOPS: [[f32; 3]; 6] = [
        [0.03, 0.10, 0.55],
        [0.02, 0.45, 0.95],
        [0.10, 0.85, 0.80],
        [0.85, 0.92, 0.25],
        [1.00, 0.45, 0.05],
        [0.80, 0.04, 0.03],
    ];
    let s = x.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let i = (s.floor() as usize).min(STOPS.len() - 2);
    let f = s - i as f32;
    let c = Vec3::from(STOPS[i]).lerp(Vec3::from(STOPS[i + 1]), f);
    c.extend(1.0)
}

/// Pressure coefficient range the skin's colours span.
pub const CP_RANGE: (f32, f32) = (-1.0, 0.9);
/// Speed range (over the free stream) the smoke's colours span.
pub const SPEED_RANGE: (f32, f32) = (0.4, 1.6);

fn tube(path: &[(Vec3, f32)], r: f32, sides: usize, out: &mut Mesh) {
    if path.len() < 2 {
        return;
    }
    let base = out.vertices.len() as u32;
    let mut normal = {
        let d = (path[1].0 - path[0].0).normalize_or_zero();
        let a = if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        d.cross(a).normalize_or_zero()
    };
    for (i, (p, speed)) in path.iter().enumerate() {
        let prev = path[i.saturating_sub(1)].0;
        let next = path[(i + 1).min(path.len() - 1)].0;
        let d = (next - prev).normalize_or_zero();
        // Parallel transport keeps the rings from twisting.
        normal = (normal - d * normal.dot(d)).normalize_or_zero();
        if normal == Vec3::ZERO {
            let a = if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
            normal = d.cross(a).normalize_or_zero();
        }
        let bi = d.cross(normal);
        let t = (speed - SPEED_RANGE.0) / (SPEED_RANGE.1 - SPEED_RANGE.0);
        let color = ramp(t);
        for k in 0..sides {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            let n = normal * a.cos() + bi * a.sin();
            out.vertices.push(
                Vertex::new(*p + n * r, n, Vec2::new(k as f32 / sides as f32, i as f32))
                    .with_color(color),
            );
        }
    }
    let s = sides as u32;
    for i in 0..path.len() as u32 - 1 {
        for k in 0..s {
            let a = base + i * s + k;
            let b = base + i * s + (k + 1) % s;
            let c = a + s;
            let d = b + s;
            out.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
}

/// The smoke lines as one mesh.
pub fn smoke_mesh(o: &Outcome, size: f32) -> Mesh {
    let mut m = Mesh::default();
    let r = (size * 0.0024).clamp(0.005, 0.04);
    for l in &o.lines {
        tube(l, r, 6, &mut m);
    }
    m
}

/// The pressure-coloured skin as one mesh.
pub fn skin_mesh(o: &Outcome) -> Mesh {
    let mut m = Mesh::default();
    // Over the paint (a boat's wetted hull), lifted clear of it.
    let lift = if o.water { 0.008 } else { 0.0 };
    for tri in &o.skin {
        for (p, n, cp) in tri {
            let t = (cp - CP_RANGE.0) / (CP_RANGE.1 - CP_RANGE.0);
            m.indices.push(m.vertices.len() as u32);
            m.vertices
                .push(Vertex::new(*p + *n * lift, *n, Vec2::ZERO).with_color(ramp(t)));
        }
    }
    m
}

/// Follow the background run: progress line, and its result into the design.
pub fn poll(world: &mut World) {
    if world.resource::<TunnelLab>().job.is_none() {
        return;
    }
    let hash = tunnel::shape_hash(&world.resource::<Editor>().design);
    let mut done = None;
    {
        let mut lab = world.resource_mut::<TunnelLab>();
        let Some(job) = &lab.job else {
            return;
        };
        if job.hash != hash {
            lab.stop();
            lab.line = "The shape changed while it was measured: measure again.".into();
            if let Some(mut ui) = world.get_resource_mut::<crate::panel::CreatorUi>() {
                ui.refresh();
            }
            return;
        }
        let mut line = String::new();
        if let Ok(mut sh) = job.shared.lock() {
            if let Some(o) = sh.outcome.take() {
                done = Some(o);
            } else {
                line = format!(
                    "{}: {:.0}% · angle {} of {} · {:.1} M cells on {} · {:.0} s",
                    sh.stage,
                    sh.fraction * 100.0,
                    (sh.points_done + 1).min(sh.points.max(1)),
                    sh.points.max(1),
                    sh.cells as f32 / 1e6,
                    if sh.backend.is_empty() {
                        "CPU"
                    } else {
                        sh.backend.as_str()
                    },
                    job.started.elapsed().as_secs_f32()
                );
            }
        }
        if done.is_none() {
            if lab.line != line {
                lab.line = line;
            }
            return;
        }
        lab.job = None;
    }
    let Some(o) = done else {
        return;
    };
    let mut lab = world.resource_mut::<TunnelLab>();
    if o.map.shape_hash != hash {
        lab.line = "The shape changed while it was measured: measure again.".into();
        lab.last = None;
    } else {
        lab.line = format!(
            "Measured in {:.0} s on {:.1} M cells; the flow shows {:.0}° angle of attack.",
            o.secs,
            o.cells as f32 / 1e6,
            o.shown.0
        );
        let map = o.map.clone();
        lab.last = Some(o);
        lab.generation += 1;
        if !lab.smoke && !lab.pressure {
            lab.smoke = true;
        }
        world.resource_mut::<Editor>().edit(|d| d.aero = Some(map));
    }
    if let Some(mut ui) = world.get_resource_mut::<crate::panel::CreatorUi>() {
        ui.refresh();
    }
}

#[derive(Component)]
pub struct FlowOverlay;

/// Draw the smoke and pressure skin, and hide the paint while the skin shows.
pub fn overlays(world: &mut World) {
    let (want_smoke, want_skin, generation, lift, size) = {
        let lab = world.resource::<TunnelLab>();
        let ed = world.resource::<Editor>();
        let flying = world.resource::<crate::flight::Flight>().active();
        let fits = !flying && ed.bench.is_none() && lab.matches(&ed.design);
        (
            fits && lab.smoke,
            fits && lab.pressure,
            lab.generation,
            ed.lift,
            ed.stats.size.length().max(1.0),
        )
    };
    let key = generation * 4 + want_smoke as u64 + 2 * want_skin as u64;
    let drawn = world.resource::<TunnelLab>().drawn;
    if key != drawn {
        let mut q = world.query_filtered::<Entity, With<FlowOverlay>>();
        let old: Vec<Entity> = q.iter(world).collect();
        for e in old {
            world.despawn(e);
        }
        let meshes = {
            let lab = world.resource::<TunnelLab>();
            lab.last.as_ref().map(|o| {
                (
                    want_smoke.then(|| smoke_mesh(o, size)),
                    want_skin.then(|| skin_mesh(o)),
                )
            })
        };
        if let Some((smoke, skin)) = meshes {
            for (mesh, unlit, key) in [
                (smoke, true, "vc/tunnel/smoke"),
                (skin, false, "vc/tunnel/skin"),
            ] {
                let Some(mesh) = mesh else {
                    continue;
                };
                let h = world.resource_mut::<Assets<Mesh>>().insert_keyed(key, mesh);
                let mut m = StandardMaterial::hex(0xffffff).with_roughness(0.55);
                m.unlit = unlit;
                let mut mr = MeshRenderer::new(h, m);
                mr.cast_shadows = !unlit;
                world.spawn((
                    Name::new(key),
                    FlowOverlay,
                    NoVirtualGeometry,
                    NoMeshLod,
                    Transform::from_translation(DVec3::new(0.0, lift as f64, 0.0)),
                    mr,
                ));
            }
        }
        world.resource_mut::<TunnelLab>().drawn = key;
    }
    // Keep up with the craft's height on the apron.
    let mut q = world.query_filtered::<&mut Transform, With<FlowOverlay>>();
    for mut tf in q.iter_mut(world) {
        if (tf.translation.y - lift as f64).abs() > 1e-4 {
            tf.translation.y = lift as f64;
        }
    }
    // The pressure skin takes the paint's place (a boat's wetted hull goes over it).
    let water = world
        .resource::<TunnelLab>()
        .last
        .as_ref()
        .is_some_and(|o| o.water);
    let want_skin = want_skin && !water;
    let body = world.resource::<Editor>().body;
    let mut q = world.query::<(&CraftVisual, &ChildOf, &mut MeshRenderer)>();
    for (_, c, mut mr) in q.iter_mut(world) {
        if Some(c.parent()) != body {
            continue;
        }
        if mr.visible == want_skin {
            mr.visible = !want_skin;
        }
    }
}

/// Lines for the results: (label, value).
pub fn summary(design: &CraftDesign, map: &AeroMap) -> Vec<(String, String)> {
    let plan = Plan::for_design(design, Quality::QUICK);
    let medium = plan.medium;
    let mut out = Vec::new();
    let nb = map.beta_deg.len();
    let at = |ai: usize, bi: usize| map.coeffs[ai * nb + bi];
    // Wind-axis lift and drag at angle of attack `a` (degrees), sideslip column 0.
    let lift_drag = |ai: usize| {
        let c = at(ai, 0);
        let a = map.alpha_deg[ai].to_radians();
        let f = Vec3::new(c[0], c[1], c[2]);
        let lift = f.dot(Vec3::new(0.0, a.cos(), -a.sin()));
        let drag = f.dot(Vec3::new(0.0, a.sin(), a.cos()));
        (lift, drag)
    };
    let i0 = map
        .alpha_deg
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .map_or(0, |(i, _)| i);
    match design.kind {
        CraftKind::Car => {
            let (lift, cd) = lift_drag(i0);
            let cda = cd * map.area;
            out.push((
                "Drag".into(),
                format!("Cd {cd:.2} on {:.2} m² · CdA {cda:.2} m²", map.area),
            ));
            for kmh in [100.0f32, 200.0] {
                let v = kmh / 3.6;
                let q = medium.dynamic_pressure(v);
                out.push((
                    format!("At {kmh:.0} km/h"),
                    format!(
                        "{:.0} N drag ({:.0} kW to push) · {}",
                        q * cda,
                        q * cda * v / 1000.0,
                        if lift < 0.0 {
                            format!("{:.0} N downforce", -lift * q * map.area)
                        } else {
                            format!("{:.0} N lift", lift * q * map.area)
                        }
                    ),
                ));
            }
            let pitch = at(i0, 0)[3];
            out.push((
                "Balance".into(),
                if pitch > 0.0 {
                    "the air lifts the nose more than the tail".into()
                } else {
                    "the air presses the nose more than the tail".into()
                },
            ));
            if nb > 1 {
                out.push((
                    format!("Crosswind {:.0}°", map.beta_deg[1]),
                    format!(
                        "side force coefficient {:.2}, drag up to Cd {:.2}",
                        at(i0, 1)[0].abs(),
                        at(i0, 1)[2]
                    ),
                ));
            }
        }
        CraftKind::Boat => {
            let (_, cd) = lift_drag(i0);
            let v = plan.speed;
            let r = medium.dynamic_pressure(v) * map.area * cd;
            let air = Medium::air_sea_level();
            let r_air = air.dynamic_pressure(v) * map.area * cd;
            out.push((
                format!("Hull at {v:.0} m/s ({:.0} kn)", v * 1.944),
                format!(
                    "{:.1} kN resistance, {:.0} kW to push (friction and form; waves on top)",
                    r / 1000.0,
                    r * v / 1000.0
                ),
            ));
            out.push((
                "Same hull in air".into(),
                format!(
                    "{r_air:.1} N: water is {:.0}× denser, the flow pattern is the same",
                    medium.density / air.density
                ),
            ));
            out.push((
                "Drag".into(),
                format!("Cd {cd:.2} on {:.2} m² underwater frontal area", map.area),
            ));
        }
        _ => {
            let rows: Vec<(f32, f32, f32)> = (0..map.alpha_deg.len())
                .map(|i| {
                    let (l, d) = lift_drag(i);
                    (map.alpha_deg[i], l, d)
                })
                .collect();
            // Lift slope over the attached-flow range.
            let lin: Vec<&(f32, f32, f32)> = rows
                .iter()
                .filter(|r| (-5.0..=9.0).contains(&r.0))
                .collect();
            if lin.len() >= 2 {
                let n = lin.len() as f32;
                let ma = lin.iter().map(|r| r.0).sum::<f32>() / n;
                let ml = lin.iter().map(|r| r.1).sum::<f32>() / n;
                let num: f32 = lin.iter().map(|r| (r.0 - ma) * (r.1 - ml)).sum();
                let den: f32 = lin.iter().map(|r| (r.0 - ma).powi(2)).sum();
                let slope = num / den.max(1e-6);
                out.push((
                    "Lift".into(),
                    format!(
                        "CL {:.2} at 0°, +{:.3} per degree ({:.1} per radian)",
                        rows[i0].1,
                        slope,
                        slope.to_degrees()
                    ),
                ));
            }
            if let Some(best) = rows.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
                let top = best.0 >= *map.alpha_deg.last().unwrap_or(&0.0);
                out.push((
                    "Most lift".into(),
                    format!(
                        "CL {:.2} at {:.0}°{}",
                        best.1,
                        best.0,
                        if top {
                            ", still rising at the last angle measured"
                        } else {
                            ": it stalls past this"
                        }
                    ),
                ));
            }
            if let Some(ld) = rows
                .iter()
                .filter(|r| r.2 > 1e-4)
                .max_by(|a, b| (a.1 / a.2).total_cmp(&(b.1 / b.2)))
            {
                out.push((
                    "Best glide".into(),
                    format!("L/D {:.1} at {:.0}°", ld.1 / ld.2, ld.0),
                ));
            }
            out.push(("Drag at 0°".into(), format!("CD {:.3}", rows[i0].2)));
            if rows.len() >= 2 {
                let a = &map.alpha_deg;
                let (lo, hi) = (i0, (i0 + 2).min(a.len() - 1));
                let dcm = (at(hi, 0)[3] - at(lo, 0)[3]) / (a[hi] - a[lo]).max(1e-3);
                out.push((
                    "Pitch".into(),
                    if dcm < 0.0 {
                        format!("stable: the nose drops as the angle rises ({dcm:.4}/°)")
                    } else {
                        format!("unstable: the nose keeps rising ({dcm:+.4}/°)")
                    },
                ));
            }
            if nb > 1 {
                let cn = at(i0, 1)[5];
                out.push((
                    "Yaw".into(),
                    if cn < 0.0 {
                        "stable: it turns into a sideslip".into()
                    } else {
                        "unstable: a sideslip grows".into()
                    },
                ));
            }
        }
    }
    let size = craft::stats::stats(design).size;
    let real = medium.reynolds(plan.speed, size.z.max(0.1));
    out.push((
        "Medium".into(),
        format!(
            "{} {} kg/m³ at {:.0} °C, {:.0} m/s",
            match medium.kind {
                FluidKind::Air => "air",
                FluidKind::Water => "sea water",
            },
            if medium.density > 100.0 {
                format!("{:.0}", medium.density)
            } else {
                format!("{:.3}", medium.density)
            },
            medium.temperature - 273.15,
            plan.speed
        ),
    ));
    out.push((
        "Reynolds".into(),
        format!(
            "real {} · the grid resolves {}; skin friction is scaled to full size as in a towing tank (finer runs resolve more)",
            fmt_big(real),
            fmt_big(map.reynolds)
        ),
    ));
    out
}

fn fmt_big(x: f32) -> String {
    if x >= 1e6 {
        format!("{:.1} M", x / 1e6)
    } else if x >= 1e3 {
        format!("{:.0} k", x / 1e3)
    } else {
        format!("{x:.0}")
    }
}
