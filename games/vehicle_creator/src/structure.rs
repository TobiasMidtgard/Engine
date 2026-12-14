//! The Structure tab and the stress camera: will the craft hold together
//! ([`engine_vehicles::craft::structure`])? Pick one of the craft's load cases (a launcher at
//! burnout, a plane pulling up, a car hitting a wall); a chart shows the most loaded joints
//! against their limit, the stress camera paints every part from cool blue (idle) through
//! green and yellow to red (at its limit) and magenta (broken), and a comparison shows what
//! the same craft would weigh, and how hard it would be working, built in another material.

use std::sync::{Arc, Mutex};

use engine::prelude::*;
use engine::render::Vertex;
use engine::render::{MeshRenderer, StandardMaterial};
use engine_ui::draw::DrawCtx;
use engine_ui::node::Rect;
use engine_ui::style::Val;
use engine_ui::{Color, El};
use engine_vehicles::craft::mesh::CraftVisual;
use engine_vehicles::craft::structure::{self, Bent, Case, Loads, Swap};

use crate::editor::Editor;
use crate::entry::{axis, strip};
use crate::panel::{CreatorUi, chips, heading};
use crate::sections::{caption, row};

const OK: u32 = 0x2f9e5b;
const WARN: u32 = 0xd98a1b;
const BAD: u32 = 0xc8452c;
const W: f32 = 380.0;
const H: f32 = 236.0;
const SH: f32 = 200.0;
/// The bending view draws the farthest tip this share of the craft's size from where it was.
const SHOW: f32 = 0.06;

/// The Structure tab's choices.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StructUi {
    /// Load case (index into the craft's cases).
    pub case: usize,
}

impl StructUi {
    /// `--load 1`: the case to start with (shots).
    pub fn from_args() -> Self {
        let arg = |n: &str| std::env::args().skip_while(|a| a != n).nth(1);
        Self {
            case: arg("--load").and_then(|a| a.parse().ok()).unwrap_or(0),
        }
    }
}

/// One craft worked through: its cases, the chosen case's loads, and the material swaps.
pub struct Worked {
    pub cases: Vec<Case>,
    pub case: usize,
    pub loads: Loads,
    pub swaps: Vec<Swap>,
    pub mass_kg: f32,
    /// The craft bent under the case, and the part that moves most.
    pub bent: Bent,
    pub bent_name: String,
}

static LAST: Mutex<Option<(u64, Arc<Worked>)>> = Mutex::new(None);

/// The craft worked through (once per change of design or case: the panel is built before
/// the editor rebuilds, so this keys on the design itself).
pub fn worked(ed: &Editor, case: usize) -> Option<Arc<Worked>> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    engine_vehicles::craft::tunnel::shape_hash(&ed.design).hash(&mut h);
    for p in &ed.design.parts {
        (p.enabled, &p.material, p.part as u32).hash(&mut h);
    }
    (ed.design.kind as u32, case).hash(&mut h);
    let key = h.finish();
    let mut last = LAST.lock().ok()?;
    if let Some((k, w)) = last.as_ref()
        && *k == key
    {
        return Some(w.clone());
    }
    let placed = engine_vehicles::craft::resolve(&ed.design);
    let cases = structure::cases(&ed.design, &placed);
    let case = case.min(cases.len().saturating_sub(1));
    let loads = cases
        .get(case)
        .map(|c| structure::analyse(&ed.design, &placed, c))
        .unwrap_or_default();
    let bent = structure::bend(&placed, &loads, SHOW);
    let w = Arc::new(Worked {
        bent_name: bent
            .max_part
            .map_or(String::new(), |i| placed[i].kind.name().to_string()),
        bent,
        swaps: structure::swaps(&ed.design, case),
        mass_kg: engine_vehicles::craft::stats::mass_props(&placed).mass,
        cases,
        case,
        loads,
    });
    *last = Some((key, w.clone()));
    Some(w)
}

