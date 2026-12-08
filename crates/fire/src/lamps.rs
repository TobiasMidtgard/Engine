//! Small flames people carry and hang up: torches, lanterns and candles.
//!
//! A [`Lamp`] on any entity (the game's torch in a hand, a lantern on a post or a hook, a
//! candle on a table) burns a flame of its kind where its `flame` point is, lights the place
//! with a flickering [`PointLight`] that goes where the flame goes, and leans its flame into
//! the air it moves through: a torch carried down a lane streams back from the hand. What
//! each does when things go wrong:
//!
//! - **Torch** (a resin-soaked head of split pine, about 40 minutes of light): held still it
//!   burns low and uneven; swung or carried it draws air and flares (torches in the
//!   Palaeolithic lighting experiments of Medina-Alcaide et al., 2021, burned 21 to 61 min,
//!   lit about 6 m around and had to be waved to keep them going). It smokes. Dropped or
//!   thrown, it keeps burning where it lies: on grass, straw or a floor it starts a fire
//!   after a moment, and held against anything that burns it sets it alight.
//! - **Lantern** (an oil lamp in a case of horn or glass): steady, the wind can't reach it.
//!   Dropped from a height or knocked off its hook it breaks and its oil spills burning: a
//!   pool fire on the ground, a fire on the floor indoors.
//! - **Candle**: sways, and goes out in a wind or when carried at a run, or when it falls.
//!
//! ```ignore
//! // A torch whose head is 0.55 m up its handle, in a hand or lying on the ground.
//! commands.spawn((Lamp::torch(), torch_body(&mut meshes), Transform::from_translation(at)));
//! // A lantern hanging from a post.
//! commands.spawn((Lamp::lantern(), Transform::from_translation(hook)));
//! ```
//!
//! The flames are drawn by the fire's flame sprites ([`LampFlames`]); the lamps themselves
//! (handle, case, glass) are the game's meshes, or [`torch_mesh`], [`lantern_mesh`] and
//! [`candle_mesh`].

use engine_assets::{Assets, Handle};
use engine_core::math::{DVec3, Mat4, Vec2, Vec3, Vec4, smoothstep};
use engine_core::prelude::*;
use engine_render::{LampFlicker, Mesh, PointLight};
use engine_world::{Combustible, Ground, Indoors, SmokeEmission, WindField};

use crate::objects::FlameShape;
use crate::props::{MeshBuilder, Ring, rounded_box, tube};
use crate::rooms::{RoomFires, started_fire};
use crate::sim::{FireCommand, FireCommands};

/// What burns in a [`Lamp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LampKind {
    #[default]
    Torch,
    Lantern,
    Candle,
}

/// A small flame someone carries or hangs up (see the module docs).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lamp {
    pub kind: LampKind,
    /// Where the flame stands, in the entity's own frame, m.
    pub flame: Vec3,
    pub lit: bool,
    /// Seconds of fuel left (the resin of a torch's head, a lantern's oil, a candle's wax).
    pub fuel_secs: f32,
    /// Light at a full flame, lumens.
    pub lumens: f32,
    /// Oil in a lantern's font, kg: what spills burning when it breaks.
    pub oil_kg: f32,
    /// A lantern that broke (its flame is out for good).
    pub broken: bool,
}

impl Default for Lamp {
    fn default() -> Self {
        Self::torch()
    }
}

impl Lamp {
    /// A torch: its head 0.55 m up the handle from where it is held, 40 minutes of resin.
    pub fn torch() -> Self {
        Self {
            kind: LampKind::Torch,
            flame: Vec3::new(0.0, 0.55, 0.0),
            lit: true,
            fuel_secs: 40.0 * 60.0,
            lumens: 320.0,
            oil_kg: 0.0,
            broken: false,
        }
    }

    /// A lantern: its flame 9 cm over the entity's origin (the bottom of its case), oil for
    /// eight hours.
    pub fn lantern() -> Self {
        Self {
            kind: LampKind::Lantern,
            flame: Vec3::new(0.0, 0.09, 0.0),
            lit: true,
            fuel_secs: 8.0 * 3600.0,
            lumens: 160.0,
            oil_kg: 0.25,
            broken: false,
        }
    }

