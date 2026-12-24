//! Markings by hand, in the Paint workspace: take a shape off the shelf and it shows on the
//! craft under the cursor, exactly as it will be painted. Click to leave it there, drag it to
//! move it, pull a corner to size it, a side to stretch it and the knob over it to turn it.
//!
//! While one is moved it is taken out of the design and drawn by itself, so the part under it
//! is not drawn anew every frame.

use std::sync::Arc;

use engine::prelude::*;
use engine_vehicles::craft::mesh::{self, decal};
use engine_vehicles::craft::{self, CraftDesign, Decal, Placed};

use crate::cam::Lens;
use crate::editor::Editor;
use crate::tools::{Tools, snap_to};

/// How near a grip the cursor must be, logical pixels.
const GRIP_PX: f32 = 11.0;
/// How far over a marking its turning knob stands.
pub const KNOB_PX: f32 = 30.0;
/// Room left between a marking and the frame its grips stand on.
pub const ROOM_PX: f32 = 7.0;

/// Something of a marking to pull.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    /// The marking itself: it goes where the cursor goes.
    Body,
    /// A corner: its size.
    Corner,
    /// The middle of a side: its width alone.
    Side,
    /// The knob over it.
    Knob,
}

/// A marking in hand.
#[derive(Debug, Clone)]
pub struct Hand {
    pub grip: Grip,
    /// The marking as it shows now.
    pub draft: Decal,
    /// Index of the placed part it shows on.
    pub on: Option<usize>,
    /// It was on the craft: the part, its place in that part's list, and the design with it.
    from: Option<(u32, usize, CraftDesign)>,
    /// Straight off the shelf: it takes a size that suits where it goes.
    pub fresh: bool,
    /// Where the pull began, and the marking then.
    start: (Vec2, Decal),
    /// Where on the marking it was taken hold of, from its middle (pixels).
    offset: Vec2,
    /// It has been moved since it was taken hold of (a click alone changes nothing).
    moved: bool,
    /// Which way up it was, craft frame (one off the craft keeps it).
    up: Option<Vec3>,
    /// What it says over it.
    pub says: String,
}

impl Hand {
    /// Let go of the button to put it down (else a click does).
    pub fn by_drag(&self) -> bool {
        self.from.is_some()
    }
}

/// How a marking lies on a part: craft frame.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub at: Vec3,
    /// To its right, up it, and out of the skin.
    pub u: Vec3,
    pub v: Vec3,
    pub n: Vec3,
    /// Half its width and height, m.
    pub half: Vec2,
}

pub fn frame(p: &Placed, d: &Decal) -> Frame {
    let n = p.dir_to_craft(Vec3::from(d.normal)).normalize_or(Vec3::Z);
    let up = p.dir_to_craft(Vec3::from(d.up));
    let v = (up - n * up.dot(n)).normalize_or(n.any_orthonormal_vector());
    let u = (-n).cross(v);
    let turn = Quat::from_axis_angle(n, d.turn.to_radians());
    Frame {
        at: p.to_craft(Vec3::from(d.at)),
        u: turn * u,
        v: turn * v,
        n,
        half: decal::half(d),
    }
}

impl Frame {
    /// With `m` metres more on every side.
    pub fn grown(self, m: f32) -> Frame {
        Frame {
            half: self.half + Vec2::splat(m),
            ..self
        }
    }

    pub fn point(&self, x: f32, y: f32) -> Vec3 {
        self.at + self.u * self.half.x * x + self.v * self.half.y * y
    }

    /// Its corners on the screen, going round from the top left.
    pub fn corners(&self, lens: &Lens) -> Option<[Vec2; 4]> {
        let mut out = [Vec2::ZERO; 4];
        for (o, (x, y)) in out
            .iter_mut()
            .zip([(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)])
        {
            *o = lens.px(self.point(x, y))?;
        }
        Some(out)
    }

    pub fn sides(&self, lens: &Lens) -> Option<[Vec2; 2]> {
        Some([
            lens.px(self.point(1.0, 0.0))?,
            lens.px(self.point(-1.0, 0.0))?,
        ])
    }