/// The stress camera's colour for a use (0 idle, 1 at the limit): a turbo-like ramp from
/// blue through green and yellow to red, magenta past breaking.
pub fn stress_col(u: f32) -> u32 {
    const STOPS: [(f32, u32); 7] = [
        (0.0, 0x2c3a8c),
        (0.15, 0x2a7fd6),
        (0.35, 0x26c6a6),
        (0.55, 0x8fdc3c),
        (0.75, 0xf2d03a),
        (0.9, 0xf07a24),
        (1.0, 0xd8241e),
    ];
    if u > 1.0 {
        return if u > 1.5 { 0xff4fd8 } else { 0xc0207a };
    }
    let u = u.max(0.0);
    for w in STOPS.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if u <= b {
            let t = (u - a) / (b - a);
            let ch = |s: u32| {
                let x = ((ca >> s) & 0xff) as f32;
                let y = ((cb >> s) & 0xff) as f32;
                ((x + (y - x) * t).round() as u32) << s
            };
            return ch(16) | ch(8) | ch(0);
        }
    }
    STOPS[6].1
}

fn tone(u: f32) -> u32 {
    if u < 0.67 {
        OK
    } else if u <= 1.0 {
        WARN
    } else {
        BAD
    }
}

fn kg(m: f32) -> String {
    if m >= 100_000.0 {
        format!("{:.0} t", m / 1_000.0)
    } else if m >= 1_000.0 {
        format!("{:.1} t", m / 1_000.0)
    } else {
        format!("{m:.0} kg")
    }
}

fn verdict(text: String, tone: u32) -> El {
    El::text(text).class("caption").with_style(move |s| {
        s.margin([6.0, 4.0, 2.0, 4.0]).bg(Color::hex(match tone {
            OK => 0x173524,
            WARN => 0x3a2c12,
            _ => 0x3d1a16,
        }))
    })
}

pub fn section(ed: &Editor, ui: &StructUi) -> Vec<El> {
    let mut out = Vec::new();
    let Some(w) = worked(ed, ui.case) else {
        return out;
    };
    if w.loads.joints.is_empty() {
        out.push(caption(
            "One part on its own carries nothing: attach parts to see what each joint holds.",
        ));
        return out;
    }
    out.push(heading("Load case"));
    out.extend(chips(w.cases.iter().enumerate().map(|(i, c)| {
        (c.name.clone(), format!("vc.sload:{i}"), i == w.case)
    })));
    if let Some(c) = w.cases.get(w.case) {
        out.push(caption(c.blurb.clone()));
    }
    let fs = w.loads.safety_factor;
    if let Some(j) = w.loads.weakest() {
        let text = if j.used > 1.0 {
            format!(
                "It breaks: the {} would need {:.0}% of what {} can take with a {:.1} safety \
                 factor. Thicken it with a stronger material, or carry the load another way.",
                j.name.to_lowercase(),
                j.used * 100.0,
                j.material,
                fs
            )
        } else if j.used > 0.67 {
            format!(
                "It holds, close to its limit: the {} works at {:.0}% of what {} allows with \
                 a {:.1} safety factor, as an airframe built to its loads does.",
                j.name.to_lowercase(),
                j.used * 100.0,
                j.material,
                fs
            )
        } else {
            format!(
                "It holds with room to spare: the most loaded joint, the {}, works at {:.0}% \
                 of what {} allows with a {:.1} safety factor.",
                j.name.to_lowercase(),
                j.used * 100.0,
                j.material,
                fs
            )
        };
        out.push(verdict(text, tone(j.used)));
    }
    if ed.design.kind == engine_vehicles::craft::CraftKind::Plane {
        out.push(heading("Pull-up test"));
        out.push(El::button("Pull until it breaks", "vc.pull").class("chip"));
        if let Some(j) = w.loads.weakest() {
            let n = w.cases.get(w.case).map_or(1.0, |c| c.n.length());
            let at = n * w.loads.safety_factor / j.used.max(1e-6);
            out.push(row(
                "Breaks at about",
                format!("{at:.1} g ({})", j.name.to_lowercase()),
            ));
        }
        out.push(caption(
            "The test pilot starts fast and high and hauls the stick back. At the load where \
             a joint's stress reaches its material's real strength (the safety factor over its \
             limit), that part and everything on it come away in flight.",
        ));
    }
    out.push(heading("The most loaded joints"));
    out.push(El::new().paint("vc.struct_joints").with_style(|st| {
        st.size(engine_ui::pct(97.0), Val::Auto)
            .aspect_ratio(W / H)
            .shrink(0.0)
            .margin([4.0, 4.0, 2.0, 4.0])
    }));
    out.push(heading("Stress camera"));
    out.extend(chips(
        [
            ("Off".to_string(), "vc.sview:0".to_string(), !ed.stress),
            ("On".to_string(), "vc.sview:1".to_string(), ed.stress),
        ]
        .into_iter(),
    ));
    out.push(strip(
        &(0..36)
            .map(|i| (10.0, stress_col(i as f32 / 30.0)))
            .collect::<Vec<_>>(),
        10.0,
    ));
    out.push(axis("idle".into(), "at its limit · broken".into()));
    out.push(heading("Bending"));
    out.extend(chips(
        [
            ("Straight".to_string(), "vc.sbend:0".to_string(), !ed.bend),
            (
                "Bent under load".to_string(),
                "vc.sbend:1".to_string(),
                ed.bend,
            ),
        ]
        .into_iter(),
    ));
    if w.bent.max_m > 1e-4 {
        let m = w.bent.max_m;
        let far = if m >= 1.0 {
            format!("{m:.2} m")
        } else if m >= 0.01 {
            format!("{:.0} cm", m * 100.0)
        } else {
            format!("{:.1} mm", m * 1000.0)
        };
        out.push(row(
            &format!("{} tip moves", w.bent_name),
            if w.bent.scale > 1.05 {
                format!("{far} (drawn ×{:.0})", w.bent.scale)
            } else {
                format!("{far} (true scale)")
            },
        ));
    }
    out.push(caption(
        "Each part bends along its length as its joint's moment and its own stiffness (the \
         material's modulus times its wall's second moment) say, and carries what hangs on \
         it round with it. Small bending is drawn larger so it shows, over a ghost of the \
         unloaded craft. A joint past its limit is drawn snapped.",
    ));
    out.push(heading("Built in another material"));
    out.push(El::new().paint("vc.struct_swaps").with_style(|st| {
        st.size(engine_ui::pct(97.0), Val::Auto)
            .aspect_ratio(W / SH)
            .shrink(0.0)
            .margin([4.0, 4.0, 2.0, 4.0])
    }));
    out.extend(chips(w.swaps.iter().map(|s| {
        (
            format!("Build in {}", short(&s.name)),
            format!("vc.sbuild:{}", s.id),
            false,
        )
    })));
    if let Some(best) = w
        .swaps
        .iter()
        .filter(|s| s.used <= 1.0)
        .min_by(|a, b| a.mass_kg.total_cmp(&b.mass_kg))
    {
        out.push(row(
            "Lightest that holds",
            format!("{}, {}", best.name, kg(best.mass_kg)),
        ));
    }
    out.push(caption(
        "Each joint carries everything hanging off it: its weight and inertia under the load \
         case, against what pushes back (engines, wings, wheels, the hull). Its wall is the \
         part's own structure spread over its skin. A stronger material builds a thinner, \
         lighter wall for the same job, but a stiff, light one can lose to buckling first.",
    ));
    out
}

