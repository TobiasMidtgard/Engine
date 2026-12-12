//! The Entry tab: the craft's entry body flown into an atmosphere
//! ([`engine_vehicles::craft::reentry`]), and the entry view, the body by itself high up in
//! the glowing shock layer it makes at its hottest.
//!
//! - Pick the world, the arrival (low orbit, home from the Moon, ...) and the flight path
//!   angle; ballistic or lifting.
//! - The corridor: the same arrival flown at every angle on the list, too shallow (it skips
//!   back out), safe, too steep for the crew or for the shield.
//! - Height, heating (coloured by how hot the shield's surface glows) and deceleration over
//!   the whole entry, and a cut through the shield: burnt, soaked with heat, untouched.

use engine::prelude::*;
use engine::render::AlphaMode;
use engine_ui::style::{Align, Val};
use engine_ui::{Color, El};
use engine_vehicles::craft::mesh::shapes;
use engine_vehicles::craft::reentry::{self, Entry, Outcome, PLANETS, Planet, Vehicle};
use engine_vehicles::craft::resolve::{self, Placed};
use engine_vehicles::ship::blackbody;

use crate::editor::Editor;
use crate::panel::{CreatorUi, chips, flow, heading};
use crate::sections::{caption, row};

/// Flight path angles offered, degrees (negative: down).
pub const ANGLES: [f32; 16] = [
    -0.5, -1.0, -1.5, -2.0, -3.0, -4.0, -5.0, -6.5, -8.0, -10.0, -12.0, -15.0, -20.0, -30.0, -45.0,
    -65.0,
];

/// The Entry tab's choices.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryUi {
    pub planet: usize,
    pub arrival: usize,
    pub angle: f32,
    /// Fly a capsule's lift (an offset centre of mass), steering it up or down.
    pub lifting: bool,
}

impl Default for EntryUi {
    fn default() -> Self {
        Self {
            planet: 0,
            arrival: 0,
            angle: PLANETS[0].arrivals[0].2,
            lifting: true,
        }
    }
}

impl EntryUi {
    /// `--planet mars --arrival 1`: the choices to start with (shots).
    pub fn from_args() -> Self {
        let arg = |n: &str| std::env::args().skip_while(|a| a != n).nth(1);
        let mut ui = Self::default();
        if let Some(i) = arg("--planet")
            .and_then(|p| PLANETS.iter().position(|q| q.name.eq_ignore_ascii_case(&p)))
        {
            ui.set_planet(i);
        }
        if let Some(i) = arg("--arrival").and_then(|a| a.parse().ok()) {
            ui.set_arrival(i);
        }
        ui
    }
}

impl EntryUi {
    pub fn planet(&self) -> &'static Planet {
        &PLANETS[self.planet.min(PLANETS.len() - 1)]
    }

    /// Speed at the top of the air, m/s.
    pub fn speed(&self) -> f32 {
        self.planet().arrivals[self.arrival.min(2)].1
    }

    pub fn set_planet(&mut self, i: usize) {
        self.planet = i.min(PLANETS.len() - 1);
        self.set_arrival(self.arrival);
    }

    /// A new arrival, at its usual angle.
    pub fn set_arrival(&mut self, i: usize) {
        self.arrival = i.min(2);
        self.angle = self.planet().arrivals[self.arrival].2;
    }
}

/// The craft's entry body and its entry with these choices (`None` without parts).
pub fn run(ed: &Editor, ui: &EntryUi) -> Option<(Vehicle, Entry)> {
    let v = reentry::vehicle(&ed.design, &ed.placed, ui.lifting)?;
    let e = reentry::simulate(ui.planet(), &v, ui.speed(), ui.angle);
    Some((v, e))
}

/// How an entry went, for the corridor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Safe,
    Skips,
    TooHard,
    ShieldFails,
    HitsHard,
}

impl Fate {
    pub fn of(e: &Entry) -> Self {
        match e.outcome {
            Outcome::SkippedOut | Outcome::Unfinished => Fate::Skips,
            Outcome::BurnedThrough(_) | Outcome::Melted(_) => Fate::ShieldFails,
            Outcome::Landed if e.margin() < 0.0 => Fate::ShieldFails,
            Outcome::Landed if e.peak_g > e.g_limit => Fate::TooHard,
            Outcome::Landed if e.landing_speed > TOUCHDOWN_MS => Fate::HitsHard,
            Outcome::Landed => Fate::Safe,
        }
    }

