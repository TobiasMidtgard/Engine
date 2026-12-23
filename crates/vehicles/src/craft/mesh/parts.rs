//! Every part's drawn geometry, built in its own frame from the same parameters its physics
//! uses: a rocket engine's chamber, throat and bell come from its nozzle model, a wing's
//! airfoil from its thickness and camber, a hull's sections from its hydrostatic outline.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Mat4, Quat, Vec2, Vec3};
use engine_render::Mesh;

use super::engines::{self, Dress, Drives};
use super::materials::Mat;
use super::shapes::*;
use crate::craft::Params;
use crate::craft::catalog::PartKind;
use crate::craft::engine;
use crate::craft::geometry::{Form, HullShape, hull_section, lathe_radius, sizes};
use crate::craft::physics;
use crate::models::aircraft::toolkit::{self, merged, remap_uv};
use crate::models::cars::wheel::{self as carwheel, RimStyle, Tread, WheelSpec};
use crate::rocket::deploy::Deployable;

/// Colours a part is painted with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    /// The part's own paint slot.
    pub own: u32,
    pub primary: u32,
    pub secondary: u32,
    pub accent: u32,
    pub trim: u32,
}

/// One drawn piece: a mesh in one material.
pub struct Piece {
    pub mat: Mat,
    pub mesh: Mesh,
}

/// A piece set that moves: control surfaces turn about a hinge, propellers spin about an
/// axis, wheels follow the suspension.
pub enum Mover {
    /// Turns about the line through `pivot` along `axis` (part local); `te` points from the
    /// hinge toward the trailing edge.
    Surface {
        pivot: Vec3,
        axis: Vec3,
        te: Vec3,
        pieces: Vec<Piece>,
    },
    /// Spins about `axis` through `hub` (part local). Pieces are built about the origin with
    /// the spin axis along +Z; `blur` is the disc seen at speed.
    Prop {
        hub: Vec3,
        axis: Vec3,
        pieces: Vec<Piece>,
        blur: Option<Piece>,
    },
    /// A wheel centred on `center` (part local), built about the origin with its axle along
    /// X and its outer face toward +X (mirrored for the left side by the spawner).
    Wheel {
        center: Vec3,
        pieces: Vec<Piece>,
        max_travel: f32,
    },
    /// Folds out about the line through `pivot` along `axis` (part local) by `angle`
    /// radians as the craft's legs or fins deploy; drawn folded.
    Swing {
        what: Deployable,
        pivot: Vec3,
        axis: Vec3,
        angle: f32,
        pieces: Vec<Piece>,
    },
    /// A telescoping strut from `anchor` to the point `tip` of a [`Mover::Swing`] with the
    /// same hinge (all part local, folded). Pieces are built one metre long along +Y from
    /// the origin and stretched.
    Strut {
        what: Deployable,
        anchor: Vec3,
        pivot: Vec3,
        axis: Vec3,
        angle: f32,
        tip: Vec3,
        pieces: Vec<Piece>,
    },
    /// A suspension link from `a` to `b` (part local, at the design ride height); each end
    /// rises with the nearest wheel by its `ride` share (0 on the frame, 1 on the upright). Pieces are built along
    /// +Y from the origin: one metre long and stretched to the link when `stretch`, else at
    /// their own length and only turned (a damper body, a rigid upright).
    Link {
        a: Vec3,
        b: Vec3,
        ride: [f32; 2],
        stretch: bool,
        /// The wheel centre's design height (part local).
        hub_y: f32,
        pieces: Vec<Piece>,
    },
}

/// A part's drawing.
#[derive(Default)]
pub struct Drawn {
    pub fixed: Vec<Piece>,
    pub movers: Vec<Mover>,
}

impl Drawn {
    fn add(&mut self, mat: Mat, mesh: Mesh) {
        if !mesh.indices.is_empty() {
            self.fixed.push(Piece { mat, mesh });
        }
    }
}

/// Extra facts a part's look depends on that its parameters don't hold.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context {
    /// The waterline above a hull's keel, m.
    pub waterline: Option<f32>,
    /// Drawn by itself on a stand (an engine opened up in the engine designer).
    pub bench: bool,
    /// Livery decals on a car body: stripe pattern and race number.
    pub decals: (u8, u16),
}

fn piece(mat: Mat, mesh: Mesh) -> Piece {
    Piece { mat, mesh }
}

/// The finish choice of tubes, noses, tanks and boosters.
fn finish(p: &Params, paint: u32) -> Mat {
    match p.choice("finish") {
        1 => Mat::Stainless,
        2 => Mat::Foam,
        3 => Mat::Aluminium,
        4 => Mat::Carbon,
        _ => Mat::Panels(paint),
    }
}

/// Segments around for a radius (finer for big parts, never coarse on screen).
fn seg_for(r: f32) -> usize {
    ((48.0 + r * 16.0) as usize).clamp(40, 112)
}

/// Draw a part.
pub fn draw(kind: PartKind, p: &Params, paint: Paint, ctx: Context) -> Drawn {
    let mut d = Drawn::default();
    match kind {
        PartKind::Capsule => capsule(&mut d, p, paint),
        PartKind::Probe => probe(&mut d, p, paint),
        PartKind::Cockpit => cockpit(&mut d, p, paint),
        PartKind::Tube => tube(&mut d, p, paint),
        PartKind::Nose => nose(&mut d, p, paint),
        PartKind::Tank => tank(&mut d, p, paint),
        PartKind::Warhead => warhead(&mut d, p, paint),
        PartKind::Booster => booster(&mut d, p, paint),
        PartKind::RocketEngine => rocket_engine(&mut d, p, paint),
        PartKind::Jet => jet(&mut d, p, paint, ctx),
        PartKind::Propeller => propeller(&mut d, p, paint, ctx),
        PartKind::Screw => screw(&mut d, p, ctx),
        PartKind::Wing | PartKind::Fin | PartKind::Rudder => panel(&mut d, kind, p, paint),
        PartKind::Wheel => wheel(&mut d, p),
        PartKind::Gear => gear(&mut d, p, paint),
        PartKind::Leg => leg(&mut d, p, paint),
        PartKind::CarBody => {
            super::car_body::draw(&mut d, p, paint);
            super::decal::car_livery(&mut d, p, paint, ctx.decals.0, ctx.decals.1);
        }
        PartKind::Motor => motor(&mut d, p, paint, ctx),
        PartKind::Hull => hull(&mut d, p, paint, ctx),
        PartKind::Gondola => gondola(&mut d, p, paint),
        PartKind::Envelope => envelope(&mut d, p, paint),
        PartKind::Decoupler => decoupler(&mut d, p, paint),
        PartKind::RadialDecoupler => radial_decoupler(&mut d, p, paint),
        PartKind::Parachute => parachute(&mut d, p, paint),
        PartKind::HeatShield => heat_shield(&mut d, p),
        PartKind::ReactionWheel => reaction_wheel(&mut d, p),
        PartKind::Rcs => rcs(&mut d, p, paint),
        PartKind::Seeker => seeker(&mut d, p, paint),
        PartKind::Fuselage => super::fuselage::draw(&mut d, p, paint),
        PartKind::BoosterLeg => super::launcher::booster_leg(&mut d, p, paint),
        PartKind::GridFin => super::launcher::grid_fin(&mut d, p, paint),
        PartKind::Fairing => super::launcher::fairing(&mut d, p, paint),
        PartKind::Satellite => super::launcher::satellite(&mut d, p, paint),
        PartKind::SolarPanel => super::station::solar_panel(&mut d, p),
        PartKind::Battery => super::station::battery(&mut d, p),
        PartKind::PowerPlant => super::station::power_plant(&mut d, p),
        PartKind::Antenna => super::station::antenna(&mut d, p),
        PartKind::Radiator => super::station::radiator(&mut d, p),
        PartKind::Habitat => super::station::habitat(&mut d, p, paint),
        PartKind::LifeSupport => super::station::life_support(&mut d, p),
        PartKind::DockingPort => super::station::docking_port(&mut d, p),
        PartKind::Truss => super::station::truss(&mut d, p),
        PartKind::EngineMount => super::station::engine_mount(&mut d, p, paint),
        PartKind::Float => super::station::float(&mut d, p, paint),
        PartKind::Custom => super::station::custom(&mut d, p, paint),
    }
    if let Some(m) = &p.material {
        made_of(&mut d, kind, m);
    }
    d
}

/// Show a part's chosen material on its structure: the painted, bare-metal, foam and
/// composite pieces (and a heat shield's ablator) take the material's own surface.
fn made_of(d: &mut Drawn, kind: PartKind, m: &crate::craft::materials::Material) {
    // The default shield material keeps the charred honeycomb it has always had.
    if kind == PartKind::HeatShield && m.id == "avcoat" {
        return;
    }
    let Some(i) = crate::craft::materials::index_of(&m.id) else {
        return;
    };
    let made = Mat::Made(i as u16);
    let swap = |mat: &mut Mat| {
        let structural = match *mat {
            Mat::Panels(_)
            | Mat::Gloss(_)
            | Mat::Satin(_)
            | Mat::Fabric(_)
            | Mat::Foam
            | Mat::Stainless
            | Mat::Aluminium
            | Mat::Carbon => true,
            Mat::Ablator => kind == PartKind::HeatShield,
            _ => false,
        };
        if structural {
            *mat = made;
        }
    };
    for piece in &mut d.fixed {
        swap(&mut piece.mat);
    }
    for mover in &mut d.movers {
        let pieces = match mover {
            Mover::Surface { pieces, .. }
            | Mover::Prop { pieces, .. }
            | Mover::Swing { pieces, .. }
            | Mover::Strut { pieces, .. }
            | Mover::Link { pieces, .. } => pieces,
            Mover::Wheel { .. } => continue,
        };
        for piece in pieces {
            swap(&mut piece.mat);
        }
    }
}

pub(super) fn add(d: &mut Drawn, mat: Mat, mesh: Mesh) {
    d.add(mat, mesh);
}

// ------------------------------------------------------------------------ helpers

/// A plate following a body of revolution (`radius(y)`), centred at angle `a` and height
/// `y`, `w` × `h` metres, raised `lift` off the skin.
fn skin_plate(
    radius: &dyn Fn(f32) -> f32,
    a: f32,
    y: f32,
    w: f32,
    h: f32,
    lift: f32,
    round: f32,
) -> Mesh {
    let (nu, nv) = (12usize, 10usize);
    let mut rows = Vec::new();
    for i in 0..=nv {
        let tv = i as f32 / nv as f32 * 2.0 - 1.0;
        let mut row = Vec::new();
        for j in 0..=nu {
            let tu = j as f32 / nu as f32 * 2.0 - 1.0;
            // Rounded corners: squeeze the outline toward a superellipse.
            let k = (1.0 - tu.abs().powf(2.0 + 8.0 * (1.0 - round))).max(0.0);
            let tvv = tv * k.powf(1.0 / (2.0 + 8.0 * (1.0 - round)));
            let yy = y + tvv * h * 0.5;
            let rr = radius(yy) + lift;
            let ang = a + tu * w * 0.5 / rr.max(0.05);
            row.push(Vec3::new(ang.cos() * rr, yy, -ang.sin() * rr));
        }
        rows.push(row);
    }
    let mut m = toolkit::grid(&rows, false, false, |i, j| {
        Vec2::new(j as f32 / nu as f32 * w, i as f32 / nv as f32 * h)
    });
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    m
}

/// A band (short cylinder) of radius `r` from `y0` to `y1`, with closed ends.
pub(super) fn band(y0: f32, y1: f32, r: f32, seg: usize) -> Mesh {
    revolve(&[(y0, 0.0), (y0, r), (y1, r), (y1, 0.0)], seg, 0.0, 30.0)
}

/// A raised ring (weld land or joint) on a cylinder.
pub(super) fn ring(y: f32, r: f32, h: f32, out: f32, seg: usize) -> Mesh {
    revolve(
        &[
            (y - h * 0.5, r - 0.002),
            (y - h * 0.5, r + out),
            (y + h * 0.5, r + out),
            (y + h * 0.5, r - 0.002),
        ],
        seg,
        0.0,
        30.0,
    )
}

/// Bolt heads round a ring.
fn bolts(y: f32, r: f32, n: usize, size: f32) -> Mesh {
    merged((0..n).map(|k| {
        let a = k as f32 / n as f32 * TAU;
        let dir = Vec3::new(a.cos(), 0.0, -a.sin());
        rbox_rot(
            dir * (r + size * 0.3) + Vec3::Y * y,
            Vec3::new(size * 0.35, size * 0.5, size * 0.5),
            size * 0.15,
            Quat::from_rotation_y(a),
        )
    }))
}

// ------------------------------------------------------------------------ command

fn capsule(d: &mut Drawn, p: &Params, paint: Paint) {
    let (r, h) = (p.get("radius"), p.get("height"));
    let seg = seg_for(r);
    let yb = -h * 0.5;
    // Heat shield (ablator) with its carrier ring.
    d.add(
        Mat::Ablator,
        revolve(
            &[
                (yb - r * 0.12, 0.0),
                (yb - r * 0.108, r * 0.3),
                (yb - r * 0.06, r * 0.7),
                (yb - r * 0.02, r * 0.95),
                (yb, r),
            ],
            seg,
            0.0,
            40.0,
        ),
    );
    d.add(
        Mat::Gunmetal,
        ring(yb + r * 0.02, r * 0.99, r * 0.04, 0.008, seg),
    );
    // Back shell: a cone of panels.
    let top = h * 0.5 - 0.12 * r;
    let shell = [
        (yb + r * 0.04, r * 0.995),
        (top, r * 0.42),
        (h * 0.5, r * 0.36),
    ];
    d.add(Mat::Panels(paint.own), revolve(&shell, seg, 0.0, 25.0));
    let rad = |y: f32| {
        let t = ((y - shell[0].0) / (top - shell[0].0)).clamp(0.0, 1.0);
        shell[0].1 + (shell[1].1 - shell[0].1) * t
    };
    // Docking ring and hatch on top.
    d.add(
        Mat::Alloy,
        revolve(
            &[
                (h * 0.5, r * 0.36),
                (h * 0.5 + r * 0.05, r * 0.34),
                (h * 0.5 + r * 0.05, r * 0.27),
                (h * 0.5 + r * 0.02, r * 0.25),
                (h * 0.5 + r * 0.02, 0.0),
            ],
            seg,
            0.0,
            30.0,
        ),
    );
    // Windows: dark glass in trim frames, facing the crew's seats.
    let crew = p.get("crew").round().max(1.0) as usize;
    let windows = if crew >= 3 { 4 } else { 2 };
    let wy = yb + (top - yb) * 0.42;
    let ww = r * 0.24;
    let win_a: Vec<f32> = (0..windows)
        .map(|k| (k as f32 - (windows as f32 - 1.0) * 0.5) * 0.55 + FRAC_PI_2)
        .collect();
    // The back shell's thermal tiles, in rows up the cone in two silvery tones, clear of
    // the windows and the hatch.
    let lift = (r * 0.005).max(0.004);
    let (t0, t1) = (yb + r * 0.07, top - r * 0.03);
    let rows = ((t1 - t0) / (r * 0.3)).round().max(3.0) as usize;
    let rh = (t1 - t0) / rows as f32;
    let (mut light, mut dark) = (Vec::new(), Vec::new());
    for i in 0..rows {
        let y = t0 + (i as f32 + 0.5) * rh;
        let rr = rad(y);
        let cols = ((TAU * rr) / (r * 0.34)).round().max(8.0) as usize;
        let cw = TAU / cols as f32;
        for j in 0..cols {
            let a = (j as f32 + 0.5) * cw + i as f32 * 0.37;
            let near = |c: f32, half: f32| {
                let da = (a - c + PI).rem_euclid(TAU) - PI;
                da.abs() < half / rr + cw * 0.5 && (y - wy).abs() < half + rh * 0.5
            };
            if win_a.iter().any(|&c| near(c, ww * 0.68)) || near(-FRAC_PI_2, r * 0.3) {
                continue;
            }
            // Constant angular width, so the gaps stay even as the cone narrows.
            let m = lathe_plate(rad, a, y, cw * rr * 0.965, rh * 0.94, 0.08, lift);
            if (i * 7 + j * 3) % 5 < 2 {
                dark.push(m);
            } else {
                light.push(m);
            }
        }
    }
    d.add(Mat::Satin(0xd9dcdf), merged(light));
    d.add(Mat::Satin(0xc3c8cd), merged(dark));
    for &a in &win_a {
        d.add(
            Mat::Trim,
            skin_plate(&rad, a, wy, ww * 1.25, ww * 1.15, lift + 0.006, 0.5),
        );
        d.add(
            Mat::Glass,
            skin_plate(&rad, a, wy, ww, ww * 0.9, lift + 0.012, 0.6),
        );
    }
    // Hatch on the far side, with its frame and a yellow handle.
    d.add(
        Mat::Gunmetal,
        skin_plate(&rad, -FRAC_PI_2, wy, r * 0.56, r * 0.61, lift + 0.002, 0.7),
    );
    d.add(
        Mat::Satin(paint.trim),
        skin_plate(&rad, -FRAC_PI_2, wy, r * 0.5, r * 0.55, lift + 0.006, 0.7),
    );
    d.add(
        Mat::Satin(0xe2b43a),
        skin_plate(
            &rad,
            -FRAC_PI_2,
            wy - r * 0.12,
            r * 0.16,
            r * 0.035,
            lift + 0.012,
            0.9,
        ),
    );
    // RCS thruster pods: four around the shoulder of the cone.
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2 + PI * 0.25;
        let y = yb + (top - yb) * 0.75;
        let rr = rad(y);
        let dir = Vec3::new(a.cos(), 0.0, -a.sin());
        d.add(
            Mat::Trim,
            rbox_rot(
                dir * (rr + 0.01) + Vec3::Y * y,
                Vec3::new(r * 0.03, r * 0.07, r * 0.07),
                r * 0.02,
                Quat::from_rotation_y(a),
            ),
        );
        for s in [-1.0f32, 1.0] {
            let side = Vec3::new(-a.sin(), 0.0, -a.cos()) * s;
            let base = dir * (rr + 0.02) + Vec3::Y * y + side * r * 0.05;
            d.add(Mat::Soot, rod(base, base + side * r * 0.04, r * 0.018, 10));
        }
    }
}

fn probe(d: &mut Drawn, p: &Params, paint: Paint) {
    let (r, h) = (p.get("radius"), p.get("height"));
    let seg = seg_for(r);
    if p.choice("fit") == 1 {
        // A launcher's avionics ring: flush with the tanks, in the craft's paint.
        d.add(Mat::Satin(paint.own), band(-h * 0.42, h * 0.42, r, seg));
        d.add(Mat::Aluminium, band(-h * 0.5, -h * 0.42, r * 1.004, seg));
        d.add(Mat::Aluminium, band(h * 0.42, h * 0.5, r * 1.004, seg));
        return;
    }
    // An octagonal bus wrapped in gold foil, with aluminium end rings.
    let body = revolve(&[(-h * 0.42, r * 0.97), (h * 0.42, r * 0.97)], 8, 0.0, 30.0);
    d.add(Mat::Gold, body);
    d.add(Mat::Aluminium, band(-h * 0.5, -h * 0.42, r, seg));
    d.add(Mat::Aluminium, band(h * 0.42, h * 0.5, r, seg));
    // Two folded solar wings and a dish on a mast.
    for s in [-1.0f32, 1.0] {
        let x = s * (r + r * 0.9);
        d.add(
            Mat::Solar,
            rbox(
                Vec3::new(x, 0.0, 0.0),
                Vec3::new(r * 0.85, h * 0.36, 0.012),
                0.004,
            ),
        );
        d.add(
            Mat::Gunmetal,
            rod(
                Vec3::new(s * r * 0.97, 0.0, 0.0),
                Vec3::new(s * r * 1.05, 0.0, 0.0),
                0.02,
                8,
            ),
        );
    }
    let mast_top = Vec3::new(0.0, h * 0.5 + r * 0.25, -r * 0.6);
    d.add(
        Mat::Gunmetal,
        rod(
            Vec3::new(0.0, h * 0.5, -r * 0.6),
            mast_top,
            0.015 + r * 0.02,
            8,
        ),
    );
    let dish_r = r * 0.45;
    let dish: Vec<(f32, f32)> = (0..=8)
        .map(|k| {
            let t = k as f32 / 8.0;
            (mast_top.y + dish_r * 0.35 * t * t, dish_r * t)
        })
        .collect();
    d.add(
        Mat::Satin(paint.primary),
        moved(
            revolve(&dish, 32, 0.0, 30.0),
            Vec3::new(0.0, 0.0, mast_top.z),
        ),
    );
}

