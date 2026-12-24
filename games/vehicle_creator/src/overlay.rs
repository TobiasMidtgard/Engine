//! What the editor draws over the view: the move, turn and size handles, the attach points
//! a held part can go on, the outline of what is selected and under the cursor, and the
//! numbers of a drag. All of it is drawn by the UI on top of the picture, so it keeps its
//! size on the screen and is never hidden inside the craft.

use engine::prelude::*;
use engine_ui::draw::DrawCtx;
use engine_ui::{Color, El};
use engine_vehicles::craft::Placed;

use crate::cam::Lens;
use crate::editor::Editor;
use crate::tools::{self, AXIS_HEX, Drag, Handle, Hulls, Rig, SQUARE, Tool, Tools, VIEW_RING};

/// The view the last frame drew, for the painter.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Seen(pub Option<Lens>);

/// Remember the camera's lens after it moved.
pub fn look(
    cams: Query<(&Transform, &Camera), With<crate::hangar::Orbit>>,
    window: Res<engine::core::window::Window>,
    editor: Res<Editor>,
    mut seen: ResMut<Seen>,
) {
    seen.0 = cams
        .single()
        .ok()
        .map(|(t, c)| Lens::of(t, c, &window, editor.lift));
}

/// The node it is painted in: the whole screen, under the panels, never in the way of the
/// mouse.
pub fn node() -> El {
    El::new()
        .paint("vc.overlay")
        .pick_ignore()
        .with_style(|s| s.fill_parent())
}

const SELECT: u32 = 0x5fe1ff;
const ALSO: u32 = 0xffc04f;
const OPEN: u32 = 0x5cf2a0;
const LOOSE: u32 = 0xff6f61;

fn col(hex: u32, a: f32) -> Color {
    Color::hex(hex).with_alpha(a)
}

pub fn paint(world: &mut World, _node: Entity, ctx: &mut DrawCtx) {
    if world
        .get_resource::<crate::flight::Flight>()
        .is_none_or(|f| f.active())
    {
        return;
    }
    let Some(lens) = world.get_resource::<Seen>().and_then(|s| s.0) else {
        return;
    };
    if !world.contains_resource::<Editor>() || !world.contains_resource::<Tools>() {
        return;
    }
    world.resource_scope(|world, mut tools: Mut<Tools>| {
        // The drawn surfaces are worked out as they are asked for.
        let mut hulls = std::mem::take(&mut tools.hulls);
        draw(world.resource::<Editor>(), &tools, &mut hulls, &lens, ctx);
        tools.hulls = hulls;
    });
}

fn draw(ed: &Editor, tools: &Tools, hulls: &mut Hulls, lens: &Lens, ctx: &mut DrawCtx) {
    if ed.solo() || !ed.show_nodes {
        return;
    }
    let px = ctx.px;
    let scale = ctx.viewport.scale;
    if let Some(h) = &tools.held {
        for at in &h.open {
            if let Some(p) = lens.px(*at) {
                let on = h.spot.as_ref().is_some_and(|s| s.at.distance(*at) < 1e-3);
                node_dot(ctx, p, on, px);
            }
        }
        if let Some(pv) = &h.preview {
            let held: Vec<&Placed> = pv
                .placed
                .iter()
                .filter(|p| pv.ids.contains(&p.source))
                .collect();
            // Green where it fits, red while it hangs on nothing.
            let c = col(if h.spot.is_some() { OPEN } else { LOOSE }, 1.0);
            let loops = outline(ctx, lens, hulls, &held, c, px);
            fill(ctx, &loops, c.with_alpha(0.2), px);
        }
        if h.spot.is_some()
            && let Some(at) = h.spot.as_ref().and_then(|s| lens.px(s.at))
        {
            ctx.glow(at, 26.0 * px, col(OPEN, 0.3), 1.6);
        }
        return;
    }
    let views = ed.wiring || ed.stress || ed.bend || ed.thermal.is_some();
    if !views {
        // What is selected, outlined: the main part, what else is, and what is pointed at.
        let sel = ed.selection();
        let more: Vec<&Placed> = ed
            .placed
            .iter()
            .filter(|p| sel.contains(&p.source) && Some(p.source) != ed.selected)
            .collect();
        outline(ctx, lens, hulls, &more, col(ALSO, 0.9), px);
        if tools.drag.is_none()
            && let Some(id) = tools.hover
            && !sel.contains(&id)
        {
            let on: Vec<&Placed> = ed.placed.iter().filter(|p| p.source == id).collect();
            let c = match ed.brush.filter(|_| ed.painting) {
                Some(slot) => col(ed.design.livery.slot(slot), 1.0),
                None => col(0xffffff, 0.8),
            };
            outline(ctx, lens, hulls, &on, c, px);
        }
        let main: Vec<&Placed> = ed
            .placed
            .iter()
            .filter(|p| Some(p.source) == ed.selected)
            .collect();
        outline(ctx, lens, hulls, &main, col(SELECT, 1.0), px);
    }
    marking(ctx, lens, ed, tools, scale, px);
    if ed.painting {
        return;
    }
    if let Some(r) = tools::rig(ed, tools, lens, scale) {
        handles(ctx, lens, &r, tools, px);
    }
}