    /// A tallow or wax candle 15 cm tall (the flame over its wick), five hours.
    pub fn candle() -> Self {
        Self {
            kind: LampKind::Candle,
            flame: Vec3::new(0.0, 0.165, 0.0),
            lit: true,
            fuel_secs: 5.0 * 3600.0,
            lumens: 13.0,
            oil_kg: 0.0,
            broken: false,
        }
    }

    /// The flame's height and width at full strength, m.
    pub fn flame_size(&self) -> (f32, f32) {
        match self.kind {
            LampKind::Torch => (0.34, 0.15),
            LampKind::Lantern => (0.055, 0.024),
            LampKind::Candle => (0.035, 0.013),
        }
    }

    fn flicker(&self) -> LampFlicker {
        match self.kind {
            LampKind::Torch => LampFlicker::torch(),
            LampKind::Lantern => LampFlicker::lantern(),
            LampKind::Candle => LampFlicker::candle(),
        }
    }
}

/// How a [`Lamp`] is burning now (added automatically).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LampState {
    /// The flame's world position last frame.
    last: Option<DVec3>,
    /// The flame's velocity, m/s.
    pub velocity: Vec3,
    /// The air streaming past the flame (the wind less its own motion), m/s.
    pub air: Vec3,
    /// How strongly it burns, 0 (out) .. about 1.15 (a torch swung through the air).
    pub vigor: f32,
    /// Seconds a torch has lain still on the ground or a floor.
    pub lying_secs: f32,
    /// Seconds to the next spot a lying torch tries to light.
    next_light_secs: f32,
    /// Its light (an entity of its own that follows the flame).
    pub light: Option<Entity>,
    /// Smoke owed since the last puff, kg.
    smoke_kg: f32,
    /// Seconds since it was lit or spawned.
    age: f32,
}

/// One small flame to draw this frame (filled by [`step_lamps`]).
#[derive(Debug, Clone, Copy)]
pub struct LampFlame {
    pub kind: LampKind,
    /// The flame's base, world m.
    pub base: DVec3,
    pub height: f32,
    pub width: f32,
    /// How far its tip is pushed sideways per meter of height (x, z).
    pub lean: [f32; 2],
    pub intensity: f32,
    pub seed: u32,
}

/// The small flames of every lit [`Lamp`] this frame, for the flame sprites.
#[derive(Resource, Debug, Clone, Default)]
pub struct LampFlames(pub Vec<LampFlame>);

/// Air past a torch that keeps it burning well, m/s: a walking pace or a swing.
const TORCH_DRAW_M_S: f32 = 1.2;
/// A lantern or candle that stops this hard (m/s lost in a frame), falling, breaks or goes out.
const BREAK_M_S: f32 = 3.5;
/// A candle goes out in air faster than this, m/s.
const CANDLE_OUT_M_S: f32 = 3.0;
/// A torch lying this close over the ground or a floor, m, lights what is under it.
const LYING_M: f32 = 0.35;
/// Seconds a torch lies before what is under it catches.
const CATCH_SECS: f32 = 1.5;
/// A lit torch's head held this close to something that burns (beyond its flame radius), m,
/// heats it, °C a second.
const CONTACT_M: f32 = 0.2;
const CONTACT_C_PER_S: f32 = 180.0;

/// Burn, move, light and break every [`Lamp`] (every frame, so carried flames keep up).
#[allow(clippy::too_many_arguments)]
/// The air a flame at `p` feels when the wind outside is `w`: all of it outdoors; indoors,
/// only the draught of an open door or window to the outside, a third of the wind in the
/// opening, falling off over a metre or so into the room (a candle a step from an open door on
/// a windy night gutters, one on the table in the middle of the room burns still).
pub fn indoor_air(indoors: &Indoors, p: DVec3, w: Vec3) -> Vec3 {
    if !indoors.sheltered(p) {
        return w;
    }
    let draught = indoors
        .portals
        .iter()
        .filter(|g| g.portal.open > 0.0 && (g.portal.front.is_empty() || g.portal.back.is_empty()))
        .map(|g| {
            let d = (p - g.center).length() as f32;
            0.35 * g.portal.open * (-d / 0.8).exp()
        })
        .fold(0.0f32, f32::max);
    w * draught
}