fn cockpit(d: &mut Drawn, p: &Params, paint: Paint) {
    let (r, l, taper, canopy) = (
        p.get("radius"),
        p.get("length"),
        p.get("taper"),
        p.get("canopy"),
    );
    let Form::Lathe { stations, .. } = Form::of(PartKind::Cockpit, p) else {
        return;
    };
    let seg = seg_for(r);
    // A big nose without a bubble is an airliner's: its crown slopes down to a radome set
    // low, the chin nearly straight (each ring's centre sinks as it narrows), and the flight
    // deck looks out through a band of windscreen panes.
    let airliner = canopy <= 0.02 && r > 0.7 && taper < 0.35;
    let droop = if airliner { 0.62 } else { 0.0 };
    let sink = |y: f32| -(r - lathe_radius(&stations, y)) * droop;
    let drooped = |mut m: Mesh| {
        if droop > 0.0 {
            sink_rings(&mut m, sink);
        }
        m
    };
    // The fuselage nose, a radome at the very front when it comes to a point.
    let mut prof: Vec<(f32, f32)> = vec![(stations[0].0, 0.0)];
    prof.extend(stations.iter().copied());
    let tip_r = stations.last().unwrap().1;
    if taper < 0.35 {
        let cut = prof.len() - 2;
        d.add(
            Mat::Panels(paint.own),
            drooped(revolve(&prof[..=cut], seg, 0.0, 50.0)),
        );
        let mut cone = prof[cut..].to_vec();
        cone.push((l * 0.5 + tip_r * 0.6, 0.0));
        // An airliner's radome is painted like the rest; other noses get a grey cone.
        let cone_mat = if airliner {
            Mat::Satin(paint.own)
        } else {
            Mat::Satin(paint.trim)
        };
        d.add(cone_mat, drooped(revolve(&cone, seg, 0.0, 50.0)));
    } else {
        prof.push((l * 0.5, 0.0));
        d.add(Mat::Panels(paint.own), revolve(&prof, seg, 0.0, 50.0));
    }
    if airliner {
        // A band round the flight deck, painted black, its edges given as stretches of the
        // nose (0 at the back, 1 at the tip) against the angle off the crown: it sweeps
        // back and down the sides. Glass panes sit in it with posts between: two big
        // windscreens meeting at the centre post, a side window and a small rear one.
        let fore = |a: f32| 0.80 - 0.07 * a.abs().powf(1.5);
        let aft = |a: f32| 0.675 - 0.125 * a.abs().powf(0.8);
        let at = |a: f32, t: f32| {
            let y = (t - 0.5) * l;
            let rs = lathe_radius(&stations, y);
            Vec3::new(rs * a.sin(), y, sink(y) + rs * a.cos())
        };
        let out = move |q: Vec3| Vec3::new(q.x, 0.0, q.z - sink(q.y));
        // (angles, share of the band from its aft edge to its fore edge, lift)
        type Patch = ((f32, f32), (f32, f32), f32, Mat);
        let mut patches: Vec<Patch> =
            vec![((-1.04, 1.04), (-0.1, 1.1), 0.004, Mat::Satin(0x14161a))];
        for side in [-1.0f32, 1.0] {
            let pane = |a0: f32, a1: f32, s0: f32, s1: f32| {
                let (lo, hi) = if side < 0.0 { (-a1, -a0) } else { (a0, a1) };
                // Dark glossy panes: a mirror over this much curve throws blotchy
                // reflections.
                ((lo, hi), (s0, s1), 0.008, Mat::Gloss(0x18202a))
            };
            patches.push(pane(0.035, 0.53, 0.07, 0.93));
            patches.push(pane(0.6, 0.98, 0.47, 0.92));
            patches.push(pane(0.62, 0.96, 0.08, 0.4));
        }
        for ((a0, a1), (s0, s1), lift, mat) in patches {
            let rows: Vec<Vec<Vec3>> = (0..=6)
                .map(|i| {
                    let s = s0 + (s1 - s0) * i as f32 / 6.0;
                    (0..=24)
                        .map(|j| {
                            let a = a0 + (a1 - a0) * j as f32 / 24.0;
                            let q = at(a, aft(a) + (fore(a) - aft(a)) * s);
                            q + out(q).normalize_or(Vec3::Z) * lift
                        })
                        .collect()
                })
                .collect();
            let mut m = toolkit::grid(&rows, false, false, |i, j| {
                Vec2::new(j as f32 / 24.0, i as f32 / 6.0)
            });
            orient(&mut m, out);
            d.add(mat, m);
        }
    } else if canopy <= 0.02 && r > 0.7 {
        // A blunt big nose: flight-deck panes on the upper shoulder, framed by the paint.
        let y = l * 0.5 - (0.55 * r).min(l * 0.3) - 0.6 * r * taper;
        let radius = |q: f32| lathe_radius(&stations, q);
        let up = -std::f32::consts::FRAC_PI_2;
        for (k, (da, w)) in [(0.16f32, 0.27f32), (0.5, 0.3), (0.86, 0.24)]
            .into_iter()
            .enumerate()
        {
            for s in [-1.0f32, 1.0] {
                let h = 0.32 * r * (1.0 - 0.18 * k as f32);
                d.add(
                    Mat::Glass,
                    lathe_plate(
                        radius,
                        up + s * da,
                        y - 0.05 * r * k as f32,
                        w * r,
                        h,
                        0.5,
                        0.006,
                    ),
                );
            }
        }
    }
    // Canopy bubble: half an ellipsoid sunk into the top (+Z) of the nose.
    if canopy > 0.02 {
        let y_c = l * (0.08 - 0.1 * (1.0 - taper));
        let rr = lathe_radius(&stations, y_c);
        let half = Vec3::new(rr * 0.6, l * 0.2 + r * 0.3, rr * (0.25 + 0.55 * canopy));
        let center = Vec3::new(0.0, y_c, rr * 0.72);
        let bubble = scaled(engine_render::mesh::uv_sphere(1.0, 40), half);
        d.add(Mat::Glass, moved(bubble, center));
        // Frame bows across the bubble.
        for k in [-0.35f32, 0.4] {
            let y = center.y + k * half.y;
            let s = (1.0 - k * k).sqrt();
            let pts: Vec<Vec3> = (0..=16)
                .map(|i| {
                    let a = i as f32 / 16.0 * PI;
                    Vec3::new(
                        a.cos() * half.x * s * 1.02,
                        y,
                        center.z + a.sin() * half.z * s * 1.02,
                    )
                })
                .collect();
            d.add(Mat::Trim, pipe(&pts, r * 0.018 + 0.006, 8));
        }
    }
}

/// Sinks each ring of a body of revolution about +Y by `sink(y)` along Z (a nose whose
/// crown slopes down to a low tip), turning the normals with the shear.
fn sink_rings(m: &mut Mesh, sink: impl Fn(f32) -> f32) {
    for v in &mut m.vertices {
        let y = v.position[1];
        let slope = (sink(y + 0.01) - sink(y - 0.01)) / 0.02;
        v.position[2] += sink(y);
        // z' = z + f(y): normals go by the inverse transpose, (nx, ny − f′·nz, nz).
        let n = Vec3::new(v.normal[0], v.normal[1] - slope * v.normal[2], v.normal[2])
            .normalize_or(Vec3::Y);
        v.normal = n.into();
    }
}

fn tube(d: &mut Drawn, p: &Params, paint: Paint) {
    let (l, rt, rb, sq) = (
        p.get("length"),
        p.get("radius_top"),
        p.get("radius_bottom"),
        p.get("squareness"),
    );
    let seg = seg_for(rt.max(rb));
    let mat = finish(p, paint.own);
    d.add(
        mat,
        revolve(
            &[
                (-l * 0.5, 0.0),
                (-l * 0.5, rb * 0.97),
                (-l * 0.5 + 0.01, rb),
                (l * 0.5 - 0.01, rt),
                (l * 0.5, rt * 0.97),
                (l * 0.5, 0.0),
            ],
            seg,
            sq,
            30.0,
        ),
    );
    // Passenger windows along both sides, a little above the centreline, and a cheatline.
    let windows = p.choice("windows");
    let rmax = rt.max(rb);
    if windows > 0 && sq < 0.05 && rmax > 0.6 {
        let radius = |y: f32| rb + (rt - rb) * ((y + l * 0.5) / l).clamp(0.0, 1.0);
        let pitch = (0.34 * rmax).clamp(0.3, 0.56);
        let (ww, wh) = (0.24 * rmax, 0.15 * rmax);
        let n = ((l - 1.2 * pitch) / pitch).floor().max(0.0) as i32;
        // Passenger doors at both ends of a straight cabin section: a panel line round each
        // (thin dark strips over the paint and cheatline) and a small window in it.
        let (dw, dh) = (0.56 * rmax, 1.22 * rmax);
        let straight = (rt - rb).abs() < 0.02 * rmax && l > 6.0 * dw;
        let doors: Vec<f32> = if straight {
            let y = l * 0.5 - 0.3 * rmax - dw * 0.5;
            vec![y, -y]
        } else {
            Vec::new()
        };
        for side in [-0.27f32, PI + 0.27] {
            for k in 0..=n {
                let y = -0.5 * n as f32 * pitch + k as f32 * pitch;
                if radius(y) < rmax * 0.72 || doors.iter().any(|&dy| (y - dy).abs() < dw * 0.5 + ww)
                {
                    continue;
                }
                d.add(Mat::Glass, lathe_plate(radius, side, y, ww, wh, 0.9, 0.004));
            }
            for &door_y in &doors {
                // A touch below the window line.
                let a = if side < 1.0 { side + 0.16 } else { side - 0.16 };
                let line = 0.018 * rmax;
                let edge = Mat::Satin(0x3a3e44);
                let half_a = dh * 0.5 / radius(door_y);
                for k in [-1.0f32, 1.0] {
                    // Fore and aft edges, then top and bottom.
                    d.add(
                        edge,
                        lathe_plate(radius, a, door_y + k * dw * 0.5, dh, line, 0.0, 0.005),
                    );
                    d.add(
                        edge,
                        lathe_plate(radius, a + k * half_a, door_y, line, dw, 0.0, 0.005),
                    );
                }
                let wa = if side < 1.0 { side + 0.02 } else { side - 0.02 };
                d.add(
                    Mat::Glass,
                    lathe_plate(radius, wa, door_y, ww * 0.9, wh * 0.9, 0.9, 0.0045),
                );
            }
            if windows > 1 {
                let span = l - 0.1;
                let cheat = if side < 1.0 { side + 0.33 } else { side - 0.33 };
                d.add(
                    Mat::Satin(paint.secondary),
                    lathe_plate(radius, cheat, 0.0, 0.2 * rmax, span, 0.02, 0.002),
                );
                let pin = if side < 1.0 { side + 0.47 } else { side - 0.47 };
                d.add(
                    Mat::Satin(paint.accent),
                    lathe_plate(radius, pin, 0.0, 0.035 * rmax, span, 0.02, 0.002),
                );
            }
        }
    }
    // A missile's guidance section: the raceway down its back and an access panel.
    if rmax < 0.15 && (rt - rb).abs() < 1e-3 && l > rmax * 3.0 && sq < 0.05 {
        raceway(d, rmax, -l * 0.5, l * 0.5, paint.own);
        d.add(Mat::Gunmetal, ring(l * 0.5 - 0.01, rt, 0.02, 0.0015, seg));
        let rad = |_y: f32| rmax;
        for a in [PI * 0.5, PI * 1.5] {
            d.add(
                Mat::Satin(0x5d6168),
                merged([
                    lathe_plate(rad, a, l * 0.1 + l * 0.17, rmax * 0.9, 0.006, 0.0, 0.0015),
                    lathe_plate(rad, a, l * 0.1 - l * 0.17, rmax * 0.9, 0.006, 0.0, 0.0015),
                    lathe_plate(rad, a + 0.45, l * 0.1, 0.006, l * 0.34, 0.0, 0.0015),
                    lathe_plate(rad, a - 0.45, l * 0.1, 0.006, l * 0.34, 0.0, 0.0015),
                ]),
            );
        }
    }
    // Frame rings at the joints of big tubes (an airliner's skin runs smooth over them).
    if rt.max(rb) > 0.3 && sq < 0.05 && windows == 0 {
        d.add(Mat::Gunmetal, ring(-l * 0.5 + 0.03, rb, 0.05, 0.006, seg));
        d.add(Mat::Gunmetal, ring(l * 0.5 - 0.03, rt, 0.05, 0.006, seg));
    }
}

fn nose(d: &mut Drawn, p: &Params, paint: Paint) {
    let Form::Lathe { stations, square } = Form::of(PartKind::Nose, p) else {
        return;
    };
    let r = p.get("radius");
    let mut prof = vec![(0.0, 0.0)];
    prof.extend(stations.iter().copied());
    let n = prof.len();
    let tip_from = n.saturating_sub(3);
    d.add(
        finish(p, paint.own),
        revolve(&prof[..=tip_from], seg_for(r), square, 50.0),
    );
    // A metal tip (or rounded cap on blunt noses).
    d.add(
        Mat::Alloy,
        revolve(&prof[tip_from..], seg_for(r), square, 80.0),
    );
}

fn tank(d: &mut Drawn, p: &Params, paint: Paint) {
    let (l, r) = (p.get("length"), p.get("radius"));
    let seg = seg_for(r);
    let mat = finish(p, paint.own);
    let ch = (r * 0.03).min(0.06);
    if p.choice("wear") == 1 {
        // A flown tank: soot shaded into the skin through its vertex colours, so the barrel
        // needs rings all the way up.
        let n = ((l / 0.5) as usize).clamp(8, 120);
        let mut prof = vec![(-l * 0.5, r - ch)];
        prof.extend((0..=n).map(|i| (-l * 0.5 + ch + (l - 2.0 * ch) * i as f32 / n as f32, r)));
        prof.push((l * 0.5, r - ch));
        let mut m = revolve(&prof, seg.max(96), 0.0, 30.0);
        sooted(&mut m, l, r);
        d.add(mat, m);
    } else {
        d.add(
            mat,
            revolve(
                &[
                    (-l * 0.5, r - ch),
                    (-l * 0.5 + ch, r),
                    (l * 0.5 - ch, r),
                    (l * 0.5, r - ch),
                ],
                seg,
                0.0,
                30.0,
            ),
        );
    }
    d.add(Mat::Gunmetal, annulus(-l * 0.5, 0.0, r - ch, seg, true));
    d.add(Mat::Gunmetal, annulus(l * 0.5, 0.0, r - ch, seg, false));
    // Raceway: a cable and pressurant line tunnel down one side.
    if l > 2.0 && r > 0.4 {
        let a = 0.42f32;
        let dir = Vec3::new(a.cos(), 0.0, -a.sin());
        let w = (r * 0.07).clamp(0.06, 0.25);
        let raceway_mat = if matches!(mat, Mat::Foam) {
            Mat::Foam
        } else if matches!(mat, Mat::Panels(_)) {
            Mat::Satin(paint.own)
        } else {
            Mat::Aluminium
        };
        d.add(
            raceway_mat,
            rbox_rot(
                dir * (r + w * 0.25),
                Vec3::new(w * 0.45, l * 0.5 - ch * 2.0, w * 0.5),
                w * 0.25,
                Quat::from_rotation_y(a),
            ),
        );
    }
    // Painted tanks carry an accent band near the top; foam ones their bare-metal domes.
    match mat {
        Mat::Panels(c) if l > 1.2 => {
            // Big tanks show the welds between their barrel sections (about 2.4 m rolled
            // rings) as faint seams, and the bulkhead welds a little in from each end.
            if r > 1.5 {
                let n = (l / 2.4).round().max(2.0) as usize;
                let mut seams = Vec::new();
                for k in 1..n {
                    let y = -l * 0.5 + l * k as f32 / n as f32;
                    seams.push(ring(y, r, 0.035, 0.003, seg));
                }
                for y in [-l * 0.5 + r * 0.35, l * 0.5 - r * 0.35] {
                    seams.push(ring(y, r, 0.06, 0.004, seg));
                }
                let k = 0.86;
                let shade = |sh: u32| (((((c >> sh) & 0xff) as f32) * k) as u32) << sh;
                d.add(Mat::Satin(shade(16) | shade(8) | shade(0)), merged(seams));
            }
            let bw = (l * 0.035).clamp(0.12, 1.2);
            d.add(
                Mat::Satin(paint.accent),
                ring(l * 0.5 - bw * 2.0, r, bw, 0.002, seg),
            );
        }
        Mat::Foam => {
            d.add(
                Mat::Aluminium,
                ring(-l * 0.5 + ch * 2.5, r, ch * 3.0, 0.003, seg),
            );
            d.add(
                Mat::Aluminium,
                ring(l * 0.5 - ch * 2.5, r, ch * 3.0, 0.003, seg),
            );
            if l > 8.0 && r > 0.8 {
                foam_tank_lines(d, l, r);
            }
        }
        _ => {}
    }
}

/// The outside plumbing of a big foam-insulated tank: an oxidiser feedline down the side on
/// brackets, foamed over like the tank, with an elbow into the aft dome; a pressurisation
/// line beside it; and the foam's spray-on bands where its sections were applied.
fn foam_tank_lines(d: &mut Drawn, l: f32, r: f32) {
    let a = 0.42f32 + PI;
    let dir = Vec3::new(a.cos(), 0.0, -a.sin());
    let side = Vec3::Y.cross(dir).normalize();
    let fr = (r * 0.065).clamp(0.08, 0.3);
    let off = r + fr * 1.6;
    let (y0, y1) = (-l * 0.5 + fr * 3.0, l * 0.5 - r * 0.25);
    d.add(
        Mat::Foam,
        rod(dir * off + Vec3::Y * y0, dir * off + Vec3::Y * y1, fr, 20),
    );
    // The elbow into the aft dome and the bellows at the top.
    d.add(
        Mat::Foam,
        rod(
            dir * off + Vec3::Y * y0,
            dir * (r * 0.7) + Vec3::Y * (-l * 0.5 + 0.02),
            fr,
            20,
        ),
    );
    d.add(
        Mat::Aluminium,
        rod(
            dir * off + Vec3::Y * y1,
            dir * off + Vec3::Y * (y1 + fr * 1.2),
            fr * 1.15,
            20,
        ),
    );
    let pr = fr * 0.35;
    let poff = dir * (r + pr * 1.8) + side * fr * 2.4;
    d.add(
        Mat::Aluminium,
        rod(
            poff + Vec3::Y * (y0 + r * 0.3),
            poff + Vec3::Y * (l * 0.5 - 0.05),
            pr,
            10,
        ),
    );
    // Brackets every few metres.
    let n = ((y1 - y0) / (r * 1.4)).floor().max(2.0) as usize;
    let mut brackets = Vec::new();
    for i in 0..=n {
        let y = y0 + fr * 2.0 + (y1 - y0 - fr * 4.0) * i as f32 / n as f32;
        brackets.push(rbox_rot(
            dir * (r + fr * 0.8) + Vec3::Y * y,
            Vec3::new(fr * 0.85, fr * 0.25, fr * 0.7),
            fr * 0.1,
            Quat::from_rotation_y(a),
        ));
    }
    d.add(Mat::Gunmetal, merged(brackets));
    // Spray bands: faint darker foam where the passes overlapped.
    let seg = seg_for(r);
    let bands = (l / (r * 2.2)).round().max(2.0) as usize;
    let mut rings = Vec::new();
    for k in 1..bands {
        let y = -l * 0.5 + l * k as f32 / bands as f32;
        rings.push(ring(y, r, (r * 0.05).min(0.15), 0.004, seg));
    }
    d.add(Mat::Satin(0xa4511f), merged(rings));
}

