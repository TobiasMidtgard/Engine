//! The Power tab and the wiring view: the craft's electrical network
//! ([`engine_vehicles::craft::wiring`]). Choose the main bus voltage and the conductor; a
//! single-line diagram shows every source, battery and load on the bus with its cable, a
//! chart shows what the harness would weigh at each voltage, and the wiring view draws the
//! cables through a see-through craft, as thick as they are and coloured by what they feed.

use std::collections::BTreeMap;

use engine::prelude::*;
use engine::render::{MeshRenderer, Shape, StandardMaterial};
use engine_ui::draw::DrawCtx;
use engine_ui::node::Rect;
use engine_ui::style::Val;
use engine_ui::{Color, El};
use engine_vehicles::craft::mesh::CraftVisual;
use engine_vehicles::craft::systems::fmt_power;
use engine_vehicles::craft::wiring::{self, CONDUCTORS, Cable, Net, Role, VOLTAGES};

use crate::editor::Editor;
use crate::entry::legend;
use crate::panel::{chips, heading};
use crate::sections::caption;

const SOURCE: u32 = 0xffc83a;
const STORE: u32 = 0x3ddc84;
const LOAD: u32 = 0x4fc3ff;
const DRIVE: u32 = 0xff7a1a;
const OK: u32 = 0x2f9e5b;
const WARN: u32 = 0xd98a1b;
const BAD: u32 = 0xc8452c;
const W: f32 = 380.0;
const H: f32 = 300.0;
const SH: f32 = 130.0;

fn role_col(r: Role) -> u32 {
    match r {
        Role::Source => SOURCE,
        Role::Store => STORE,
        Role::Load => LOAD,
        Role::Drive => DRIVE,
    }
}

/// The craft's network as it is set now.
pub fn net(ed: &Editor) -> Net {
    let placed = engine_vehicles::craft::resolve(&ed.design);
    wiring::wire_design(&ed.design, &placed)
}

fn kg(m: f32) -> String {
    if m >= 1_000.0 {
        format!("{:.1} t", m / 1_000.0)
    } else if m >= 10.0 {
        format!("{m:.0} kg")
    } else {
        format!("{m:.1} kg")
    }
}