/// The frame and grips of the marking in hand, picked out or under the cursor.
fn marking(ctx: &mut DrawCtx, lens: &Lens, ed: &Editor, tools: &Tools, scale: f32, px: f32) {
    use crate::mark::{self, Grip};
    let edges = |ctx: &mut DrawCtx, c: [Vec2; 4], w: f32, color: Color| {
        for i in 0..4 {
            stroke(ctx, c[i], c[(i + 1) % 4], w * px, color, px);
        }
    };
    let (f, hand) = match &tools.mark {
        Some(h) => {
            let Some(p) = h.on.and_then(|i| ed.placed.get(i)) else {
                return;
            };
            (mark::frame(p, &h.draft), Some(h))
        }
        None if !ed.painting => return,
        None => {
            if let Some(m) = tools.mark_hover.filter(|m| Some(*m) != ed.mark_sel)
                && let Some(p) = ed.placed.iter().find(|p| p.source == m.0)
                && let Some(d) = ed.design.part(m.0).and_then(|p| p.decals.get(m.1))
                && let Some(c) = mark::frame(p, d).corners(lens)
            {
                edges(ctx, c, 1.6, col(0xffffff, 0.8));
            }
            let Some((p, d)) = mark::chosen(ed, lens) else {
                return;
            };
            (mark::frame(p, d), None)
        }
    };
    if f.n.dot(lens.at - f.at) <= 0.0 {
        return;
    }
    // Room round it, so the grips of a small one leave it to be seen.
    let f = f.grown(lens.metres(f.at) * mark::ROOM_PX * scale);
    let (Some(c), Some(sides), Some((top, knob))) =
        (f.corners(lens), f.sides(lens), f.knob(lens, scale))
    else {
        return;
    };
    let new = hand.is_some_and(|h| !h.by_drag());
    let tone = if new { OPEN } else { ALSO };
    edges(ctx, c, 1.8, col(tone, 1.0));
    let lit = |g: Grip| hand.map_or(tools.grip, |h| Some(h.grip)) == Some(g);
    if !new {
        stroke(ctx, top, knob, 1.6 * px, col(tone, 1.0), px);
        let grip = |ctx: &mut DrawCtx, at: Vec2, round: bool, on: bool| {
            let r = if on { 7.5 } else { 5.5 } * px;
            let hex = if on { 0xffffff } else { tone };
            ctx.rect(
                engine_ui::Rect::new(at.x - r, at.y - r, 2.0 * r, 2.0 * r),
                col(hex, 1.0),
                if round { r } else { 2.0 * px },
                1.8 * px,
                col(0x03080c, 0.7),
            );
        };
        for at in c {
            grip(ctx, at, false, lit(Grip::Corner));
        }
        for at in sides {
            grip(ctx, at, true, lit(Grip::Side));
        }
        grip(ctx, knob, true, lit(Grip::Knob));
    }
    if let Some(h) = hand
        && !h.says.is_empty()
    {
        let at = c.iter().fold(Vec2::new(0.0, f32::MAX), |a, p| {
            Vec2::new(a.x + p.x * 0.25, a.y.min(p.y))
        });
        label(ctx, &h.says, at - Vec2::Y * 56.0 * px, px);
    }
}