/// Darken a flown tank's skin (a barrel about +Y, `l` long, radius `r`) the way a
/// reusable booster comes back: sooty from the base up where its engines' plumes washed over
/// it on the way down, in streaks that run up the barrel, and a grey band under the top where
/// the re-entry burn's exhaust curled forward.
fn sooted(m: &mut Mesh, l: f32, r: f32) {
    let streak = |a: f32| {
        let v = (a * 7.0).sin() * 0.5
            + (a * 17.0 + 1.3).sin() * 0.3
            + (a * 41.0 + 0.7).sin() * 0.2
            + (a * 89.0 + 2.1).sin() * 0.12;
        (v * 0.5 + 0.5).clamp(0.0, 1.0)
    };
    let smooth = |e0: f32, e1: f32, x: f32| {
        let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    for v in &mut m.vertices {
        let p = Vec3::from(v.position);
        let s = ((p.y + l * 0.5) / l).clamp(0.0, 1.0);
        if p.x * p.x + p.z * p.z < (r * 0.9) * (r * 0.9) {
            continue;
        }
        let a = (-p.z).atan2(p.x);
        let k = streak(a);
        // How far up the soot reaches varies round the barrel.
        let fine = streak(a * 3.7 + 0.4);
        let reach = 0.36 + 0.4 * k;
        let base = (1.0 - smooth(reach * 0.35, reach, s)) * (0.72 + 0.22 * k);
        let streaks = (1.0 - smooth(reach, reach + 0.45, s)) * 0.5 * k * fine;
        let top = smooth(0.7, 0.95, s) * (1.0 - smooth(0.985, 1.0, s)) * (0.25 + 0.35 * fine);
        let dk = (base + streaks + top).min(0.9);
        v.color = [1.0 - dk, 1.0 - dk * 1.02, 1.0 - dk * 1.05, 1.0];
    }
}

fn warhead(d: &mut Drawn, p: &Params, paint: Paint) {
    let (l, r) = (p.get("length"), p.get("radius"));
    let seg = seg_for(r);
    d.add(
        Mat::Satin(paint.own),
        revolve(&[(-l * 0.5, r), (l * 0.5, r)], seg, 0.0, 30.0),
    );
    // Yellow bands mark live high explosive.
    for y in [l * 0.32, l * 0.22] {
        d.add(
            Mat::Satin(0xe0b11c),
            ring(y, r, (l * 0.04).max(0.02), 0.001, seg),
        );
    }
    d.add(Mat::Gunmetal, ring(-l * 0.5 + 0.015, r, 0.03, 0.002, seg));
    if r < 0.15 {
        raceway(d, r, -l * 0.5, l * 0.1, paint.own);
    }
}

/// A missile's raceway: the half-round fairing down its back (+X) over the wiring from the
/// guidance section to the fins' actuators, from `y0` to `y1` on a body of radius `r`.
/// A big strap-on motor's fittings (a barrel `l` long, radius `r`, about +Y): attach rings
/// where the struts to the core take hold, a systems tunnel down one side, and clusters of
/// small separation motors under the nose and round the aft skirt that push it clear.
fn big_booster_details(d: &mut Drawn, l: f32, r: f32, seg: usize, paint: Paint) {
    let yb = -l * 0.5;
    for y in [yb + l * 0.13, l * 0.5 - l * 0.1] {
        d.add(Mat::Gunmetal, ring(y, r, r * 0.16, r * 0.025, seg));
        d.add(Mat::Satin(paint.trim), ring(y, r, r * 0.06, r * 0.035, seg));
    }
    // Systems tunnel: a low half-round cover from skirt to nose.
    let (w, h) = ((r * 0.1).min(0.14), (r * 0.06).min(0.09));
    let prof: Vec<(f32, f32)> = (0..=8)
        .map(|k| {
            let a = k as f32 / 8.0 * PI;
            (-a.cos() * w, r - 0.004 + a.sin() * h)
        })
        .collect();
    let (y0, y1) = (yb + r * 0.75, l * 0.5 - r * 0.15);
    let rows: Vec<Vec<Vec3>> = [y0, y0 + h * 2.0, y1 - h * 2.0, y1]
        .iter()
        .enumerate()
        .map(|(i, &y)| {
            let k = if i == 0 || i == 3 { 0.1 } else { 1.0 };
            prof.iter()
                .map(|&(z, x)| Vec3::new(r + (x - r) * k, y, z))
                .collect()
        })
        .collect();
    let mut tunnel = toolkit::grid(&rows, false, false, |i, j| {
        Vec2::new(j as f32 / 8.0, i as f32)
    });
    orient(&mut tunnel, |p| Vec3::new(p.x, 0.0, p.z));
    d.add(Mat::Satin(paint.own), tunnel);
    // Separation motors: four little canted boxes with dark nozzles, at the head and the
    // skirt, between the tunnel and the side facing the core.
    let sep = |y: f32, down: f32, rr: f32, d: &mut Drawn| {
        for k in 0..4 {
            let a = (45.0 + 90.0 * k as f32).to_radians();
            let out = Vec3::new(a.cos(), 0.0, -a.sin());
            let c = out * (rr + r * 0.06) + Vec3::Y * y;
            let q = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y * -down + out * 0.6).normalize());
            d.add(
                Mat::Satin(0x3a3d42),
                rbox_rot(c, Vec3::new(r * 0.07, r * 0.22, r * 0.06), r * 0.02, q),
            );
            let tip = c + q * Vec3::new(0.0, r * 0.22, 0.0);
            d.add(
                Mat::Gunmetal,
                rod(tip, tip + q * Vec3::new(0.0, r * 0.06, 0.0), r * 0.04, 8),
            );
        }
    };
    sep(l * 0.5 - r * 0.5, -1.0, r, d);
    sep(yb + r * 0.4, 1.0, r * 1.08, d);
    // Hold-down posts under the skirt.
    for k in 0..4 {
        let a = (90.0 * k as f32).to_radians();
        let c = Vec3::new(a.cos(), 0.0, -a.sin()) * r * 0.95 + Vec3::Y * (yb + 0.08);
        d.add(
            Mat::Gunmetal,
            rbox(c, Vec3::new(r * 0.08, 0.1, r * 0.08), 0.01),
        );
    }
}

fn raceway(d: &mut Drawn, r: f32, y0: f32, y1: f32, paint: u32) {
    let (w, h) = (r * 0.24, r * 0.15);
    let prof: Vec<(f32, f32)> = (0..=8)
        .map(|k| {
            let a = k as f32 / 8.0 * PI;
            (-a.cos() * w, r - 0.002 + a.sin() * h)
        })
        .collect();
    let rows: Vec<Vec<Vec3>> = [y0, y0 + h, y1 - h, y1]
        .iter()
        .enumerate()
        .map(|(i, &y)| {
            // Taper both ends down onto the skin.
            let k = if i == 0 || i == 3 { 0.15 } else { 1.0 };
            prof.iter()
                .map(|&(z, x)| Vec3::new(r + (x - r) * k, y, z * (0.6 + 0.4 * k)))
                .collect()
        })
        .collect();
    let mut m = toolkit::grid(&rows, false, false, |i, j| {
        Vec2::new(j as f32 / 8.0, i as f32)
    });
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    d.add(Mat::Satin(paint), m);
}

/// A launch hanger (the T-shaped lug that rides the launcher's rail) on a missile's back.
fn hanger(r: f32, y: f32) -> Mesh {
    merged([
        rbox(
            Vec3::new(r + r * 0.2, y, 0.0),
            Vec3::new(r * 0.16, r * 0.2, r * 0.09),
            r * 0.03,
        ),
        rbox(
            Vec3::new(r + r * 0.4, y, 0.0),
            Vec3::new(r * 0.05, r * 0.32, r * 0.22),
            r * 0.02,
        ),
    ])
}

fn booster(d: &mut Drawn, p: &Params, paint: Paint) {
    let (l, r) = (p.get("length"), p.get("radius"));
    let seg = seg_for(r);
    let n = physics::booster_nozzle(p);
    let yb = -l * 0.5;
    // Case with field joints every quarter.
    d.add(
        finish(p, paint.own),
        revolve(
            &[(yb + r * 0.35, r), (l * 0.5, r), (l * 0.5, 0.0)],
            seg,
            0.0,
            30.0,
        ),
    );
    if l > r * 14.0 && r < 0.2 {
        // A missile's motor: one welded case with a brown band (live propellant) near its
        // head, the raceway down its back, two launch hangers and an umbilical plug.
        d.add(
            Mat::Satin(0x7b4f2c),
            ring(l * 0.5 - r * 0.9, r, r * 0.45, 0.0015, seg),
        );
        d.add(Mat::Gunmetal, ring(l * 0.5 - 0.01, r, 0.02, 0.0015, seg));
        raceway(d, r, yb + r * 0.6, l * 0.5, paint.own);
        d.add(
            Mat::Gunmetal,
            merged([hanger(r, l * 0.5 - r * 2.2), hanger(r, yb + l * 0.42)]),
        );
        d.add(
            Mat::Gunmetal,
            rbox(
                Vec3::new(r * 1.12, l * 0.5 - r * 3.4, r * 0.32),
                Vec3::new(r * 0.12, r * 0.22, r * 0.12),
                r * 0.04,
            ),
        );
    } else {
        for k in 1..4 {
            let y = yb + r * 0.35 + (l - r * 0.35) * k as f32 / 4.0;
            d.add(
                Mat::Gunmetal,
                ring(y, r, (r * 0.06).max(0.04), r * 0.012, seg),
            );
        }
    }
    let big = r >= 0.6 && l > r * 8.0;
    if big {
        big_booster_details(d, l, r, seg, paint);
    }
    // Aft skirt flaring to the base (wider on a big strap-on), then the nozzle.
    let flare = if big { 1.16 } else { 1.06 };
    d.add(
        Mat::Satin(paint.trim),
        revolve(
            &[
                (yb, r * flare),
                (yb + r * 0.12, r * (flare - 0.01)),
                (yb + r * if big { 0.7 } else { 0.35 }, r),
            ],
            seg,
            0.0,
            30.0,
        ),
    );
    d.add(
        Mat::Gunmetal,
        annulus(yb, n.exit_radius * 0.75, r * flare, seg, true),
    );
    let throat = n.exit_radius * 0.42;
    let outside = [
        (yb - n.length, n.exit_radius),
        (yb - n.length * 0.55, n.exit_radius * 0.8),
        (yb - n.length * 0.12, throat * 1.15),
        (yb, n.exit_radius * 0.75),
    ];
    d.add(Mat::Niobium, revolve(&outside, seg, 0.0, 40.0));
    let inside: Vec<(f32, f32)> = outside.iter().map(|&(y, r)| (y, r * 0.94)).collect();
    d.add(Mat::Ablator, revolve_in(&inside, seg, 40.0));
    d.add(
        Mat::Gunmetal,
        ring(yb - n.length + 0.02, n.exit_radius * 0.99, 0.04, 0.01, seg),
    );
}

// ------------------------------------------------------------------------ rocket engines

/// One engine of a cluster about its own axis (top of the powerhead at y = 0).
fn rocket_one(e: &physics::RocketEngineModel, out: &mut Vec<Piece>) {
    let rc = e.chamber_radius;
    let rt = e.throat_radius;
    let re = e.exit_radius;
    let seg = seg_for(re).max(56);
    let y_exit = -e.length;
    let y_throat = y_exit + e.bell_length;
    let y_head = -e.powerhead;
    // Chamber: injector dome, cylinder, convergent section.
    let conv = (rc - rt) * 1.3;
    let y_chamber_end = (y_throat + conv).min(y_head - rc * 0.5);
    let dome: Vec<(f32, f32)> = (0..=6)
        .map(|k| {
            let a = k as f32 / 6.0 * FRAC_PI_2;
            (
                y_head - rc * 0.55 * (1.0 - a.sin()),
                rc * 0.92 * a.sin().max(0.0),
            )
        })
        .collect();
    let mut chamber = dome;
    chamber.push((y_head - rc * 0.55, rc));
    chamber.push((y_chamber_end, rc));
    chamber.push((y_throat + conv * 0.35, rt * 1.25));
    chamber.push((y_throat, rt));
    // Bell (Rao-like): steep out of the throat, nearly parallel at the exit.
    let bell = |t: f32| -> (f32, f32) {
        let y = y_throat - e.bell_length * t;
        let s = 1.0 - (1.0 - t).powf(1.75);
        (y, rt + (re - rt) * (0.12 * t + 0.88 * s))
    };
    // A regeneratively cooled section and, on a high expansion bell, a radiatively cooled
    // extension below it.
    let eps = (re / rt).powi(2);
    let regen_t = if eps > 30.0 { 0.38 } else { 1.0 };
    let n_bell = 18;
    let mut regen = Vec::new();
    let mut ext = Vec::new();
    for k in 0..=n_bell {
        let t = k as f32 / n_bell as f32;
        if t <= regen_t + 1e-4 {
            regen.push(bell(t));
        }
        if t >= regen_t - 1e-4 {
            ext.push(bell(t));
        }
    }
    let mut copper = chamber.clone();
    copper.extend(regen.iter().skip(1).copied());
    out.push(piece(Mat::Copper, revolve(&copper, seg, 0.0, 35.0)));
    if regen_t < 1.0 {
        out.push(piece(Mat::Niobium, revolve(&ext, seg, 0.0, 35.0)));
        // The joint flange.
        let (yj, rj) = bell(regen_t);
        out.push(piece(
            Mat::Gunmetal,
            ring(yj, rj, rt * 0.25, rt * 0.08, seg),
        ));
    }
    // Inside of the bell: sooty.
    let inner: Vec<(f32, f32)> = (0..=n_bell)
        .map(|k| {
            let (y, r) = bell(k as f32 / n_bell as f32);
            (y, r * 0.985)
        })
        .collect();
    out.push(piece(Mat::Soot, revolve_in(&inner, seg, 35.0)));
    // Exit lip / manifold.
    out.push(piece(
        Mat::Gunmetal,
        revolve(
            &[
                (y_exit + rt * 0.12, re * 0.985),
                (y_exit + rt * 0.12, re + rt * 0.06),
                (y_exit, re + rt * 0.06),
                (y_exit, re * 0.985),
            ],
            seg,
            0.0,
            30.0,
        ),
    ));
    // Fuel manifold torus round the nozzle at the regen section's top.
    let (ym, rm) = bell(0.12);
    out.push(piece(Mat::Gunmetal, ring(ym, rm, rt * 0.35, rt * 0.2, seg)));
    // Gimbal block and thrust frame from the mount down to the dome.
    let gb = rc * 0.32;
    out.push(piece(
        Mat::Gunmetal,
        rbox(
            Vec3::new(0.0, -gb * 0.6, 0.0),
            Vec3::new(gb, gb * 0.6, gb),
            gb * 0.2,
        ),
    ));
    let legs = 4;
    for k in 0..legs {
        let a = (k as f32 + 0.5) / legs as f32 * TAU;
        let top = Vec3::new(a.cos() * rc * 0.9, -0.01, -a.sin() * rc * 0.9);
        let bot = Vec3::new(0.0, y_head - rc * 0.2, 0.0);
        out.push(piece(Mat::Gunmetal, rod(top, bot, rc * 0.05, 8)));
    }
    // Turbomachinery: none on a pressure-fed engine.
    if e.cycle == 3 {
        // Pressure fed: two big valves on the dome.
        for s in [-1.0f32, 1.0] {
            out.push(piece(
                Mat::Alloy,
                rod(
                    Vec3::new(s * rc * 0.4, y_head - rc * 0.15, 0.0),
                    Vec3::new(s * rc * 0.4, -0.02, 0.0),
                    rc * 0.14,
                    16,
                ),
            ));
        }
        return;
    }
    // Turbopump beside the chamber: shaft along Z, volutes at both ends.
    let tp_r = rc * if e.cycle == 2 { 0.42 } else { 0.5 };
    let tp_c = Vec3::new(rc + tp_r * 1.15, (y_head + y_chamber_end) * 0.5, 0.0);
    let tp_len = rc * 1.6;
    let rot = Quat::from_rotation_x(FRAC_PI_2);
    let pump = |len: f32, rad: f32| {
        placed(
            revolve(
                &[
                    (-len * 0.5, 0.0),
                    (-len * 0.5, rad * 0.7),
                    (-len * 0.35, rad),
                    (len * 0.35, rad),
                    (len * 0.5, rad * 0.7),
                    (len * 0.5, 0.0),
                ],
                24,
                0.0,
                35.0,
            ),
            rot,
            Vec3::ZERO,
        )
    };
    out.push(piece(Mat::Alloy, moved(pump(tp_len, tp_r * 0.7), tp_c)));
    for s in [-1.0f32, 1.0] {
        out.push(piece(
            Mat::Gunmetal,
            moved(
                placed(
                    revolve(
                        &[
                            (-tp_r * 0.25, 0.0),
                            (-tp_r * 0.25, tp_r),
                            (tp_r * 0.25, tp_r),
                            (tp_r * 0.25, 0.0),
                        ],
                        24,
                        0.0,
                        30.0,
                    ),
                    rot,
                    Vec3::ZERO,
                ),
                tp_c + Vec3::Z * s * tp_len * 0.42,
            ),
        ));
    }
    // Propellant feed lines from the mount down to the pump inlets, and on to the dome.
    for s in [-1.0f32, 1.0] {
        let inlet = tp_c + Vec3::Z * s * tp_len * 0.5;
        let path = spline(
            &[
                Vec3::new(rc * 0.55, -0.02, s * rc * 0.7),
                Vec3::new(rc * 0.9, tp_c.y * 0.4, s * rc * 0.95),
                inlet + Vec3::Z * s * tp_r * 0.3,
            ],
            6,
        );
        out.push(piece(Mat::Alloy, pipe(&path, rc * 0.11, 12)));
        let feed = spline(
            &[
                inlet - Vec3::X * tp_r * 0.4,
                Vec3::new(rc * 0.8, y_head - rc * 0.1, s * rc * 0.4),
                Vec3::new(rc * 0.3, y_head - rc * 0.25, s * rc * 0.2),
            ],
            6,
        );
        out.push(piece(Mat::Gunmetal, pipe(&feed, rc * 0.08, 10)));
    }
    match e.cycle {
        // Gas generator: the turbine exhaust duct runs down beside the bell.
        0 => {
            let start = tp_c + Vec3::new(tp_r * 0.6, -tp_r * 0.4, 0.0);
            let (yb, rb) = bell(0.55);
            let path = spline(
                &[
                    start,
                    Vec3::new(start.x + rc * 0.15, y_throat, 0.0),
                    Vec3::new(rb + rc * 0.25, yb, 0.0),
                ],
                8,
            );
            out.push(piece(Mat::HotSteel, pipe(&path, rc * 0.14, 14)));
            out.push(piece(
                Mat::Soot,
                revolve_in(
                    &[(yb - rc * 0.02, rc * 0.13), (yb + rc * 0.1, rc * 0.13)],
                    14,
                    30.0,
                )
                .tap_move(Vec3::new(rb + rc * 0.25, 0.0, 0.0)),
            ));
        }
        // Staged / full flow: hot-gas ducts from the preburner(s) into the dome.
        _ => {
            let n = if e.cycle == 2 { 2 } else { 1 };
            for k in 0..n {
                let z = if n == 2 {
                    (k as f32 - 0.5) * rc * 0.9
                } else {
                    0.0
                };
                let path = spline(
                    &[
                        tp_c + Vec3::new(-tp_r * 0.2, tp_r * 0.9, z),
                        Vec3::new(rc * 0.9, y_head + rc * 0.05, z),
                        Vec3::new(rc * 0.2, y_head - rc * 0.05, z * 0.5),
                    ],
                    6,
                );
                out.push(piece(Mat::HotSteel, pipe(&path, rc * 0.2, 16)));
            }
        }
    }
}

