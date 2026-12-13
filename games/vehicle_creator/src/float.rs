//! The Float tab: how the craft sits in the water and whether it comes back upright
//! ([`engine_vehicles::craft::hydrostatics`]). A cross-section seen from astern shows it
//! heeled with its waterline, centre of mass G, centre of buoyancy B and the righting arm
//! between them; a chart shows the righting arm from upright to upside down against a beam
//! gale's heeling arm.

use std::sync::{Arc, Mutex};

use engine::prelude::*;
use engine_ui::draw::DrawCtx;
use engine_ui::node::Rect;
use engine_ui::style::Val;
use engine_ui::{Color, El};
use engine_vehicles::craft::PartKind;
use engine_vehicles::craft::hydrostatics::{Body, GALE_MS, SEA_WATER, Section, Stability};

use crate::editor::Editor;
use crate::entry::legend;
use crate::panel::{CreatorUi, chips, heading};
use crate::sections::caption;

const HEELS: [f32; 8] = [0.0, 30.0, 45.0, 60.0, 90.0, 120.0, 150.0, 180.0];
const OK: u32 = 0x2f9e5b;
const WARN: u32 = 0xd98a1b;
const BAD: u32 = 0xc8452c;
const SEA: u32 = 0x1d5a86;
const HULL: u32 = 0xc9ced6;
const WET: u32 = 0x6f8396;
const G_COL: u32 = 0xf2c14e;
const B_COL: u32 = 0x7fd3ff;
const WIND: u32 = 0xe0884a;
const W: f32 = 380.0;
const H: f32 = 250.0;
const CH: f32 = 150.0;

/// The Float tab's choices.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatUi {
    /// Heel shown in the section, °.
    pub heel: f32,
}

impl FloatUi {
    /// `--heel 30`: the heel to start with (shots).
    pub fn from_args() -> Self {
        let arg = |n: &str| std::env::args().skip_while(|a| a != n).nth(1);
        Self {
            heel: arg("--heel")
                .and_then(|a| a.parse().ok())
                .unwrap_or(30.0f32)
                .clamp(0.0, 180.0),
        }
    }
}

/// One float worked out: the stability and the end-on outline.
pub struct Afloat {
    pub stab: Stability,
    pub section: Section,
}

/// The last craft floated, by its build.
static LAST: Mutex<Option<(u64, Arc<Afloat>)>> = Mutex::new(None);

/// The craft floated (worked out once per change of shape, weight or bags, from the design as it is now: the panel
/// is built before the editor rebuilds the craft).
pub fn afloat(ed: &Editor) -> Option<Arc<Afloat>> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    engine_vehicles::craft::tunnel::shape_hash(&ed.design).hash(&mut h);
    for p in &ed.design.parts {
        (p.enabled, &p.material).hash(&mut h);
    }
    let key = h.finish();
    let mut last = LAST.lock().ok()?;
    if let Some((b, a)) = last.as_ref()
        && *b == key
    {
        return Some(a.clone());
    }
    let body = Body::of(&engine_vehicles::craft::resolve(&ed.design), 40_000)?;
    let a = Arc::new(Afloat {
        stab: body.stability(),
        section: body.section.clone(),
    });
    *last = Some((key, a.clone()));
    Some(a)
}

