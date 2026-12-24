//! The editor's camera: it turns about a point that stays put while you build (the craft
//! growing never moves the view), glides to what you frame, and has straight-on views with
//! almost no perspective for lining parts up. Also the picture math the tools share: rays
//! under the cursor and where points land on the screen.

use engine::prelude::*;

use crate::editor::Editor;

/// The camera's place and lens in the craft's frame, for picking and drawing over the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lens {
    /// Camera position (craft frame).
    pub at: Vec3,
    pub turn: Quat,
    /// Tangent of half the vertical field of view.
    pub tan: f32,
    /// Picture size, physical pixels.
    pub size: Vec2,
}

impl Lens {
    pub fn of(
        t: &Transform,
        cam: &Camera,
        window: &engine::core::window::Window,
        lift: f32,
    ) -> Self {
        let fov = match cam.projection {
            Projection::Perspective { fov_y_deg, .. } => fov_y_deg.to_radians(),
            _ => 0.6,
        };
        Self {
            at: (t.translation - DVec3::Y * lift as f64).as_vec3(),
            turn: t.rotation,
            tan: (fov * 0.5).tan(),
            size: Vec2::new(window.width.max(1) as f32, window.height.max(1) as f32),
        }
    }

    /// The ray under a pixel: origin and unit direction.
    pub fn ray(&self, px: Vec2) -> (Vec3, Vec3) {
        let x = px.x / self.size.x * 2.0 - 1.0;
        let y = 1.0 - px.y / self.size.y * 2.0;
        let d = Vec3::new(x * self.tan * self.size.x / self.size.y, y * self.tan, -1.0);
        (self.at, (self.turn * d).normalize())
    }

    /// Where a point lands on the screen (`None` behind the camera).
    pub fn px(&self, p: Vec3) -> Option<Vec2> {
        let v = self.turn.inverse() * (p - self.at);
        if v.z > -1e-3 {
            return None;
        }
        let k = 1.0 / (-v.z * self.tan);
        let aspect = self.size.x / self.size.y;
        Some(Vec2::new(
            (v.x * k / aspect + 1.0) * 0.5 * self.size.x,
            (1.0 - v.y * k) * 0.5 * self.size.y,
        ))
    }

    /// Metres one pixel covers at the depth of `p`.
    pub fn metres(&self, p: Vec3) -> f32 {
        let depth = (p - self.at).dot(self.forward()).max(0.05);
        2.0 * depth * self.tan / self.size.y
    }

    pub fn forward(&self) -> Vec3 {
        self.turn * Vec3::NEG_Z
    }
}

/// A straight-on (or usual) way to look at the craft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Free,
    Front,
    Side,
    Top,
}