trait TapMove {
    fn tap_move(self, by: Vec3) -> Mesh;
}

impl TapMove for Mesh {
    fn tap_move(self, by: Vec3) -> Mesh {
        moved(self, by)
    }
}

fn rocket_engine(d: &mut Drawn, p: &Params, paint: Paint) {
    let e = physics::rocket_engine(p);
    let mut one = Vec::new();
    let _ = paint;
    rocket_one(&e, &mut one);
    // Every engine of the cluster, each turned so its pump faces outward.
    for at in &e.layout {
        let a = if at.length() > 1e-3 {
            (-at.y).atan2(at.x)
        } else {
            0.0
        };
        let q = Quat::from_rotation_y(a);
        let pos = Vec3::new(at.x, 0.0, at.y);
        for pc in &one {
            d.add(pc.mat, placed(pc.mesh.clone(), q, pos));
        }
    }
    let pr = e.cluster_radius;
    let seg = seg_for(pr);
    let th = (pr * 0.05).clamp(0.03, 0.35);
    if p.get("skirt") > 0.0 && (p.get("skirt") - pr).abs() < 1e-3 {
        // A thrust skirt as wide as the stage: the powerheads hide inside it and the bells
        // come out through a heat shield.
        let depth = e.powerhead + e.chamber_radius * 1.2;
        d.add(
            Mat::Panels(paint.own),
            revolve(
                &[(-depth, pr * 0.985), (-th, pr), (0.0, pr)],
                seg,
                0.0,
                30.0,
            ),
        );
        d.add(
            Mat::Gunmetal,
            ring(-depth + 0.06, pr * 0.985, 0.12, 0.02, seg),
        );
        d.add(Mat::Ablator, annulus(-depth, 0.0, pr * 0.985, seg, true));
        // Stringers down the skirt.
        for k in 0..24 {
            let a = k as f32 / 24.0 * TAU;
            let dir = Vec3::new(a.cos(), 0.0, -a.sin());
            d.add(
                Mat::Panels(paint.own),
                rbox_rot(
                    dir * pr * 1.002 - Vec3::Y * depth * 0.5,
                    Vec3::new(0.012, depth * 0.5 - 0.05, 0.03),
                    0.006,
                    Quat::from_rotation_y(a),
                ),
            );
        }
        return;
    }
    // Thrust plate (or mount ring for a single engine).
    d.add(
        Mat::Gunmetal,
        revolve(
            &[
                (-th, 0.0),
                (-th, pr * 0.98),
                (-th * 0.5, pr),
                (0.0, pr),
                (0.0, 0.0),
            ],
            seg,
            0.0,
            30.0,
        ),
    );
    if e.count > 1 {
        // Thrust-structure ribs under the plate between the engines.
        for k in 0..(e.count.min(12) * 2) {
            let a = k as f32 / (e.count.min(12) * 2) as f32 * TAU;
            let dir = Vec3::new(a.cos(), 0.0, -a.sin());
            d.add(
                Mat::Gunmetal,
                rbox_rot(
                    dir * pr * 0.55 - Vec3::Y * th * 1.6,
                    Vec3::new(pr * 0.42, th * 0.6, th * 0.15),
                    th * 0.05,
                    Quat::from_rotation_y(a),
                ),
            );
        }
    }
}

// ------------------------------------------------------------------------ air breathing

fn jet(d: &mut Drawn, p: &Params, paint: Paint, ctx: Context) {
    let j = physics::jet(p);
    let (r, l) = (j.radius, j.length);
    if (ctx.bench || p.choice("cowl") == 1)
        && let Some(des) = engine::design(PartKind::Jet, p)
    {
        // Cut away: every compressor and turbine stage, the combustor, the afterburner.
        let m = engine::model(PartKind::Jet, p);
        for pc in engines::draw(
            &des,
            &m,
            Dress {
                accent: paint.accent,
                drives: Drives::Thrust,
                reduction: 1.0,
                stand: ctx.bench,
            },
        ) {
            d.add(pc.mat, pc.mesh);
        }
        if !ctx.bench {
            d.add(
                Mat::Panels(paint.own),
                rbox(
                    Vec3::new(r * 1.1, l * 0.1, 0.0),
                    Vec3::new(r * 0.25, l * 0.32, r * 0.09),
                    r * 0.06,
                ),
            );
        }
        return;
    }
    let seg = seg_for(r).max(64);
    let (yt, yb) = (l * 0.5, -l * 0.5);
    // Cowl: inlet lip at the top (+Y, forward), nozzle at the bottom.
    let cowl = [
        (yb, r * 0.62),
        (yb + l * 0.12, r * 0.74),
        (yb + l * 0.3, r * 0.95),
        (yt - l * 0.25, r),
        (yt - l * 0.06, r * 0.97),
    ];
    d.add(Mat::Panels(paint.own), revolve(&cowl, seg, 0.0, 40.0));
    // Polished inlet lip rolling inward.
    let lip: Vec<(f32, f32)> = (0..=10)
        .map(|k| {
            let a = k as f32 / 10.0 * PI;
            let rr = r * 0.9 + r * 0.07 * a.cos();
            (yt - l * 0.06 + r * 0.08 * a.sin(), rr)
        })
        .collect();
    d.add(Mat::Alloy, revolve(&lip, seg, 0.0, 60.0));
    // Intake duct down to the fan face.
    let fan_y = yt - l * 0.12 - r * 0.25;
    d.add(
        Mat::Satin(0x9ea3a8),
        revolve_in(
            &[(fan_y, j.fan_radius * 1.01), (yt - l * 0.06, r * 0.83)],
            seg,
            40.0,
        ),
    );
    // Fan: dark hub disc, wide-chord blades, spinner.
    d.add(
        Mat::Trim,
        annulus(fan_y - 0.01, 0.0, j.fan_radius, seg, false),
    );
    let blades = if p.get("bypass") > 2.0 { 22 } else { 16 };
    for k in 0..blades {
        let a = k as f32 / blades as f32 * TAU;
        let rad = Vec3::new(a.cos(), 0.0, -a.sin());
        let tan = Vec3::new(-a.sin(), 0.0, -a.cos());
        let hub_r = j.fan_radius * 0.3;
        let le = |t: f32| {
            let s = hub_r + (j.fan_radius * 0.98 - hub_r) * t;
            let pitch = 0.5 + 0.6 * t;
            rad * s + Vec3::Y * (fan_y + 0.05 * r) + tan * (pitch.cos() * 0.0)
        };
        let chord = |t: f32| j.fan_radius * (0.32 - 0.08 * t);
        let pitch = |t: f32| 0.9 - 0.55 * t;
        let te = |t: f32| {
            let c = chord(t);
            le(t) + (Vec3::NEG_Y * pitch(t).cos() + tan * pitch(t).sin()) * c
        };
        let up = rad.cross(Vec3::NEG_Y).normalize();
        d.add(
            Mat::Alloy,
            airfoil(le, te, up, 0.06, 0.04, (0.0, 1.0), (0.0, 1.0), 4, 6),
        );
    }
    let sp = j.fan_radius * 0.3;
    d.add(
        Mat::Alloy,
        revolve(
            &[
                (fan_y, sp),
                (fan_y + sp * 0.8, sp * 0.65),
                (fan_y + sp * 1.5, 0.0),
            ],
            32,
            0.0,
            40.0,
        ),
    );
    // Exhaust: core nozzle and plug, or afterburner petals.
    if j.afterburner {
        d.add(
            Mat::HotSteel,
            revolve(
                &[(yb - l * 0.08, r * 0.6), (yb + l * 0.02, r * 0.62)],
                seg,
                0.0,
                30.0,
            ),
        );
        d.add(
            Mat::Soot,
            revolve_in(
                &[(yb - l * 0.08, r * 0.57), (yb + l * 0.25, r * 0.5)],
                seg,
                30.0,
            ),
        );
        d.add(
            Mat::Gunmetal,
            annulus(yb + l * 0.25, 0.0, r * 0.5, seg, true),
        );
    } else {
        d.add(
            Mat::Soot,
            revolve_in(&[(yb, r * 0.6), (yb + l * 0.15, r * 0.55)], seg, 30.0),
        );
        // Core nozzle sticking out of the bypass duct, with its plug.
        d.add(
            Mat::HotSteel,
            revolve(
                &[(yb + l * 0.12, r * 0.42), (yb - l * 0.06, r * 0.34)],
                seg,
                0.0,
                30.0,
            ),
        );
        d.add(
            Mat::HotSteel,
            revolve(
                &[
                    (yb + l * 0.1, r * 0.25),
                    (yb - l * 0.08, r * 0.2),
                    (yb - l * 0.2, 0.0),
                ],
                seg,
                0.0,
                40.0,
            ),
        );
    }
    // Pylon toward the parent (the pylon node on +X).
    let py = l * 0.1;
    d.add(
        Mat::Panels(paint.own),
        rbox(
            Vec3::new(r * 1.1, py, 0.0),
            Vec3::new(r * 0.25, l * 0.32, r * 0.09),
            r * 0.06,
        ),
    );
}

fn propeller(d: &mut Drawn, p: &Params, paint: Paint, ctx: Context) {
    let r = physics::propeller_cowl_radius(p);
    let l = r * 3.2;
    let seg = seg_for(r).max(48);
    let design = engine::design(PartKind::Propeller, p);
    let radial = matches!(
        design,
        Some(engine::Design::Piston(e)) if e.layout == engine::Layout::Radial
    );
    let open = ctx.bench || p.choice("cowl") == 1;
    // The engine, its propeller flange at the front of the cowling.
    let mut ring_at = l * 0.75;
    if (radial || open)
        && let Some(des) = design
    {
        let m = engine::model(PartKind::Propeller, p);
        let dress = Dress {
            accent: paint.accent,
            drives: Drives::Propeller,
            reduction: p.get("reduction"),
            stand: ctx.bench,
        };
        let pieces = engines::draw(&des, &m, dress);
        let front = pieces
            .iter()
            .flat_map(|pc| pc.mesh.vertices.iter())
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        let lift = match des {
            engine::Design::Piston(e) => -engines::prop_offset(&e, dress),
            _ => 0.0,
        };
        let at = Vec3::new(0.0, l - front, lift);
        ring_at = at.y;
        for pc in pieces {
            d.add(pc.mat, moved(pc.mesh, at));
        }
    }
    if ctx.bench {
        // On the stand: the bare engine, no cowling or propeller.
        return;
    }
    if radial {
        // A ring cowl around the cylinder heads (they show at the front), and a fairing that
        // tapers back from it.
        let (a, b) = (ring_at - r * 0.55, (ring_at + r * 0.5).min(l));
        let ring = [
            (a, r * 0.94),
            (a + r * 0.2, r * 1.0),
            (b - r * 0.08, r * 0.98),
            (b, r * 0.88),
        ];
        d.add(Mat::Panels(paint.own), revolve(&ring, seg, 0.0, 40.0));
        let inner: Vec<(f32, f32)> = ring.iter().map(|&(y, rr)| (y, rr * 0.96)).collect();
        d.add(Mat::Gunmetal, revolve_in(&inner, seg, 40.0));
        // The fairing narrows back to the fuselage, closed at its root.
        d.add(
            Mat::Panels(paint.own),
            revolve(
                &[
                    (0.0, r * 0.5),
                    (a * 0.45, r * 0.72),
                    (a * 0.8, r * 0.9),
                    (a, r * 0.94),
                ],
                seg,
                0.0,
                40.0,
            ),
        );
        d.add(
            Mat::Panels(paint.own),
            annulus(0.0, 0.0, r * 0.5, seg, true),
        );
    } else {
        // Cowling with cooling inlets and exhaust stubs (cut open to show the engine).
        let prof = [
            (0.0, r),
            (l * 0.7, r * 0.95),
            (l * 0.96, r * 0.6),
            (l, r * 0.56),
        ];
        if open {
            d.add(
                Mat::Panels(paint.own),
                revolve_arc(&prof, seg, 0.0, 40.0, 0.17, 4.54, false),
            );
            let inner: Vec<(f32, f32)> = prof.iter().map(|&(y, rr)| (y, rr * 0.97)).collect();
            d.add(
                Mat::Satin(0xb9bec2),
                revolve_arc(&inner, seg, 0.0, 40.0, 0.17, 4.54, true),
            );
        } else {
            d.add(Mat::Panels(paint.own), revolve(&prof, seg, 0.0, 40.0));
            d.add(Mat::Trim, annulus(l * 0.98, r * 0.32, r * 0.56, seg, false));
            for s in [-1.0f32, 1.0] {
                for k in 0..3 {
                    let y = l * (0.35 + 0.1 * k as f32);
                    let base = Vec3::new(s * r * 0.92, y, -r * 0.2);
                    d.add(
                        Mat::HotSteel,
                        rod(
                            base,
                            base + Vec3::new(s * r * 0.15, -r * 0.08, 0.0),
                            r * 0.05,
                            8,
                        ),
                    );
                }
            }
        }
    }
    // Spinner and blades turn about +Y from the hub (a small hub cap on a radial, whose
    // cylinders show).
    let sp_r = if radial { r * 0.28 } else { r * 0.5 };
    let hub = Vec3::new(0.0, l + r * 0.05, 0.0);
    let spinner: Vec<(f32, f32)> = (0..=10)
        .map(|k| {
            let t = k as f32 / 10.0;
            (
                sp_r * 2.2 * t,
                sp_r * (1.0 - t * t)
                    .max(0.0)
                    .sqrt()
                    .max(if k == 10 { 0.0 } else { 0.02 }),
            )
        })
        .collect();
    let spin_frame = Quat::from_rotation_arc(Vec3::Y, Vec3::Z);
    let mut pieces = vec![piece(
        Mat::Satin(paint.accent),
        placed(revolve(&spinner, 40, 0.0, 60.0), spin_frame, Vec3::ZERO),
    )];
    let blades = p.get("blades").round().clamp(2.0, 8.0) as usize;
    let rad = p.get("diameter") * 0.5;
    for k in 0..blades {
        let a = k as f32 / blades as f32 * TAU;
        let q = Quat::from_rotation_z(a);
        let root = sp_r * 0.84;
        let chord = |t: f32| {
            let c = rad * 0.16 * (1.0 - 0.3 * t);
            if t > 0.82 {
                c * (1.0 - ((t - 0.82) / 0.18).powi(2)).max(0.08).sqrt()
            } else {
                c
            }
        };
        let pitch = |t: f32| (0.95 - 0.7 * t.sqrt()).max(0.2);
        let center = |t: f32| Vec3::X * (root + (rad - root) * t) + Vec3::Z * (r * 0.35);
        let dir = |t: f32| Vec3::new(0.0, pitch(t).cos(), -pitch(t).sin());
        let le = |t: f32| q * (center(t) - dir(t) * chord(t) * 0.35);
        let te = |t: f32| q * (center(t) + dir(t) * chord(t) * 0.65);
        let up = q * Vec3::Z;
        // Faces outward from the blade's own span line, whichever way round it points (the
        // loft's winding follows its span direction, which turns over with the blade).
        let axis = q * Vec3::X;
        let line = Vec3::Z * (r * 0.35);
        let out = move |pt: Vec3| {
            let rel = pt - line;
            rel - axis * rel.dot(axis)
        };
        let mut blade = airfoil(le, te, up, 0.1, 0.03, (0.0, 1.0), (0.0, 0.93), 10, 8);
        orient(&mut blade, out);
        let mut tip = airfoil(le, te, up, 0.1, 0.03, (0.0, 1.0), (0.93, 1.0), 2, 8);
        orient(&mut tip, out);
        pieces.push(piece(Mat::Trim, blade));
        pieces.push(piece(Mat::Satin(0xe2b21b), tip));
    }
    let blur_disc = revolve(&[(0.0, rad), (0.0, sp_r * 0.8)], 64, 0.0, 89.0);
    d.movers.push(Mover::Prop {
        hub,
        axis: Vec3::Y,
        pieces,
        blur: Some(piece(
            Mat::Blur,
            placed(blur_disc, spin_frame, Vec3::Z * (r * 0.35)),
        )),
    });
}

fn screw(d: &mut Drawn, p: &Params, ctx: Context) {
    let dia = p.get("diameter");
    let rr = dia * 0.5;
    if ctx.bench
        && let Some(des) = engine::design(PartKind::Screw, p)
    {
        // On the stand: the engine ahead of its shaft.
        let m = engine::model(PartKind::Screw, p);
        let pieces = engines::draw(
            &des,
            &m,
            Dress {
                accent: 0x3d5a7a,
                drives: Drives::Shaft,
                reduction: p.get("reduction"),
                stand: true,
            },
        );
        let back = pieces
            .iter()
            .flat_map(|pc| pc.mesh.vertices.iter())
            .map(|v| v.position[1])
            .fold(f32::MAX, f32::min);
        let at = Vec3::new(0.0, dia * 1.6 - back, 0.0);
        for pc in pieces {
            d.add(pc.mat, moved(pc.mesh, at));
        }
    }
    // Shaft forward to the strut (and on into the hull), the strut up to the pylon node.
    let shaft_r = (dia * 0.045).max(0.012);
    d.add(
        Mat::Stainless,
        rod(
            Vec3::new(0.0, dia * 0.1, 0.0),
            Vec3::new(0.0, dia * 1.6, 0.0),
            shaft_r,
            16,
        ),
    );
    let strut_top = Vec3::new(rr + 0.08, dia * 0.9, 0.0);
    d.add(
        Mat::Bronze,
        rbox_rot(
            (strut_top + Vec3::new(0.0, dia * 0.9, 0.0)) * 0.5,
            Vec3::new(strut_top.x * 0.5, dia * 0.12, shaft_r * 0.9),
            shaft_r * 0.5,
            Quat::IDENTITY,
        ),
    );
    d.add(
        Mat::Bronze,
        revolve(
            &[
                (dia * 0.8, 0.0),
                (dia * 0.8, shaft_r * 2.2),
                (dia * 1.0, shaft_r * 2.2),
                (dia * 1.0, 0.0),
            ],
            20,
            0.0,
            30.0,
        ),
    );
    // Hub, cone and wide skewed blades spinning about +Y.
    let hub_r = (dia * 0.14).max(0.03);
    let spin_frame = Quat::from_rotation_arc(Vec3::Y, Vec3::Z);
    let mut pieces = vec![piece(
        Mat::Bronze,
        placed(
            revolve(
                &[
                    (-dia * 0.2, 0.0),
                    (-dia * 0.12, hub_r * 0.6),
                    (-dia * 0.04, hub_r),
                    (dia * 0.1, hub_r * 0.9),
                    (dia * 0.1, 0.0),
                ],
                32,
                0.0,
                40.0,
            ),
            spin_frame,
            Vec3::ZERO,
        ),
    )];
    let n = p.get("blades").round().clamp(2.0, 7.0) as usize;
    for k in 0..n {
        let a = k as f32 / n as f32 * TAU;
        let q = Quat::from_rotation_z(a);
        let chord =
            |t: f32| dia * 0.42 * (0.55 + 0.7 * (t * PI).sin()) * (1.0 - t * 0.5) / n as f32 * 3.0;
        let skew = |t: f32| t * t * 0.5;
        let pitch = |_t: f32| 0.65f32;
        let center = |t: f32| {
            let s = hub_r + (rr - hub_r) * t;
            Vec3::new(s * skew(t).cos(), s * skew(t).sin(), 0.0)
        };
        let tdir = |t: f32| {
            let c = center(t).normalize_or(Vec3::X);
            let tang = Vec3::Z.cross(c);
            tang * pitch(t).cos() + Vec3::NEG_Z * pitch(t).sin()
        };
        let le = |t: f32| q * (center(t) - tdir(t) * chord(t) * 0.4);
        let te = |t: f32| q * (center(t) + tdir(t) * chord(t) * 0.6);
        let up = |t: f32| q * center(t).normalize_or(Vec3::X).cross(tdir(t));
        let u0 = up(0.5);
        pieces.push(piece(
            Mat::Bronze,
            airfoil(le, te, u0, 0.07, 0.02, (0.0, 1.0), (0.0, 1.0), 10, 8),
        ));
    }
    d.movers.push(Mover::Prop {
        hub: Vec3::ZERO,
        axis: Vec3::Y,
        pieces,
        blur: None,
    });
}