/// A material's short name for a chip.
fn short(name: &str) -> String {
    match name {
        "Aluminium 2219" => "aluminium".into(),
        "Aluminium-lithium 2195" => "Al-Li".into(),
        "Titanium Ti-6Al-4V" => "titanium".into(),
        "Stainless steel 304L" => "steel".into(),
        "Carbon fibre composite" => "carbon fibre".into(),
        "Graphene laminate" => "graphene".into(),
        n => n.to_lowercase(),
    }
}

fn ui_case(world: &World) -> usize {
    world
        .get_resource::<CreatorUi>()
        .map_or_else(|| StructUi::from_args().case, |u| u.structure.case)
}

/// Paints the most loaded joints as bars against the 100% line.
pub fn paint_joints(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let case = ui_case(world);
    let Some(w) = worked(world.resource::<Editor>(), case) else {
        return;
    };
    let r = ctx.rect;
    let px = ctx.px;
    ctx.rect(r, Color::hex(0x14171c), 4.0 * px, 0.0, Color::TRANSPARENT);
    // Mirror copies carry the same load: show each joint once, with a count.
    let mut rows: Vec<(String, String, f32, usize)> = Vec::new();
    let mut js: Vec<_> = w.loads.joints.iter().collect();
    js.sort_by(|a, b| b.used.total_cmp(&a.used));
    for j in js {
        match rows
            .iter_mut()
            .find(|(n, _, u, _)| *n == j.name && (u - j.used).abs() < 0.005)
        {
            Some(row) => row.3 += 1,
            None => rows.push((j.name.clone(), j.material.clone(), j.used, 1)),
        }
    }
    rows.truncate(7);
    let top = rows.first().map_or(1.0, |r| r.2).max(1.0) * 1.1;
    let pad = 10.0 * px;
    let label_w = r.w * 0.5;
    let x0 = r.x + label_w;
    let bar_w = r.w - label_w - pad - 34.0 * px;
    let rh = (r.h - 2.0 * pad - 14.0 * px) / 7.0;
    let limit_x = x0 + bar_w / top;
    for (k, (name, mat, used, count)) in rows.iter().enumerate() {
        let y = r.y + pad + k as f32 * rh;
        // Long names are cut to fit beside the bars.
        let mut label: String = name.chars().take(34).collect();
        if name.chars().count() > 34 {
            label = format!("{}…", label.trim_end());
        }
        if *count > 1 {
            label = format!("{label} ×{count}");
        }
        ctx.text(
            &label,
            10.5,
            600,
            Color::hex(0xe8ebf0),
            Vec2::new(r.x + pad, y + rh * 0.32),
            Vec2::new(0.0, 0.5),
        );
        ctx.text(
            mat,
            9.0,
            400,
            Color::hex(0x8a93a0),
            Vec2::new(r.x + pad, y + rh * 0.72),
            Vec2::new(0.0, 0.5),
        );
        ctx.rect(
            Rect::new(x0, y + rh * 0.2, bar_w, rh * 0.6),
            Color::hex(0x232830),
            2.0 * px,
            0.0,
            Color::TRANSPARENT,
        );
        ctx.rect(
            Rect::new(
                x0,
                y + rh * 0.2,
                (bar_w * used / top).max(2.0 * px),
                rh * 0.6,
            ),
            Color::hex(stress_col(*used)),
            2.0 * px,
            0.0,
            Color::TRANSPARENT,
        );
        ctx.text(
            &format!("{:.0}%", used * 100.0),
            10.5,
            700,
            Color::hex(0xe8ebf0),
            Vec2::new(r.x + r.w - pad, y + rh * 0.5),
            Vec2::new(1.0, 0.5),
        );
    }
    // The limit.
    ctx.rect(
        Rect::new(
            limit_x - px,
            r.y + pad * 0.5,
            2.0 * px,
            r.h - pad - 14.0 * px,
        ),
        Color::hex(0xff5a4a),
        0.0,
        0.0,
        Color::TRANSPARENT,
    );
    ctx.text(
        &format!(
            "limit: strength / {:.1} safety factor",
            w.loads.safety_factor
        ),
        9.5,
        600,
        Color::hex(0xff8a7a),
        Vec2::new(limit_x - 4.0 * px, r.y + r.h - pad),
        Vec2::new(1.0, 1.0),
    );
}