/// A free attach point: a ring, filled when the held part is on it.
fn node_dot(ctx: &mut DrawCtx, p: Vec2, on: bool, px: f32) {
    let c = col(OPEN, 1.0);
    ctx.glow(p, 18.0 * px, col(OPEN, if on { 0.55 } else { 0.22 }), 1.4);
    ctx.ring(
        p,
        Vec2::splat(if on { 11.0 } else { 7.0 } * px),
        2.2 * px,
        c,
        0.0,
        std::f32::consts::TAU,
        0.0,
    );
    dot(ctx, p, if on { 5.0 } else { 2.4 } * px, c);
}

fn dot(ctx: &mut DrawCtx, p: Vec2, r: f32, c: Color) {
    ctx.rect(
        engine_ui::Rect::new(p.x - r, p.y - r, 2.0 * r, 2.0 * r),
        c,
        r,
        0.0,
        Color::TRANSPARENT,
    );
}

/// The outline of parts as seen: a dark edge under a bright line round all of them together.
fn outline(
    ctx: &mut DrawCtx,
    lens: &Lens,
    hulls: &mut Hulls,
    parts: &[&Placed],
    c: Color,
    px: f32,
) -> Vec<Vec<Vec2>> {
    if parts.is_empty() {
        return Vec::new();
    }
    let mut tris = Vec::new();
    for p in parts {
        for t in hulls.of(p).tris.iter() {
            if let [Some(a), Some(b), Some(d)] = t.map(|v| lens.px(p.to_craft(v))) {
                tris.push([a, b, d]);
            }
        }
    }
    let loops = contour(&tris, 2.0 * px, lens.size);
    for (w, c) in [(5.0, col(0x03080c, 0.35)), (2.4, c)] {
        for l in &loops {
            for (i, a) in l.iter().enumerate() {
                ctx.line(*a, l[(i + 1) % l.len()], w * px, c, 0.0);
            }
        }
    }
    loops
}