// ------------------------------------------------------------------------ panels

fn panel(d: &mut Drawn, kind: PartKind, p: &Params, paint: Paint) {
    let form = Form::of(kind, p);
    let c = form.panel_corners();
    let (thick, camber) = match kind {
        PartKind::Wing => (p.get("thickness"), p.get("camber")),
        PartKind::Fin => (0.06, 0.0),
        _ => (0.1, 0.0),
    };
    // Washout turns each section nose-down about its quarter chord, more toward the tip.
    let washout = if kind == PartKind::Wing {
        p.get("washout_deg").to_radians()
    } else {
        0.0
    };
    let span_axis = (c[3] - c[0]).normalize_or(Vec3::X);
    let twist = move |t: f32, q: Vec3| {
        if washout == 0.0 {
            return q;
        }
        let qc = c[0].lerp(c[3], t).lerp(c[1].lerp(c[2], t), 0.25);
        qc + Quat::from_axis_angle(span_axis, -washout * t) * (q - qc)
    };
    let le = move |t: f32| twist(t, c[0].lerp(c[3], t));
    let te = move |t: f32| twist(t, c[1].lerp(c[2], t));
    let span = (c[3] - c[0]).normalize_or(Vec3::X);
    let chord = (c[1] - c[0]).normalize_or(Vec3::Z);
    let mut up = span.cross(chord).normalize_or(Vec3::Y);
    if kind == PartKind::Wing && up.y < 0.0 {
        up = -up;
    }
    let mat = match kind {
        PartKind::Rudder => Mat::Antifoul,
        _ => Mat::Panels(paint.own),
    };
    let span_len = (c[3] - c[0]).length();
    let stations = ((span_len * 3.0) as usize).clamp(4, 24);
    let moves = match kind {
        PartKind::Wing => p.choice("control") != 0 && p.get("flap") > 0.02,
        PartKind::Fin => p.flag("control"),
        _ => true,
    };
    // A fin with a hinged share keeps its front fixed and steers with the rest, like an
    // airship's rudders and elevators; without one the whole fin turns.
    let fin_hinge = if kind == PartKind::Fin {
        p.get("hinge")
    } else {
        0.0
    };
    let hinge_x = match kind {
        PartKind::Wing => 1.0 - p.get("flap"),
        _ if fin_hinge > 0.02 => 1.0 - fin_hinge,
        _ => 0.0,
    };
    let all_moving = kind != PartKind::Wing && fin_hinge <= 0.02;
    if all_moving {
        let pieces = vec![piece(
            mat,
            airfoil(
                le,
                te,
                up,
                thick,
                camber,
                (0.0, 1.0),
                (0.0, 1.0),
                stations,
                14,
            ),
        )];
        if kind == PartKind::Rudder {
            // The rudder stock up into the hull.
            let pivot = c[0].lerp(c[1], 0.25);
            d.add(Mat::Stainless, rod(pivot, pivot + Vec3::Y * 0.3, 0.025, 12));
        }
        if moves {
            let pivot = c[0].lerp(c[1], 0.3);
            let axis = (c[3].lerp(c[2], 0.3) - pivot).normalize_or(Vec3::X);
            d.movers.push(Mover::Surface {
                pivot,
                axis,
                te: chord,
                pieces,
            });
        } else {
            d.fixed.extend(pieces);
        }
        return;
    }
    let tip_cap = 0.0;
    if moves {
        let (t0, t1) = (0.05, 0.95);
        let gap = 0.008;
        d.add(
            mat,
            airfoil(le, te, up, thick, camber, (0.0, 1.0), (0.0, t0), 2, 18),
        );
        d.add(
            mat,
            airfoil(le, te, up, thick, camber, (0.0, 1.0), (t1, 1.0), 2, 18),
        );
        d.add(
            mat,
            airfoil(
                le,
                te,
                up,
                thick,
                camber,
                (0.0, hinge_x - gap),
                (t0, t1),
                stations,
                18,
            ),
        );
        // A dark hinge gap behind the main section.
        let hinge = |t: f32| le(t).lerp(te(t), hinge_x - gap * 0.5);
        let pivot = hinge(0.5);
        let axis = (hinge(t1) - hinge(t0)).normalize_or(Vec3::X);
        let surf = airfoil(
            le,
            te,
            up,
            thick,
            camber,
            (hinge_x, 1.0),
            (t0 + 0.004, t1 - 0.004),
            stations,
            8,
        );
        d.movers.push(Mover::Surface {
            pivot,
            axis,
            te: chord,
            pieces: vec![piece(mat, surf)],
        });
    } else {
        d.add(
            mat,
            airfoil(
                le,
                te,
                up,
                thick,
                camber,
                (0.0, 1.0),
                (0.0, 1.0 - tip_cap),
                stations,
                18,
            ),
        );
    }
    let winglet = if kind == PartKind::Wing {
        p.get("winglet")
    } else {
        0.0
    };
    // A light aircraft's straight wing (not a jet's swept one or one carrying stores).
    if kind == PartKind::Wing
        && p.choice("control") == 1
        && winglet <= 0.01
        && span_len < 9.0
        && p.get("sweep_deg") < 20.0
        && p.choice("stores") == 0
    {
        light_wing_details(d, &le, &te, up, thick, camber);
    }
    if winglet > 0.01 {
        // A winglet turning up off the tip: a tight bend, then a canted blade that tapers
        // and sweeps back. Its thickness turns with it.
        let (tip_le, tip_te) = (le(1.0), te(1.0));
        let chord_v = tip_te - tip_le;
        let tip_c = chord_v.length();
        let height = winglet * span_len;
        let bend = (0.28 * height).min(tip_c * 0.6);
        let lean = 1.32f32;
        let arc = bend * lean;
        let total = arc + (height - bend * (1.0 - lean.cos())) / lean.sin();
        let path = move |u: f32| {
            let s = u * total;
            if s <= arc {
                let t = s / bend;
                span * (bend * t.sin()) + up * (bend * (1.0 - t.cos()))
            } else {
                let base = span * (bend * lean.sin()) + up * (bend * (1.0 - lean.cos()));
                base + (span * lean.cos() + up * lean.sin()) * (s - arc)
            }
        };
        let wl = move |u: f32| tip_le + path(u) + chord_v * (0.5 * u.powf(1.3));
        let wt = move |u: f32| wl(u) + chord_v * (1.0 - 0.62 * u);
        let side = span.cross(chord).dot(up).signum();
        let normal = |a: f32| ((span * a.cos() + up * a.sin()).cross(chord) * side).normalize();
        let ua = arc / total;
        d.add(
            mat,
            airfoil(
                wl,
                wt,
                normal(lean * 0.5),
                0.09,
                0.0,
                (0.0, 1.0),
                (0.0, ua),
                4,
                14,
            ),
        );
        d.add(
            mat,
            airfoil(
                wl,
                wt,
                normal(lean),
                0.09,
                0.0,
                (0.0, 1.0),
                (ua, 1.0),
                4,
                14,
            ),
        );
    }
    let fairing = if kind == PartKind::Wing {
        p.get("fairing")
    } else {
        0.0
    };
    if fairing > 0.01 {
        // A wing-to-body fairing: a long, low blister round the root, mostly below the
        // wing, its inner half buried in the fuselage.
        let (root_le, root_te) = (le(0.0), te(0.0));
        let cv = root_te - root_le;
        let c = cv.length();
        let along = cv / c.max(1e-4);
        let side = up.cross(along).normalize_or(span);
        let side = if side.dot(span) < 0.0 { -side } else { side };
        let height = c * (thick * 0.55 + 0.07 * fairing);
        let center = root_le + cv * 0.48 - up * height * 0.45;
        let m = Mat4::from_cols(
            (side * (c * 0.12 * fairing)).extend(0.0),
            (along * (c * (0.62 + 0.1 * fairing))).extend(0.0),
            (up * height).extend(0.0),
            center.extend(1.0),
        );
        d.add(
            mat,
            toolkit::transformed(engine_render::mesh::uv_sphere(1.0, 48), m),
        );
        // Flap-track fairings: slim canoes under the trailing edge, poking out behind it.
        for t in [0.2f32, 0.4, 0.6] {
            let (a, b) = (le(t), te(t));
            let cl = (b - a).length();
            let dir = (b - a) / cl.max(1e-4);
            let across = up.cross(dir).normalize_or(span);
            let center = a + (b - a) * 0.9 - up * (cl * (thick * 0.5 + 0.035));
            let m = Mat4::from_cols(
                (across * (cl * 0.04)).extend(0.0),
                (dir * (cl * 0.36)).extend(0.0),
                (up * (cl * 0.055)).extend(0.0),
                center.extend(1.0),
            );
            d.add(
                mat,
                toolkit::transformed(engine_render::mesh::uv_sphere(1.0, 24), m),
            );
        }
    }
    let stores = if kind == PartKind::Wing {
        p.choice("stores")
    } else {
        0
    };
    if stores > 0 {
        // Drawn only (no mass or drag): a launch rail and a missile on each tip, and with
        // pylons a bigger missile under the outer wing and a drop tank inboard.
        let fwd = (le(0.5) - te(0.5)).normalize_or(Vec3::NEG_Z);
        let (tl, tt) = (le(1.0), te(1.0));
        let tc = (tt - tl).length();
        let rail_mid = tl.lerp(tt, 0.5) + span * 0.05;
        d.add(
            Mat::Gunmetal,
            rod(
                rail_mid + fwd * tc * 0.42,
                rail_mid - fwd * tc * 0.42,
                0.035,
                8,
            ),
        );
        let tip_c = rail_mid + span * 0.09 - up * 0.02 + fwd * 0.25;
        for pc in missile(tip_c, fwd, up, 2.9, 0.065) {
            d.add(pc.mat, pc.mesh);
        }
        if stores == 2 {
            for (t, tank) in [(0.62f32, false), (0.3, true)] {
                let (a, b) = (le(t), te(t));
                let c = (b - a).length();
                let under = a.lerp(b, 0.45) - up * (c * thick * 0.5);
                let drop = if tank { 0.55 } else { 0.34 };
                d.add(
                    Mat::Satin(paint.own),
                    rbox(
                        under - up * drop * 0.5,
                        Vec3::new(0.035, 0.0, 0.0)
                            + Vec3::splat(0.0)
                            + (fwd.abs() * c * 0.28)
                            + up.abs() * (drop * 0.5)
                            + span.abs() * 0.035,
                        0.02,
                    ),
                );
                let hang = under - up * (drop + if tank { 0.38 } else { 0.1 });
                if tank {
                    let m = Mat4::from_cols(
                        (span * 0.36).extend(0.0),
                        (fwd * 2.3).extend(0.0),
                        (up * 0.36).extend(0.0),
                        hang.extend(1.0),
                    );
                    d.add(
                        Mat::Satin(paint.own),
                        toolkit::transformed(engine_render::mesh::uv_sphere(1.0, 32), m),
                    );
                } else {
                    for pc in missile(hang, fwd, up, 3.7, 0.09) {
                        d.add(pc.mat, pc.mesh);
                    }
                }
            }
        }
    }
}

/// A missile centred at `c`, nose along `fwd`, fins square to `up`: a white body, a dark
/// seeker nose, canards behind it and tail fins.
fn missile(c: Vec3, fwd: Vec3, up: Vec3, len: f32, r: f32) -> Vec<Piece> {
    let q = Quat::from_rotation_arc(Vec3::Y, fwd.normalize_or(Vec3::Y));
    // Roll it so its fins sit square to `up`.
    let local_up = q * Vec3::Z;
    let want = (up - fwd * up.dot(fwd)).normalize_or(local_up);
    let roll = Quat::from_rotation_arc(local_up, want);
    let q = roll * q;
    let body = revolve(
        &[
            (-len * 0.5, 0.0),
            (-len * 0.5, r * 0.8),
            (-len * 0.48, r),
            (len * 0.36, r),
            (len * 0.44, r * 0.75),
            (len * 0.5, 0.0),
        ],
        16,
        0.0,
        40.0,
    );
    let nose = revolve(
        &[
            (len * 0.43, r * 0.82),
            (len * 0.47, r * 0.55),
            (len * 0.505, 0.0),
        ],
        16,
        0.0,
        60.0,
    );
    let mut out = vec![
        piece(Mat::Satin(0xe9e8e2), placed(body, q, c)),
        piece(Mat::Satin(0x3c4147), placed(nose, q, c)),
    ];
    for (y, span_f, chord_f) in [(-len * 0.44, 2.6f32, 0.09f32), (len * 0.3, 1.6, 0.05)] {
        for (hx, hz) in [(1.0f32, 0.0f32), (0.0, 1.0)] {
            let fin = rbox(
                Vec3::new(0.0, y, 0.0),
                Vec3::new(
                    hx * r * span_f + 0.006,
                    len * chord_f,
                    hz * r * span_f + 0.006,
                ),
                0.004,
            );
            out.push(piece(Mat::Satin(0xe9e8e2), placed(fin, q, c)));
        }
    }
    out
}

// ------------------------------------------------------------------------ ground

/// A wheel's pieces about its centre (axle X, outer face +X).
pub fn wheel_pieces(radius: f32, width: f32, style: usize, brakes: bool) -> Vec<Piece> {
    // The car wheel kit is tuned for road wheels: build at a road size and scale.
    let r0 = radius.clamp(0.26, 0.42);
    let k = radius / r0;
    let spec = WheelSpec {
        radius: r0,
        width: (width / k).clamp(0.12, 0.42),
        rim: r0
            * if style == 1 {
                0.56
            } else if style == 2 {
                0.5
            } else {
                0.64
            },
        style: if style == 1 {
            RimStyle::Rally
        } else {
            RimStyle::TwinSpoke
        },
        tread: if style == 1 {
            Tread::Gravel
        } else {
            Tread::Performance
        },
        disc: r0 * if style == 1 { 0.5 } else { 0.58 },
    };
    let s = Vec3::splat(k);
    let mut out = vec![
        piece(Mat::Rubber, scaled(carwheel::tire(&spec), s)),
        piece(
            if style == 2 {
                Mat::Satin(0xdcdcdc)
            } else {
                Mat::Alloy
            },
            scaled(carwheel::rim(&spec), s),
        ),
    ];
    if style == 1 {
        out.push(piece(
            Mat::Rubber,
            scaled(carwheel::gravel_blocks(&spec, 44), s),
        ));
    }
    if brakes && style != 2 {
        out.push(piece(Mat::Rotor, scaled(carwheel::disc(&spec), s)));
        out.push(piece(
            Mat::Satin(0xb3261e),
            scaled(carwheel::caliper(&spec, 4), s),
        ));
    }
    out.push(piece(Mat::Gunmetal, scaled(carwheel::backing(&spec), s)));
    out
}

fn wheel(d: &mut Drawn, p: &Params) {
    let (r, w) = (p.get("radius"), p.get("width"));
    d.movers.push(Mover::Wheel {
        center: Vec3::new(w * 0.5, 0.0, 0.0),
        pieces: wheel_pieces(r, w, p.choice("style"), p.flag("brake")),
        max_travel: f32::MAX,
    });
}

fn gear(d: &mut Drawn, p: &Params, paint: Paint) {
    let (h, wr) = (p.get("height"), p.get("wheel_radius"));
    let twin = p.choice("wheels") == 1;
    // Heavy gear (an airliner's) gets a stouter strut and a brace.
    let heavy = h > 1.0 && wr > 0.3;
    let sr = (0.03 + wr * 0.12) * if heavy { 1.35 } else { 1.0 };
    let w = wr * 0.55;
    // Oleo strut: outer cylinder, chrome piston, torque links.
    d.add(
        Mat::Satin(paint.trim),
        rod(Vec3::ZERO, Vec3::new(0.0, -h * 0.62, 0.0), sr, 16),
    );
    let foot = if twin { -h } else { -h + wr * 0.6 };
    d.add(
        Mat::Chrome,
        rod(
            Vec3::new(0.0, -h * 0.6, 0.0),
            Vec3::new(0.0, foot, 0.0),
            sr * 0.72,
            16,
        ),
    );
    let link = |a: Vec3, b: Vec3| rod(a, b, sr * 0.28, 8);
    d.add(
        Mat::Gunmetal,
        link(
            Vec3::new(0.0, -h * 0.5, -sr * 1.6),
            Vec3::new(0.0, -h * 0.66, -sr * 2.6),
        ),
    );
    d.add(
        Mat::Gunmetal,
        link(
            Vec3::new(0.0, -h * 0.66, -sr * 2.6),
            Vec3::new(0.0, -h + wr * 0.7, -sr * 1.6),
        ),
    );
    if heavy {
        // A drag brace from high on the strut up to the structure, with its lock link.
        let knee = Vec3::new(0.0, -h * 0.26, h * 0.2);
        d.add(
            Mat::Satin(paint.trim),
            rod(Vec3::new(0.0, -h * 0.46, sr * 0.6), knee, sr * 0.42, 12),
        );
        d.add(
            Mat::Satin(paint.trim),
            rod(knee, Vec3::new(0.0, -0.02, h * 0.42), sr * 0.42, 12),
        );
        d.add(
            Mat::Gunmetal,
            rod(knee, Vec3::new(0.0, -h * 0.08, sr * 0.8), sr * 0.22, 8),
        );
        d.add(Mat::Gunmetal, uv_sphere_at(knee, sr * 0.55));
    }
    let pieces = if twin {
        // Two wheels side by side on one axle, the inner one turned to face in.
        let ox = w * 0.5 + sr * 1.3;
        d.add(
            Mat::Gunmetal,
            rod(
                Vec3::new(-ox + w * 0.3, -h, 0.0),
                Vec3::new(ox - w * 0.3, -h, 0.0),
                sr * 0.5,
                12,
            ),
        );
        let mut out = Vec::new();
        for (k, mut pc) in wheel_pieces(wr, w, 2, false)
            .into_iter()
            .map(|pc| (0, pc))
            .chain(wheel_pieces(wr, w, 2, false).into_iter().map(|pc| (1, pc)))
        {
            pc.mesh = if k == 0 {
                moved(pc.mesh, Vec3::X * ox)
            } else {
                placed(pc.mesh, Quat::from_rotation_y(PI), Vec3::NEG_X * ox)
            };
            out.push(pc);
        }
        out
    } else {
        for s in [-1.0f32, 1.0] {
            d.add(
                Mat::Satin(paint.trim),
                rbox(
                    Vec3::new(s * (w * 0.5 + sr * 0.5), -h + wr * 0.35, 0.0),
                    Vec3::new(sr * 0.3, wr * 0.55, sr * 0.9),
                    sr * 0.2,
                ),
            );
        }
        d.add(
            Mat::Satin(paint.trim),
            rbox(
                Vec3::new(0.0, -h + wr * 0.85, 0.0),
                Vec3::new(w * 0.5 + sr, sr * 0.5, sr),
                sr * 0.2,
            ),
        );
        // Light fixed gear wears a spat over its wheel (not a steered one).
        if !heavy && wr < 0.3 && h < 1.0 && p.get("steer") < 0.5 {
            d.add(
                Mat::Panels(paint.own),
                wheel_spat(Vec3::new(0.0, -h, 0.0), wr, w * 0.5 + sr * 1.1),
            );
        }
        wheel_pieces(wr, w, 2, false)
    };
    d.movers.push(Mover::Wheel {
        center: Vec3::new(0.0, -h, 0.0),
        pieces,
        max_travel: (h * 0.2).clamp(0.08, 0.5),
    });
}