    fn color(self) -> u32 {
        match self {
            Fate::Safe => 0x2f9e5b,
            Fate::Skips => 0x3b4f75,
            Fate::TooHard => 0xd98a1b,
            Fate::ShieldFails => 0xc8452c,
            Fate::HitsHard => 0x8a6d3b,
        }
    }
}

/// The fastest touchdown a craft walks away from, m/s (a capsule under parachutes lands at
/// 7 to 9).
const TOUCHDOWN_MS: f32 = 12.0;

/// One line on how it went.
pub fn verdict(v: &Vehicle, e: &Entry) -> (String, bool) {
    let mat = &v.shield.material;
    let cm = |m: f32| m * 100.0;
    let who = if v.crewed { "the crew" } else { "the probe" };
    match Fate::of(e) {
        Fate::Safe => (
            format!(
                "Comes home: {:.1} g at worst, {:.1} of {:.1} cm of {} burnt, {:.0}% of it to spare.",
                e.peak_g,
                cm(e.ablated_m),
                cm(e.thickness_m),
                mat.name,
                e.margin() * 100.0
            ),
            true,
        ),
        Fate::Skips => (
            "Skips off the top of the air and back out to space: too shallow. Steepen the \
             entry."
                .into(),
            false,
        ),
        Fate::TooHard => (
            format!(
                "Gets down, but {:.0} g crushes {who} (they take {:.0}): enter shallower{}.",
                e.peak_g,
                e.g_limit,
                if v.lift_to_drag > 0.0 {
                    ""
                } else {
                    ", or fly a lifting capsule"
                }
            ),
            false,
        ),
        Fate::ShieldFails => match e.outcome {
            Outcome::Melted(t) => (
                format!(
                    "The {} fails {:.0} s in: the nose reaches {:.0} K and it takes {:.0} K. \
                     An ablator (Avcoat, PICA) holds where this can't.",
                    mat.name, t, e.peak_wall_k, mat.max_temp_k
                ),
                false,
            ),
            Outcome::BurnedThrough(t) => (
                format!(
                    "Burns through {t:.0} s in: all {:.1} cm of {} gone. A thicker shield, or a \
                     shallower or slower entry.",
                    cm(e.thickness_m),
                    mat.name
                ),
                false,
            ),
            _ => (
                format!(
                    "Gets down, but the heat soaks through: {:.1} cm deep under {:.1} cm of \
                     shield left. A thicker shield.",
                    cm(e.soak_m),
                    cm((e.thickness_m - e.ablated_m).max(0.0))
                ),
                false,
            ),
        },
        Fate::HitsHard => (
            format!(
                "Survives the heat, then hits the ground at {:.0} m/s: add parachutes.",
                e.landing_speed
            ),
            false,
        ),
    }
}

fn hex(c: [f32; 3]) -> u32 {
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u32);
    (r << 16) | (g << 8) | b
}

/// The colour a shield's surface glows at `k` (a dull grey while it doesn't).
fn glow_hex(k: f32) -> u32 {
    let (c, s) = blackbody(k);
    if s < 0.05 { 0x5b6270 } else { hex(c) }
}

/// Columns of a chart over time: the largest value in each slice of the entry.
fn columns(e: &Entry, n: usize, f: impl Fn(&reentry::Sample) -> f32) -> Vec<(f32, usize)> {
    let end = e.duration_s.max(1.0);
    let mut out = vec![(0.0f32, 0usize); n];
    for (i, s) in e.samples.iter().enumerate() {
        let k = ((s.t / end) * n as f32).min(n as f32 - 1.0) as usize;
        let v = f(s);
        if v >= out[k].0 {
            out[k] = (v, i);
        }
    }
    out
}

/// A column chart: each value of `max`, `h` px tall.
pub(crate) fn chart(values: &[(f32, u32)], max: f32, h: f32) -> El {
    const W: f32 = 4.0;
    El::new()
        .with_style(move |s| {
            s.row()
                .size(Val::Auto, Val::Px(h))
                .shrink(0.0)
                .margin([3.0, 4.0, 0.0, 4.0])
                .bg(Color::hex(0x14171c))
        })
        .children(values.iter().map(|&(v, c)| {
            let bh = (v / max.max(1e-9)).clamp(0.0, 1.0) * h;
            El::new()
                .with_style(move |s| s.column().size(Val::Px(W), Val::Px(h)))
                .children([
                    El::new().with_style(move |s| s.size(Val::Px(W), Val::Px(h - bh))),
                    El::new()
                        .with_style(move |s| s.size(Val::Px(W), Val::Px(bh)).bg(Color::hex(c))),
                ])
        }))
}