/// A tint over the area inside `loops` (holes left clear), row by row.
fn fill(ctx: &mut DrawCtx, loops: &[Vec<Vec2>], c: Color, px: f32) {
    let h = 3.0 * px;
    for (y, x0, x1) in rows(loops, h) {
        ctx.rect(
            engine_ui::Rect::new(x0, y - h * 0.5, x1 - x0, h),
            c,
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
    }
}

/// The spans (middle height, left, right) of rows `h` high inside `loops`.
fn rows(loops: &[Vec<Vec2>], h: f32) -> Vec<(f32, f32, f32)> {
    let mut cuts: std::collections::BTreeMap<i64, Vec<f32>> = Default::default();
    for l in loops {
        for (i, a) in l.iter().enumerate() {
            let b = l[(i + 1) % l.len()];
            let (lo, hi) = (a.y.min(b.y), a.y.max(b.y));
            // Rows whose middle lies in lo..hi.
            let mut k = (lo / h - 0.5).ceil() as i64;
            while (k as f32 + 0.5) * h < hi {
                let y = (k as f32 + 0.5) * h;
                cuts.entry(k)
                    .or_default()
                    .push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
                k += 1;
            }
        }
    }
    let mut out = Vec::new();
    for (k, mut xs) in cuts {
        xs.sort_by(f32::total_cmp);
        for s in xs.as_chunks::<2>().0 {
            out.push(((k as f32 + 0.5) * h, s[0], s[1]));
        }
    }
    out
}

/// The edges of the area `tris` (pixels) cover, as closed smooth lines. Worked out on a grid
/// of `cell` pixels, coarser for something large.
fn contour(tris: &[[Vec2; 3]], cell: f32, size: Vec2) -> Vec<Vec<Vec2>> {
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for v in tris.iter().flatten() {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    let edge = Vec2::splat(40.0);
    let (lo, hi) = (lo.max(-edge), hi.min(size + edge));
    if tris.is_empty() || lo.x >= hi.x || lo.y >= hi.y {
        return Vec::new();
    }
    let cell = cell.max((hi - lo).max_element() / 640.0);
    let o = lo - Vec2::splat(cell * 2.0);
    let (w, h) = (
        ((hi.x - lo.x) / cell).ceil() as usize + 5,
        ((hi.y - lo.y) / cell).ceil() as usize + 5,
    );
    let mut on = vec![false; w * h];
    let mut mark = |x: f32, y: f32| {
        if x >= 1.0 && y >= 1.0 && x < (w - 1) as f32 && y < (h - 1) as f32 {
            on[y as usize * w + x as usize] = true;
        }
    };
    for t in tris {
        let [a, b, c] = t.map(|v| (v - o) / cell);
        let (mn, mx) = (a.min(b).min(c), a.max(b).max(c));
        if mx.x < 0.0 || mx.y < 0.0 || mn.x > w as f32 || mn.y > h as f32 {
            continue;
        }
        for v in [a, b, c] {
            mark(v.x, v.y);
        }
        // Rows of it through the middle of the cells.
        let (y0, y1) = (
            (mn.y - 0.5).ceil().max(0.0) as usize,
            (mx.y - 0.5).floor().min(h as f32) as i64,
        );
        for y in y0 as i64..=y1 {
            let yc = y as f32 + 0.5;
            let (mut x0, mut x1) = (f32::MAX, f32::MIN);
            for (p, q) in [(a, b), (b, c), (c, a)] {
                if (p.y <= yc) != (q.y <= yc) {
                    let x = p.x + (q.x - p.x) * (yc - p.y) / (q.y - p.y);
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                }
            }
            if x0 > x1 {
                continue;
            }
            // Slivers thinner than a cell still count.
            let (x0, x1) = (x0.max(0.0), x1.min(w as f32));
            let mut x = x0;
            while x < x1 {
                mark(x, yc);
                x += 1.0;
            }
            mark(x1, yc);
        }
    }
    // Walk round the filled cells, them on the left.
    let filled = |x: i64, y: i64| {
        x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && on[y as usize * w + x as usize]
    };
    let mut next: std::collections::HashMap<(i64, i64), Vec<(i64, i64)>> = Default::default();
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            if !filled(x, y) {
                continue;
            }
            for (dx, dy, from, to) in [
                (0, -1, (x + 1, y), (x, y)),
                (-1, 0, (x, y), (x, y + 1)),
                (0, 1, (x, y + 1), (x + 1, y + 1)),
                (1, 0, (x + 1, y + 1), (x + 1, y)),
            ] {
                if !filled(x + dx, y + dy) {
                    next.entry(from).or_default().push(to);
                }
            }
        }
    }
    let mut starts: Vec<(i64, i64)> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut out = Vec::new();
    for s in starts {
        let mut at = s;
        let mut l: Vec<Vec2> = Vec::new();
        while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
            // The middle of each step, so stairs become slopes.
            l.push(Vec2::new((at.0 + to.0) as f32, (at.1 + to.1) as f32) * 0.5);
            at = to;
            if at == s {
                break;
            }
        }
        // Specks and pinholes say nothing.
        if l.len() < 14 {
            continue;
        }
        for _ in 0..3 {
            let n = l.len();
            l = (0..n)
                .map(|i| (l[(i + n - 1) % n] + l[i] * 2.0 + l[(i + 1) % n]) * 0.25)
                .collect();
        }
        out.push(l.iter().step_by(2).map(|p| o + *p * cell).collect());
    }
    out
}

/// A line with a dark edge, so it shows over any paint.
fn stroke(ctx: &mut DrawCtx, a: Vec2, b: Vec2, w: f32, c: Color, px: f32) {
    ctx.line(a, b, w + 2.4 * px, col(0x03080c, 0.45 * c.a), 0.0);
    ctx.line(a, b, w, c, 0.0);
}

/// An arrow's head at `tip`, pointing along `dir`.
fn head(ctx: &mut DrawCtx, tip: Vec2, dir: Vec2, r: f32, c: Color) {
    let d = dir.normalize_or(Vec2::Y);
    let n = Vec2::new(-d.y, d.x);
    // Lines across it from its base to its point fill it.
    let steps = 9;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let at = tip - d * r * 2.0 * (1.0 - t);
        let half = r * 0.92 * (1.0 - t).max(0.05);
        ctx.line(at - n * half, at + n * half, r * 0.34, c, 0.0);
    }
}