    /// The knob: over the middle of its top edge.
    pub fn knob(&self, lens: &Lens, scale: f32) -> Option<(Vec2, Vec2)> {
        let top = lens.px(self.point(0.0, 1.0))?;
        let mid = lens.px(self.at)?;
        let up = lens.px(self.at + self.v * lens.metres(self.at) * 50.0)? - mid;
        let up = up.normalize_or(Vec2::NEG_Y);
        Some((top, top + up * KNOB_PX * scale))
    }

    /// Is a point of the skin under it?
    fn covers(&self, p: Vec3) -> bool {
        let d = p - self.at;
        d.dot(self.u).abs() <= self.half.x
            && d.dot(self.v).abs() <= self.half.y
            && d.dot(self.n).abs() <= self.half.max_element() * 1.3 + 0.1
    }
}

/// The marking being edited: the copy of its part nearest the camera, and it.
pub fn chosen<'a>(ed: &'a Editor, lens: &Lens) -> Option<(&'a Placed, &'a Decal)> {
    let (id, i) = ed.mark_sel?;
    let d = ed.design.part(id)?.decals.get(i)?;
    let seen = |p: &Placed| {
        let f = frame(p, d);
        // The side it is read from, before the nearer one.
        let faces = f.n.dot(lens.at - f.at) > 0.0;
        (!faces, f.at.distance(lens.at))
    };
    let p = ed.placed.iter().filter(|p| p.source == id).min_by(|a, b| {
        let (a, b) = (seen(a), seen(b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    })?;
    Some((p, d))
}

/// The grip of the marking being edited under the cursor.
pub fn grip_at(ed: &Editor, lens: &Lens, px: Vec2, scale: f32) -> Option<Grip> {
    let (p, d) = chosen(ed, lens)?;
    let f = frame(p, d);
    if f.n.dot(lens.at - f.at) <= 0.0 {
        return None;
    }
    let f = f.grown(lens.metres(f.at) * ROOM_PX * scale);
    let near = |at: Vec2| at.distance(px) < GRIP_PX * scale;
    if f.knob(lens, scale).is_some_and(|k| near(k.1)) {
        return Some(Grip::Knob);
    }
    if f.corners(lens).is_some_and(|c| c.into_iter().any(near)) {
        return Some(Grip::Corner);
    }
    if f.sides(lens).is_some_and(|c| c.into_iter().any(near)) {
        return Some(Grip::Side);
    }
    None
}

/// The marking at a point of placed part `i`'s skin: the last one stuck there.
pub fn mark_at(ed: &Editor, i: usize, at: Vec3) -> Option<(u32, usize)> {
    let p = ed.placed.get(i)?;
    let ds = &ed.design.part(p.source)?.decals;
    let k = ds.iter().rposition(|d| frame(p, d).covers(at))?;
    Some((p.source, k))
}

/// Take a new one in hand: shape `k` off the shelf, or another like the last.
pub fn take(ed: &mut Editor, tools: &mut Tools, k: Option<u8>) {
    put_back(ed, tools);
    ed.mark_sel = None;
    if let Some(k) = k {
        ed.mark.shape = k.min(craft::DECALS.len() as u8 - 1);
        ed.mark.stretch = 1.0;
        ed.mark.turn = 0.0;
        // Two colours that show against each other.
        if ed.mark.color2 == ed.mark.color {
            ed.mark.color2 = if ed.mark.color == craft::DECAL_SECONDARY {
                craft::DECAL_ACCENT
            } else {
                craft::DECAL_SECONDARY
            };
        }
    }
    ed.brush = None;
    tools.mark = Some(Hand {
        grip: Grip::Body,
        draft: ed.mark.clone(),
        on: None,
        from: None,
        fresh: k.is_some(),
        start: (Vec2::ZERO, ed.mark.clone()),
        offset: Vec2::ZERO,
        moved: true,
        up: None,
        says: String::new(),
    });
    ed.note = "Click the craft where it goes. Q and E turn it, W and S size it.".into();
}

/// Take hold of the marking being edited by `grip`.
pub fn grab(ed: &mut Editor, tools: &mut Tools, lens: &Lens, grip: Grip, px: Vec2) {
    let Some((id, i)) = ed.mark_sel else { return };
    let Some((p, d)) = chosen(ed, lens) else {
        return;
    };
    let (d, on) = (
        d.clone(),
        ed.placed
            .iter()
            .position(|q| q.source == p.source && q.copy == p.copy),
    );
    let mid = lens.px(frame(p, &d).at).unwrap_or(px);
    let up = p.dir_to_craft(Vec3::from(d.up));
    let before = ed.design.clone();
    ed.live(|c| {
        if let Some(p) = c.part_mut(id) {
            p.decals.remove(i);
        }
    });
    tools.mark = Some(Hand {
        grip,
        draft: d.clone(),
        on,
        from: Some((id, i, before)),
        fresh: false,
        start: (px, d),
        offset: px - mid,
        moved: false,
        up: Some(up),
        says: String::new(),
    });
}

/// The skin of a placed part, kept while the cursor stays on parts of its shape.
fn skin(tools: &mut Tools, p: &Placed) -> Arc<Mesh> {
    let key = (p.kind as u32, p.params.hash());
    match &tools.skin {
        Some((k, m)) if *k == key => m.clone(),
        _ => {
            let m = Arc::new(decal::skin_of(p.kind, &p.params));
            tools.skin = Some((key, m.clone()));
            m
        }
    }
}

/// Which way up a marking goes on a skin facing `n`: along the craft's own axis nearest to
/// what is up on the screen, so lettering stands straight however the view is tilted.
fn upright(n: Vec3, screen_up: Vec3) -> Vec3 {
    let flat = |v: Vec3| v - n * v.dot(n);
    let want = flat(screen_up).normalize_or(Vec3::Y);
    [Vec3::X, Vec3::Y, Vec3::Z]
        .into_iter()
        .flat_map(|a| [a, -a])
        .filter(|a| flat(*a).length() > 0.5)
        .max_by(|a, b| {
            let k = |a: &Vec3| flat(*a).normalize_or_zero().dot(want);
            k(a).total_cmp(&k(b))
        })
        .unwrap_or(Vec3::Y)
}

/// A height that suits a marking of `half` proportions on a part `ext` across and up.
fn suited(d: &Decal, across: f32, up: f32, middling: f32) -> f32 {
    let wide = {
        let h = decal::half(d);
        h.x / h.y
    };
    let s = (0.4 * up.min(middling)).min(0.7 * across / wide);
    let step = if s < 0.5 { 0.02 } else { 0.1 };
    snap_to(s, step).clamp(0.05, 20.0)
}

/// Follow the cursor with the marking in hand. `free` leaves its turn unsnapped.
pub fn carry(ed: &mut Editor, tools: &mut Tools, lens: &Lens, px: Vec2, over_ui: bool, free: bool) {
    let Some(mut h) = tools.mark.take() else {
        return;
    };
    let snapping = tools.snapping != free;
    h.moved |= px.distance(h.start.0) > lens.size.y / 300.0;
    if !h.moved {
        tools.mark = Some(h);
        return;
    }
    match h.grip {
        Grip::Body => {
            if h.from.is_none() {
                // Its words and colours come from the panel.
                h.draft = Decal {
                    at: h.draft.at,
                    normal: h.draft.normal,
                    up: h.draft.up,
                    ..ed.mark.clone()
                };
            }
            h.on = None;
            let (o, d) = lens.ray(px - h.offset);
            if !over_ui && let Some(hit) = tools.hulls.cast(&ed.placed, o, d, |_| false) {
                let p = ed.placed[hit.placed].clone();
                let n = hit.normal;
                let up =
                    h.up.filter(|u| (*u - n * u.dot(n)).length() > 0.4)
                        .unwrap_or_else(|| upright(n, lens.turn * Vec3::Y));
                if h.fresh {
                    let (lo, hi) = p.craft_bounds();
                    let e = hi - lo;
                    let u = hit.normal.cross(up).normalize_or(Vec3::X).abs();
                    let mut by = e.to_array();
                    by.sort_by(f32::total_cmp);
                    let (across, along) = (u.dot(e), up.abs().dot(e));
                    // Words run up something tall and thin, as they do on a rocket.
                    let tall = h.draft.shape == 0 && along > 2.2 * across;
                    h.draft.turn = if tall { 90.0 } else { 0.0 };
                    h.draft.size = if tall {
                        suited(&h.draft, along * 0.6, across, by[1])
                    } else {
                        suited(&h.draft, across, along, by[1])
                    };
                    (ed.mark.size, ed.mark.turn) = (h.draft.size, h.draft.turn);
                }
                let skin = skin(tools, &p);
                let (lo, ld) = (p.to_local(o), p.to_local(o + d) - p.to_local(o));
                let lu = p.to_local(p.position + up) - p.to_local(p.position);
                if let Some(dc) = decal::place_on(&skin, lo, ld, lu, &h.draft) {
                    h.draft = dc;
                    h.on = Some(hit.placed);
                }
            }
            h.says = if h.fresh || h.on.is_none() {
                String::new()
            } else {
                format!("{:.2} m tall", h.draft.size)
            };
        }
        grip => {
            let Some(p) = h.on.and_then(|i| ed.placed.get(i)) else {
                tools.mark = Some(h);
                return;
            };
            let f = frame(p, &h.start.1);
            let Some(c) = lens.px(f.at) else {
                tools.mark = Some(h);
                return;
            };
            let from = h.start.0;
            match grip {
                Grip::Corner => {
                    let k = (px - c).length() / (from - c).length().max(1.0);
                    let s = h.start.1.size * k;
                    let step = if s < 0.5 { 0.01 } else { 0.05 };
                    h.draft.size = if snapping { snap_to(s, step) } else { s }.clamp(0.05, 20.0);
                    h.says = format!("{:.2} m tall", h.draft.size);
                }
                Grip::Side => {
                    let along = (from - c).normalize_or(Vec2::X);
                    let k = (px - c).dot(along) / (from - c).length().max(1.0);
                    let s = h.start.1.stretch * k;
                    h.draft.stretch = if snapping { snap_to(s, 0.05) } else { s }.clamp(0.2, 8.0);
                    h.says = format!("{:.2} m wide", decal::half(&h.draft).x * 2.0);
                }
                _ => {
                    let angle = |px: Vec2| {
                        let (o, d) = lens.ray(px);
                        let k = (f.at - o).dot(f.n) / d.dot(f.n);
                        let q = o + d * k - f.at;
                        q.dot(f.v).atan2(q.dot(f.u)).to_degrees()
                    };
                    let t = h.start.1.turn + angle(px) - angle(from);
                    let t = if snapping {
                        snap_to(t, tools.turn_deg())
                    } else {
                        t
                    };
                    h.draft.turn = (t + 180.0).rem_euclid(360.0) - 180.0;
                    h.says = format!("{:.0}°", h.draft.turn);
                }
            }
        }
    }
    tools.mark = Some(h);
}

/// Leave the marking where it shows. With `again` (Shift) a new one stays in hand.
pub fn put_down(ed: &mut Editor, tools: &mut Tools, over_ui: bool, again: bool) {
    let Some(h) = tools.mark.take() else { return };
    let name = h.draft.name();
    let Some(p) = h.on.and_then(|i| ed.placed.get(i)).map(|p| p.source) else {
        match h.from {
            // Dropped on the panels: off it comes.
            Some((_, _, before)) if over_ui => {
                ed.commit_from(before);
                ed.mark_sel = None;
                ed.note = format!("Took {name} off. Ctrl+Z brings it back.");
            }
            Some((id, i, before)) => {
                ed.live(|d| *d = before);
                ed.mark_sel = Some((id, i));
                ed.note = format!("{name} went back: Delete takes it off.");
            }
            None => {
                ed.note = "That missed the craft: click on a part.".into();
                if !over_ui {
                    tools.mark = Some(h);
                }
            }
        }
        return;
    };
    let before = match &h.from {
        Some((_, _, b)) => b.clone(),
        None => ed.design.clone(),
    };
    let mut at = 0;
    ed.live(|d| {
        if let Some(q) = d.part_mut(p) {
            at = match &h.from {
                Some((id, i, _)) if *id == p => (*i).min(q.decals.len()),
                _ => q.decals.len(),
            };
            q.decals.insert(at, h.draft.clone());
        }
    });
    ed.commit_from(before);
    ed.select(p, false);
    ed.mark = h.draft.clone();
    ed.mark_sel = Some((p, at));
    ed.note = match h.grip {
        Grip::Body if h.from.is_none() => {
            format!("Stuck {name} on. Drag it to move it, a corner to size it.")
        }
        _ => String::new(),
    };
    if again && h.from.is_none() {
        take(ed, tools, None);
    }
}

/// Let go without changing anything.
pub fn put_back(ed: &mut Editor, tools: &mut Tools) {
    if let Some(h) = tools.mark.take()
        && let Some((id, i, before)) = h.from
    {
        ed.live(|d| *d = before);
        ed.mark_sel = Some((id, i));
    }
}

/// A key while a marking is in hand, or picked out on the craft.
pub fn key(ed: &mut Editor, tools: &mut Tools, key: KeyCode) -> bool {
    let turn =
        |d: f32| move |m: &mut Decal| m.turn = (m.turn + d + 180.0).rem_euclid(360.0) - 180.0;
    let size = |k: f32| move |m: &mut Decal| m.size = (m.size * k).clamp(0.05, 20.0);
    let deg = tools.turn_deg();
    let change: Box<dyn Fn(&mut Decal)> = match key {
        KeyCode::Q => Box::new(turn(deg)),
        KeyCode::E => Box::new(turn(-deg)),
        KeyCode::W => Box::new(size(1.1)),
        KeyCode::S => Box::new(size(1.0 / 1.1)),
        KeyCode::Escape => {
            if tools.mark.is_some() {
                put_back(ed, tools);
                ed.note.clear();
            } else {
                ed.mark_sel = None;
            }
            return true;
        }
        KeyCode::Delete => {
            if tools.mark.is_some() {
                put_back(ed, tools);
            }
            ed.drop_mark();
            return true;
        }
        // The rest would work on the part behind it.
        _ => return tools.mark.is_some(),
    };
    match tools.mark.as_mut() {
        Some(h) if h.from.is_some() => change(&mut h.draft),
        Some(h) => {
            h.fresh = false;
            change(&mut ed.mark);
        }
        None => ed.set_mark(change),
    }
    true
}

/// The body the marking in hand is drawn under.
#[derive(Component)]
pub struct MarkGhost;

/// Draw the marking in hand on the craft.
pub fn ghost(world: &mut World, mut last: Local<Option<(Entity, u64, usize)>>) {
    let want = world
        .resource::<Tools>()
        .mark
        .as_ref()
        .and_then(|h| h.on.map(|i| (h.draft.clone(), i)));
    let lift = world.resource::<Editor>().lift;
    if let (Some((d, i)), Some((_, was, on))) = (&want, *last)
        && d.hash() == was
        && *i == on
    {
        return;
    }
    if let Some((e, ..)) = last.take()
        && let Ok(e) = world.get_entity_mut(e)
    {
        e.despawn();
    }
    let Some((d, i)) = want else { return };
    let (design, copies) = {
        let ed = world.resource::<Editor>();
        let Some(p) = ed.placed.get(i) else { return };
        let copies: Vec<Placed> = ed
            .placed
            .iter()
            .filter(|q| q.source == p.source)
            .cloned()
            .collect();
        (ed.design.clone(), copies)
    };
    let skin = skin(&mut world.resource_mut::<Tools>(), &copies[0]);
    let body = world
        .spawn((
            Name::new("marking in hand"),
            MarkGhost,
            Transform::from_translation(DVec3::Y * lift as f64),
        ))
        .id();
    let copies: Vec<&Placed> = copies.iter().collect();
    mesh::spawn_mark(world, body, &design, &copies, &skin, &d);
    *last = Some((body, d.hash(), i));
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_vehicles::craft::catalog::PartKind;

    fn lens(from: DVec3, to: DVec3) -> Lens {
        let t = Transform::from_translation(from).looking_at(to, Vec3::Y);
        Lens {
            at: t.translation.as_vec3(),
            turn: t.rotation,
            tan: 0.28,
            size: Vec2::new(2560.0, 1440.0),
        }
    }

    /// Off the shelf onto a fuselage's side: upright, a size that suits, picked by a click on
    /// it; dragged along, sized by a corner and turned by the knob, each one undo step.
    #[test]
    fn a_marking_is_stuck_moved_sized_and_turned_by_hand() {
        let mut ed = Editor::new("twin_jet");
        for p in &mut ed.design.parts {
            p.decals.clear();
        }
        let d = ed.design.clone();
        ed.replace(d);
        let mut tools = Tools::new();
        let l = lens(DVec3::new(60.0, 26.0, 24.0), DVec3::ZERO);
        let body = ed
            .placed
            .iter()
            .find(|p| p.kind == PartKind::Tube)
            .unwrap()
            .clone();
        let aim = l.px(body.to_craft(Vec3::ZERO)).unwrap();
        take(&mut ed, &mut tools, Some(0));
        carry(&mut ed, &mut tools, &l, aim, false, false);
        let h = tools.mark.clone().unwrap();
        let on = h.on.expect("it shows on the craft");
        assert!((0.2..3.0).contains(&h.draft.size), "{}", h.draft.size);
        let f = frame(&ed.placed[on], &h.draft);
        // A side leans, but the lettering's foot stays level.
        assert!(f.u.y.abs() < 0.05, "{}", f.u);
        put_down(&mut ed, &mut tools, false, false);
        let (id, i) = ed.mark_sel.unwrap();
        assert_eq!(ed.design.part(id).unwrap().decals.len(), i + 1);
        // A click on it finds it.
        let (o, r) = l.ray(aim);
        let hit = tools.hulls.cast(&ed.placed, o, r, |_| false).unwrap();
        assert_eq!(mark_at(&ed, hit.placed, hit.at), Some((id, i)));

        let one = |ed: &Editor| ed.design.part(id).unwrap().decals[i].clone();
        let was = one(&ed);
        let steps = ed.steps().0;
        let f = frame(&ed.placed[on], &was);
        let corner = f.corners(&l).unwrap()[1];
        assert_eq!(grip_at(&ed, &l, corner, 1.0), Some(Grip::Corner));
        grab(&mut ed, &mut tools, &l, Grip::Corner, corner);
        let c = l.px(f.at).unwrap();
        carry(
            &mut ed,
            &mut tools,
            &l,
            c + (corner - c) * 2.0,
            false,
            false,
        );
        put_down(&mut ed, &mut tools, false, false);
        assert!((one(&ed).size / was.size - 2.0).abs() < 0.05);

        let knob = frame(&ed.placed[on], &one(&ed)).knob(&l, 1.0).unwrap().1;
        assert_eq!(grip_at(&ed, &l, knob, 1.0), Some(Grip::Knob));
        grab(&mut ed, &mut tools, &l, Grip::Knob, knob);
        let side = f.sides(&l).unwrap()[0];
        carry(&mut ed, &mut tools, &l, side, false, false);
        put_down(&mut ed, &mut tools, false, false);
        assert!(
            (one(&ed).turn.abs() - 90.0).abs() < 1.0,
            "{}",
            one(&ed).turn
        );

        grab(&mut ed, &mut tools, &l, Grip::Body, c);
        let to = l.px(f.at + Vec3::Z * 2.0).unwrap();
        carry(&mut ed, &mut tools, &l, to, false, false);
        put_down(&mut ed, &mut tools, false, false);
        let (id, i) = ed.mark_sel.unwrap();
        let now = frame(&ed.placed[on], &ed.design.part(id).unwrap().decals[i]);
        assert!(
            (now.at - f.at - Vec3::Z * 2.0).length() < 0.4,
            "{}",
            now.at - f.at
        );
        assert_eq!(ed.steps().0, steps + 3);
        for _ in 0..3 {
            ed.undo();
        }
        assert_eq!(one(&ed), was);
    }
}