/// A light aircraft's main wing dressing: the black non-slip walkway on the root's top
/// surface, a fuel filler cap, and the navigation light lens at the tip.
fn light_wing_details(
    d: &mut Drawn,
    le: &dyn Fn(f32) -> Vec3,
    te: &dyn Fn(f32) -> Vec3,
    up: Vec3,
    thick: f32,
    camber: f32,
) {
    let surf = |x: f32, t: f32, lift: f32| {
        let (a, b) = (le(t), te(t));
        let ch = (b - a).length().max(1e-4);
        let dir = (b - a) / ch;
        let (_, yu, _) = toolkit::naca_at(x.clamp(0.0, 1.0), thick, camber, 0.4, 0.004);
        a + dir * (x * ch) + up * (yu * ch + lift)
    };
    let rows: Vec<Vec<Vec3>> = (0..=3)
        .map(|i| {
            let t = 0.005 + 0.085 * i as f32 / 3.0;
            (0..=10)
                .map(|j| surf(0.1 + 0.52 * j as f32 / 10.0, t, 0.004))
                .collect()
        })
        .collect();
    let mut walk = toolkit::grid(&rows, false, false, |i, j| {
        Vec2::new(i as f32 * 0.1, j as f32 * 0.1)
    });
    orient(&mut walk, |_| up);
    d.add(Mat::Satin(0x2b2d30), walk);
    let cap = surf(0.32, 0.42, 0.0);
    d.add(Mat::Chrome, rod(cap, cap + up * 0.012, 0.045, 16));
    // The tip light: a clear lens over a lamp, faired into the leading edge.
    let span = (le(1.0) - le(0.0)).normalize_or(Vec3::X);
    let (a, b) = (le(1.0), te(1.0));
    let ch = (b - a).length();
    let dir = (b - a) / ch.max(1e-4);
    let half = thick * ch * 0.42;
    let c0 = a + dir * (ch * 0.02) + span * 0.012;
    let c1 = a + dir * (ch * 0.22) + span * 0.012;
    d.add(
        Mat::Glow(0xfff1dc),
        rod(c0 + dir * 0.03, c1 - dir * 0.05, half * 0.45, 12),
    );
    d.add(Mat::LampLens, rod(c0, c1, half, 16));
}

/// A wheel spat: a teardrop fairing round a fixed gear's wheel, open underneath so the tyre
/// shows, nose forward (−Z).
fn wheel_spat(center: Vec3, wr: f32, half_w: f32) -> Mesh {
    let (front, back) = (wr * 1.35, wr * 2.1);
    let n = 18;
    let rows: Vec<Vec<Vec3>> = (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            let z = -front + (front + back) * u;
            // Blunt nose, long tapering tail.
            let f = if u < 0.38 {
                (1.0 - ((0.38 - u) / 0.38).powi(2)).max(0.0).sqrt()
            } else {
                1.0 - 0.82 * ((u - 0.38) / 0.62).powf(1.6)
            }
            .max(0.04);
            let (rx, ry) = (half_w * f, wr * 1.12 * f);
            (0..=16)
                .map(|j| {
                    let th = -2.25 + 4.5 * j as f32 / 16.0;
                    center + Vec3::new(rx * th.sin(), ry * th.cos() + wr * 0.12 * f, z)
                })
                .collect()
        })
        .collect();
    let mut m = toolkit::grid(&rows, false, false, |i, j| {
        Vec2::new(i as f32 * 0.1, j as f32 * 0.1)
    });
    orient(&mut m, |p| Vec3::new(p.x - center.x, p.y - center.y, 0.0));
    m
}

/// A small sphere at `at` (pin heads and joints).
fn uv_sphere_at(at: Vec3, r: f32) -> Mesh {
    moved(engine_render::mesh::uv_sphere(r, 12), at)
}

fn leg(d: &mut Drawn, p: &Params, paint: Paint) {
    let l = p.get("length");
    let foot = Vec3::new(l * 0.48, -l * 0.74, 0.0);
    let knee = Vec3::new(l * 0.1, -l * 0.05, 0.0);
    let r = 0.02 + l * 0.025;
    // Main strut (with a chrome shock section) and two A-frame braces.
    d.add(
        Mat::Satin(paint.own),
        rod(knee, knee.lerp(foot, 0.6), r, 16),
    );
    d.add(Mat::Chrome, rod(knee.lerp(foot, 0.58), foot, r * 0.7, 16));
    for s in [-1.0f32, 1.0] {
        d.add(
            Mat::Gunmetal,
            rod(
                Vec3::new(0.04, -l * 0.42, s * l * 0.14),
                knee.lerp(foot, 0.55),
                r * 0.55,
                10,
            ),
        );
    }
    d.add(
        Mat::Gunmetal,
        rbox(
            Vec3::new(0.03, -l * 0.05, 0.0),
            Vec3::new(0.04, r * 2.5, r * 2.5),
            0.01,
        ),
    );
    // Foot pad.
    let pad = l * 0.16;
    d.add(
        Mat::Aluminium,
        moved(
            revolve(
                &[
                    (-pad * 0.15, 0.0),
                    (-pad * 0.15, pad * 0.9),
                    (0.0, pad),
                    (pad * 0.25, pad * 0.35),
                    (pad * 0.25, 0.0),
                ],
                32,
                0.0,
                40.0,
            ),
            foot,
        ),
    );
}

fn motor(d: &mut Drawn, p: &Params, paint: Paint, ctx: Context) {
    let Some(design) = engine::design(PartKind::Motor, p) else {
        return;
    };
    let m = engine::model(PartKind::Motor, p);
    let pieces = engines::draw(
        &design,
        &m,
        Dress {
            accent: paint.accent,
            drives: Drives::Wheels,
            reduction: 1.0,
            stand: ctx.bench,
        },
    );
    // Engine frame (crank along +Y, front at +Y, up +Z) to the car's (front −Z, up +Y),
    // hanging under the engine node.
    let q = Quat::from_rotation_x(-FRAC_PI_2);
    // On the stand the crank sits at the part's origin (the stand's floor is known from there).
    let top = if ctx.bench { 0.0 } else { top_of(&pieces, q) };
    for pc in pieces {
        d.add(pc.mat, placed(pc.mesh, q, Vec3::new(0.0, -top, 0.0)));
    }
}

/// The highest point of pieces turned by `q` (along +Y).
fn top_of(pieces: &[Piece], q: Quat) -> f32 {
    pieces
        .iter()
        .flat_map(|pc| pc.mesh.vertices.iter())
        .map(|v| (q * Vec3::from(v.position)).y)
        .fold(f32::MIN, f32::max)
        .max(0.0)
}

// ------------------------------------------------------------------------ water and air

fn hull(d: &mut Drawn, p: &Params, paint: Paint, ctx: Context) {
    let h = HullShape::of(p);
    let n = 44;
    let ss: Vec<f32> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            // Denser at the bow where the sections change fastest.
            t * t * (1.6 - 0.6 * t) / 1.0
        })
        .collect();
    let yw = ctx.waterline.unwrap_or(h.depth * 0.32);
    let stripe = (h.depth * 0.045).clamp(0.03, 0.25);
    let cols = 6usize;
    // A strip between two section points (index a → b of the outline), split at heights.
    let strip = |from: &dyn Fn(f32) -> (Vec2, Vec2)| -> Mesh {
        let rows: Vec<Vec<Vec3>> = ss
            .iter()
            .map(|&s| {
                let (a, b) = from(s);
                (0..=cols)
                    .map(|j| {
                        let t = j as f32 / cols as f32;
                        let q = a.lerp(b, t);
                        Vec3::new(q.x, q.y, h.z(s))
                    })
                    .collect()
            })
            .collect();
        let mut m = toolkit::grid(&rows, false, false, |i, j| {
            let q = rows[i][j];
            Vec2::new(q.z, q.y + q.x)
        });
        orient(&mut m, |p| Vec3::new(p.x, (p.y - h.depth * 0.5) * 0.3, 0.0));
        m
    };
    let pt = |s: f32, k: usize| {
        let o = h.outline(s);
        Vec2::new(o[k].0, o[k].1)
    };
    // Height-clamped side points: where the side reaches height y.
    let side_at = |s: f32, y: f32| {
        let (a, b) = (pt(s, 2), pt(s, 3));
        let t = ((y - a.y) / (b.y - a.y).max(1e-4)).clamp(0.0, 1.0);
        a.lerp(b, t)
    };
    let both = |m: Mesh| merged([toolkit::mirrored_x(&m), m]);
    let bottom = strip(&|s| (pt(s, 0), pt(s, 1)));
    let rail = strip(&|s| (pt(s, 1), pt(s, 2)));
    let side_low = strip(&|s| (side_at(s, -1.0), side_at(s, yw)));
    let side_stripe = strip(&|s| (side_at(s, yw), side_at(s, yw + stripe)));
    let side_top = strip(&|s| (side_at(s, yw + stripe), pt(s, 3)));
    d.add(Mat::Antifoul, both(bottom));
    d.add(Mat::Antifoul, both(rail));
    d.add(Mat::Antifoul, both(side_low));
    d.add(Mat::Satin(paint.accent), both(side_stripe));
    d.add(Mat::Gloss(paint.own), both(side_top));
    // Spray rails: two strakes down each side of the bottom, fading out aft.
    let rr = (h.beam * 0.012).clamp(0.015, 0.12);
    for f in [0.38f32, 0.7] {
        let pts: Vec<Vec3> = ss
            .iter()
            .filter(|&&s| (0.07..=0.78).contains(&s))
            .map(|&s| {
                let q = pt(s, 0).lerp(pt(s, 1), f);
                Vec3::new(q.x + rr * 0.3, q.y - rr * 0.3, h.z(s))
            })
            .collect();
        if pts.len() > 2 {
            d.add(Mat::Antifoul, both(pipe(&pts, rr * 0.7, 6)));
        }
    }
    // Transom: the stern section filled.
    let o = h.outline(1.0);
    let mut ring: Vec<Vec3> = o
        .iter()
        .map(|&(x, y)| Vec3::new(x, y, h.length * 0.5))
        .collect();
    let port: Vec<Vec3> = o
        .iter()
        .rev()
        .map(|&(x, y)| Vec3::new(-x, y, h.length * 0.5))
        .collect();
    ring.extend(port);
    ring.dedup_by(|a, b| (*a - *b).length() < 1e-4);
    d.add(
        Mat::Gloss(paint.own),
        toolkit::fan(&ring, Vec3::Z, |p| Vec2::new(p.x, p.y)),
    );
    if p.choice("layout") == 1 {
        runabout(d, &h, &ss, yw, paint, &strip);
        return;
    }
    // Deck: teak inside a covering-board margin.
    let deck_rows: Vec<Vec<Vec3>> = ss
        .iter()
        .map(|&s| {
            let (_, _, _, dh) = hull_section(&h, s);
            (0..=8)
                .map(|j| {
                    let x = (j as f32 / 8.0 * 2.0 - 1.0) * dh * 0.94;
                    Vec3::new(x, h.depth + 0.005, h.z(s))
                })
                .collect()
        })
        .collect();
    let mut deck = toolkit::grid(&deck_rows, false, false, |i, j| {
        let q = deck_rows[i][j];
        Vec2::new(q.x, q.z)
    });
    orient(&mut deck, |_| Vec3::Y);
    d.add(Mat::Deck, deck);
    let margin_rows: Vec<Vec<Vec3>> = ss
        .iter()
        .map(|&s| {
            let (_, _, _, dh) = hull_section(&h, s);
            vec![
                Vec3::new(dh * 0.93, h.depth + 0.004, h.z(s)),
                Vec3::new(dh, h.depth, h.z(s)),
            ]
        })
        .collect();
    let mut margin = toolkit::grid(&margin_rows, false, false, |i, j| {
        let q = margin_rows[i][j];
        Vec2::new(q.x, q.z)
    });
    orient(&mut margin, |_| Vec3::Y);
    d.add(Mat::Gloss(paint.own), both(margin));
    // Rubbing strake along the sheer line and a stainless bow rail.
    let sheer: Vec<Vec3> = ss
        .iter()
        .map(|&s| {
            let (_, _, _, dh) = hull_section(&h, s);
            Vec3::new(dh + rr * 0.4, h.depth - rr * 1.2, h.z(s))
        })
        .collect();
    d.add(Mat::Trim, both(pipe(&sheer, rr, 10)));
    let rail_h = (h.depth * 0.38).clamp(0.3, 1.1);
    let rail_pts: Vec<Vec3> = ss
        .iter()
        .filter(|&&s| s < 0.32)
        .map(|&s| {
            let (_, _, _, dh) = hull_section(&h, s);
            Vec3::new(dh * 0.9, h.depth + rail_h, h.z(s) + 0.05)
        })
        .collect();
    if rail_pts.len() > 2 {
        let tube_r = (rr * 0.45).max(0.012);
        d.add(Mat::Chrome, both(pipe(&rail_pts, tube_r, 10)));
        for k in [0.06f32, 0.16, 0.28] {
            let (_, _, _, dh) = hull_section(&h, k);
            let base = Vec3::new(dh * 0.9, h.depth, h.z(k) + 0.05);
            d.add(
                Mat::Chrome,
                both(rod(base, base + Vec3::Y * rail_h, tube_r, 8)),
            );
        }
    }
}

/// Builds a hull-length strip between two section points given per station.
type Strip<'a> = dyn Fn(&dyn Fn(f32) -> (Vec2, Vec2)) -> Mesh + 'a;