/// Paints the material comparison: the craft's mass and its most loaded joint in each.
pub fn paint_swaps(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let case = ui_case(world);
    let Some(w) = worked(world.resource::<Editor>(), case) else {
        return;
    };
    let r = ctx.rect;
    let px = ctx.px;
    ctx.rect(r, Color::hex(0x14171c), 4.0 * px, 0.0, Color::TRANSPARENT);
    if w.swaps.is_empty() {
        return;
    }
    let pad = 10.0 * px;
    let n = w.swaps.len() as f32;
    let head = 16.0 * px;
    let rh = (r.h - 2.0 * pad - head) / n;
    let name_w = r.w * 0.27;
    let col_w = (r.w - name_w - 2.0 * pad) * 0.5 - 6.0 * px;
    let mass_x = r.x + pad + name_w;
    let use_x = mass_x + col_w + 12.0 * px;
    let heavy = w
        .swaps
        .iter()
        .map(|s| s.mass_kg)
        .fold(w.mass_kg, f32::max)
        .max(1.0);
    let busiest = w.swaps.iter().map(|s| s.used).fold(1.0, f32::max) * 1.05;
    let grey = Color::hex(0x8a93a0);
    ctx.text(
        "Craft mass",
        9.5,
        600,
        grey,
        Vec2::new(mass_x, r.y + pad),
        Vec2::new(0.0, 0.0),
    );
    ctx.text(
        "Most loaded joint",
        9.5,
        600,
        grey,
        Vec2::new(use_x, r.y + pad),
        Vec2::new(0.0, 0.0),
    );
    // The craft as drawn, for reference.
    let now_x = mass_x + col_w * 0.72 * w.mass_kg / heavy;
    ctx.rect(
        Rect::new(
            now_x - 0.5 * px,
            r.y + pad + head - 2.0 * px,
            px,
            r.h - 2.0 * pad - head,
        ),
        Color::hex(0xe8ebf0),
        0.0,
        0.0,
        Color::TRANSPARENT,
    );
    let limit_x = use_x + col_w * 0.78 / busiest;
    ctx.rect(
        Rect::new(
            limit_x - px,
            r.y + pad + head - 2.0 * px,
            2.0 * px,
            r.h - 2.0 * pad - head,
        ),
        Color::hex(0xff5a4a),
        0.0,
        0.0,
        Color::TRANSPARENT,
    );
    for (k, s) in w.swaps.iter().enumerate() {
        let y = r.y + pad + head + k as f32 * rh;
        ctx.text(
            &short(&s.name),
            10.5,
            600,
            Color::hex(0xe8ebf0),
            Vec2::new(r.x + pad, y + rh * 0.5),
            Vec2::new(0.0, 0.5),
        );
        let mw = col_w * 0.72 * s.mass_kg / heavy;
        ctx.rect(
            Rect::new(mass_x, y + rh * 0.22, mw.max(2.0 * px), rh * 0.56),
            Color::hex(0x5b8fd6),
            2.0 * px,
            0.0,
            Color::TRANSPARENT,
        );
        ctx.text(
            &kg(s.mass_kg),
            9.5,
            700,
            Color::hex(0xe8ebf0),
            Vec2::new(mass_x + mw + 4.0 * px, y + rh * 0.5),
            Vec2::new(0.0, 0.5),
        );
        let uw = col_w * 0.78 * s.used / busiest;
        ctx.rect(
            Rect::new(use_x, y + rh * 0.22, uw.max(2.0 * px), rh * 0.56),
            Color::hex(stress_col(s.used)),
            2.0 * px,
            0.0,
            Color::TRANSPARENT,
        );
        ctx.text(
            &format!("{:.0}%", s.used * 100.0),
            9.5,
            700,
            Color::hex(0xe8ebf0),
            Vec2::new(use_x + uw + 4.0 * px, y + rh * 0.5),
            Vec2::new(0.0, 0.5),
        );
    }
}