pub(crate) fn axis(left: String, right: String) -> El {
    El::new().class("row").children([
        El::text(left).class("caption"),
        El::new().with_style(|s| s.grow(1.0)),
        El::text(right).class("caption"),
    ])
}

/// A bar of coloured segments `w` px wide each.
pub(crate) fn strip(cells: &[(f32, u32)], h: f32) -> El {
    El::new()
        .with_style(move |s| {
            s.row()
                .size(Val::Auto, Val::Px(h))
                .shrink(0.0)
                .margin([3.0, 4.0, 3.0, 4.0])
        })
        .children(cells.iter().map(|&(w, c)| {
            El::new().with_style(move |s| {
                s.size(Val::Px(w.max(1.0)), Val::Px(h))
                    .bg(Color::hex(c))
                    .margin([0.0, 1.0, 0.0, 0.0])
            })
        }))
}

pub(crate) fn legend(items: &[(&str, u32)]) -> El {
    flow(items.iter().map(|&(t, c)| {
        El::new()
            .class("row")
            .with_style(|s| s.align_items(Align::Center))
            .children([
                El::new().with_style(move |s| {
                    s.size(Val::Px(10.0), Val::Px(10.0))
                        .bg(Color::hex(c))
                        .margin([0.0, 4.0, 0.0, 4.0])
                }),
                El::text(t.to_string()).class("caption"),
            ])
    }))
}

fn clock(t: f32) -> String {
    let t = t.max(0.0) as u32;
    format!("{}:{:02}", t / 60, t % 60)
}