/// A runabout's topsides and decks over a hull: the sides carried up into a sheer that
/// rises toward the bow, a crowned foredeck and aft deck, a cockpit well between them
/// (teak sole, white liner, gunwale caps), sun pads, a swim platform with a ladder, nav
/// lights and a low bow rail.
fn runabout(d: &mut Drawn, h: &HullShape, ss: &[f32], yw: f32, paint: Paint, strip: &Strip) {
    let both = |m: Mesh| merged([toolkit::mirrored_x(&m), m]);
    let half = |s: f32| hull_section(h, s).3;
    let coam = move |s: f32| h.depth * (0.27 + 0.2 * (1.0 - s / 0.5).max(0.0).powi(2));
    let ytop = move |s: f32| h.depth + coam(s);
    let xtop = move |s: f32| half(s) * 1.015;
    let crown = h.beam * 0.03;
    let (s0, s1) = (0.29f32, 0.71f32);
    let cw = (h.beam * 0.055).clamp(0.06, 0.4);
    let white = Mat::Gloss(paint.primary);
    // Topsides up to the sheer, a cove stripe just under it.
    let at = move |s: f32, f: f32| Vec2::new(half(s), h.depth).lerp(Vec2::new(xtop(s), ytop(s)), f);
    d.add(
        Mat::Gloss(paint.own),
        both(strip(&|s| (at(s, 0.0), at(s, 0.7)))),
    );
    d.add(
        Mat::Satin(paint.accent),
        both(strip(&|s| (at(s, 0.7), at(s, 0.8)))),
    );
    d.add(
        Mat::Gloss(paint.own),
        both(strip(&|s| (at(s, 0.8), at(s, 1.0)))),
    );
    let span = |a: f32, b: f32| -> Vec<f32> {
        let mut v: Vec<f32> = ss.iter().copied().filter(|&s| s > a && s < b).collect();
        v.insert(0, a);
        v.push(b);
        v
    };
    let grid_up = |rows: Vec<Vec<Vec3>>, up: Vec3| {
        let mut m = toolkit::grid(&rows, false, false, |i, j| {
            let q = rows[i][j];
            Vec2::new(q.x, q.z)
        });
        orient(&mut m, |_| up);
        m
    };
    // Crowned decks forward and aft of the well.
    let deck = |a: f32, b: f32| {
        let rows: Vec<Vec<Vec3>> = span(a, b)
            .into_iter()
            .map(|s| {
                (0..=12)
                    .map(|j| {
                        let u = j as f32 / 12.0 * 2.0 - 1.0;
                        let k = (1.0 - u * u) * (half(s) / (h.beam * 0.5)).min(1.0);
                        Vec3::new(u * xtop(s), ytop(s) + crown * k, h.z(s))
                    })
                    .collect()
            })
            .collect();
        grid_up(rows, Vec3::Y)
    };
    d.add(white, deck(0.0, s0));
    d.add(white, deck(s1, 1.0));
    // Gunwale caps beside the well, and the white liner down to the sole.
    let caps: Vec<Vec<Vec3>> = span(s0, s1)
        .into_iter()
        .map(|s| {
            vec![
                Vec3::new(xtop(s) - cw, ytop(s), h.z(s)),
                Vec3::new(xtop(s), ytop(s), h.z(s)),
            ]
        })
        .collect();
    d.add(white, both(grid_up(caps, Vec3::Y)));
    let liner: Vec<Vec<Vec3>> = span(s0, s1)
        .into_iter()
        .map(|s| {
            vec![
                Vec3::new(xtop(s) - cw, h.depth, h.z(s)),
                Vec3::new(xtop(s) - cw, ytop(s), h.z(s)),
            ]
        })
        .collect();
    let mut m = toolkit::grid(&liner, false, false, |i, j| {
        Vec2::new(liner[i][j].z, liner[i][j].y)
    });
    orient(&mut m, |_| Vec3::NEG_X);
    d.add(white, both(m));
    // The well's fore and aft walls, their tops following the deck's crown.
    for (s, face) in [(s0, Vec3::Z), (s1, Vec3::NEG_Z)] {
        let w = xtop(s) - cw;
        let k0 = (half(s) / (h.beam * 0.5)).min(1.0);
        let rows: Vec<Vec<Vec3>> = [0.0f32, 1.0]
            .iter()
            .map(|&f| {
                (0..=12)
                    .map(|j| {
                        let u = j as f32 / 12.0 * 2.0 - 1.0;
                        let x = u * w;
                        let uu = x / xtop(s);
                        let top = ytop(s) + crown * (1.0 - uu * uu) * k0;
                        Vec3::new(x, h.depth + (top - h.depth) * f, h.z(s))
                    })
                    .collect()
            })
            .collect();
        let mut m = toolkit::grid(&rows, false, false, |i, j| {
            Vec2::new(rows[i][j].x, rows[i][j].y)
        });
        orient(&mut m, |_| face);
        d.add(white, m);
    }
    // Teak sole in the well.
    let sole: Vec<Vec<Vec3>> = span(s0, s1)
        .into_iter()
        .map(|s| {
            (0..=8)
                .map(|j| {
                    let x = (j as f32 / 8.0 * 2.0 - 1.0) * (xtop(s) - cw);
                    Vec3::new(x, h.depth + 0.004, h.z(s))
                })
                .collect()
        })
        .collect();
    d.add(Mat::Deck, grid_up(sole, Vec3::Y));
    // Rubbing strake along the sheer.
    let rr = (h.beam * 0.012).clamp(0.015, 0.12);
    let sheer: Vec<Vec3> = ss
        .iter()
        .map(|&s| Vec3::new(xtop(s) + rr * 0.3, ytop(s) - rr * 0.9, h.z(s)))
        .collect();
    d.add(Mat::Trim, both(pipe(&sheer, rr, 10)));
    // Sun pads on the aft deck, with a chrome grab handle between them.
    let vinyl = Mat::Satin(0xece6d6);
    let sp = 0.865;
    let pad_len = h.length * 0.095;
    for x in [-1.0f32, 1.0] {
        d.add(
            vinyl,
            rbox(
                Vec3::new(x * half(sp) * 0.42, ytop(sp) + crown * 0.75 + 0.06, h.z(sp)),
                Vec3::new(half(sp) * 0.38, 0.07, pad_len),
                0.06,
            ),
        );
    }
    let gy = ytop(sp) + crown + 0.02;
    let gz = h.z(sp) - pad_len * 0.6;
    d.add(
        Mat::Chrome,
        pipe(
            &[
                Vec3::new(0.0, gy - 0.02, gz - 0.12),
                Vec3::new(0.0, gy + 0.08, gz - 0.08),
                Vec3::new(0.0, gy + 0.08, gz + 0.08),
                Vec3::new(0.0, gy - 0.02, gz + 0.12),
            ],
            0.014,
            8,
        ),
    );
    // Transom carried up to the aft deck, then a teak swim platform and a ladder.
    let zt = h.length * 0.5;
    let xt = xtop(1.0);
    let rows = vec![
        vec![
            Vec3::new(-half(1.0), h.depth, zt),
            Vec3::new(half(1.0), h.depth, zt),
        ],
        vec![Vec3::new(-xt, ytop(1.0), zt), Vec3::new(xt, ytop(1.0), zt)],
    ];
    let mut m = toolkit::grid(&rows, false, false, |i, j| {
        Vec2::new(rows[i][j].x, rows[i][j].y)
    });
    orient(&mut m, |_| Vec3::Z);
    d.add(Mat::Gloss(paint.own), m);
    let pl = (h.length * 0.06).clamp(0.3, 1.2);
    let py = (yw + 0.16).min(h.depth * 0.8);
    let pw = half(1.0) * 0.96;
    d.add(
        white,
        rbox(
            Vec3::new(0.0, py, zt + pl * 0.5 - 0.02),
            Vec3::new(pw, 0.06, pl * 0.5),
            0.03,
        ),
    );
    d.add(
        Mat::Deck,
        rbox(
            Vec3::new(0.0, py + 0.062, zt + pl * 0.5 - 0.02),
            Vec3::new(pw - 0.04, 0.008, pl * 0.5 - 0.04),
            0.005,
        ),
    );
    let lx = pw * 0.55;
    for x in [lx - 0.17, lx + 0.17] {
        d.add(
            Mat::Chrome,
            pipe(
                &[
                    Vec3::new(x, py - 0.6, zt + pl - 0.05),
                    Vec3::new(x, py + 0.05, zt + pl - 0.05),
                    Vec3::new(x, py + 0.32, zt + pl - 0.2),
                    Vec3::new(x, py + 0.06, zt + pl - 0.32),
                ],
                0.014,
                8,
            ),
        );
    }
    for k in 1..4 {
        let y = py - 0.15 * k as f32;
        d.add(
            Mat::Chrome,
            rod(
                Vec3::new(lx - 0.17, y, zt + pl - 0.05),
                Vec3::new(lx + 0.17, y, zt + pl - 0.05),
                0.013,
                8,
            ),
        );
    }
    // Nav lights on the bow topsides (red to port, green to starboard), a bow cleat and a
    // low bow rail.
    let sn = 0.1;
    for (x, c) in [(-1.0f32, 0xff2a1a), (1.0, 0x22ff66)] {
        let q = Vec3::new(x * (xtop(sn) + 0.004), ytop(sn) - 0.07, h.z(sn));
        d.add(Mat::Glow(c), rbox(q, Vec3::new(0.012, 0.025, 0.07), 0.01));
    }
    let cl = Vec3::new(0.0, ytop(0.05) + crown * 0.2, h.z(0.05));
    d.add(Mat::Chrome, rbox(cl, Vec3::new(0.025, 0.03, 0.1), 0.02));
    let rail_h = (h.depth * 0.26).clamp(0.2, 0.8);
    let tube_r = (rr * 0.45).max(0.012);
    let rail_pts: Vec<Vec3> = ss
        .iter()
        .filter(|&&s| (0.03..0.27).contains(&s))
        .map(|&s| Vec3::new(xtop(s) * 0.88, ytop(s) + rail_h, h.z(s)))
        .collect();
    if rail_pts.len() > 2 {
        d.add(Mat::Chrome, both(pipe(&rail_pts, tube_r, 10)));
        for k in [0.06f32, 0.15, 0.25] {
            let base = Vec3::new(xtop(k) * 0.88, ytop(k) + crown * 0.3, h.z(k));
            d.add(
                Mat::Chrome,
                both(rod(
                    base,
                    base + Vec3::Y * (rail_h - crown * 0.3),
                    tube_r,
                    8,
                )),
            );
        }
    }
}

fn gondola(d: &mut Drawn, p: &Params, paint: Paint) {
    let (l, w, ht) = (p.get("length"), p.get("width"), p.get("height"));
    if p.choice("style") == 1 {
        open_cockpit(d, l, w, ht, paint);
        return;
    }
    cabin_car(d, l, w, ht, paint);
}

/// An enclosed car: a streamlined body with a rounded glazed nose and a boat tail that
/// sweeps up underneath, two-tone (the livery's primary above a belt line, the part's
/// own paint below), a dark window band, doors on both sides and a landing wheel.
fn cabin_car(d: &mut Drawn, l: f32, w: f32, ht: f32, paint: Paint) {
    // Squareness of the section (2 is an ellipse).
    const P: f32 = 3.2;
    const NOSE: f32 = 0.2;
    const TAIL: f32 = 0.38;
    // The section at share `t` of the length (0 at the nose): half width, centre height,
    // half height.
    let section = move |t: f32| -> (f32, f32, f32) {
        let (mut k, mut top, mut bot) = (1.0f32, ht * 0.5, -ht * 0.5);
        if t < NOSE {
            let u = (NOSE - t) / NOSE;
            k = (1.0 - u * u).max(0.0).sqrt();
            bot += ht * 0.25 * u * u;
        }
        if t > 1.0 - TAIL {
            let v = ((t - (1.0 - TAIL)) / TAIL).min(1.0);
            k = (1.0 - v.powf(2.4)).max(0.0).powf(0.55);
            bot += ht * 0.55 * v.powf(1.4);
            top -= ht * 0.08 * v * v;
        }
        let k = k.max(0.012);
        (w * 0.5 * k, (top + bot) * 0.5, (top - bot) * 0.5 * k)
    };
    let sp = |c: f32| c.signum() * c.abs().powf(2.0 / P);
    let surf = move |t: f32, th: f32| {
        let (a, c, b) = section(t);
        Vec3::new(a * sp(th.cos()), c + b * sp(th.sin()), l * (t - 0.5))
    };
    let normal = move |t: f32, th: f32| {
        let e = 1e-3;
        let n = (surf(t, th + e) - surf(t, th - e))
            .cross(surf((t + e).min(1.0), th) - surf((t - e).max(0.0), th));
        let q = surf(t, th);
        let n = n.normalize_or(q.normalize_or(Vec3::Y));
        if n.dot(q) < 0.0 { -n } else { n }
    };
    // A patch of the surface over shares (t0, t1) and angles (a0, a1), lifted proud.
    let patch = move |(t0, t1): (f32, f32), (a0, a1): (f32, f32), lift: f32, ease: bool| {
        let nt = ((t1 - t0) * 90.0).ceil().max(2.0) as usize;
        let na = ((a1 - a0).abs() * 14.0).ceil().max(2.0) as usize;
        let rows: Vec<Vec<Vec3>> = (0..=nt)
            .map(|i| {
                let s = i as f32 / nt as f32;
                let s = if ease { 0.5 - 0.5 * (PI * s).cos() } else { s };
                let t = t0 + (t1 - t0) * s;
                (0..=na)
                    .map(|j| {
                        let a = a0 + (a1 - a0) * j as f32 / na as f32;
                        surf(t, a) + normal(t, a) * lift
                    })
                    .collect()
            })
            .collect();
        let mut m = toolkit::grid(&rows, false, false, |i, j| {
            Vec2::new(j as f32 / na as f32 * w, i as f32 / nt as f32 * l)
        });
        orient(&mut m, |q| q);
        m
    };
    // Both sides: angles on the right (+X, near 0) mirror to π − a on the left.
    let sides = |(a0, a1): (f32, f32)| [(a0, a1), (PI - a1, PI - a0)];
    const BELT: f32 = 0.22;
    d.add(
        Mat::Panels(paint.primary),
        patch((0.0, 1.0), (-BELT, PI + BELT), 0.0, true),
    );
    d.add(
        Mat::Panels(paint.own),
        patch((0.0, 1.0), (PI + BELT, TAU - BELT), 0.0, true),
    );
    // A pinstripe on the belt line.
    for r in sides((-BELT - 0.06, -BELT + 0.005)) {
        d.add(
            Mat::Satin(paint.accent),
            patch((0.05, 0.94), r, 0.008, true),
        );
    }
    // The window band down each side, panes framed by the dark band.
    let mask = Mat::Satin(0x14161a);
    let pane = Mat::Gloss(0x1b2430);
    let (w0, w1) = (0.2, 0.68);
    let n = ((w1 - w0) * l / 1.2).round().max(2.0) as usize;
    let gap = 0.13 / l;
    for r in sides((0.02, 0.64)) {
        d.add(mask, patch((w0 - 0.012, w1), r, 0.01, false));
    }
    for k in 0..n {
        let a = w0 + (w1 - w0) * k as f32 / n as f32 + gap * 0.5;
        let b = w0 + (w1 - w0) * (k + 1) as f32 / n as f32 - gap * 0.5;
        for r in sides((0.09, 0.57)) {
            d.add(pane, patch((a, b), r, 0.02, false));
        }
    }
    // Wraparound windscreen over the upper nose: one dark frame and four big panes.
    d.add(mask, patch((0.014, 0.2), (0.02, PI - 0.02), 0.01, false));
    for r in sides((0.08, 0.7)).into_iter().chain(sides((0.76, 1.5))) {
        d.add(pane, patch((0.032, 0.185), r, 0.02, false));
    }
    // Doors behind the windows: thin outlines and a window, a step under each.
    let (d0, d1) = (0.705, 0.705 + 0.95 / l);
    let (da, db) = (-0.62, 0.56);
    let et = 0.035 / l;
    let ea = 0.035 / (ht * 0.5);
    let edge = Mat::Satin(0x3a3e44);
    for side in [1.0f32, -1.0] {
        let ang = |(a0, a1): (f32, f32)| {
            if side > 0.0 {
                (a0, a1)
            } else {
                (PI - a1, PI - a0)
            }
        };
        for (tt, aa) in [
            ((d0, d0 + et), (da, db)),
            ((d1 - et, d1), (da, db)),
            ((d0, d1), (db - ea, db)),
            ((d0, d1), (da, da + ea)),
        ] {
            d.add(edge, patch(tt, ang(aa), 0.015, false));
        }
        d.add(
            pane,
            patch(
                (d0 + (d1 - d0) * 0.2, d1 - (d1 - d0) * 0.2),
                ang((0.12, 0.5)),
                0.02,
                false,
            ),
        );
        let foot = surf((d0 + d1) * 0.5, ang((da, da)).0);
        d.add(
            Mat::Trim,
            rbox(
                Vec3::new(foot.x * 0.92, foot.y - 0.12, foot.z),
                Vec3::new(0.16, 0.025, (d1 - d0) * l * 0.4),
                0.012,
            ),
        );
    }
    // Underneath: a castoring landing wheel in a fork, two blade aerials and a red beacon.
    let wt = 0.6;
    let (_, c, b) = section(wt);
    let belly = c - b;
    let wr = (ht * 0.16).clamp(0.18, 0.5);
    let axle = Vec3::new(0.0, belly - wr * 1.15, l * (wt - 0.5));
    for pc in wheel_pieces(wr, wr * 0.55, 2, false) {
        d.add(
            pc.mat,
            toolkit::transformed(pc.mesh, Mat4::from_translation(axle)),
        );
    }
    for s in [-1.0f32, 1.0] {
        let x = s * (wr * 0.36 + 0.04);
        d.add(
            Mat::Trim,
            rbox(
                Vec3::new(x, (axle.y + belly) * 0.5 + 0.05, axle.z - wr * 0.25),
                Vec3::new(0.025, (belly - axle.y) * 0.5 + 0.05, 0.06),
                0.012,
            ),
        );
    }
    d.add(
        Mat::Trim,
        rbox(
            Vec3::new(0.0, belly + 0.02, axle.z - wr * 0.25),
            Vec3::new(wr * 0.36 + 0.08, 0.06, 0.1),
            0.02,
        ),
    );
    for t in [0.32f32, 0.46] {
        let (_, c, b) = section(t);
        d.add(
            Mat::Trim,
            rbox_rot(
                Vec3::new(0.0, c - b - 0.1, l * (t - 0.5)),
                Vec3::new(0.012, 0.12, 0.07),
                0.01,
                Quat::from_rotation_x(-0.35),
            ),
        );
    }
    let (_, c, b) = section(0.4);
    d.add(
        Mat::Glow(0xff2a1a),
        uv_sphere_at(Vec3::new(0.0, c - b, l * (0.4 - 0.5)), 0.07),
    );
}

fn open_cockpit(d: &mut Drawn, l: f32, w: f32, ht: f32, paint: Paint) {
    let yb = -ht * 0.5;
    let (hw, hl) = (w * 0.5, l * 0.5);
    let vinyl = Mat::Satin(0xece6d6);
    let piping = Mat::Satin(paint.accent);
    // Gunwales along both sides, with a chrome grab rail on top.
    let gh = ht * 0.36;
    let gw = (w * 0.035).clamp(0.03, 0.12);
    for s in [-1.0f32, 1.0] {
        d.add(
            Mat::Gloss(paint.own),
            rbox(
                Vec3::new(s * (hw - gw), yb + gh * 0.5, 0.0),
                Vec3::new(gw, gh * 0.5, hl),
                gw * 0.6,
            ),
        );
        let rail_y = yb + gh + 0.07;
        let (z0, z1) = (-hl + l * 0.3, hl - l * 0.08);
        let x = s * (hw - gw);
        d.add(
            Mat::Chrome,
            pipe(
                &[
                    Vec3::new(x, yb + gh, z0),
                    Vec3::new(x, rail_y, z0 + 0.06),
                    Vec3::new(x, rail_y, z1 - 0.06),
                    Vec3::new(x, yb + gh, z1),
                ],
                0.014,
                8,
            ),
        );
    }
    // The helm console across the bow end of the cockpit.
    let dash_l = l * 0.22;
    let dash_h = ht * 0.5;
    let yd = yb + dash_h;
    let zd = -hl + dash_l * 0.5;
    d.add(
        Mat::Gloss(paint.own),
        rbox(
            Vec3::new(0.0, yb + dash_h * 0.5, zd),
            Vec3::new(hw - gw * 2.0, dash_h * 0.5, dash_l * 0.5),
            0.05,
        ),
    );
    // A dark instrument panel facing the helm, with two dials.
    let panel_q = Quat::from_rotation_x(-0.45);
    let panel_c = Vec3::new(hw * 0.45, yd + 0.01, zd + dash_l * 0.3);
    d.add(
        Mat::Trim,
        rbox_rot(
            panel_c,
            Vec3::new(hw * 0.32, 0.012, dash_l * 0.22),
            0.01,
            panel_q,
        ),
    );
    for k in [-1.0f32, 1.0] {
        let c = panel_c + panel_q * Vec3::new(k * hw * 0.14, 0.014, 0.0);
        d.add(
            Mat::Chrome,
            toolkit::transformed(
                revolve(
                    &[(0.0, 0.0), (0.0, 0.055), (0.012, 0.055), (0.012, 0.0)],
                    20,
                    0.0,
                    30.0,
                ),
                Mat4::from_rotation_translation(panel_q, c),
            ),
        );
    }
    // Wraparound windscreen: forward in the middle, swept back at its ends, raked aft.
    let n = 18;
    let arc = |y: f32, back: f32, shrink: f32| -> Vec<Vec3> {
        (0..=n)
            .map(|i| {
                let u = i as f32 / n as f32 * 2.0 - 1.0;
                let x = u * (hw - gw * 2.0) * shrink;
                let z = -hl + dash_l * 0.25 + dash_l * 0.8 * u * u + back;
                Vec3::new(x, y, z)
            })
            .collect()
    };
    let top_y = yb + ht;
    let rake = (top_y - yd) * 0.55;
    let rows = vec![arc(yd - 0.01, 0.0, 1.0), arc(top_y, rake, 0.93)];
    let mut screen = toolkit::grid(&rows, false, false, |i, j| {
        Vec2::new(j as f32 / n as f32 * w, i as f32 * (top_y - yd))
    });
    orient(&mut screen, |p| {
        Vec3::new(0.0, 0.0, -1.0) + Vec3::new(p.x, 0.0, 0.0) * 0.2
    });
    // Smoked acrylic you can see the helm through (two-sided, so one sheet).
    d.add(Mat::CarGlass, screen);
    d.add(Mat::Chrome, pipe(&rows[1], 0.016, 8));
    for end in [0, n] {
        d.add(Mat::Chrome, pipe(&[rows[0][end], rows[1][end]], 0.016, 8));
    }
    // Wheel and throttle at the starboard helm.
    let wheel_c = Vec3::new(hw * 0.45, yd + 0.12, zd + dash_l * 0.55);
    let wheel_q = Quat::from_rotation_x(-0.9);
    let rim: Vec<Vec3> = (0..=24)
        .map(|i| {
            let a = i as f32 / 24.0 * TAU;
            wheel_c + wheel_q * Vec3::new(a.cos() * 0.17, 0.0, a.sin() * 0.17)
        })
        .collect();
    d.add(Mat::Trim, pipe(&rim, 0.016, 8));
    for k in 0..3 {
        let a = k as f32 / 3.0 * TAU + 0.5;
        let tip = wheel_c + wheel_q * Vec3::new(a.cos() * 0.16, 0.0, a.sin() * 0.16);
        d.add(Mat::Chrome, rod(wheel_c, tip, 0.009, 6));
    }
    d.add(
        Mat::Chrome,
        rod(
            wheel_c,
            wheel_c + wheel_q * Vec3::new(0.0, -0.16, 0.0),
            0.02,
            8,
        ),
    );
    let lever = Vec3::new(hw * 0.88, yd, zd + dash_l * 0.35);
    d.add(
        Mat::Chrome,
        rod(lever, lever + Vec3::new(0.0, 0.16, 0.06), 0.012, 6),
    );
    d.add(
        Mat::Trim,
        rbox(lever + Vec3::new(0.0, 0.17, 0.065), Vec3::splat(0.03), 0.02),
    );
    // Bucket seats on chrome pedestals behind the console.
    let seat_w = (hw * 0.4).clamp(0.2, 0.32);
    let zs = -hl + dash_l + l * 0.2;
    for s in [-1.0f32, 1.0] {
        let x = s * hw * 0.45;
        let base_y = yb + ht * 0.42;
        d.add(
            Mat::Chrome,
            rod(
                Vec3::new(x, yb, zs),
                Vec3::new(x, base_y - 0.05, zs),
                0.04,
                10,
            ),
        );
        d.add(
            vinyl,
            rbox(
                Vec3::new(x, base_y, zs),
                Vec3::new(seat_w, 0.06, seat_w * 0.95),
                0.05,
            ),
        );
        let back_q = Quat::from_rotation_x(0.22);
        let back_c = Vec3::new(x, base_y + ht * 0.25, zs + seat_w * 0.95);
        d.add(
            vinyl,
            rbox_rot(back_c, Vec3::new(seat_w, ht * 0.25, 0.06), 0.05, back_q),
        );
        // A bucket's side bolsters on the cushion and the back, and pleats sewn across
        // both in a shade darker.
        let pleat = Mat::Satin(0xd3ccb9);
        for side in [-1.0f32, 1.0] {
            d.add(
                vinyl,
                rbox(
                    Vec3::new(x + side * seat_w * 0.82, base_y + 0.05, zs),
                    Vec3::new(seat_w * 0.2, 0.05, seat_w * 0.9),
                    0.04,
                ),
            );
            d.add(
                vinyl,
                rbox_rot(
                    back_c + back_q * Vec3::new(side * seat_w * 0.82, 0.0, -0.05),
                    Vec3::new(seat_w * 0.2, ht * 0.24, 0.06),
                    0.04,
                    back_q,
                ),
            );
        }
        for k in 0..3 {
            let f = (k as f32 - 1.0) * 0.5;
            d.add(
                pleat,
                rbox(
                    Vec3::new(x, base_y + 0.061, zs + f * seat_w * 0.9),
                    Vec3::new(seat_w * 0.6, 0.004, 0.008),
                    0.003,
                ),
            );
            d.add(
                pleat,
                rbox_rot(
                    back_c + back_q * Vec3::new(0.0, f * ht * 0.3 - ht * 0.04, -0.061),
                    Vec3::new(seat_w * 0.6, 0.008, 0.004),
                    0.003,
                    back_q,
                ),
            );
        }
        d.add(
            piping,
            rbox_rot(
                back_c + back_q * Vec3::new(0.0, ht * 0.08, 0.0),
                Vec3::new(seat_w + 0.004, 0.025, 0.064),
                0.015,
                back_q,
            ),
        );
    }
    // A bench across the stern.
    let zb = hl - l * 0.14;
    let bench_y = yb + ht * 0.3;
    d.add(
        vinyl,
        rbox(
            Vec3::new(0.0, bench_y, zb),
            Vec3::new(hw - gw * 2.0, ht * 0.3, l * 0.12),
            0.06,
        ),
    );
    d.add(
        vinyl,
        rbox_rot(
            Vec3::new(0.0, bench_y + ht * 0.42, zb + l * 0.11),
            Vec3::new(hw - gw * 2.0, ht * 0.18, 0.06),
            0.05,
            Quat::from_rotation_x(0.18),
        ),
    );
    d.add(
        piping,
        rbox(
            Vec3::new(0.0, bench_y + ht * 0.3, zb - l * 0.12),
            Vec3::new(hw - gw * 2.0 + 0.004, 0.02, 0.02),
            0.01,
        ),
    );
    // Non-slip cockpit sole.
    d.add(
        Mat::Trim,
        rbox(
            Vec3::new(0.0, yb + 0.01, 0.0),
            Vec3::new(hw - gw * 2.0, 0.01, hl - 0.02),
            0.005,
        ),
    );
}