#[allow(clippy::too_many_arguments)]
pub fn step_lamps(
    mut commands: Commands,
    time: Res<Time>,
    wind: Option<Res<WindField>>,
    indoors: Option<Res<Indoors>>,
    ground: Option<Res<Ground>>,
    rooms: Option<Res<RoomFires>>,
    mut fire_commands: ResMut<FireCommands>,
    mut flames: ResMut<LampFlames>,
    mut smoke: MessageWriter<SmokeEmission>,
    mut lamps: Query<(Entity, &GlobalTransform, &mut Lamp, Option<&mut LampState>)>,
    mut lights: Query<(&mut Transform, &mut PointLight), Without<Lamp>>,
    mut things: Query<(&GlobalTransform, &mut Combustible, Option<&FlameShape>), Without<Lamp>>,
) {
    flames.0.clear();
    let dt = time.delta_secs();
    let t = time.elapsed_secs_f64();
    for (e, gt, mut lamp, state) in &mut lamps {
        let Some(mut s) = state else {
            commands.entity(e).insert(LampState {
                vigor: if lamp.lit { 0.8 } else { 0.0 },
                ..Default::default()
            });
            continue;
        };
        let p = gt.transform_point(lamp.flame.as_dvec3());
        let seed = e.index_u32().wrapping_mul(0x9e37_79b9);
        // Velocity from where the flame was (smoothed over a few frames: hands jitter).
        let v = match s.last {
            Some(last) if dt > 1e-4 => ((p - last) / dt as f64).as_vec3(),
            _ => Vec3::ZERO,
        };
        let previous = s.velocity;
        s.velocity = if dt > 1e-4 {
            previous + (v - previous) * (1.0 - (-dt / 0.05).exp())
        } else {
            previous
        };
        s.last = Some(p);
        s.age += dt;
        let w = wind.as_ref().map_or(Vec3::ZERO, |w| w.sample(p));
        let w = indoors.as_deref().map_or(w, |i| indoor_air(i, p, w));
        s.air = match lamp.kind {
            // A lantern's case keeps the air off its flame.
            LampKind::Lantern => -s.velocity * 0.05,
            _ => w - s.velocity,
        };
        // A hard stop while falling: the lantern hit the ground (or a wall).
        let stopped = (previous - v).length() > BREAK_M_S && previous.y < -1.0 && s.age > 0.2;

        if lamp.lit && !lamp.broken {
            lamp.fuel_secs -= dt;
            if lamp.fuel_secs <= 0.0 {
                lamp.lit = false;
            }
        }
        match lamp.kind {
            LampKind::Lantern if stopped && !lamp.broken => {
                lamp.broken = true;
                if lamp.lit && lamp.oil_kg > 0.0 {
                    spill(
                        &mut commands,
                        &mut fire_commands,
                        rooms.as_deref(),
                        ground.as_deref(),
                        p,
                        lamp.oil_kg,
                        seed,
                    );
                }
                lamp.lit = false;
            }
            LampKind::Candle if stopped || s.air.length() > CANDLE_OUT_M_S => {
                lamp.lit = false;
            }
            _ => {}
        }

        // How strongly it burns.
        let air = s.air.length();
        let target = if !lamp.lit {
            0.0
        } else {
            match lamp.kind {
                LampKind::Torch => {
                    // Still, it burns low and gutters now and then; moving, it flares; flung
                    // hard, the rush of air flattens it.
                    let moving = smoothstep(0.15, TORCH_DRAW_M_S, air);
                    let gutter = engine_core::math::noise::perlin2(t * 0.6, seed as f64 * 1e-3, 3)
                        .max(0.0) as f32
                        * 0.5
                        * (1.0 - moving);
                    (0.62 + 0.5 * moving - 0.45 * smoothstep(9.0, 18.0, air) - gutter)
                        .clamp(0.25, 1.15)
                }
                LampKind::Lantern => 1.0,
                LampKind::Candle => 1.0 - 0.4 * smoothstep(0.8, CANDLE_OUT_M_S, air),
            }
        };
        // A torch takes a second to flare and a few to die back.
        let tau = if target > s.vigor { 0.8 } else { 3.0 };
        let tau = if lamp.lit { tau } else { 0.15 };
        s.vigor += (target - s.vigor) * (1.0 - (-dt / tau).exp());

        // Its light, an entity of its own following the flame.
        let light = match s.light {
            Some(l) => Some(l),
            None if lamp.lit => {
                let l = commands
                    .spawn((
                        Name::new("Lamp light"),
                        Transform::from_translation(p),
                        PointLight {
                            color: match lamp.kind {
                                LampKind::Torch => [1.0, 0.56, 0.24],
                                _ => [1.0, 0.66, 0.36],
                            },
                            intensity_lm: 0.0,
                            range: 8.0,
                            radius: 0.03,
                        },
                        lamp.flicker().with_seed(seed),
                    ))
                    .id();
                s.light = Some(l);
                None
            }
            None => None,
        };
        if let Some(l) = light
            && let Ok((mut lt, mut pl)) = lights.get_mut(l)
        {
            // Out in front of a torch's head a little, so its own handle doesn't shadow it.
            lt.translation =
                p + (Vec3::Y * 0.08 * (lamp.kind == LampKind::Torch) as u8 as f32).as_dvec3();
            pl.intensity_lm = lamp.lumens * s.vigor.max(0.0);
            pl.range = (lamp.lumens.sqrt() * 0.6).clamp(2.5, 14.0);
            pl.radius = match lamp.kind {
                LampKind::Torch => 0.08,
                LampKind::Lantern => 0.03,
                LampKind::Candle => 0.01,
            };
        }

        if s.vigor < 0.03 {
            continue;
        }
        let (h, wd) = lamp.flame_size();
        let height = h * s.vigor.sqrt();
        // Leaning with the air past it, as the fire's other flames do; a lantern's is still.
        let l = s.air / (1.5 + air * 0.5) * (0.4 / height.max(0.02)).sqrt().min(2.5);
        flames.0.push(LampFlame {
            kind: lamp.kind,
            base: p,
            height,
            width: wd * (0.8 + 0.2 * s.vigor),
            lean: [l.x.clamp(-2.0, 2.0), l.z.clamp(-2.0, 2.0)],
            intensity: s.vigor.min(1.0),
            seed,
        });

        if lamp.kind != LampKind::Torch {
            continue;
        }
        // Resin smoke: about 0.4 kg of head burns in 40 minutes, a sooty fifth of it as smoke
        // (game-thick, to trail behind a carried torch).
        s.smoke_kg += 1.6e-4 * 0.2 * s.vigor * dt;
        if s.smoke_kg > 2e-5 {
            smoke.write(SmokeEmission {
                position: p + DVec3::Y * (height as f64 * 0.9),
                velocity: Vec3::Y * 0.8,
                radius: 0.08,
                mass_kg: s.smoke_kg,
                temperature_c: 200.0,
                darkness: 0.65,
            });
            s.smoke_kg = 0.0;
        }
        // Held to anything that burns, it heats it.
        for (ogt, mut c, shape) in &mut things {
            let shape = shape
                .copied()
                .unwrap_or_else(|| FlameShape::from_fuel(c.fuel_kg));
            let center = shape.center(ogt.translation());
            let reach = shape.radius + CONTACT_M;
            if center.distance(p) as f32 <= reach.max(0.3) && c.temperature_c < c.ignition_c + 100.0
            {
                c.temperature_c += CONTACT_C_PER_S * s.vigor * dt;
            }
        }
        // Lying on the ground or a floor, it lights what it lies on.
        let floor = rooms
            .as_deref()
            .and_then(|r| r.room_at(p).map(|i| r.rooms[i].floor_y));
        let under = floor.or_else(|| ground.as_deref().and_then(|g| g.0.height(p)));
        let lying = s.velocity.length() < 0.3 && under.is_some_and(|y| p.y - y < LYING_M as f64);
        if lying {
            s.lying_secs += dt;
            s.next_light_secs -= dt;
            if s.lying_secs > CATCH_SECS && s.next_light_secs <= 0.0 {
                s.next_light_secs = 3.0;
                match floor {
                    // Indoors the straw and boards under it catch, once.
                    Some(y) if s.lying_secs < CATCH_SECS + 0.5 => {
                        commands.spawn(started_fire(DVec3::new(p.x, y + 0.05, p.z)));
                    }
                    Some(_) => {}
                    None => fire_commands.0.push(FireCommand::Ignite {
                        at: DVec3::new(p.x, under.unwrap_or(p.y), p.z),
                        radius: 0.4,
                        temperature_c: 650.0,
                    }),
                }
            }
        } else {
            s.lying_secs = 0.0;
            s.next_light_secs = 0.0;
        }
    }
}