impl View {
    pub const ALL: [(View, &'static str); 4] = [
        (View::Free, "Free"),
        (View::Front, "Front"),
        (View::Side, "Side"),
        (View::Top, "Top"),
    ];

    /// The camera's yaw and pitch for it (yaw 0 looks from the tail, +Z).
    fn angles(self) -> (f32, f32) {
        use std::f32::consts::{FRAC_PI_2, PI};
        match self {
            View::Free => (0.75, 0.2),
            View::Front => (PI, 0.0),
            View::Side => (FRAC_PI_2, 0.0),
            View::Top => (0.0, FRAC_PI_2 - 1e-3),
        }
    }
}

/// Where the camera is and where it is gliding to.
#[derive(Resource, Debug, Clone, Copy)]
pub struct BuildCam {
    /// The window's camera is ours (picture runs place their own).
    pub on: bool,
    now: Pose,
    goal: Pose,
    pub view: View,
    /// The design last framed (its frame request number).
    framed: u64,
    /// The craft's size when nothing was in hand last.
    size: Vec3,
    drag: Drag,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose {
    aim: Vec3,
    yaw: f32,
    pitch: f32,
    /// Height of what the view shows at the aim point, metres.
    span: f32,
    fov: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Drag {
    #[default]
    None,
    Turn,
    Pan,
}

/// Field of view of the free view and of the straight-on ones, degrees.
const FREE_FOV: f32 = 32.0;
const FLAT_FOV: f32 = 4.0;

impl Default for BuildCam {
    fn default() -> Self {
        let p = Pose {
            aim: Vec3::ZERO,
            yaw: 0.75,
            pitch: 0.2,
            span: 10.0,
            fov: FREE_FOV,
        };
        Self {
            on: false,
            now: p,
            goal: p,
            view: View::Free,
            framed: 0,
            size: Vec3::ZERO,
            drag: Drag::None,
        }
    }
}

impl BuildCam {
    /// Glide to show the box `lo..hi` (world).
    pub fn frame(&mut self, lo: Vec3, hi: Vec3, aspect: f32) {
        self.goal.aim = (lo + hi) * 0.5;
        self.goal.span = span_for(
            (hi - lo) * 0.5,
            self.goal.yaw,
            self.goal.pitch,
            // The panels stand at both sides: fit what is left between them.
            aspect * 0.56,
        );
    }

    /// Glide in front of something facing `n` at `at` (world), `size` across.
    pub fn face(&mut self, at: Vec3, n: Vec3, size: f32) {
        use std::f32::consts::{PI, TAU};
        let yaw = if n.y.abs() < 0.98 {
            n.x.atan2(n.z)
        } else {
            self.goal.yaw
        };
        // The short way round.
        let way = (yaw - self.goal.yaw + PI).rem_euclid(TAU) - PI;
        self.view = View::Free;
        self.goal = Pose {
            aim: at,
            yaw: self.goal.yaw + way,
            pitch: n.y.clamp(-1.0, 1.0).asin().clamp(-0.1, 1.4),
            span: (size * 1.6).max(0.5),
            fov: FREE_FOV,
        };
    }

    /// Step back when the craft grew out of a view that showed all of it. A close look at one
    /// corner stays where it is.
    fn follow(&mut self, lo: Vec3, hi: Vec3, aspect: f32) {
        let (was, size) = (self.size, hi - lo);
        self.size = size;
        if !size.is_finite() || !size.cmpgt(was * 1.02 + 0.01).any() {
            return;
        }
        let span = |s: Vec3| span_for(s * 0.5, self.goal.yaw, self.goal.pitch, aspect * 0.56);
        if self.goal.span > span(was) * 0.75 && self.goal.span < span(size) {
            self.frame(lo, hi, aspect);
        }
    }

    /// Look from `v`; the free view keeps its last turn.
    pub fn look(&mut self, v: View) {
        self.view = v;
        let (yaw, pitch) = v.angles();
        // The short way round.
        let tau = std::f32::consts::TAU;
        let mut d = (yaw - self.now.yaw).rem_euclid(tau);
        if d > tau * 0.5 {
            d -= tau;
        }
        self.goal.yaw = self.now.yaw + d;
        self.goal.pitch = pitch;
        self.goal.fov = if v == View::Free { FREE_FOV } else { FLAT_FOV };
    }

    /// Arrive at once (tests, pictures).
    pub fn settle(&mut self) {
        self.now = self.goal;
    }

    fn pose(&self) -> Transform {
        let p = &self.now;
        let dir = Vec3::new(
            p.yaw.sin() * p.pitch.cos(),
            p.pitch.sin(),
            p.yaw.cos() * p.pitch.cos(),
        );
        let dist = p.span * 0.5 / (p.fov.to_radians() * 0.5).tan();
        let mut eye = p.aim + dir * dist;
        // Never under the apron.
        eye.y = eye.y.max(0.25);
        let up = if p.pitch.abs() > 1.5 {
            Vec3::new(-p.yaw.sin(), 0.0, -p.yaw.cos())
        } else {
            Vec3::Y
        };
        Transform::from_translation(eye.as_dvec3()).looking_at(p.aim.as_dvec3(), up)
    }
}

/// The view height that shows a box of half size `h` from an angle, with room around it.
fn span_for(h: Vec3, yaw: f32, pitch: f32, aspect: f32) -> f32 {
    let dir = Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        yaw.cos() * pitch.cos(),
    );
    let right = Vec3::Y.cross(dir).normalize_or(Vec3::X);
    let up = dir.cross(right);
    let reach = |a: Vec3| (a.abs() * h).element_sum();
    (2.0 * reach(up) / 0.72)
        .max(2.0 * reach(right) / aspect.max(0.2))
        .max(0.4)
        + reach(dir) * 0.35
}

/// Turn, pan, zoom and glide. Left-drag on nothing turns (as does right-drag anywhere),
/// middle-drag or Shift pans, the wheel zooms toward the part under the cursor.
#[allow(clippy::too_many_arguments)]
pub fn build_camera(
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<Mouse>,
    keys: Res<ButtonInput<KeyCode>>,
    ui: Option<Res<engine_ui::input::UiInputState>>,
    editor: Res<Editor>,
    tools: Res<crate::tools::Tools>,
    window: Res<engine::core::window::Window>,
    flight: Res<crate::flight::Flight>,
    time: Res<Time>,
    mut cam: ResMut<BuildCam>,
    mut cams: Query<(&mut Transform, &mut Camera), With<crate::hangar::Orbit>>,
) {
    if !cam.on || flight.active() {
        return;
    }
    let cam = &mut *cam;
    let aspect = window.width.max(1) as f32 / window.height.max(1) as f32;
    if cam.framed != editor.frames {
        let first = cam.framed == 0;
        cam.framed = editor.frames;
        let (lo, hi) = editor.world_bounds();
        cam.frame(lo, hi, aspect);
        // A rocket's first part leaves room for what stacks under it.
        if editor.placed.len() == 1 && editor.design.kind.vertical() {
            cam.goal.span *= 1.9;
        }
        cam.size = hi - lo;
        if first {
            cam.settle();
        }
    } else if tools.held.is_none() && tools.drag.is_none() {
        let (lo, hi) = editor.world_bounds();
        cam.follow(lo, hi, aspect);
    }
    let over_ui = ui.is_some_and(|u| u.hit.is_some());
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let down = |b: MouseButton| mouse.just_pressed(b) && !over_ui;
    if down(MouseButton::Left) && !tools.owns_mouse() && !editor.shape.took_press
        || down(MouseButton::Right)
    {
        cam.drag = if shift && mouse.just_pressed(MouseButton::Right) {
            Drag::Pan
        } else {
            Drag::Turn
        };
    }
    if down(MouseButton::Middle) {
        cam.drag = Drag::Pan;
    }
    if !mouse.pressed(MouseButton::Left)
        && !mouse.pressed(MouseButton::Right)
        && !mouse.pressed(MouseButton::Middle)
        || (tools.owns_mouse() && mouse.pressed(MouseButton::Left))
    {
        cam.drag = Drag::None;
    }
    let px = cam.now.span / window.height.max(1) as f32;
    let basis = cam.pose().rotation;
    match cam.drag {
        Drag::Turn if motion.delta != Vec2::ZERO => {
            cam.goal.yaw -= motion.delta.x * 0.0052;
            cam.goal.pitch = (cam.goal.pitch + motion.delta.y * 0.0042).clamp(-0.6, 1.5);
            // Turning leaves a straight-on view.
            cam.goal.fov = FREE_FOV;
            cam.view = View::Free;
        }
        Drag::Pan if motion.delta != Vec2::ZERO => {
            let step = basis * Vec3::new(-motion.delta.x * px, motion.delta.y * px, 0.0);
            cam.goal.aim += step;
            cam.now.aim += step;
        }
        _ => {}
    }
    if !over_ui && motion.scroll.y != 0.0 {
        let k = 0.88f32.powf(motion.scroll.y);
        let span = (cam.goal.span * k).clamp(0.2, 900.0);
        // Over the craft, what is under the cursor stays under it. Over bare ground the view
        // comes straight in, or a few clicks would leave the craft behind.
        if let Some(at) = motion.position
            && (tools.hover.is_some() || tools.owns_mouse())
        {
            let off = Vec2::new(
                at.x - window.width as f32 * 0.5,
                window.height as f32 * 0.5 - at.y,
            ) / window.height.max(1) as f32;
            let d = cam.goal.span - span;
            cam.goal.aim += basis * Vec3::new(off.x * d, off.y * d, 0.0);
        }
        cam.goal.span = span;
    }
    let k = 1.0 - (-time.real_delta_secs().min(0.1) * 13.0).exp();
    let (n, g) = (&mut cam.now, &cam.goal);
    n.aim = n.aim.lerp(g.aim, k);
    n.yaw += (g.yaw - n.yaw) * k;
    n.pitch += (g.pitch - n.pitch) * k;
    n.span += (g.span - n.span) * k;
    n.fov += (g.fov - n.fov) * k;
    let pose = cam.pose();
    for (mut t, mut c) in &mut cams {
        *t = pose;
        if let Projection::Perspective { fov_y_deg, near } = &mut c.projection {
            *fov_y_deg = cam.now.fov;
            let dist = (pose.translation.as_vec3() - cam.now.aim).length();
            *near = (dist * 0.02).clamp(0.02, 5.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_through_a_points_pixel_meets_the_point() {
        let t = Transform::from_xyz(12.0, 5.0, 9.0).looking_at(DVec3::ZERO, Vec3::Y);
        let l = Lens {
            at: t.translation.as_vec3(),
            turn: t.rotation,
            tan: 0.28,
            size: Vec2::new(2560.0, 1440.0),
        };
        let p = Vec3::new(1.0, 2.0, -0.7);
        let px = l.px(p).unwrap();
        let (o, d) = l.ray(px);
        let along = (p - o).dot(d);
        assert!((o + d * along - p).length() < 1e-3);
        // A pixel to the side is `metres` away.
        let q = p + l.turn * Vec3::X * l.metres(p) * 10.0;
        assert!((l.px(q).unwrap().distance(px) - 10.0).abs() < 0.05);
    }

    #[test]
    fn the_view_steps_back_only_from_a_craft_it_showed_whole() {
        let half = |y: f32| Vec3::new(2.0, y, 2.0);
        let mut c = BuildCam::default();
        c.frame(-half(2.0), half(2.0), 1.78);
        c.size = half(2.0) * 2.0;
        let small = c.goal.span;
        c.follow(-half(9.0), half(9.0), 1.78);
        assert!(c.goal.span > small * 2.0);
        // Close on a detail: a longer craft leaves the view alone.
        c.goal.span = 1.0;
        c.follow(-half(15.0), half(15.0), 1.78);
        assert_eq!(c.goal.span, 1.0);
    }

    #[test]
    fn framing_shows_the_whole_box_from_every_view() {
        for (v, _) in View::ALL {
            let mut c = BuildCam::default();
            c.look(v);
            let (lo, hi) = (Vec3::new(-6.0, 1.0, -9.0), Vec3::new(6.0, 5.0, 9.0));
            c.frame(lo, hi, 16.0 / 9.0);
            c.settle();
            let t = c.pose();
            let l = Lens {
                at: t.translation.as_vec3(),
                turn: t.rotation,
                tan: (c.now.fov.to_radians() * 0.5).tan(),
                size: Vec2::new(1600.0, 900.0),
            };
            for k in 0..8 {
                let p = Vec3::new(
                    if k & 1 == 0 { lo.x } else { hi.x },
                    if k & 2 == 0 { lo.y } else { hi.y },
                    if k & 4 == 0 { lo.z } else { hi.z },
                );
                let px = l.px(p).unwrap();
                assert!(px.y > 20.0 && px.y < 880.0, "{v:?} {px}");
                assert!(px.x > 180.0 && px.x < 1420.0, "{v:?} {px}");
            }
        }
    }
}