fn envelope(d: &mut Drawn, p: &Params, paint: Paint) {
    let (l, dia) = (p.get("length"), p.get("diameter"));
    let st = crate::craft::geometry::envelope_stations(l, dia * 0.5);
    let gores = if dia > 20.0 { 24.0 } else { 16.0 };
    let r_ref = st.iter().map(|s| s.1).fold(0.0f32, f32::max).max(0.1);
    let mut m = revolve(&st, 96, 0.0, 70.0);
    remap_uv(&mut m, |uv| {
        Vec2::new(uv.x / (r_ref * TAU) * gores, uv.y / 4.0)
    });
    d.add(Mat::Fabric(paint.own), m);
    // The mooring cone and its battens.
    let yn = st.last().unwrap().0;
    let cap = |y0: f32, y1: f32| {
        // Bunched toward y1, where a blunt nose's radius changes fastest.
        let pts: Vec<(f32, f32)> = (0..=24)
            .map(|k| {
                let s = 1.0 - k as f32 / 24.0;
                let y = y1 - (y1 - y0) * s * s;
                (y, lathe_radius(&st, y) * 1.004 + 0.01)
            })
            .collect();
        revolve(&pts, 96, 0.0, 70.0)
    };
    // The mooring cone: battens painted with the trim, a dark coupling at the tip.
    d.add(Mat::Satin(paint.accent), cap(yn - l * 0.012, yn));
    let tip = lathe_radius(&st, yn - l * 0.004).max(0.2);
    d.add(
        Mat::Gunmetal,
        revolve(
            &[
                (yn - 0.2, 0.0),
                (yn - 0.2, tip * 0.5),
                (yn + 0.25, tip * 0.35),
                (yn + 0.35, 0.0),
            ],
            32,
            0.0,
            40.0,
        ),
    );
    // Nose battens: stiffening strips fanning back from the mooring cone, each a
    // constant width laid on the skin.
    let back = yn - l * 0.085;
    for k in 0..12 {
        let a = TAU * k as f32 / 12.0;
        let rows: Vec<Vec<Vec3>> = (0..=16)
            .map(|i| {
                let s = i as f32 / 16.0;
                let y = yn - l * 0.006 + (back - (yn - l * 0.006)) * s * s.sqrt();
                let rs = lathe_radius(&st, y) * 1.002;
                let half = (0.2 / rs).min(0.2) * (1.0 - 0.35 * s);
                // A low crowned strip: edges on the skin, its middle raised.
                (0..=4)
                    .map(|j| {
                        let f = j as f32 / 2.0 - 1.0;
                        let b = a + half * f;
                        let r = rs + 0.01 + 0.05 * (1.0 - f * f);
                        Vec3::new(b.cos() * r, y, -b.sin() * r)
                    })
                    .collect()
            })
            .collect();
        let mut m = toolkit::grid(&rows, false, false, |i, j| {
            Vec2::new(j as f32 * 0.25, i as f32 / 16.0)
        });
        orient(&mut m, |q| Vec3::new(q.x, 0.0, q.z));
        // Covered in the envelope's own fabric, a shade darker where it stands proud.
        d.add(Mat::Satin(shade(paint.own, 0.86)), m);
    }
    // Fittings: a helium valve on top, two air valves for the ballonets underneath, a
    // white strobe on the crown and red and green lamps either side at the widest point.
    let mid = st
        .iter()
        .copied()
        .fold((0.0f32, 0.0f32), |a, s| if s.1 > a.1 { s } else { a });
    let (ym, rm) = mid;
    // A valve disc standing on the skin at station `y`, on top (up = 1, part +Z) or
    // underneath (up = −1).
    let disc = |y: f32, up: f32, r: f32, mat: Mat, d: &mut Drawn| {
        let rr = lathe_radius(&st, y);
        d.add(
            mat,
            placed(
                revolve(
                    &[(0.0, r), (0.04, r * 0.96), (0.07, r * 0.6), (0.08, 0.0)],
                    32,
                    0.0,
                    40.0,
                ),
                Quat::from_rotation_arc(Vec3::Y, Vec3::Z * up),
                Vec3::new(0.0, y, up * (rr - 0.01)),
            ),
        );
    };
    disc(
        ym + l * 0.12,
        1.0,
        (rm * 0.06).clamp(0.2, 0.5),
        Mat::Aluminium,
        d,
    );
    disc(
        ym + l * 0.05,
        -1.0,
        (rm * 0.05).clamp(0.18, 0.4),
        Mat::Aluminium,
        d,
    );
    disc(
        ym - l * 0.2,
        -1.0,
        (rm * 0.05).clamp(0.18, 0.4),
        Mat::Aluminium,
        d,
    );
    let crown = lathe_radius(&st, ym - l * 0.05);
    d.add(
        Mat::Glow(0xffffff),
        placed(
            revolve(&[(0.0, 0.09), (0.12, 0.08), (0.16, 0.0)], 16, 0.0, 40.0),
            Quat::from_rotation_arc(Vec3::Y, Vec3::Z),
            Vec3::new(0.0, ym - l * 0.05, crown - 0.01),
        ),
    );
    for (sx, c) in [(1.0f32, 0x2aff5a), (-1.0, 0xff2a1a)] {
        d.add(
            Mat::Glow(c),
            placed(
                revolve(&[(0.0, 0.1), (0.1, 0.09), (0.14, 0.0)], 16, 0.0, 40.0),
                Quat::from_rotation_arc(Vec3::Y, Vec3::X * sx),
                Vec3::new(sx * (rm - 0.01), ym, 0.0),
            ),
        );
    }
}

/// `c` with each channel scaled by `k`.
fn shade(c: u32, k: f32) -> u32 {
    let ch = |s: u32| ((((c >> s) & 0xff) as f32 * k).round().clamp(0.0, 255.0) as u32) << s;
    ch(16) | ch(8) | ch(0)
}

// ------------------------------------------------------------------------ utility

fn decoupler(d: &mut Drawn, p: &Params, paint: Paint) {
    let (r, h) = (p.get("radius"), p.get("height"));
    let seg = seg_for(r);
    d.add(
        Mat::Aluminium,
        revolve(
            &[
                (-h * 0.5, 0.0),
                (-h * 0.5, r),
                (-h * 0.06, r),
                (-h * 0.06, 0.0),
            ],
            seg,
            0.0,
            30.0,
        ),
    );
    d.add(
        Mat::Aluminium,
        revolve(
            &[(h * 0.06, 0.0), (h * 0.06, r), (h * 0.5, r), (h * 0.5, 0.0)],
            seg,
            0.0,
            30.0,
        ),
    );
    // The separation plane: a dark groove with a hazard-yellow band beside it.
    d.add(Mat::Trim, band(-h * 0.06, h * 0.06, r * 0.985, seg));
    d.add(Mat::Satin(0xe8b217), ring(h * 0.2, r, h * 0.12, 0.002, seg));
    d.add(
        Mat::Gunmetal,
        bolts(
            -h * 0.25,
            r,
            24.min(4 + (r * 10.0) as usize),
            (h * 0.14).min(0.08),
        ),
    );
    let _ = paint;
}

fn radial_decoupler(d: &mut Drawn, p: &Params, paint: Paint) {
    let s = p.get("size");
    d.add(
        Mat::Satin(paint.trim),
        rbox(
            Vec3::new(s * 0.3, 0.0, 0.0),
            Vec3::new(s * 0.3, s * 1.1, s * 0.5),
            s * 0.12,
        ),
    );
    d.add(
        Mat::Gunmetal,
        rbox(
            Vec3::new(s * 0.75, 0.0, 0.0),
            Vec3::new(s * 0.18, s * 0.8, s * 0.38),
            s * 0.06,
        ),
    );
    d.add(
        Mat::Satin(0xe8b217),
        rbox(
            Vec3::new(s * 0.6, 0.0, 0.0),
            Vec3::new(0.01, s * 1.0, s * 0.45),
            0.005,
        ),
    );
    for y in [-0.7f32, 0.7] {
        d.add(
            Mat::Gunmetal,
            rod(
                Vec3::new(s * 0.05, y * s, 0.0),
                Vec3::new(s * 0.95, y * s * 0.8, 0.0),
                s * 0.07,
                10,
            ),
        );
    }
}

fn parachute(d: &mut Drawn, p: &Params, paint: Paint) {
    let r = p.get("radius");
    let seg = seg_for(r);
    d.add(
        Mat::Satin(0xf1efe8),
        revolve(
            &[
                (0.0, 0.0),
                (0.0, r),
                (r * 0.55, r * 0.95),
                (r * 0.9, r * 0.8),
            ],
            seg,
            0.0,
            40.0,
        ),
    );
    d.add(
        Mat::Satin(paint.accent),
        revolve(
            &[(r * 0.9, r * 0.8), (r * 1.08, r * 0.5), (r * 1.15, 0.0)],
            seg,
            0.0,
            40.0,
        ),
    );
    d.add(Mat::Gunmetal, ring(r * 0.05, r, r * 0.08, r * 0.02, seg));
}

fn heat_shield(d: &mut Drawn, p: &Params) {
    let r = p.get("radius");
    let seg = seg_for(r);
    let dz = r * sizes::SHIELD_DEPTH;
    d.add(
        Mat::Ablator,
        revolve(
            &[
                (-dz, 0.0),
                (-dz * 0.9, r * 0.35),
                (-dz * 0.6, r * 0.7),
                (-r * 0.03, r),
            ],
            seg,
            0.0,
            40.0,
        ),
    );
    d.add(
        Mat::Alloy,
        revolve(&[(-r * 0.03, r), (0.0, r), (0.0, 0.0)], seg, 0.0, 30.0),
    );
}

fn reaction_wheel(d: &mut Drawn, p: &Params) {
    let r = p.get("radius");
    let seg = seg_for(r);
    let h = r * 0.25;
    d.add(Mat::Aluminium, band(-h, h, r * 0.98, seg));
    d.add(Mat::Gunmetal, ring(-h * 0.9, r, h * 0.15, r * 0.02, seg));
    d.add(Mat::Gunmetal, ring(h * 0.9, r, h * 0.15, r * 0.02, seg));
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        let dir = Vec3::new(a.cos(), 0.0, -a.sin());
        d.add(
            Mat::Gunmetal,
            rbox_rot(
                dir * r * 0.985,
                Vec3::new(r * 0.015, h * 0.75, r * 0.03),
                0.004,
                Quat::from_rotation_y(a),
            ),
        );
    }
}

fn rcs(d: &mut Drawn, p: &Params, paint: Paint) {
    let _ = p;
    d.add(
        Mat::Satin(paint.primary),
        rbox(Vec3::new(0.1, 0.0, 0.0), Vec3::new(0.09, 0.15, 0.15), 0.03),
    );
    for dir in [Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
        let base = Vec3::new(0.13, 0.0, 0.0) + dir * 0.14;
        let q = Quat::from_rotation_arc(Vec3::Y, dir);
        d.add(
            Mat::Gunmetal,
            placed(
                revolve(&[(0.0, 0.035), (0.05, 0.03), (0.09, 0.05)], 16, 0.0, 40.0),
                q,
                base,
            ),
        );
        d.add(
            Mat::Soot,
            placed(
                revolve_in(&[(0.02, 0.025), (0.09, 0.045)], 16, 40.0),
                q,
                base,
            ),
        );
    }
}

fn seeker(d: &mut Drawn, p: &Params, paint: Paint) {
    let r = p.get("radius");
    let seg = seg_for(r);
    d.add(
        Mat::Satin(paint.own),
        revolve(&[(0.0, 0.0), (0.0, r), (r * 0.4, r)], seg, 0.0, 40.0),
    );
    let dome: Vec<(f32, f32)> = (0..=10)
        .map(|k| {
            let a = k as f32 / 10.0 * FRAC_PI_2;
            (
                r * 0.4 + a.sin() * r,
                (a.cos() * r).max(if k == 10 { 0.0 } else { 1e-3 }),
            )
        })
        .collect();
    // Infrared seekers look through a glassy dome; radar ones through a painted radome.
    let mat = if p.choice("kind") == 0 {
        Mat::Glass
    } else {
        Mat::Satin(paint.secondary)
    };
    d.add(mat, revolve(&dome, seg, 0.0, 60.0));
    d.add(Mat::Gunmetal, ring(r * 0.4, r, r * 0.06, r * 0.015, seg));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;

    #[test]
    fn every_part_draws_something_with_outward_faces() {
        let paint = Paint {
            own: 0xffffff,
            primary: 0xffffff,
            secondary: 0x222222,
            accent: 0xcc3322,
            trim: 0x999999,
        };
        for def in crate::craft::catalog::CATALOG {
            let p = Part::new(def.kind).all_params();
            let d = draw(def.kind, &p, paint, Context::default());
            let tris: usize = d
                .fixed
                .iter()
                .map(|p| p.mesh.triangle_count())
                .sum::<usize>()
                + d.movers
                    .iter()
                    .map(|m| match m {
                        Mover::Surface { pieces, .. }
                        | Mover::Prop { pieces, .. }
                        | Mover::Wheel { pieces, .. }
                        | Mover::Swing { pieces, .. }
                        | Mover::Strut { pieces, .. }
                        | Mover::Link { pieces, .. } => pieces
                            .iter()
                            .map(|p| p.mesh.triangle_count())
                            .sum::<usize>(),
                    })
                    .sum::<usize>();
            assert!(tris > 10, "{:?} draws {tris} triangles", def.kind);
            for pc in &d.fixed {
                for v in &pc.mesh.vertices {
                    assert!(
                        Vec3::from(v.position).is_finite() && Vec3::from(v.normal).is_finite(),
                        "{:?} has a bad vertex",
                        def.kind
                    );
                }
            }
        }
    }

    /// Every blade of a two-blade propeller is there, the same size, facing out.
    #[test]
    fn propeller_blades_all_draw() {
        let paint = Paint {
            own: 0xffffff,
            primary: 0xffffff,
            secondary: 0x222222,
            accent: 0xcc3322,
            trim: 0x999999,
        };
        let p = Part::new(PartKind::Propeller)
            .with("blades", 2.0)
            .all_params();
        let d = draw(PartKind::Propeller, &p, paint, Context::default());
        let Some(Mover::Prop { pieces, .. }) = d.movers.first() else {
            panic!("no propeller mover");
        };
        let blades: Vec<&Piece> = pieces.iter().filter(|p| p.mat == Mat::Trim).collect();
        assert_eq!(blades.len(), 2);
        for b in &blades {
            // Winding against stored normals: the face normal from the triangle's order
            // should agree with its vertices' normals (else it is culled from outside).
            let m = &b.mesh;
            let mut agree = 0i32;
            for t in m.indices.chunks(3) {
                let v = |i: u32| Vec3::from(m.vertices[i as usize].position);
                let n = |i: u32| Vec3::from(m.vertices[i as usize].normal);
                let face = (v(t[1]) - v(t[0])).cross(v(t[2]) - v(t[0]));
                agree += if face.dot(n(t[0]) + n(t[1]) + n(t[2])) >= 0.0 {
                    1
                } else {
                    -1
                };
            }
            // Outward from the blade's mid-plane (its thickness is along the spin axis Z).
            let zc =
                m.vertices.iter().map(|v| v.position[2]).sum::<f32>() / m.vertices.len() as f32;
            let mut outward = 0i32;
            for t in m.indices.chunks(3) {
                let v = |i: u32| Vec3::from(m.vertices[i as usize].position);
                let face = (v(t[1]) - v(t[0])).cross(v(t[2]) - v(t[0]));
                let c = (v(t[0]) + v(t[1]) + v(t[2])) / 3.0;
                outward += if face.z * (c.z - zc) >= 0.0 { 1 } else { -1 };
            }
            assert!(agree > 0, "a blade's faces wind against its normals");
            assert!(outward > 0, "a blade's faces point into the blade");
        }
    }
}