/// A broken lantern's burning oil: a pool fire on the ground, a fire on the floor indoors.
fn spill(
    commands: &mut Commands,
    fire_commands: &mut FireCommands,
    rooms: Option<&RoomFires>,
    ground: Option<&Ground>,
    p: DVec3,
    oil_kg: f32,
    seed: u32,
) {
    if let Some(r) = rooms
        && let Some(i) = r.room_at(p)
    {
        let y = r.rooms[i].floor_y;
        commands.spawn(started_fire(DVec3::new(p.x, y + 0.05, p.z)));
        return;
    }
    let y = ground.and_then(|g| g.0.height(p)).unwrap_or(p.y);
    fire_commands.0.push(FireCommand::Splash {
        at: DVec3::new(p.x, y, p.z),
        // A quarter litre of lamp oil runs out over a meter or so and soaks into the ground.
        radius: 0.35 + oil_kg * 1.2,
        kg: oil_kg,
        seed,
        lit: true,
    });
}

/// Remove a lamp's light when the lamp goes.
pub fn drop_lamp_lights(
    mut commands: Commands,
    mut gone: RemovedComponents<LampState>,
    states: Query<(Entity, &LampState)>,
    mut known: Local<Vec<(Entity, Entity)>>,
) {
    for e in gone.read() {
        if let Some(i) = known.iter().position(|(l, _)| *l == e) {
            let (_, light) = known.swap_remove(i);
            commands.entity(light).try_despawn();
        }
    }
    known.clear();
    for (e, s) in &states {
        if let Some(l) = s.light {
            known.push((e, l));
        }
    }
}

