//! Seeing the air: what a flying aircraft does to the water in it, and airshow smoke.
//!
//! - **Wingtip vortices.** Each wing sheds its circulation as a vortex from its tip
//!   (Γ = 4L / (πρVb) for an elliptic load); the core spins fastest at about 7% of the
//!   semispan (a Lamb–Oseen vortex), and its pressure drop there expands and cools the air.
//!   When the core falls below the dew point, a white thread streams from the tip.
//! - **Wing vapour.** Over the top of a lifting wing the air speeds up (its suction peak,
//!   Cp ≈ −(0.35 + 1.25 C_L)), and the temperature falls by −Cp·V²/(2c_p). Below the dew
//!   point by a few kelvin (the air passes in milliseconds, so it needs more) a sheet of
//!   cloud lies on the wing.
//! - **Contrails.** Engine exhaust adds water and heat; by the Schmidt–Appleman criterion
//!   the mix saturates when the air is colder than about −40 °C at airliner heights, and
//!   white trails stream from every jet.
//! - **Airshow smoke** from the wingtips in the livery's accent colour, at the press of a
//!   button.
//!
//! The air is the International Standard Atmosphere at the aircraft's height, at a relative
//! humidity chosen in the Craft tab ([`HUMIDITY`]).

use engine::prelude::*;
use engine::render::{MaterialRef, Mesh, MeshRef, MeshRenderer, StandardMaterial, Vertex};
use engine_vehicles::craft::CraftKind;
use engine_vehicles::craft::catalog::PartKind;
use engine_vehicles::craft::mesh::CraftVisual;
use engine_vehicles::{Aircraft, VehicleTelemetry};
use engine_vfx::effect::{Curve, Gradient};
use engine_vfx::{RibbonStyle, Trail};

use crate::editor::Editor;
use crate::flight::Flight;

/// Air humidity choices: name and relative humidity (fair first: the usual).
pub const HUMIDITY: [(&str, f32); 4] = [
    ("Fair", 0.6),
    ("Dry", 0.35),
    ("Humid", 0.85),
    ("Misty", 0.97),
];

/// The humidity choices in the order the panel shows them.
pub const HUMIDITY_ORDER: [usize; 4] = [1, 0, 2, 3];

/// Specific heat of air, J/(kg·K).
const CP: f32 = 1005.0;

/// The standard atmosphere at height `h` (m): temperature (K) and pressure (Pa).
pub fn isa(h: f32) -> (f32, f32) {
    let h = h.clamp(-500.0, 20_000.0);
    if h <= 11_000.0 {
        let t = 288.15 - 0.0065 * h;
        (t, 101_325.0 * (t / 288.15).powf(5.2559))
    } else {
        let p11 = 22_632.0;
        (216.65, p11 * (-(h - 11_000.0) / 6341.6).exp())
    }
}

/// Dew point (K) of air at `t` (K) and relative humidity `rh` (Magnus, over water).
pub fn dew_point(t: f32, rh: f32) -> f32 {
    let c = t - 273.15;
    let g = rh.clamp(0.01, 1.0).ln() + 17.62 * c / (243.12 + c);
    243.12 * g / (17.62 - g) + 273.15
}

/// The temperature in a wingtip vortex's core (K): a wing half carrying `lift` (N) over a
/// semispan `semi` (m) at airspeed `v` in air of density `rho`, pressure `p`, temperature
/// `t`. Also the core radius, m.
pub fn vortex_core(lift: f32, semi: f32, v: f32, rho: f32, p: f32, t: f32) -> (f32, f32) {
    let b = 2.0 * semi.max(0.1);
    let gamma = 4.0 * (2.0 * lift.abs()) / (std::f32::consts::PI * rho * v.max(1.0) * b);
    let rc = 0.035 * b;
    let w = gamma / (std::f32::consts::TAU * rc);
    // Lamb–Oseen: the core sits ln 2 · ρ (Γ / 2πr_c)² below the free stream.
    let dp = (std::f32::consts::LN_2 * rho * w * w).min(0.5 * p);
    (t * (1.0 - dp / p).powf(0.2857), rc)
}

/// The air at the suction peak over a wing flying at lift coefficient `cl`, K.
pub fn suction_peak(cl: f32, v: f32, t: f32) -> f32 {
    let cp = -(0.35 + 1.25 * cl.max(0.0)).min(6.0);
    t + cp * v * v / (2.0 * CP)
}