pub fn section(ed: &Editor, ui: &EntryUi) -> Vec<El> {
    let mut out = Vec::new();
    let planet = ui.planet();
    out.push(heading("Into the air of"));
    out.extend(chips(PLANETS.iter().enumerate().map(|(i, p)| {
        (
            p.name.to_string(),
            format!("vc.eplanet:{i}"),
            i == ui.planet,
        )
    })));
    out.push(heading("Arriving from"));
    out.extend(chips(planet.arrivals.iter().enumerate().map(|(i, a)| {
        (
            format!("{} · {:.1} km/s", a.0, a.1 / 1000.0),
            format!("vc.earrive:{i}"),
            i == ui.arrival,
        )
    })));
    out.push(heading("Flight path angle"));
    out.extend(chips(ANGLES.iter().map(|&a| {
        (
            format!("{a}°"),
            format!("vc.eangle:{a}"),
            (a - ui.angle).abs() < 1e-3,
        )
    })));

    let Some((v, e)) = run(ed, ui) else {
        out.push(caption("Add parts: there is nothing to bring home."));
        return out;
    };

    // The corridor: this arrival at every angle.
    let fates: Vec<(f32, Fate)> = ANGLES
        .iter()
        .map(|&a| (a, Fate::of(&reentry::simulate(planet, &v, ui.speed(), a))))
        .collect();
    let w = 380.0 / ANGLES.len() as f32 - 1.0;
    out.push(strip(
        &fates
            .iter()
            .map(|&(a, f)| {
                let c = f.color();
                // The chosen angle stands out.
                let c = if (a - ui.angle).abs() < 1e-3 {
                    c | 0x303030
                } else {
                    c
                };
                (w, c)
            })
            .collect::<Vec<_>>(),
        12.0,
    ));
    let safe: Vec<f32> = fates
        .iter()
        .filter(|(_, f)| *f == Fate::Safe)
        .map(|(a, _)| *a)
        .collect();
    out.push(legend(&[
        ("skips", Fate::Skips.color()),
        ("safe", Fate::Safe.color()),
        ("too many g", Fate::TooHard.color()),
        ("shield fails", Fate::ShieldFails.color()),
    ]));
    out.push(caption(match (safe.first(), safe.last()) {
        (Some(a), Some(b)) if a != b => format!("Safe corridor: {a}° to {b}°."),
        (Some(a), _) => format!("Safe only at {a}°: a narrow corridor."),
        _ => "No safe angle for this arrival: change the shield or the arrival.".into(),
    }));
    out.extend(chips(
        [
            ("Ballistic", "vc.elift:off", !ui.lifting),
            ("Lifting", "vc.elift:on", ui.lifting),
        ]
        .into_iter()
        .map(|(a, b, c)| (a.to_string(), b.to_string(), c)),
    ));

    // The verdict.
    let (text, ok) = verdict(&v, &e);
    out.push(El::text(text).class("caption").with_style(move |s| {
        s.margin([6.0, 4.0, 4.0, 4.0])
            .bg(Color::hex(if ok { 0x173524 } else { 0x3d1a16 }))
    }));
    out.push(El::button(
        if ed.entry_view {
            "Back to the craft"
        } else {
            "Show it in the plasma"
        },
        if ed.entry_view {
            "vc.eview:off"
        } else {
            "vc.eview:on"
        },
    ));

    let mat = &v.shield.material;
    // A cut through the shield.
    out.push(heading("Through the shield"));
    let t = e.thickness_m.max(1e-6);
    let burnt = e.ablated_m.min(t);
    let soaked = e.soak_m.min(t - burnt);
    let left = (t - burnt - soaked).max(0.0);
    const W: f32 = 340.0;
    // Its own colour, lifted so a black ablator (PICA) still shows on the dark panel.
    let virgin = {
        let c = mat.look.color;
        let mix = |sh: u32| ((((c >> sh) & 0xff) as f32 * 0.55 + 0.45 * 0xc8 as f32) as u32) << sh;
        mix(16) | mix(8) | mix(0)
    };
    out.push(strip(
        &[
            (W * burnt / t, 0x1c1a18),
            (W * soaked / t, 0x9a4a22),
            (W * left / t, virgin),
            (40.0, 0x8d939c),
        ],
        18.0,
    ));
    out.push(legend(&[
        ("burnt away", 0x1c1a18),
        ("soaked with heat", 0x9a4a22),
        ("untouched", virgin),
        ("structure", 0x8d939c),
    ]));
    out.push(caption(format!(
        "{:.1} cm burnt · {:.1} cm soaked · {:.1} cm untouched over the structure.",
        burnt * 100.0,
        soaked * 100.0,
        left * 100.0
    )));
    // Over time.
    const N: usize = 96;
    out.push(heading("Height"));
    let top = planet.top_m;
    out.push(chart(
        &columns(&e, N, |s| s.alt_m)
            .iter()
            .map(|&(h, _)| (h, 0x4f8fd0))
            .collect::<Vec<_>>(),
        top,
        34.0,
    ));
    out.push(heading("Heating at the nose"));
    let heat: Vec<(f32, u32)> = columns(&e, N, |s| s.q_conv + s.q_rad)
        .iter()
        .map(|&(q, i)| (q, glow_hex(e.samples.get(i).map_or(0.0, |s| s.wall_k))))
        .collect();
    out.push(chart(&heat, e.peak_q, 44.0));
    out.push(heading("Deceleration"));
    let gmax = e.peak_g.max(e.g_limit);
    let gs: Vec<(f32, u32)> = columns(&e, N, |s| s.g)
        .iter()
        .map(|&(g, _)| (g, if g > e.g_limit { 0xe0533a } else { 0xd9d4c7 }))
        .collect();
    out.push(chart(&gs, gmax, 34.0));
    out.push(axis("0:00".into(), clock(e.duration_s)));
    out.push(caption(
        "Heating bars glow the colour the shield's surface does: dark red to yellow-white.",
    ));

    // Numbers.
    out.push(heading("Peaks"));
    let peak = e
        .samples
        .iter()
        .max_by(|a, b| (a.q_conv + a.q_rad).total_cmp(&(b.q_conv + b.q_rad)))
        .copied()
        .unwrap_or_default();
    out.push(row(
        "Peak heating",
        format!(
            "{:.2} MW/m² at {} · {:.0} km · {:.1} km/s",
            e.peak_q / 1e6,
            clock(e.peak_q_t),
            peak.alt_m / 1000.0,
            peak.speed / 1000.0
        ),
    ));
    if peak.q_rad > 0.02 * e.peak_q {
        out.push(row(
            "From the glowing shock",
            format!("{:.0}% of it", peak.q_rad / e.peak_q.max(1.0) * 100.0),
        ));
    }
    out.push(row("Heat load", format!("{:.0} MJ/m²", e.heat_load / 1e6)));
    out.push(row(
        "Hottest surface",
        format!("{:.0} K · it takes {:.0} K", e.peak_wall_k, mat.max_temp_k),
    ));
    out.push(row(
        "Peak deceleration",
        format!("{:.1} g · limit {:.0} g", e.peak_g, e.g_limit),
    ));
    out.push(row("Downrange", format!("{:.0} km", e.downrange_km)));
    if e.outcome == Outcome::Landed {
        out.push(row(
            "Down after",
            format!(
                "{} · {:.1} m/s at touchdown",
                clock(e.duration_s),
                e.landing_speed
            ),
        ));
    }

    // The entry body.
    out.push(heading("Entry body"));
    out.push(row(
        "Mass",
        format!(
            "{} · {:.1} m across",
            crate::sections::kg(v.mass_kg),
            v.radius_m * 2.0
        ),
    ));
    out.push(row(
        "Ballistic coefficient",
        format!("{:.0} kg/m²", v.mass_kg / (v.cd * v.area_m2)),
    ));
    out.push(row(
        "Shield",
        format!(
            "{} {:.1} cm{}",
            mat.name,
            v.shield.thickness_m * 100.0,
            if v.shield.fitted {
                ""
            } else if v.shield.ablates() {
                " (the capsule's own)"
            } else {
                " (bare structure)"
            }
        ),
    ));

    out
}