/// A torch: a handle of ash 0.6 m long from the origin up +Y, its head a bundle of split pine
/// bound with cord and soaked black with pitch, 0.4 to 0.6 m up.
pub fn torch_mesh() -> Mesh {
    let mut b = MeshBuilder::default();
    let wood = Vec4::new(0.42, 0.30, 0.19, 1.0);
    let rings: Vec<Ring> = (0..=6)
        .map(|i| Ring {
            center: Vec3::new(0.0, -0.05 + i as f32 * 0.08, 0.0),
            radius: 0.016 + i as f32 * 0.0012,
            color: wood,
        })
        .collect();
    tube(&mut b, &rings, 8, 1.0, 0.3, 0.0, &|_, _| 1.0);
    let pitch = Vec4::new(0.05, 0.04, 0.035, 1.0);
    let head: Vec<Ring> = [
        (0.38, 0.026),
        (0.42, 0.042),
        (0.5, 0.048),
        (0.58, 0.044),
        (0.62, 0.03),
    ]
    .into_iter()
    .map(|(y, r)| Ring {
        center: Vec3::new(0.0, y, 0.0),
        radius: r,
        color: pitch,
    })
    .collect();
    tube(&mut b, &head, 10, 2.0, 0.2, 0.0, &|a, i| {
        1.0 + 0.12 * ((a * 5.0 + i as f32).sin())
    });
    for y in [0.44f32, 0.53] {
        b.add(
            rounded_box(
                Vec3::new(0.1, 0.012, 0.1),
                0.005,
                Vec4::new(0.3, 0.24, 0.16, 1.0),
                &|_, p| Vec2::new(p.x, p.z),
            ),
            Mat4::from_translation(Vec3::Y * y),
        );
    }
    b.finish()
}