/// Paints every part by how hard its joints are working while the stress camera is on
/// (after each rebuild; the next rebuild brings the paint back).
pub fn stress_paint(
    editor: Res<Editor>,
    ui: Option<Res<CreatorUi>>,
    cams: Query<&Camera>,
    mut parts: Query<(&CraftVisual, &mut MeshRenderer)>,
    mut last: Local<Option<(u64, usize, bool)>>,
) {
    let case = ui.map_or_else(|| StructUi::from_args().case, |u| u.structure.case);
    let key = (editor.built, case, editor.stress);
    if last.as_ref() == Some(&key) {
        return;
    }
    if !editor.stress {
        *last = Some(key);
        return;
    }
    if editor.solo() || parts.is_empty() || editor.built != editor.version {
        return;
    }
    *last = Some(key);
    let Some(w) = worked(&editor, case) else {
        return;
    };
    let lum = crate::entry::mid_grey(&cams);
    let mut n = 0;
    for (tag, mut r) in &mut parts {
        let Some(&u) = w.loads.part_used.get(tag.placed) else {
            continue;
        };
        let hex = stress_col(u);
        let rgb = [(hex >> 16) & 0xff, (hex >> 8) & 0xff, hex & 0xff].map(|v| v as f32 / 255.0);
        let lin = rgb.map(|v| v.powf(2.2));
        let mut m = StandardMaterial::hex(hex).with_roughness(0.75);
        m.metallic = 0.0;
        r.material = m.with_emissive(lin, lum * 1.6).into();
        n += 1;
    }
    tracing::info!(
        "stress camera ({}): {} pieces, weakest {:.0}%",
        w.cases.get(w.case).map_or("", |c| c.name.as_str()),
        n,
        w.loads.weakest().map_or(0.0, |j| j.used * 100.0)
    );
}

/// A ghost of the unloaded craft, drawn under the bent one.
#[derive(Component)]
pub struct Ghost;