// ---------------------------------------------------------------- the entry view

/// The glowing gas around the entry body.
#[derive(Component)]
pub struct EntryGlow;

/// How the entry body hangs in the entry view: heading down and to the side, heat shield
/// first.
pub fn pose() -> Quat {
    Quat::from_rotation_z(-0.6) * Quat::from_rotation_x(-0.3)
}

/// The radius and bottom (heat shield) of the entry body, craft frame.
fn body_extent(placed: &[Placed]) -> (f32, f32, f32) {
    let (lo, hi) = resolve::bounds(placed);
    let r =
        lo.x.abs()
            .max(hi.x.abs())
            .max(lo.z.abs())
            .max(hi.z.abs())
            .max(0.2);
    (r, lo.y, hi.y)
}

/// The entry view's bounds (world): the body and the bright gas around its shield.
pub fn view_bounds(placed: &[Placed], lift: f32) -> (Vec3, Vec3) {
    let (r, y0, y1) = body_extent(placed);
    let lo = Vec3::new(-1.6 * r, y0 - 0.5 * r, -1.6 * r);
    let hi = Vec3::new(1.6 * r, y1 + 0.6 * r, 1.6 * r);
    let q = pose();
    let mut out = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for k in 0..8 {
        let c = Vec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        let w = q * c + Vec3::Y * lift;
        out = (out.0.min(w), out.1.max(w));
    }
    out
}

/// The gas's colours: next to the shield, the shock's edge, the wake. Air glows orange from
/// hot nitrogen and oxygen; carbon dioxide (Mars, Venus) white-violet from carbon monoxide;
/// Titan's nitrogen and methane violet from cyanogen.
fn gas_colors(p: &Planet) -> [[f32; 3]; 3] {
    match p.name {
        "Earth" => [[1.0, 0.78, 0.5], [1.0, 0.42, 0.22], [0.95, 0.36, 0.55]],
        "Titan" => [[0.9, 0.7, 1.0], [0.62, 0.38, 1.0], [0.45, 0.3, 0.95]],
        _ => [[0.95, 0.9, 1.0], [0.7, 0.62, 1.0], [0.55, 0.5, 1.0]],
    }
}

/// The bow shock about the body's axis: (y, radius) from its nose out to `reach` × r, a
/// hyperbola (Billig's shape) standing `standoff` × r ahead of the shield.
fn shock_profile(
    r: f32,
    y0: f32,
    standoff: f32,
    nose: f32,
    tan_b: f32,
    reach: f32,
) -> Vec<(f32, f32)> {
    let rs = nose * r;
    let apex = y0 - standoff * r;
    (0..=28)
        .map(|i| {
            let x = reach * r * (i as f32 / 28.0).powf(1.4);
            let y = apex + rs / (tan_b * tan_b) * ((1.0 + (x * tan_b / rs).powi(2)).sqrt() - 1.0);
            (y, x)
        })
        .collect()
}