/// The warmest air (K) a kerosene jet's exhaust makes a contrail in at pressure `p` (Pa):
/// the Schmidt–Appleman threshold for dry air (Schumann 1996, overall efficiency 0.3).
pub fn contrail_limit(p: f32) -> f32 {
    // Mixing-line slope G = EI·c_p·p / (ε·Q·(1 − η)), Pa/K.
    let g = 1.25 * CP * p / (0.622 * 43.2e6 * 0.7);
    let x = (g - 0.053).max(0.01).ln();
    -46.46 + 9.43 * x + 0.72 * x * x + 273.15
}

/// How strongly the air condenses, 0..1, `below` kelvin under where it starts to.
fn strength(below: f32, over: f32) -> f32 {
    (below / over).clamp(0.0, 1.0)
}

fn linear(hex: u32) -> [f32; 3] {
    let f = |c: u32| {
        let s = c as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    [f((hex >> 16) & 255), f((hex >> 8) & 255), f(hex & 255)]
}

/// Daylight on a white cloud, cd/m² (ribbons are not lit: they carry their own radiance).
const CLOUD: f32 = 14_000.0;

/// A white condensation ribbon `width` metres wide lasting `life` seconds.
fn cloud_trail(width: f32, life: f32, grow: f32, opacity: f32) -> Trail {
    Trail {
        width,
        lifetime: life,
        min_spacing: (width * 0.6).clamp(0.3, 4.0),
        color: Gradient::new(&[
            (0.0, [0.95, 0.96, 0.98, opacity]),
            (0.6, [0.93, 0.94, 0.96, opacity * 0.6]),
            (1.0, [0.92, 0.93, 0.95, 0.0]),
        ]),
        width_over_life: Curve::new(&[(0.0, 1.0), (1.0, grow)]),
        emissive: CLOUD,
        additive: 0.0,
        style: RibbonStyle::Smoke,
        paused: false,
        max_points: 600,
    }
}

/// One place a ribbon streams from.
struct Spout {
    anchor: Entity,
    trail: Option<Entity>,
    level: f32,
}

/// A wing: its strips' surfaces, its tip spout, its vapour sheets.
struct WingAir {
    strips: Vec<usize>,
    tip: Spout,
    smoke: Option<Entity>,
    /// Sheets of cloud over its top.
    sheets: Vec<Entity>,
    sheet_level: f32,
    shown: u8,
}

/// The air around the flight under way.
#[derive(Default)]
pub struct Air {
    body: Option<Entity>,
    wings: Vec<WingAir>,
    jets: Vec<Spout>,
}

/// Readouts for the panel (shared with it through this resource).
#[derive(Resource, Debug, Default, Clone)]
pub struct AirNow {
    pub line: String,
}

fn despawn(commands: &mut Commands, e: Option<Entity>) {
    if let Some(e) = e {
        commands.entity(e).despawn();
    }
}

/// Sheets of cloud over the top of a wing's pieces: its upward-facing skin, lifted off it.
fn sheet_mesh(mesh: &Mesh, rot: Quat, lift: f32) -> Option<Mesh> {
    let mut verts: Vec<Vertex> = Vec::new();
    let mut idx = Vec::new();
    let mut map = std::collections::HashMap::new();
    for t in mesh.indices.as_chunks::<3>().0 {
        let n: Vec3 = t
            .iter()
            .map(|&k| Vec3::from(mesh.vertices[k as usize].normal))
            .sum();
        if (rot * n.normalize_or_zero()).y < 0.35 {
            continue;
        }
        for &k in t {
            let at = *map.entry(k).or_insert_with(|| {
                let v = mesh.vertices[k as usize];
                let n = Vec3::from(v.normal);
                verts.push(Vertex {
                    position: (Vec3::from(v.position) + n * lift).to_array(),
                    ..v
                });
                verts.len() as u32 - 1
            });
            idx.push(at);
        }
    }
    (!idx.is_empty()).then(|| Mesh::new(verts, idx))
}

/// Set up the spouts and sheets for a new flight.
#[allow(clippy::too_many_arguments)]
fn build(
    commands: &mut Commands,
    air: &mut Air,
    body: Entity,
    editor: &Editor,
    aircraft: &Aircraft,
    visuals: &Query<(&CraftVisual, &ChildOf, &Transform, &MeshRenderer), Without<VehicleTelemetry>>,
    meshes: &mut Assets<Mesh>,
) {
    let placed = &editor.placed;
    // The main wings: horizontal panels with most of the span.
    let mut by_wing: Vec<(usize, Vec<usize>)> = Vec::new();
    for (si, s) in aircraft.surfaces.iter().enumerate() {
        if (s.rotation * Vec3::Y).y < 0.7 || s.water {
            continue;
        }
        let tail = s.name.rsplit(' ').next().unwrap_or("");
        let Ok(index) = tail.split('.').next().unwrap_or("").parse::<u32>() else {
            continue;
        };
        let Some(pi) = placed.iter().position(|p| p.index == index) else {
            continue;
        };
        if placed[pi].kind != PartKind::Wing {
            continue;
        }
        match by_wing.iter_mut().find(|w| w.0 == pi) {
            Some(w) => w.1.push(si),
            None => by_wing.push((pi, vec![si])),
        }
    }
    let span =
        |strips: &[usize]| -> f32 { strips.iter().map(|&s| aircraft.surfaces[s].span).sum() };
    let widest = by_wing.iter().map(|w| span(&w.1)).fold(0.0, f32::max);
    for (pi, strips) in by_wing {
        if span(&strips) < 0.55 * widest {
            continue;
        }
        // The tip: the far end of the outermost strip, at its trailing edge.
        let mut tip = Vec3::ZERO;
        for &si in &strips {
            let s = &aircraft.surfaces[si];
            let x = s.rotation * Vec3::X * (s.span * 0.5);
            for end in [s.position + x, s.position - x] {
                let te = end + s.rotation * Vec3::Z * (0.7 * s.chord);
                if te.x.abs() > tip.x.abs() {
                    tip = te;
                }
            }
        }
        let anchor = commands
            .spawn((
                Name::new("vapour: wing tip"),
                Transform::from_translation(tip.as_dvec3()),
                ChildOf(body),
            ))
            .id();
        // Sheets: the wing's pieces, their tops lifted a little, white and see-through.
        let mut sheets = Vec::new();
        for (tag, parent, tf, r) in visuals.iter() {
            if tag.placed != pi {
                continue;
            }
            let h = match &r.mesh {
                MeshRef::Handle(h) => *h,
                MeshRef::Asset(k) => match meshes.by_key(k) {
                    Some(h) => h,
                    None => continue,
                },
                MeshRef::Shape(_) => continue,
            };
            let Some(m) = meshes.get(h) else {
                continue;
            };
            let chord = strips
                .iter()
                .map(|&s| aircraft.surfaces[s].chord)
                .fold(0.0, f32::max);
            let Some(sheet) = sheet_mesh(m, tf.rotation, (0.012 * chord).clamp(0.01, 0.08)) else {
                continue;
            };
            let mut renderer = MeshRenderer::new(
                MeshRef::Handle(meshes.add(sheet)),
                MaterialRef::from(StandardMaterial::hex(0xffffff).with_alpha(0.0)),
            );
            renderer.cast_shadows = false;
            renderer.visible = false;
            sheets.push(
                commands
                    .spawn((
                        Name::new("vapour: wing sheet"),
                        *tf,
                        renderer,
                        ChildOf(parent.parent()),
                    ))
                    .id(),
            );
        }
        air.wings.push(WingAir {
            strips,
            tip: Spout {
                anchor,
                trail: None,
                level: 0.0,
            },
            smoke: None,
            sheets,
            sheet_level: 0.0,
            shown: 0,
        });
    }
    // Jets: at each exhaust.
    for p in placed.iter().filter(|p| p.kind == PartKind::Jet) {
        let (lo, _) = p.form().bounds();
        let exit = p.to_craft(Vec3::new(0.0, lo.y, 0.0));
        let anchor = commands
            .spawn((
                Name::new("vapour: jet exhaust"),
                Transform::from_translation(exit.as_dvec3()),
                ChildOf(body),
            ))
            .id();
        air.jets.push(Spout {
            anchor,
            trail: None,
            level: 0.0,
        });
    }
}

fn clear(commands: &mut Commands, air: &mut Air) {
    for w in air.wings.drain(..) {
        // Trails left behind fade out on their own.
        despawn(commands, w.tip.trail);
        despawn(commands, w.smoke);
        despawn(commands, Some(w.tip.anchor));
        for s in w.sheets {
            despawn(commands, Some(s));
        }
    }
    for j in air.jets.drain(..) {
        despawn(commands, j.trail);
        despawn(commands, Some(j.anchor));
    }
    air.body = None;
}

/// Start or stop a ribbon at a spout as its strength crosses on and off.
fn ribbon(commands: &mut Commands, s: &mut Spout, level: f32, make: impl FnOnce(f32) -> Trail) {
    if s.trail.is_none() && level > 0.08 {
        s.trail = Some(
            commands
                .spawn((make(level), Transform::default(), ChildOf(s.anchor)))
                .id(),
        );
    } else if s.trail.is_some() && level < 0.03 {
        despawn(commands, s.trail.take());
    }
}

/// Watch the air around the flight under way.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn vapour(
    mut commands: Commands,
    time: Res<Time>,
    editor: Res<Editor>,
    flight: Res<Flight>,
    mut now: ResMut<AirNow>,
    bodies: Query<(&VehicleTelemetry, &Aircraft)>,
    visuals: Query<(&CraftVisual, &ChildOf, &Transform, &MeshRenderer), Without<VehicleTelemetry>>,
    mut renderers: Query<&mut MeshRenderer, Without<CraftVisual>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut air: Local<Air>,
) {
    let body = flight
        .body
        .filter(|_| editor.design.kind == CraftKind::Plane);
    if air.body != body {
        clear(&mut commands, &mut air);
        now.line.clear();
    }
    let Some(body) = body else {
        return;
    };
    let Ok((tel, aircraft)) = bodies.get(body) else {
        return;
    };
    if air.body.is_none() {
        // Wait for the drawn craft to be there.
        if !visuals.iter().any(|(_, p, _, _)| p.parent() == body) && flight.t < 0.5 {
            return;
        }
        build(
            &mut commands,
            &mut air,
            body,
            &editor,
            aircraft,
            &visuals,
            &mut meshes,
        );
        air.body = Some(body);
    }
    let dt = time.delta_secs().clamp(0.0, 0.1);
    let ease = |level: &mut f32, to: f32| *level += (to - *level) * (dt * 5.0).min(1.0);
    let h = tel.altitude_m as f32;
    let (t, p) = isa(h);
    let rh = HUMIDITY[flight.humidity.min(HUMIDITY.len() - 1)].1;
    let td = dew_point(t, rh);
    let rho = if tel.air_density > 0.0 {
        tel.air_density
    } else {
        p / (287.05 * t)
    };
    let v = tel.airspeed.max(1.0);
    let q = 0.5 * rho * v * v;
    let smoke_rgb = linear(editor.design.livery.accent);
    let mut seen = (0.0f32, 0.0f32, 0.0f32);
    let shown_v = v > 15.0;
    for w in air.wings.iter_mut() {
        let lift: f32 = w
            .strips
            .iter()
            .map(|&s| aircraft.surfaces[s].state.lift_n)
            .sum();
        let semi: f32 = w.strips.iter().map(|&s| aircraft.surfaces[s].span).sum();
        let area: f32 = w.strips.iter().map(|&s| aircraft.surfaces[s].area()).sum();
        let (core, rc) = vortex_core(lift, semi, v, rho, p, t);
        // The core lasts long enough to condense just under the dew point.
        let tip = if shown_v {
            strength(td - 0.3 - core, 2.0)
        } else {
            0.0
        };
        ease(&mut w.tip.level, tip);
        let level = w.tip.level;
        ribbon(&mut commands, &mut w.tip, level, |l| {
            cloud_trail(2.0 * rc * (0.6 + 0.6 * l), 2.5, 2.2, 0.75)
        });
        // Over the wing the air passes in milliseconds: it needs to be well under.
        let cl = lift / (q * area.max(1e-3));
        let peak = suction_peak(cl, v, t);
        let sheet = if shown_v {
            strength(td - 3.0 - peak, 4.0)
        } else {
            0.0
        };
        ease(&mut w.sheet_level, sheet);
        let shown = (w.sheet_level * 12.0).round() as u8;
        if shown != w.shown {
            if w.shown == 0 {
                tracing::info!(
                    "vapour: cloud on a wing ({} sheets), C_L {cl:.2}, peak {:.0} °C, dew point {:.0} °C",
                    w.sheets.len(),
                    peak - 273.15,
                    td - 273.15
                );
            }
            w.shown = shown;
            for &s in &w.sheets {
                if let Ok(mut r) = renderers.get_mut(s) {
                    r.visible = shown > 0;
                    r.material = MaterialRef::from(
                        StandardMaterial::hex(0xf4f6f8)
                            .with_roughness(1.0)
                            .with_alpha(0.55 * shown as f32 / 12.0),
                    );
                }
            }
        }
        // Airshow smoke from the tips.
        if flight.smoke && w.smoke.is_none() {
            let c = smoke_rgb;
            w.smoke = Some(
                commands
                    .spawn((
                        Trail {
                            width: 0.9,
                            lifetime: 14.0,
                            min_spacing: 1.2,
                            // It puffs out of the nozzle: faint for its first instant.
                            color: Gradient::new(&[
                                (0.0, [c[0], c[1], c[2], 0.0]),
                                (0.02, [c[0], c[1], c[2], 0.95]),
                                (0.7, [c[0], c[1], c[2], 0.6]),
                                (1.0, [c[0], c[1], c[2], 0.0]),
                            ]),
                            width_over_life: Curve::new(&[(0.0, 1.0), (0.1, 2.5), (1.0, 9.0)]),
                            emissive: CLOUD * 0.9,
                            additive: 0.0,
                            style: RibbonStyle::Smoke,
                            paused: false,
                            max_points: 800,
                        },
                        Transform::default(),
                        ChildOf(w.tip.anchor),
                    ))
                    .id(),
            );
        } else if !flight.smoke && w.smoke.is_some() {
            despawn(&mut commands, w.smoke.take());
        }
        seen.0 = seen.0.max(w.tip.level);
        seen.1 = seen.1.max(w.sheet_level);
    }
    // Contrails: colder than the Schmidt–Appleman limit, with the engines running.
    let limit = contrail_limit(p);
    let trail = if shown_v && tel.throttle > 0.15 {
        strength(limit - t, 2.0)
    } else {
        0.0
    };
    for j in air.jets.iter_mut() {
        ease(&mut j.level, trail);
        let level = j.level;
        ribbon(&mut commands, j, level, |_| {
            cloud_trail(1.2, 25.0, 9.0, 0.85)
        });
        seen.2 = seen.2.max(j.level);
    }
    now.line = format!(
        "Air {:.0} °C, dew point {:.0} °C ({:.0}% humid){}{}{}",
        t - 273.15,
        td - 273.15,
        rh * 100.0,
        if seen.0 > 0.1 { " · tip vortices" } else { "" },
        if seen.1 > 0.1 {
            " · vapour on the wings"
        } else {
            ""
        },
        if seen.2 > 0.1 { " · contrails" } else { "" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_atmosphere_and_dew_point() {
        let (t, p) = isa(0.0);
        assert!((t - 288.15).abs() < 0.01 && (p - 101_325.0).abs() < 1.0);
        let (t, p) = isa(10_000.0);
        assert!((t - 223.15).abs() < 0.1, "{t}");
        assert!((p - 26_500.0).abs() < 300.0, "{p}");
        // 15 °C at 60%: dew point about 7.3 °C.
        let td = dew_point(288.15, 0.6) - 273.15;
        assert!((td - 7.3).abs() < 0.3, "{td}");
    }

    #[test]
    fn an_airliner_pulling_hard_in_humid_air_trails_its_tips_but_not_cruising() {
        let (t, p) = isa(600.0);
        let rho = p / (287.05 * t);
        let td = dew_point(t, 0.85);
        // 96 t on two 15 m wing halves at 150 m/s.
        let half = 96_000.0 * 9.81 * 0.5;
        let (cruise, _) = vortex_core(half, 15.5, 150.0, rho, p, t);
        let (pull, rc) = vortex_core(half * 3.5, 15.5, 150.0, rho, p, t);
        assert!(cruise > td, "cruise core {cruise} dew {td}");
        assert!(pull < td - 0.3, "pull core {pull} dew {td}");
        assert!(rc > 0.5 && rc < 2.0);
    }

    #[test]
    fn contrails_form_at_cruise_height_not_near_the_ground() {
        let (t, p) = isa(10_500.0);
        assert!(t < contrail_limit(p), "{} vs {}", t, contrail_limit(p));
        let (t, p) = isa(3000.0);
        assert!(t > contrail_limit(p));
        // About −40 °C at 250 hPa.
        let l = contrail_limit(25_000.0) - 273.15;
        assert!((-44.0..-38.0).contains(&l), "{l}");
    }
}