fn axis_color(k: usize, hot: bool) -> Color {
    let c = Color::hex(AXIS_HEX[k]);
    if hot {
        c.lerp(Color::hex(0xffffff), 0.55)
    } else {
        c
    }
}

fn handles(ctx: &mut DrawCtx, lens: &Lens, r: &Rig, tools: &Tools, px: f32) {
    let Some(c) = lens.px(r.pivot) else {
        return;
    };
    let drag = tools.drag.as_ref();
    let tool = drag.map_or(tools.tool, |d| d.tool);
    let lit = |h: Handle| match drag {
        Some(d) => d.handle == h,
        None => tools.hot == Some(h),
    };
    // While one handle is dragged the others step back.
    let shown = |h: Handle| drag.is_none_or(|d| d.handle == h);
    let arm = 104.0 * r.m;
    if let Some(d) = drag {
        guide(ctx, lens, d, r, px);
    }
    match tool {
        Tool::Move => {
            for k in 0..3 {
                let h = Handle::Plane(k);
                if shown(h) && !tools::edge_on(r, k, lens) {
                    let (a, b) = (r.axes[(k + 1) % 3], r.axes[(k + 2) % 3]);
                    square(
                        ctx,
                        lens,
                        r.pivot,
                        a,
                        b,
                        arm,
                        axis_color(k, lit(h)),
                        lit(h),
                        px,
                    );
                }
            }
            // The far arrows first.
            let mut order = [0usize, 1, 2];
            order.sort_by(|a, b| {
                let f = lens.forward();
                r.axes[*b].dot(f).total_cmp(&r.axes[*a].dot(f))
            });
            for k in order {
                let h = Handle::Axis(k);
                if !shown(h) || tools::end_on(r, k, lens) {
                    continue;
                }
                let (Some(a), Some(b)) = (
                    lens.px(r.pivot + r.axes[k] * arm * 0.13),
                    lens.px(r.pivot + r.axes[k] * arm),
                ) else {
                    continue;
                };
                let color = axis_color(k, lit(h));
                stroke(ctx, a, b, if lit(h) { 5.0 } else { 3.6 } * px, color, px);
                let d = b - a;
                head(
                    ctx,
                    b + d.normalize_or_zero() * 12.0 * px,
                    d,
                    8.5 * px,
                    color,
                );
            }
            let h = Handle::Free;
            if shown(h) {
                let c1 = if lit(h) { 1.0 } else { 0.85 };
                dot(ctx, c, 6.5 * px, col(0x03080c, 0.5));
                dot(ctx, c, 5.0 * px, col(0xffffff, c1));
                ctx.ring(
                    c,
                    Vec2::splat(11.0 * px),
                    1.8 * px,
                    col(0xffffff, c1),
                    0.0,
                    std::f32::consts::TAU,
                    0.0,
                );
            }
        }
        Tool::Turn => {
            let h = Handle::ViewRing;
            if shown(h) {
                ctx.ring(
                    c,
                    Vec2::splat(104.0 * VIEW_RING * px),
                    if lit(h) { 3.4 } else { 1.8 } * px,
                    col(0xffffff, if lit(h) { 1.0 } else { 0.4 }),
                    0.0,
                    std::f32::consts::TAU,
                    0.0,
                );
            }
            for k in 0..3 {
                let h = Handle::Ring(k);
                if !shown(h) {
                    continue;
                }
                let color = axis_color(k, lit(h));
                let pts = tools::ring_points(r, k, lens);
                for w in pts.windows(2) {
                    let (Some(a), Some(b)) = (lens.px(w[0].0), lens.px(w[1].0)) else {
                        continue;
                    };
                    if w[0].1 && w[1].1 {
                        ctx.line(a, b, if lit(h) { 5.2 } else { 3.6 } * px, color, 0.0);
                    } else {
                        ctx.line(a, b, 1.4 * px, color.fade(0.28), 0.0);
                    }
                }
            }
            dot(ctx, c, 4.0 * px, col(0xffffff, 0.9));
        }
        Tool::Size => {
            for (k, side, at) in &r.faces {
                let h = Handle::Face(*k, *side);
                if !shown(h) {
                    continue;
                }
                let Some(p) = lens.px(*at) else { continue };
                let color = axis_color(*k, lit(h));
                let s = if lit(h) { 9.0 } else { 7.0 } * px;
                ctx.line(c, p, 1.6 * px, color.fade(0.45), 6.0 * px);
                let r = engine_ui::Rect::new(p.x - s, p.y - s, 2.0 * s, 2.0 * s);
                ctx.rect(r, color, 2.5 * px, 2.0 * px, col(0x03080c, 0.6));
            }
            let h = Handle::All;
            if shown(h) {
                let s = if lit(h) { 8.5 } else { 7.0 } * px;
                let r = engine_ui::Rect::new(c.x - s, c.y - s, 2.0 * s, 2.0 * s);
                ctx.rect(
                    r,
                    col(0xffffff, 0.95),
                    2.5 * px,
                    2.0 * px,
                    col(0x03080c, 0.6),
                );
            }
        }
        _ => {}
    }
    if let Some(d) = drag {
        says(ctx, c, d, px);
    }
}