/// A shell of glowing gas: `alpha(y, radius)` how much of the view it fills.
fn shell(profile: &[(f32, f32)], alpha: impl Fn(f32, f32) -> f32) -> Mesh {
    let mut m = shapes::revolve(profile, 64, 0.0, 80.0);
    for v in &mut m.vertices {
        let p = Vec3::from(v.position);
        let rad = (p.x * p.x + p.z * p.z).sqrt();
        v.color = [1.0, 1.0, 1.0, alpha(p.y, rad).clamp(0.0, 1.0)];
    }
    m
}

fn glow_material(color: [f32; 3], strength: f32) -> StandardMaterial {
    let mut m = StandardMaterial::hex(0x000000).with_roughness(1.0);
    m.alpha_mode = AlphaMode::Blend;
    m.double_sided = true;
    m.receives_wetness = false;
    m.with_emissive(color, strength)
}

/// Mid-grey luminance the camera is exposed for, cd/m².
pub(crate) fn mid_grey(cams: &Query<&Camera>) -> f32 {
    let ev = cams
        .iter()
        .find(|c| c.active)
        .map_or(14.0, |c| match c.exposure {
            Exposure::Manual { ev100 } => ev100,
            Exposure::Auto { .. } => 14.0,
        });
    0.125 * 2f32.powf(ev)
}