/// Bends the craft under the Structure tab's load case while the bending view is on: each
/// piece moves with its part, and a part's own pieces are bent along it (after each
/// rebuild; the next rebuild draws it straight again).
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn bend_view(
    mut commands: Commands,
    editor: Res<Editor>,
    ui: Option<Res<CreatorUi>>,
    flight: Res<crate::flight::Flight>,
    ghosts: Query<Entity, With<Ghost>>,
    mut parts: Query<(&CraftVisual, &ChildOf, &mut Transform, &mut MeshRenderer)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut last: Local<Option<(u64, usize, bool)>>,
) {
    let case = ui.map_or_else(|| StructUi::from_args().case, |u| u.structure.case);
    let on = editor.bend && !flight.active() && !editor.solo();
    let key = (editor.built, case, on);
    if last.as_ref() == Some(&key) {
        return;
    }
    if on && (parts.is_empty() || editor.built != editor.version) {
        return;
    }
    *last = Some(key);
    for e in &ghosts {
        commands.entity(e).despawn();
    }
    if !on {
        return;
    }
    let (Some(body), Some(w)) = (editor.body, worked(&editor, case)) else {
        return;
    };
    let mut ghost = StandardMaterial::hex(0xe6eefc).with_roughness(0.5);
    ghost.metallic = 0.0;
    let ghost = ghost.with_alpha(0.3);
    let size = editor.stats.size.max_element().max(0.1);
    let mut bent = 0;
    for (tag, parent, mut tf, mut r) in &mut parts {
        if parent.parent() != body {
            continue;
        }
        let Some(b) = w.bent.parts.get(tag.placed).copied() else {
            continue;
        };
        // The unloaded shape, faint, where the part has moved off it.
        let tip = b.joint + b.axis * b.length;
        let moved = (b.apply(tip) - tip)
            .length()
            .max((b.apply(b.joint) - b.joint).length());
        let mut g = MeshRenderer {
            mesh: r.mesh.clone(),
            material: ghost.into(),
            ..r.clone()
        };
        g.cast_shadows = false;
        if moved > 0.004 * size {
            commands.spawn((Ghost, *tf, g, ChildOf(body)));
        }
        let t0 = tf.translation.as_vec3();
        let r0 = tf.rotation;
        // The part's own bending, in its pieces' vertices.
        if b.kappa > 0.0 {
            let (h, mkey) = match &r.mesh {
                MeshRef::Handle(h) => (*h, format!("{h:?}")),
                MeshRef::Asset(k) => match meshes.by_key(k) {
                    Some(h) => (h, k.clone()),
                    None => continue,
                },
                MeshRef::Shape(_) => continue,
            };
            let Some(mesh) = meshes.get(h) else {
                continue;
            };
            let inv = r0.inverse();
            let vertices: Vec<Vertex> = mesh
                .vertices
                .iter()
                .map(|v| {
                    let x = t0 + r0 * Vec3::from(v.position);
                    let y = inv * (b.flex(x) - t0);
                    Vertex {
                        position: y.to_array(),
                        ..*v
                    }
                })
                .collect();
            let bent_mesh = Mesh::new(vertices, mesh.indices.clone());
            let k = format!(
                "vc/bend/{mkey}/{}/{:.5}/{:.3}",
                tag.placed, b.kappa, b.length
            );
            r.mesh = MeshRef::Handle(meshes.insert_keyed(&k, bent_mesh));
        }
        tf.translation = (b.turn * t0 + b.shift).as_dvec3();
        tf.rotation = b.turn * r0;
        bent += 1;
    }
    tracing::info!(
        "bending view: {bent} pieces, farthest tip {:.3} m, drawn x{:.1}",
        w.bent.max_m,
        w.bent.scale
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_works_the_airliner_and_offers_lighter_builds() {
        let ed = Editor::new("twin_jet");
        let w = worked(&ed, 0).unwrap();
        let j = w.loads.weakest().unwrap();
        assert!(j.used > 0.2 && j.used < 1.0, "{} at {}", j.name, j.used);
        let cf = w.swaps.iter().find(|s| s.id == "cfrp").unwrap();
        assert!(cf.mass_kg < w.mass_kg);
        assert!(!section(&ed, &StructUi::default()).is_empty());
        // The colour ramp runs blue to red, magenta past breaking.
        assert_eq!(stress_col(0.0), 0x2c3a8c);
        assert_eq!(stress_col(1.0), 0xd8241e);
        assert_eq!(stress_col(2.0), 0xff4fd8);
    }
}