fn metres(m: f32) -> String {
    if m < 10.0 {
        format!("{m:.1} m")
    } else {
        format!("{m:.0} m")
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

pub fn section(ed: &Editor) -> Vec<El> {
    let mut out = Vec::new();
    let n = net(ed);
    if n.cables.is_empty() {
        out.push(caption(
            "Nothing aboard makes, stores or uses power. Add solar wings, a battery, a power \
             plant, or parts that need power.",
        ));
        return out;
    }
    let usual = {
        let placed = engine_vehicles::craft::resolve(&ed.design);
        wiring::usual_voltage(&ed.design, &placed)
    };
    out.push(heading("Main bus voltage"));
    out.extend(chips(VOLTAGES.iter().map(|(v, _)| {
        (
            format!("{v:.0} V"),
            format!("vc.pbus:{v}"),
            (v - n.volts).abs() < 0.5,
        )
    })));
    let what = VOLTAGES
        .iter()
        .find(|(v, _)| (v - n.volts).abs() < 0.5)
        .map_or("", |(_, w)| *w);
    out.push(caption(format!(
        "{:.0} V is the {what} voltage{}.",
        n.volts,
        if (usual - n.volts).abs() < 0.5 {
            ", the usual one for this craft".to_string()
        } else {
            format!(" (this craft would usually run at {usual:.0} V)")
        }
    )));
    out.push(heading("The harness at each voltage"));
    out.push(El::new().paint("vc.power_sweep").with_style(|st| {
        st.size(engine_ui::pct(97.0), Val::Auto)
            .aspect_ratio(W / SH)
            .shrink(0.0)
            .margin([4.0, 4.0, 2.0, 4.0])
    }));
    out.push(heading("Wire"));
    out.extend(chips(CONDUCTORS.iter().enumerate().map(|(i, c)| {
        (
            c.name.to_string(),
            format!("vc.pwire:{i}"),
            i == n.conductor,
        )
    })));
    out.push(heading("Wiring view"));
    out.extend(chips(
        [
            ("Off".to_string(), "vc.pview:0".to_string(), !ed.wiring),
            (
                "See-through".to_string(),
                "vc.pview:1".to_string(),
                ed.wiring,
            ),
        ]
        .into_iter(),
    ));

    out.push(heading("Single-line diagram"));
    out.push(El::new().paint("vc.power_bus").with_style(|st| {
        st.size(engine_ui::pct(97.0), Val::Auto)
            .aspect_ratio(W / H)
            .shrink(0.0)
            .margin([4.0, 4.0, 2.0, 4.0])
    }));
    out.push(legend(&[
        ("makes power", SOURCE),
        ("stores it", STORE),
        ("uses it", LOAD),
        ("drive motor", DRIVE),
    ]));
    let moved = n.load_w.max(n.source_w);
    let share = n.loss_share();
    out.push(verdict(
        format!(
            "{} cables move {} at {:.0} V. The harness weighs {} and turns {} ({:.1}%) into \
             heat.",
            n.cables.len(),
            fmt_power(moved),
            n.volts,
            kg(n.mass_kg),
            fmt_power(n.loss_w),
            share * 100.0
        ),
        if share < 0.03 {
            OK
        } else if share < 0.06 {
            WARN
        } else {
            BAD
        },
    ));
    if let Some(c) = n
        .cables
        .iter()
        .max_by(|a, b| a.mass_kg.total_cmp(&b.mass_kg))
    {
        out.push(caption(format!(
            "The heaviest is the {} feed: {:.0} A over {:.0} m in {}, {}{}.",
            c.name.to_lowercase(),
            c.current_a,
            c.length_m,
            wiring::fmt_area(c.area_mm2, c.runs),
            kg(c.mass_kg),
            if c.wires > 1 {
                " with its return wire"
            } else {
                ", returning through the frame"
            }
        )));
    }
    out.push(caption(
        "Every cable carries its power without overheating and loses at most 3% of the \
         voltage on the way (2% from a source). Only the power feeds are counted, not signal \
         wiring.",
    ));
    out
}

/// Cables alike (four solar wings) shown once with a count.
fn grouped(cables: &[Cable]) -> Vec<(Cable, usize)> {
    let mut out: Vec<(Cable, usize)> = Vec::new();
    for c in cables {
        match out.iter_mut().find(|(o, _)| {
            o.name == c.name
                && o.role == c.role
                && o.area_mm2 == c.area_mm2
                && o.runs == c.runs
                && (o.power_w - c.power_w).abs() < 1.0
        }) {
            Some((_, k)) => *k += 1,
            None => out.push((c.clone(), 1)),
        }
    }
    out
}

/// Paints the single-line diagram.
pub fn paint_bus(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let n = net(world.resource::<Editor>());
    let r = ctx.rect;
    let px = ctx.px;
    ctx.rect(r, Color::hex(0x14171c), 4.0 * px, 0.0, Color::TRANSPARENT);
    if n.cables.is_empty() {
        return;
    }
    let groups = grouped(&n.cables);
    let mut left: Vec<&(Cable, usize)> = groups
        .iter()
        .filter(|(c, _)| matches!(c.role, Role::Source | Role::Store))
        .collect();
    let mut right: Vec<&(Cable, usize)> = groups
        .iter()
        .filter(|(c, _)| matches!(c.role, Role::Load | Role::Drive))
        .collect();
    let by_power = |a: &&(Cable, usize), b: &&(Cable, usize)| {
        (b.0.power_w * b.1 as f32).total_cmp(&(a.0.power_w * a.1 as f32))
    };
    left.sort_by(by_power);
    right.sort_by(by_power);
    const ROWS: usize = 7;
    let more = right.len().saturating_sub(ROWS);
    if more > 0 {
        right.truncate(ROWS - 1);
    }
    left.truncate(ROWS);
    let pad = 8.0 * px;
    let top = r.y + 30.0 * px;
    let bottom = r.y + r.h - pad;
    let bus_x = r.x + r.w * 0.5;
    let bw = r.w * 0.5 - 30.0 * px - pad;
    let bh = 34.0 * px;
    // The bus bar.
    let bus_col = Color::hex(0xe8ebf0);
    ctx.rect(
        Rect::new(
            bus_x - 3.0 * px,
            top - 6.0 * px,
            6.0 * px,
            bottom - top + 6.0 * px,
        ),
        bus_col,
        2.0 * px,
        0.0,
        Color::TRANSPARENT,
    );
    ctx.text(
        &format!(
            "{:.0} V main bus, in the {}",
            n.volts,
            n.hub_name.to_lowercase()
        ),
        11.0,
        700,
        bus_col,
        Vec2::new(bus_x, r.y + 8.0 * px),
        Vec2::new(0.5, 0.0),
    );
    let max_area = n
        .cables
        .iter()
        .map(|c| c.area_mm2 * c.runs as f32)
        .fold(1.0, f32::max);
    let column = |ctx: &mut DrawCtx, items: &[&(Cable, usize)], is_left: bool, extra: usize| {
        let rows = items.len() + usize::from(extra > 0);
        if rows == 0 {
            return;
        }
        let gap = ((bottom - top) - rows as f32 * bh) / rows as f32;
        for (k, (c, count)) in items.iter().enumerate() {
            let y = top + gap * 0.5 + k as f32 * (bh + gap);
            let x = if is_left {
                r.x + pad
            } else {
                r.x + r.w - pad - bw
            };
            let col = Color::hex(role_col(c.role));
            // The cable: as thick as it is (to the square root), into the bus.
            let a = c.area_mm2 * c.runs as f32;
            let thick = (1.2 + 7.0 * (a / max_area).sqrt()) * px;
            let (from, to) = if is_left {
                (x + bw, bus_x - 3.0 * px)
            } else {
                (x, bus_x + 3.0 * px)
            };
            ctx.line(
                Vec2::new(from, y + bh * 0.5),
                Vec2::new(to, y + bh * 0.5),
                thick,
                col,
                0.0,
            );
            ctx.rect(
                Rect::new(x, y, bw, bh),
                Color::hex(0x1d222b),
                4.0 * px,
                1.5 * px,
                col,
            );
            let name = if *count > 1 {
                format!("{} × {count}", c.name)
            } else {
                c.name.clone()
            };
            let power = match c.role {
                Role::Store => format!("{} out", fmt_power(c.power_w)),
                _ => fmt_power(c.power_w),
            };
            ctx.text(
                &name,
                10.0,
                700,
                Color::hex(0xe8ebf0),
                Vec2::new(x + 6.0 * px, y + 4.0 * px),
                Vec2::ZERO,
            );
            ctx.text(
                &power,
                10.0,
                600,
                col,
                Vec2::new(x + bw - 6.0 * px, y + 4.0 * px),
                Vec2::new(1.0, 0.0),
            );
            ctx.text(
                &format!(
                    "{} · {:.0} A · {}",
                    wiring::fmt_area(c.area_mm2, c.runs),
                    c.current_a,
                    metres(c.length_m)
                ),
                9.0,
                500,
                Color::hex(0x9aa3b0),
                Vec2::new(x + 6.0 * px, y + bh - 4.0 * px),
                Vec2::new(0.0, 1.0),
            );
        }
        if extra > 0 {
            let y = top + gap * 0.5 + items.len() as f32 * (bh + gap);
            let x = r.x + r.w - pad - bw;
            ctx.line(
                Vec2::new(x, y + bh * 0.5),
                Vec2::new(bus_x + 3.0 * px, y + bh * 0.5),
                1.5 * px,
                Color::hex(LOAD),
                4.0 * px,
            );
            ctx.text(
                &format!("and {extra} more loads"),
                10.0,
                600,
                Color::hex(0x9aa3b0),
                Vec2::new(x + 6.0 * px, y + bh * 0.5),
                Vec2::new(0.0, 0.5),
            );
        }
    };
    column(ctx, &left, true, 0);
    let more_count: usize = if more > 0 {
        groups
            .iter()
            .filter(|(c, _)| matches!(c.role, Role::Load | Role::Drive))
            .count()
            - (ROWS - 1)
    } else {
        0
    };
    column(ctx, &right, false, more_count);
}

/// Paints the harness mass at every voltage (log scale), the chosen one lit.
pub fn paint_sweep(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let ed = world.resource::<Editor>();
    let placed = engine_vehicles::craft::resolve(&ed.design);
    let chosen = wiring::wire_design(&ed.design, &placed).volts;
    let sw = wiring::sweep(&ed.design, &placed, ed.design.power.conductor as usize);
    let r = ctx.rect;
    let px = ctx.px;
    ctx.rect(r, Color::hex(0x14171c), 4.0 * px, 0.0, Color::TRANSPARENT);
    let hi = sw.iter().map(|s| s.1).fold(0.01, f32::max);
    let lo = (hi / 1.0e4).max(0.01);
    let pad = 8.0 * px;
    let base = r.y + r.h - 18.0 * px;
    let top = r.y + 22.0 * px;
    let n = sw.len() as f32;
    let slot = (r.w - 2.0 * pad) / n;
    for (i, (v, m, _)) in sw.iter().enumerate() {
        let t = ((m.max(lo) / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0);
        let h = (base - top) * t.max(0.02);
        let x = r.x + pad + slot * i as f32 + slot * 0.18;
        let w = slot * 0.64;
        let on = (v - chosen).abs() < 0.5;
        let col = if on { 0x4fc3ff } else { 0x3a4658 };
        ctx.rect(
            Rect::new(x, base - h, w, h),
            Color::hex(col),
            2.0 * px,
            0.0,
            Color::TRANSPARENT,
        );
        ctx.text(
            &kg(*m),
            10.0,
            700,
            Color::hex(if on { 0xe8ebf0 } else { 0xaab3c0 }),
            Vec2::new(x + w * 0.5, base - h - 3.0 * px),
            Vec2::new(0.5, 1.0),
        );
        ctx.text(
            &format!("{v:.0} V"),
            10.0,
            600,
            Color::hex(0x8d96a3),
            Vec2::new(x + w * 0.5, base + 3.0 * px),
            Vec2::new(0.5, 0.0),
        );
    }
}

/// A wire's piece in the wiring view.
#[derive(Component)]
pub struct Wire;

/// The wiring view: makes the craft see-through and draws its cables (after each rebuild).
#[allow(clippy::type_complexity)]
pub fn wiring_view(
    mut commands: Commands,
    editor: Res<Editor>,
    old: Query<Entity, With<Wire>>,
    mut parts: Query<(&CraftVisual, &mut MeshRenderer)>,
    flight: Res<crate::flight::Flight>,
    mut last: Local<Option<(u64, bool, bool)>>,
) {
    let on = editor.wiring && !flight.active() && !editor.solo();
    let key = (editor.built, on, parts.is_empty());
    if last.as_ref() == Some(&key) {
        return;
    }
    *last = Some(key);
    for e in &old {
        commands.entity(e).despawn();
    }
    if !on || parts.is_empty() {
        return;
    }
    for (_, mut r) in &mut parts {
        let mut m = StandardMaterial::hex(0x8fa3bd).with_roughness(0.6);
        m.metallic = 0.0;
        r.material = m.with_alpha(0.13).into();
        r.cast_shadows = false;
    }
    let n = wiring::wire_design(&editor.design, &editor.placed);
    let up = Vec3::Y * editor.lift;
    let size = editor.stats.size.max_element().max(1.0);
    let glow = |hex: u32| {
        let rgb = [(hex >> 16) & 0xff, (hex >> 8) & 0xff, hex & 0xff]
            .map(|v| (v as f32 / 255.0).powf(2.2));
        let mut m = StandardMaterial::hex(hex).with_emissive(rgb, 3.0);
        m.unlit = true;
        m
    };
    // Shared routes: each cable a hair to the side of the last, so bundles show.
    let mut seen: BTreeMap<(i32, i32, i32), u32> = BTreeMap::new();
    for c in &n.cables {
        let a = c.area_mm2 * c.runs as f32;
        // As thick as the copper really is (to the square root), so a low voltage shows.
        let radius = (size * (0.003 + 0.00025 * a.sqrt())).min(size * 0.05);
        let mat = glow(role_col(c.role));
        for (k, seg) in c.path.windows(2).enumerate() {
            let key = {
                let m = (seg[0] + seg[1]) * 0.5 * 10.0;
                (m.x as i32, m.y as i32, m.z as i32)
            };
            let lane = seen.entry(key).or_insert(0);
            let side = Vec3::new(1.0, 0.0, 1.0).normalize() * (*lane as f32) * radius * 1.6;
            *lane += 1;
            let (a0, b0) = (seg[0] + side + up, seg[1] + side + up);
            let d = b0 - a0;
            let len = d.length();
            if len < 1e-3 {
                continue;
            }
            let mut mr = MeshRenderer::new(
                Shape::Cylinder {
                    radius,
                    height: len,
                    segments: 10,
                },
                mat,
            );
            mr.cast_shadows = false;
            commands.spawn((
                Wire,
                Transform::from_translation((a0 + d * 0.5).as_dvec3())
                    .with_rotation(Quat::from_rotation_arc(Vec3::Y, d / len)),
                mr,
            ));
            if k == 0 {
                // The part's end: a bead.
                let mut mr = MeshRenderer::new(
                    Shape::Sphere {
                        radius: radius * 2.2,
                        segments: 12,
                    },
                    mat,
                );
                mr.cast_shadows = false;
                commands.spawn((Wire, Transform::from_translation(a0.as_dvec3()), mr));
            }
        }
    }
    // The bus itself.
    let mut mr = MeshRenderer::new(
        Shape::Sphere {
            radius: size * 0.022,
            segments: 20,
        },
        glow(0xffffff),
    );
    mr.cast_shadows = false;
    commands.spawn((
        Wire,
        Transform::from_translation((n.hub_at + up).as_dvec3()),
        mr,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_power_tab_reads_the_station_and_the_car() {
        for name in ["orbital_station", "coupe", "prop_plane"] {
            let ed = Editor::new(name);
            let n = net(&ed);
            assert!(!n.cables.is_empty(), "{name}");
            let els = section(&ed);
            assert!(els.len() > 8, "{name}: {} items", els.len());
        }
        let ed = Editor::new("orbital_station");
        let g = grouped(&net(&ed).cables);
        assert!(g.iter().any(|(c, k)| c.role == Role::Source && *k == 4));
    }
}