/// Draws the plasma around the entry body while the entry view is on, as it is at the
/// moment of peak heating.
#[allow(clippy::too_many_arguments)]
pub fn glow(
    mut commands: Commands,
    editor: Res<Editor>,
    ui: Option<Res<CreatorUi>>,
    flight: Res<crate::flight::Flight>,
    cams: Query<&Camera>,
    old: Query<Entity, With<EntryGlow>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut last: Local<Option<(u64, EntryUi, bool, i32)>>,
) {
    let entry = ui.map_or_else(EntryUi::from_args, |u| u.entry.clone());
    let on = editor.entry_view && editor.bench.is_none() && !flight.active();
    let lum = mid_grey(&cams);
    let key = (editor.built, entry.clone(), on, (lum.log2() * 4.0) as i32);
    if last.as_ref() == Some(&key) {
        return;
    }
    *last = Some(key);
    for e in &old {
        commands.entity(e).despawn();
    }
    if !on || editor.bench_placed.is_empty() {
        return;
    }
    let Some((_, e)) = run(&editor, &entry) else {
        return;
    };
    let (r, y0, y1) = body_extent(&editor.bench_placed);
    let planet = entry.planet();
    let [inner, edge, wake] = gas_colors(planet);
    // Brighter the harder it heats (a low orbit return about 1 MW/m², from the Moon 5).
    let f = (e.peak_q / 0.5e6).sqrt().clamp(0.7, 3.0);
    // The shield's own glow tints the gas next to it.
    let (bb, _) = blackbody(e.peak_wall_k.max(1_200.0));
    let inner = [0, 1, 2].map(|i| inner[i] * 0.6 + bb[i] * 0.4);
    let tf =
        Transform::from_translation(DVec3::new(0.0, editor.lift as f64, 0.0)).with_rotation(pose());
    let height = (y1 - y0).max(r);

    let mut layers: Vec<(String, Mesh, [f32; 3], f32)> = vec![
        // The shock layer: hot, thin, bright, hugging the shield.
        (
            "vc/entry/layer".into(),
            shell(&shock_profile(r, y0, 0.14, 1.9, 0.6, 1.16), |_, x| {
                0.85 - 0.6 * (x / (1.16 * r)).powi(4)
            }),
            inner,
            lum * 12.0 * f,
        ),
        // Gas streaming past the sides.
        (
            "vc/entry/sheath".into(),
            shell(
                &[
                    (y0 + 0.1 * r, 1.12 * r),
                    (y0 + 0.5 * (y1 - y0), 0.84 * r),
                    (y1 + 0.15 * r, 0.5 * r),
                ],
                |y, _| 0.16 * (1.0 - ((y - y0) / (y1 - y0 + 0.2 * r)).clamp(0.0, 1.0)),
            ),
            edge,
            lum * 5.0 * f,
        ),
    ];
    // The bow shock curling back past the shoulder: nested shells, so it fades out toward
    // its edge instead of ending in a rim.
    for k in 0..3 {
        let reach = 1.45 + 0.28 * k as f32;
        layers.push((
            format!("vc/entry/shock{k}"),
            shell(
                &shock_profile(r, y0, 0.2 + 0.07 * k as f32, 1.6, 0.7, reach),
                move |_, x| {
                    let out = (x / (reach * r)).clamp(0.0, 1.0);
                    0.2 * (1.0 - out * out) * (x / r).min(1.0).powf(0.5)
                },
            ),
            edge,
            lum * 7.0 * f,
        ));
    }
    // The wake: nested cones behind the body, densest along the middle, so its edges are
    // soft.
    for k in 0..4 {
        let w = 1.0 - k as f32 * 0.2;
        let len = height * (1.4 + 1.3 * k as f32);
        let start = y1 - 0.3 * (y1 - y0);
        layers.push((
            format!("vc/entry/wake{k}"),
            shell(
                &[
                    (start, 0.6 * r * w),
                    (y1 + 0.3 * len, 0.5 * r * w),
                    (y1 + 0.65 * len, 0.28 * r * w),
                    (y1 + len, 0.04 * r),
                ],
                move |y, _| {
                    let along = ((y - start) / (y1 + len - start)).clamp(0.0, 1.0);
                    0.085 * (along * 6.0).min(1.0) * (1.0 - along).powf(1.4)
                },
            ),
            if k < 2 { wake } else { edge },
            lum * 3.0 * f,
        ));
    }
    for (key, mesh, color, strength) in layers {
        let h = meshes.insert_keyed(key.as_str(), mesh);
        let mut mr = MeshRenderer::new(h, glow_material(color, strength));
        mr.cast_shadows = false;
        commands.spawn((Name::new("entry glow"), EntryGlow, tf, mr));
    }
    tracing::info!(
        "entry view: {} at {:.1} km/s, peak {:.2} MW/m², wall {:.0} K, {:?}",
        planet.name,
        entry.speed() / 1000.0,
        e.peak_q / 1e6,
        e.peak_wall_k,
        e.outcome
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_vehicles::craft::presets;

    fn editor(preset: &str) -> Editor {
        Editor::new(preset)
    }

    #[test]
    fn the_splashdown_capsule_comes_home_from_orbit_and_the_moon() {
        let ed = editor("splashdown_capsule");
        let mut ui = EntryUi::default();
        let (v, e) = run(&ed, &ui).expect("an entry body");
        assert!(v.shield.fitted, "its heat shield part is the shield");
        assert!(v.chute_cda > 0.0, "it carries parachutes");
        assert_eq!(Fate::of(&e), Fate::Safe, "{:?}", verdict(&v, &e));
        ui.set_arrival(1);
        let (v, e) = run(&ed, &ui).unwrap();
        assert_eq!(Fate::of(&e), Fate::Safe, "{:?}", verdict(&v, &e));
        assert!(e.peak_q > 2.0e6, "a lunar return heats hard: {}", e.peak_q);
    }

    #[test]
    fn the_corridor_has_a_shallow_edge_and_a_steep_edge() {
        let ed = editor("splashdown_capsule");
        let mut ui = EntryUi::default();
        ui.set_arrival(1);
        let (v, _) = run(&ed, &ui).unwrap();
        let fates: Vec<Fate> = ANGLES
            .iter()
            .map(|&a| Fate::of(&reentry::simulate(ui.planet(), &v, ui.speed(), a)))
            .collect();
        assert_eq!(fates[0], Fate::Skips, "{fates:?}");
        assert!(fates.contains(&Fate::Safe), "{fates:?}");
        assert_ne!(*fates.last().unwrap(), Fate::Safe, "{fates:?}");
    }

    #[test]
    fn every_preset_has_an_entry_body() {
        for (name, d) in presets::all() {
            let mut ed = editor(name);
            ed.replace(d);
            assert!(
                run(&ed, &EntryUi::default()).is_some(),
                "{name} has nothing to bring home"
            );
        }
    }

    #[test]
    fn the_entry_view_shows_only_the_entry_body() {
        let mut ed = editor("heavy_launcher");
        let all = ed.placed.len();
        ed.set_entry_view(true);
        assert!(!ed.bench_placed.is_empty());
        assert!(ed.bench_placed.len() < all, "the launcher stays behind");
        let (lo, _) = ed.world_bounds();
        assert!(lo.y > 10.0, "it hangs high up: {lo}");
        ed.set_entry_view(false);
        assert!(ed.bench_placed.is_empty());
    }
}