/// A two-axis square, seen in its own plane.
#[allow(clippy::too_many_arguments)]
fn square(
    ctx: &mut DrawCtx,
    lens: &Lens,
    o: Vec3,
    a: Vec3,
    b: Vec3,
    arm: f32,
    c: Color,
    lit: bool,
    px: f32,
) {
    let mid = o + (a + b) * arm * SQUARE;
    let s = arm * 0.1;
    let q = [
        mid - a * s - b * s,
        mid + a * s - b * s,
        mid + a * s + b * s,
        mid - a * s + b * s,
    ]
    .map(|p| lens.px(p));
    let [Some(p0), Some(p1), Some(p2), Some(p3)] = q else {
        return;
    };
    // Filled by lines side by side, thick enough to meet.
    let n = 12;
    let w = (p0.distance(p3).max(p1.distance(p2)) / n as f32 * 1.7).max(1.0);
    for i in 0..n {
        let t = (i as f32 + 0.5) / n as f32;
        ctx.line(
            p0.lerp(p3, t),
            p1.lerp(p2, t),
            w,
            c.lerp(col(0x0a1218, 1.0), if lit { 0.0 } else { 0.35 }),
            0.0,
        );
    }
    for (u, v) in [(p0, p1), (p1, p2), (p2, p3), (p3, p0)] {
        ctx.line(u, v, 1.8 * px, c, 0.0);
    }
}

/// What a drag runs along: the axis through the whole view, or the angle swept.
fn guide(ctx: &mut DrawCtx, lens: &Lens, d: &Drag, r: &Rig, px: f32) {
    let long = |ctx: &mut DrawCtx, k: usize| {
        let a = d.axes[k].normalize_or(Vec3::Y);
        let reach = lens.metres(d.pivot) * 3000.0;
        let ends = [-1.0f32, 1.0].map(|s| {
            // Pulled in until it is in front of the camera.
            let mut l = reach;
            for _ in 0..12 {
                if let Some(p) = lens.px(d.pivot + a * s * l) {
                    return Some(p);
                }
                l *= 0.5;
            }
            None
        });
        if let [Some(a), Some(b)] = ends {
            ctx.line(a, b, 1.5 * px, axis_color(k, false).fade(0.7), 0.0);
        }
    };
    match d.handle {
        Handle::Axis(k) => {
            long(ctx, k);
            if let Some(p) = lens.px(d.pivot) {
                // Where it came from.
                ctx.ring(
                    p,
                    Vec2::splat(6.0 * px),
                    1.6 * px,
                    col(0xffffff, 0.7),
                    0.0,
                    std::f32::consts::TAU,
                    0.0,
                );
            }
        }
        Handle::Plane(k) => {
            long(ctx, (k + 1) % 3);
            long(ctx, (k + 2) % 3);
        }
        Handle::Ring(_) | Handle::ViewRing => {
            let axis = match d.handle {
                Handle::Ring(k) => d.axes[k].normalize_or(Vec3::Y),
                _ => -lens.forward(),
            };
            let u = axis.any_orthonormal_vector();
            let k = if matches!(d.handle, Handle::ViewRing) {
                VIEW_RING
            } else {
                1.0
            };
            let rad = 104.0 * r.m * k;
            let at = |deg: f32| {
                lens.px(d.pivot + Quat::from_axis_angle(axis, deg.to_radians()) * u * rad)
            };
            let Some(c) = lens.px(d.pivot) else { return };
            let n = (d.amount.abs() / 3.0).ceil().clamp(1.0, 120.0) as usize;
            for i in 0..=n {
                if let Some(p) = at(d.amount * i as f32 / n as f32) {
                    let end = i == 0 || i == n;
                    ctx.line(
                        c,
                        p,
                        if end { 2.2 } else { 1.4 } * px,
                        col(0xffffff, if end { 0.95 } else { 0.16 }),
                        0.0,
                    );
                }
            }
        }
        _ => {}
    }
}