fn tonnes(kg: f32) -> String {
    if kg >= 1_000.0 {
        format!("{:.1} t", kg / 1_000.0)
    } else {
        format!("{kg:.0} kg")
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

/// Its uprighting bags: (any, all inflated).
fn bags(ed: &Editor) -> (bool, bool) {
    let mut any = false;
    let mut all = true;
    for p in &ed.design.parts {
        if p.part == PartKind::Float && p.param("kind") == 1.0 {
            any = true;
            all &= p.enabled;
        }
    }
    (any, all)
}

pub fn section(ed: &Editor, ui: &FloatUi) -> Vec<El> {
    let mut out = Vec::new();
    let Some(a) = afloat(ed) else {
        out.push(caption("Nothing to float yet."));
        return out;
    };
    let s = &a.stab;
    if !s.floats {
        out.push(verdict(
            format!(
                "It sinks: it weighs {} but its closed volume of {:.1} m³ holds up only {} \
                 of sea water. Add floats or lighten it.",
                tonnes(s.mass),
                s.volume,
                tonnes(s.volume * SEA_WATER)
            ),
            BAD,
        ));
        return out;
    }
    let up = s.upright;
    out.push(caption(format!(
        "Floats with its lowest point {:.2} m under{}, displacing {:.1} m³ of sea water ({}). It could carry {:.0}% \
         more before it goes under.",
        up.draft,
        if up.trim_deg.abs() >= 0.5 {
            format!(
                ", {:.1}° {}",
                up.trim_deg.abs(),
                if up.trim_deg > 0.0 {
                    "bow down"
                } else {
                    "bow up"
                }
            )
        } else {
            String::new()
        },
        s.displaced,
        tonnes(s.mass),
        s.reserve * 100.0
    )));

    let (has_bags, inflated) = bags(ed);
    if has_bags {
        out.push(heading("Uprighting bags"));
        out.extend(chips(
            vec![
                ("Stowed".to_string(), "vc.fbags:0".to_string(), !inflated),
                ("Inflated".to_string(), "vc.fbags:1".to_string(), inflated),
            ]
            .into_iter(),
        ));
    }

    out.push(heading("Heeled over, seen from astern"));
    out.extend(chips(HEELS.iter().map(|&h| {
        (
            format!("{h:.0}°"),
            format!("vc.fheel:{h}"),
            (h - ui.heel).abs() < 0.5,
        )
    })));
    out.push(El::new().paint("vc.float_section").with_style(|st| {
        st.size(engine_ui::pct(97.0), Val::Auto)
            .aspect_ratio(W / H)
            .shrink(0.0)
            .margin([4.0, 4.0, 2.0, 4.0])
    }));

    // Upright.
    let gm = s.gm_t;
    out.push(verdict(
        if gm <= 0.0 {
            format!(
                "Unstable upright: its centre of mass sits {:.2} m above the metacentre, so it \
                 falls over to one side.",
                -gm
            )
        } else {
            format!(
                "GM {gm:.2} m: {}{}",
                if gm < 0.15 {
                    "tender, it heels easily"
                } else if gm > 3.0 {
                    "very stiff"
                } else {
                    "stiff upright"
                },
                s.roll_period_s
                    .map_or(String::new(), |p| format!(", it rolls in {p:.1} s."))
            )
        },
        if gm <= 0.0 {
            BAD
        } else if gm < 0.15 {
            WARN
        } else {
            OK
        },
    ));
    // The range.
    let side_rest = s.rests.iter().copied().find(|r| *r > 3.0 && *r < 177.0);
    let (text, tone) = if s.self_righting {
        (
            format!(
                "Comes back upright from any heel, even upside down (the most righting is \
                 {:.2} m at {:.0}°).",
                s.max_gz.1, s.max_gz.0
            ),
            OK,
        )
    } else if let Some(r) = side_rest {
        (
            format!(
                "Comes back from up to {:.0}°, but past that it settles on its side at \
                 {r:.0}° and stays there.",
                s.vanish_deg.unwrap_or(0.0)
            ),
            BAD,
        )
    } else if s.capsized_stable {
        (
            format!(
                "Comes back from up to {:.0}° (the most righting is {:.2} m at {:.0}°). \
                 Past that it turns turtle and floats upside down.",
                s.vanish_deg.unwrap_or(180.0),
                s.max_gz.1,
                s.max_gz.0
            ),
            if s.vanish_deg.unwrap_or(0.0) >= 90.0 {
                WARN
            } else {
                BAD
            },
        )
    } else {
        (
            format!(
                "Comes back from up to {:.0}°.",
                s.vanish_deg.unwrap_or(180.0)
            ),
            WARN,
        )
    };
    out.push(verdict(text, tone));
    // The gale.
    if s.windage_m2 > 0.0 {
        out.push(verdict(
            match s.wind_heel_deg {
                Some(h) if h < 1.0 => format!(
                    "A {:.0} km/h beam gale on its {:.0} m² of side hardly heels it.",
                    GALE_MS * 3.6,
                    s.windage_m2
                ),
                Some(h) => format!(
                    "A {:.0} km/h beam gale on its {:.0} m² of side heels it {h:.0}°.",
                    GALE_MS * 3.6,
                    s.windage_m2
                ),
                None => format!(
                    "A {:.0} km/h beam gale on its {:.0} m² of side lays it over.",
                    GALE_MS * 3.6,
                    s.windage_m2
                ),
            },
            match s.wind_heel_deg {
                Some(h) if h < 15.0 => OK,
                Some(h) if h < 30.0 => WARN,
                _ => BAD,
            },
        ));
    }

    out.push(heading("Righting arm from upright to upside down (m)"));
    out.push(El::new().paint("vc.float_gz").with_style(|st| {
        st.size(engine_ui::pct(97.0), Val::Auto)
            .aspect_ratio(W / CH)
            .shrink(0.0)
            .margin([4.0, 4.0, 2.0, 4.0])
    }));
    out.push(legend(&[
        ("rights it", OK),
        ("turns it over", BAD),
        ("gale heeling arm", WIND),
    ]));
    out.push(caption(format!(
        "From the drawn shape, filled where it is closed, in sea water, free to trim. It \
         assumes nothing floods in. Pitch: GM {:.1} m along its length.",
        s.gm_l
    )));
    out
}

/// Paints the heeled cross-section.
pub fn paint_section(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let Some(ui) = world.get_resource::<CreatorUi>().map(|u| u.float) else {
        return;
    };
    let Some(a) = afloat(world.resource::<Editor>()) else {
        return;
    };
    let s = &a.stab;
    let r = ctx.rect;
    let px = ctx.px;
    ctx.rect(r, Color::hex(0x14171c), 4.0 * px, 0.0, Color::TRANSPARENT);
    if !s.floats || s.curve.is_empty() {
        return;
    }
    let pose = s.pose_at(ui.heel);
    let sec = &a.section;
    // Fit the craft at any heel, centred on G (a little above the middle).
    let reach = sec.reach().max(0.5);
    let scale = (r.h * 0.5).min(r.w * 0.5) / (reach * 1.08);
    let c = Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.48);
    let to_screen = |x: f32, y: f32| Vec2::new(c.x + x * scale, c.y - y * scale);
    let water_screen = to_screen(0.0, pose.water_y).y.clamp(r.y, r.y + r.h);
    // The sea.
    ctx.rect(
        Rect::new(r.x, water_screen, r.w, r.y + r.h - water_screen),
        Color::hex(SEA).with_alpha(0.55),
        0.0,
        0.0,
        Color::TRANSPARENT,
    );
    // The craft, a row at a time: turned back from the world into its own frame.
    let (sn, cs) = pose.heel_deg.to_radians().sin_cos();
    let step = (1.25 * px).max(r.h / 260.0);
    let hull = Color::hex(HULL);
    let wet = Color::hex(WET);
    let mut y = r.y;
    while y < r.y + r.h {
        let wy = (c.y - (y + step * 0.5)) / scale;
        let under = wy < pose.water_y;
        let mut x = r.x;
        let mut run: Option<f32> = None;
        while x <= r.x + r.w {
            let wx = (x + step * 0.5 - c.x) / scale;
            let inside = x < r.x + r.w && sec.at(cs * wx - sn * wy, sn * wx + cs * wy);
            match (inside, run) {
                (true, None) => run = Some(x),
                (false, Some(x0)) => {
                    ctx.rect(
                        Rect::new(x0, y, x - x0, step + 0.3),
                        if under { wet } else { hull },
                        0.0,
                        0.0,
                        Color::TRANSPARENT,
                    );
                    run = None;
                }
                _ => {}
            }
            x += step;
        }
        y += step;
    }
    // The waterline over the hull, so it reads through it.
    ctx.line(
        Vec2::new(r.x, water_screen),
        Vec2::new(r.x + r.w, water_screen),
        1.5 * px,
        Color::hex(0x9fd2f5),
        0.0,
    );
    ctx.text(
        "waterline",
        10.0,
        500,
        Color::hex(0x9fd2f5),
        Vec2::new(r.x + r.w - 6.0 * px, water_screen - 3.0 * px),
        Vec2::new(1.0, 1.0),
    );
    // G, B, their lines of action and the arm between them.
    let g = to_screen(0.0, 0.0);
    let b = to_screen(pose.b.x, pose.b.y);
    let arm = pose.gz;
    let arm_col = Color::hex(if arm >= 0.0 { OK } else { BAD });
    let len = 34.0 * px;
    let arrow = |ctx: &mut DrawCtx, from: Vec2, to: Vec2, col: Color| {
        ctx.line(from, to, 2.0 * px, col, 0.0);
        let d = (to - from).normalize_or_zero();
        let side = Vec2::new(-d.y, d.x);
        for k in [-1.0, 1.0] {
            ctx.line(
                to,
                to - d * 7.0 * px + side * k * 4.5 * px,
                2.0 * px,
                col,
                0.0,
            );
        }
    };
    ctx.line(
        Vec2::new(g.x, r.y + 4.0 * px),
        Vec2::new(g.x, r.y + r.h - 4.0 * px),
        1.0 * px,
        Color::hex(G_COL).with_alpha(0.45),
        5.0 * px,
    );
    ctx.line(
        Vec2::new(b.x, r.y + 4.0 * px),
        Vec2::new(b.x, r.y + r.h - 4.0 * px),
        1.0 * px,
        Color::hex(B_COL).with_alpha(0.45),
        5.0 * px,
    );
    arrow(ctx, g, g + Vec2::new(0.0, len), Color::hex(G_COL));
    arrow(ctx, b, b - Vec2::new(0.0, len), Color::hex(B_COL));
    if (b.x - g.x).abs() > 1.5 * px {
        ctx.line(g, Vec2::new(b.x, g.y), 3.0 * px, arm_col, 0.0);
    }
    for (p, col, name) in [(g, G_COL, "G"), (b, B_COL, "B")] {
        let d = 9.0 * px;
        ctx.rect(
            Rect::new(p.x - d * 0.5, p.y - d * 0.5, d, d),
            Color::hex(col),
            d * 0.5,
            1.5 * px,
            Color::hex(0x14171c),
        );
        let right = if name == "G" { g.x <= b.x } else { b.x < g.x };
        ctx.text(
            name,
            12.0,
            700,
            Color::hex(col),
            p + Vec2::new(if right { -8.0 } else { 8.0 } * px, -6.0 * px),
            Vec2::new(if right { 1.0 } else { 0.0 }, 1.0),
        );
    }
    // What it all means, top left.
    ctx.text(
        &format!(
            "Heeled {:.0}°{}",
            pose.heel_deg,
            if pose.trim_deg.abs() >= 1.0 {
                format!(
                    ", trimmed {:.0}° bow {}",
                    pose.trim_deg.abs(),
                    if pose.trim_deg > 0.0 { "down" } else { "up" }
                )
            } else {
                String::new()
            }
        ),
        12.0,
        600,
        Color::hex(0xe8ebf0),
        Vec2::new(r.x + 8.0 * px, r.y + 8.0 * px),
        Vec2::ZERO,
    );
    ctx.text(
        &if arm.abs() < 0.005 {
            "No arm: it balances here".to_string()
        } else if arm > 0.0 {
            format!("Righting arm {arm:.2} m: it turns back")
        } else {
            format!("Arm {:.2} m the wrong way: it goes over", -arm)
        },
        11.0,
        500,
        arm_col,
        Vec2::new(r.x + 8.0 * px, r.y + 26.0 * px),
        Vec2::ZERO,
    );
}

/// Paints the righting arm curve.
pub fn paint_gz(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let Some(ui) = world.get_resource::<CreatorUi>().map(|u| u.float) else {
        return;
    };
    let Some(a) = afloat(world.resource::<Editor>()) else {
        return;
    };
    let s = &a.stab;
    let r = ctx.rect;
    let px = ctx.px;
    ctx.rect(r, Color::hex(0x14171c), 4.0 * px, 0.0, Color::TRANSPARENT);
    if !s.floats || s.curve.is_empty() {
        return;
    }
    let hi = s
        .curve
        .iter()
        .map(|p| p.gz)
        .fold(s.wind_arm, f32::max)
        .max(0.05);
    let lo = s
        .curve
        .iter()
        .map(|p| p.gz)
        .fold(0.0, f32::min)
        .min(-0.1 * hi);
    let span = (hi - lo) * 1.15;
    let pad = 8.0 * px;
    let inner = Rect::new(
        r.x + pad,
        r.y + pad,
        r.w - 2.0 * pad,
        r.h - 2.0 * pad - 12.0 * px,
    );
    let x_at = |deg: f32| inner.x + deg / 180.0 * inner.w;
    let y_at = |v: f32| inner.y + inner.h * (1.0 - (v - lo + 0.075 * (hi - lo)) / span);
    let grid = Color::hex(0x2a2f38);
    for deg in [0.0, 45.0, 90.0, 135.0, 180.0] {
        ctx.line(
            Vec2::new(x_at(deg), inner.y),
            Vec2::new(x_at(deg), inner.y + inner.h),
            1.0 * px,
            grid,
            0.0,
        );
        ctx.text(
            &format!("{deg:.0}°"),
            10.0,
            500,
            Color::hex(0x8d96a3),
            Vec2::new(x_at(deg), inner.y + inner.h + 2.0 * px),
            Vec2::new(
                if deg == 0.0 {
                    0.0
                } else if deg == 180.0 {
                    1.0
                } else {
                    0.5
                },
                0.0,
            ),
        );
    }
    let zero = y_at(0.0);
    // Area under the curve, a column at a time.
    let cols = (inner.w / (1.5 * px)).max(60.0) as usize;
    let w = inner.w / cols as f32;
    for i in 0..cols {
        let deg = (i as f32 + 0.5) / cols as f32 * 180.0;
        let v = s.gz_at(deg);
        let y = y_at(v);
        let (top, h) = if v >= 0.0 {
            (y, zero - y)
        } else {
            (zero, y - zero)
        };
        ctx.rect(
            Rect::new(inner.x + i as f32 * w, top, w + 0.3, h),
            Color::hex(if v >= 0.0 { OK } else { BAD }).with_alpha(0.35),
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
    }
    ctx.line(
        Vec2::new(inner.x, zero),
        Vec2::new(inner.x + inner.w, zero),
        1.0 * px,
        Color::hex(0x6b7380),
        0.0,
    );
    // The curve, and the gale's heeling arm.
    let mut prev: Option<(Vec2, Vec2)> = None;
    for i in 0..=cols {
        let deg = i as f32 / cols as f32 * 180.0;
        let p = Vec2::new(x_at(deg), y_at(s.gz_at(deg)));
        let q = Vec2::new(x_at(deg), y_at(s.wind_arm_at(deg)));
        if let Some((pp, pq)) = prev {
            ctx.line(pp, p, 2.0 * px, Color::hex(0xe8ebf0), 0.0);
            if s.wind_arm > 0.0 && deg <= 90.0 {
                ctx.line(pq, q, 1.5 * px, Color::hex(WIND), 0.0);
            }
        }
        prev = Some((p, q));
    }
    // The heel shown in the section.
    let x = x_at(ui.heel);
    ctx.line(
        Vec2::new(x, inner.y),
        Vec2::new(x, inner.y + inner.h),
        1.5 * px,
        Color::hex(0xe8ebf0).with_alpha(0.6),
        4.0 * px,
    );
    // Marks: the peak, where it vanishes, and steady heels.
    let (md, mv) = s.max_gz;
    let mark = |ctx: &mut DrawCtx, deg: f32, v: f32, col: u32| {
        let d = 7.0 * px;
        let p = Vec2::new(x_at(deg), y_at(v));
        ctx.rect(
            Rect::new(p.x - d * 0.5, p.y - d * 0.5, d, d),
            Color::hex(col),
            d * 0.5,
            1.0 * px,
            Color::hex(0x14171c),
        );
        p
    };
    let p = mark(ctx, md, mv, OK);
    ctx.text(
        &format!("{mv:.2} m at {md:.0}°"),
        10.0,
        600,
        Color::hex(0xcfe9d8),
        p + Vec2::new(0.0, -6.0 * px),
        Vec2::new(if md > 140.0 { 1.0 } else { 0.5 }, 1.0),
    );
    if let Some(v) = s.vanish_deg {
        let p = mark(ctx, v, 0.0, BAD);
        ctx.text(
            &format!("vanishes {v:.0}°"),
            10.0,
            600,
            Color::hex(0xf0c2b8),
            p + Vec2::new(4.0 * px, 4.0 * px),
            Vec2::new(if v > 140.0 { 1.0 } else { 0.0 }, 0.0),
        );
    }
    for &rest in &s.rests {
        if rest > 3.0 && rest < 177.0 {
            let p = mark(ctx, rest, 0.0, WARN);
            ctx.text(
                &format!("rests {rest:.0}°"),
                10.0,
                600,
                Color::hex(WARN),
                p + Vec2::new(0.0, 6.0 * px),
                Vec2::new(0.5, 0.0),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_float_tab_explains_the_capsule_and_the_boat() {
        for name in ["splashdown_capsule", "speedboat", "floatplane"] {
            let ed = Editor::new(name);
            let a = afloat(&ed).unwrap();
            assert!(a.stab.floats, "{name} sinks");
            assert!(a.section.on.iter().any(|b| *b), "{name}: empty outline");
            let els = section(&ed, &FloatUi { heel: 30.0 });
            assert!(els.len() > 6, "{name}: {} items", els.len());
        }
    }
}