/// A lantern's iron frame, roof and ring, its origin at the bottom of the case (the flame 9 cm
/// up); the glass is [`lantern_glass_mesh`], drawn glowing while it burns.
pub fn lantern_mesh() -> Mesh {
    let mut b = MeshBuilder::default();
    let iron = Vec4::new(0.12, 0.11, 0.1, 1.0);
    let bx = |size: Vec3, at: Vec3, b: &mut MeshBuilder| {
        b.add(
            rounded_box(size, 0.004, iron, &|_, p| Vec2::new(p.x + p.z, p.y)),
            Mat4::from_translation(at),
        );
    };
    // Base, font and roof.
    bx(
        Vec3::new(0.15, 0.03, 0.15),
        Vec3::new(0.0, 0.015, 0.0),
        &mut b,
    );
    bx(
        Vec3::new(0.07, 0.05, 0.07),
        Vec3::new(0.0, 0.055, 0.0),
        &mut b,
    );
    bx(
        Vec3::new(0.16, 0.02, 0.16),
        Vec3::new(0.0, 0.23, 0.0),
        &mut b,
    );
    bx(Vec3::new(0.1, 0.04, 0.1), Vec3::new(0.0, 0.26, 0.0), &mut b);
    // Corner posts.
    for (x, z) in [(-0.07, -0.07), (0.07, -0.07), (0.07, 0.07), (-0.07, 0.07)] {
        bx(Vec3::new(0.012, 0.2, 0.012), Vec3::new(x, 0.125, z), &mut b);
    }
    // The ring it hangs by.
    let ring: Vec<Ring> = (0..=12)
        .map(|i| {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            Ring {
                center: Vec3::new(a.cos() * 0.03, 0.31 + a.sin() * 0.03, 0.0),
                radius: 0.004,
                color: iron,
            }
        })
        .collect();
    tube(&mut b, &ring, 6, 1.0, 0.1, 0.0, &|_, _| 1.0);
    b.finish()
}

/// A lantern's four panes, between its posts.
pub fn lantern_glass_mesh() -> Mesh {
    let mut b = MeshBuilder::default();
    b.add(
        rounded_box(Vec3::new(0.135, 0.19, 0.135), 0.002, Vec4::ONE, &|_, p| {
            Vec2::new(p.x + p.z, p.y)
        }),
        Mat4::from_translation(Vec3::Y * 0.125),
    );
    b.finish()
}

/// A candle 15 cm tall, 2.2 cm across, its wick at the top.
pub fn candle_mesh() -> Mesh {
    let mut b = MeshBuilder::default();
    let wax = Vec4::new(0.92, 0.86, 0.72, 1.0);
    let rings: Vec<Ring> = [(0.0, 0.011), (0.14, 0.011), (0.148, 0.009), (0.15, 0.004)]
        .into_iter()
        .map(|(y, r)| Ring {
            center: Vec3::new(0.0, y, 0.0),
            radius: r,
            color: wax,
        })
        .collect();
    tube(&mut b, &rings, 12, 1.0, 0.1, 0.0, &|_, _| 1.0);
    b.add(
        rounded_box(
            Vec3::new(0.002, 0.012, 0.002),
            0.0005,
            Vec4::new(0.05, 0.04, 0.03, 1.0),
            &|_, p| Vec2::new(p.x, p.y),
        ),
        Mat4::from_translation(Vec3::Y * 0.155),
    );
    b.finish()
}

/// Handles to the lamps' meshes ([`lamp_meshes`]).
#[derive(Debug, Clone, Copy)]
pub struct LampMeshes {
    pub torch: Handle<Mesh>,
    pub lantern: Handle<Mesh>,
    pub lantern_glass: Handle<Mesh>,
    pub candle: Handle<Mesh>,
}

/// Add the lamps' meshes to the world's mesh assets (once; later calls return the same).
pub fn lamp_meshes(world: &mut World) -> LampMeshes {
    let mut assets = world.resource_mut::<Assets<Mesh>>();
    LampMeshes {
        torch: assets.get_or_insert_keyed("fire.lamp.torch", torch_mesh),
        lantern: assets.get_or_insert_keyed("fire.lamp.lantern", lantern_mesh),
        lantern_glass: assets.get_or_insert_keyed("fire.lamp.lantern_glass", lantern_glass_mesh),
        candle: assets.get_or_insert_keyed("fire.lamp.candle", candle_mesh),
    }
}