/// The drag's amount, and what has been typed, above the handles.
fn says(ctx: &mut DrawCtx, c: Vec2, d: &Drag, px: f32) {
    let text = if d.typed.is_empty() {
        d.says.clone()
    } else {
        format!("{}  [{}]", d.says, d.typed)
    };
    if text.is_empty() {
        return;
    }
    label(ctx, &text, Vec2::new(c.x, c.y - 156.0 * px), px);
}

/// Words in a small dark box centred on `at`.
fn label(ctx: &mut DrawCtx, text: &str, at: Vec2, px: f32) {
    let size = 19.0 * px;
    let w = text.chars().count() as f32 * size * 0.6 + 26.0 * px;
    let r = engine_ui::Rect::new(at.x - w * 0.5, at.y - 17.0 * px, w, 34.0 * px);
    ctx.rect(r, col(0x061019, 0.88), 7.0 * px, 1.4 * px, col(SELECT, 0.6));
    ctx.text(text, 19.0, 600, col(0xeafcff, 1.0), at, Vec2::splat(0.5));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two triangles make one square with one outline round it; a hole gets its own.
    /// The tint fills a ring's body and leaves its hole clear.
    #[test]
    fn the_tint_leaves_holes_clear() {
        let square = |r: f32| {
            vec![
                Vec2::new(-r, -r),
                Vec2::new(r, -r),
                Vec2::new(r, r),
                Vec2::new(-r, r),
            ]
        };
        let spans = rows(&[square(30.0), square(12.0)], 3.0);
        let area: f32 = spans.iter().map(|(_, a, b)| (b - a) * 3.0).sum();
        assert!((area - (3600.0 - 576.0)).abs() < 1.0, "{area}");
        assert!(spans.iter().all(|(y, a, b)| y.abs() > 12.0 || a * b > 0.0));
    }

    #[test]
    fn an_outline_goes_round_what_is_covered() {
        let v = |x: f32, y: f32| Vec2::new(x, y);
        let quad = |x0: f32, y0: f32, x1: f32, y1: f32| {
            [
                [v(x0, y0), v(x1, y0), v(x1, y1)],
                [v(x0, y0), v(x1, y1), v(x0, y1)],
            ]
        };
        let size = v(800.0, 600.0);
        let one = contour(&quad(100.0, 100.0, 300.0, 260.0), 2.0, size);
        assert_eq!(one.len(), 1);
        for p in &one[0] {
            let edge = (p.x - 100.0)
                .abs()
                .min((p.x - 300.0).abs())
                .min((p.y - 100.0).abs())
                .min((p.y - 260.0).abs());
            assert!(edge < 5.0, "{p}");
        }
        let frame: Vec<[Vec2; 3]> = [
            quad(100.0, 100.0, 300.0, 140.0),
            quad(100.0, 220.0, 300.0, 260.0),
            quad(100.0, 100.0, 140.0, 260.0),
            quad(260.0, 100.0, 300.0, 260.0),
        ]
        .concat();
        assert_eq!(contour(&frame, 2.0, size).len(), 2);
        assert!(contour(&quad(-500.0, 0.0, -400.0, 90.0), 2.0, size).is_empty());
    }
}
