//! Building in a frame of its own: boxes that are solid or only drawn, walls with holes cut,
//! rooms ([`Room`] with a [`FireRoom`]), portals, glazed windows, hinged doors and trap doors,
//! NPC spots, furniture that burns, lights and things to pick up. The tavern, Halfbell and the
//! Burnt Mill are built with it, each in its own frame (its middle on the ground, turned about
//! Y), so their numbers read as the plan of the house.

use engine::prelude::*;
use engine::render::{LampFlicker, MaterialPreset};
use engine::world::interior::{Portal, PortalKind, Room, RoomBox};
use engine::world::{Combustible, Saved, UseSpot};
use engine_fire::lamps::Lamp;
use engine_fire::rooms::{FireRoom, Lining, RoomLining};
use engine_fire::{BurnTime, Burning, Charring, FlameShape};
use engine_rpg::WorldItem;
use showcase::furniture::{self, Kind};

use crate::lamps::{Hook, LampBody, LitHours, hanging_from};

use crate::stage::{block, mat, prop, stage_id};

/// A bed's top (its blanket) over the floor, m: the animation module's mattress
/// (`engine_anim::build::humanoid::MATTRESS_HEIGHT`), so sleepers lie on it, not in it or over
/// it. A bed is solid only to 0.3 m, a step the NPC paths climb.
pub const MATTRESS: f64 = 0.5;

/// How far a fireplace's hearthstone stands over the floor, m (its firebox floor).
pub const HEARTHSTONE_M: f64 = 0.12;

pub(crate) fn stone() -> StandardMaterial {
    mat(MaterialPreset::Cobblestone, [0.66, 0.63, 0.58])
}

pub(crate) fn flags() -> StandardMaterial {
    mat(MaterialPreset::Cobblestone, [0.5, 0.48, 0.45])
}

pub(crate) fn plaster() -> StandardMaterial {
    mat(MaterialPreset::Plaster, [0.93, 0.88, 0.78])
}

pub(crate) fn boards() -> StandardMaterial {
    mat(MaterialPreset::WoodPlanks, [0.62, 0.47, 0.34])
}

pub(crate) fn timber() -> StandardMaterial {
    mat(MaterialPreset::WoodPlanks, [0.33, 0.24, 0.17])
}

pub(crate) fn roof_tiles() -> StandardMaterial {
    mat(MaterialPreset::WoodPlanks, [0.42, 0.22, 0.17])
}

/// Builds in a building's own frame (its middle on the ground, turned `yaw` about Y), in the
/// world.
pub(crate) struct Builder<'a, 'w, 's> {
    pub c: &'a mut Commands<'w, 's>,
    /// The frame's origin in the world.
    pub o: DVec3,
    /// How far the frame is turned about Y, degrees.
    pub yaw: f32,
}

impl<'a, 'w, 's> Builder<'a, 'w, 's> {
    /// A builder for a frame at `o`, unturned.
    pub fn at(c: &'a mut Commands<'w, 's>, o: DVec3) -> Self {
        Self { c, o, yaw: 0.0 }
    }

    /// The frame's turn.
    pub fn turn(&self) -> Quat {
        Quat::from_rotation_y(self.yaw.to_radians())
    }

    /// A point of the frame in the world.
    pub fn p(&self, x: f64, y: f64, z: f64) -> DVec3 {
        self.o + (self.turn() * Vec3::new(x as f32, y as f32, z as f32)).as_dvec3()
    }

    /// A direction of the frame in the world.
    pub fn dir(&self, d: Vec3) -> Vec3 {
        self.turn() * d
    }

    /// A solid box from its low and high corners.
    pub fn bx(&mut self, name: &str, lo: [f64; 3], hi: [f64; 3], m: StandardMaterial) -> Entity {
        let c = self.p(
            (lo[0] + hi[0]) * 0.5,
            (lo[1] + hi[1]) * 0.5,
            (lo[2] + hi[2]) * 0.5,
        );
        let size = [
            (hi[0] - lo[0]) as f32,
            (hi[1] - lo[1]) as f32,
            (hi[2] - lo[2]) as f32,
        ];
        block(self.c, name, c, size, self.yaw, m)
    }

    /// A drawn box nothing collides with.
    pub fn deco(&mut self, name: &str, lo: [f64; 3], hi: [f64; 3], m: StandardMaterial) -> Entity {
        let c = self.p(
            (lo[0] + hi[0]) * 0.5,
            (lo[1] + hi[1]) * 0.5,
            (lo[2] + hi[2]) * 0.5,
        );
        prop(
            self.c,
            name,
            Transform::from_translation(c).with_rotation(self.turn()),
            Shape::Cuboid {
                size: [
                    (hi[0] - lo[0]) as f32,
                    (hi[1] - lo[1]) as f32,
                    (hi[2] - lo[2]) as f32,
                ],
            },
            m,
        )
    }

    /// A solid box that is part of a room's burnable lining.
    pub fn lined(
        &mut self,
        name: &str,
        lo: [f64; 3],
        hi: [f64; 3],
        m: StandardMaterial,
        room: &str,
    ) {
        let e = self.bx(name, lo, hi, m);
        self.c.entity(e).insert((
            RoomLining { room: room.into() },
            Charring {
                shrink: 0.0,
                char_secs: 60.0,
                ..Default::default()
            },
            Burning::default(),
        ));
    }

    /// A wall `t` thick across X (`axis` 2: at z = `at`, from x `from` to `to`) or across Z
    /// (`axis` 0: at x = `at`, from z `from` to `to`), from `y0` to `y1`, with rectangular
    /// holes `[a0, a1, b0, b1]` (along it, and up). `room`: whose lining it is, if it burns.
    #[allow(clippy::too_many_arguments)]
    pub fn wall(
        &mut self,
        name: &str,
        axis: usize,
        at: f64,
        (from, to): (f64, f64),
        (y0, y1): (f64, f64),
        t: f64,
        holes: &[[f64; 4]],
        m: StandardMaterial,
        room: Option<&str>,
    ) {
        let mut pieces: Vec<[f64; 4]> = Vec::new();
        let mut holes = holes.to_vec();
        holes.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut x = from;
        for h in &holes {
            pieces.push([x, h[0], y0, y1]);
            pieces.push([h[0], h[1], y0, h[2]]);
            pieces.push([h[0], h[1], h[3], y1]);
            x = h[1];
        }
        pieces.push([x, to, y0, y1]);
        for [a0, a1, b0, b1] in pieces {
            if a1 - a0 < 1e-3 || b1 - b0 < 1e-3 {
                continue;
            }
            let (lo, hi) = if axis == 0 {
                ([at - t * 0.5, b0, a0], [at + t * 0.5, b1, a1])
            } else {
                ([a0, b0, at - t * 0.5], [a1, b1, at + t * 0.5])
            };
            match room {
                Some(r) => self.lined(name, lo, hi, m, r),
                None => {
                    self.bx(name, lo, hi, m);
                }
            }
        }
    }

    /// A room of boxes (low and high corners), with its fire.
    pub fn room(&mut self, name: &str, boxes: &[([f64; 3], [f64; 3])], fire: FireRoom, ev: f32) {
        // Stone rooms ring longer than boarded ones.
        let reverb_s = if fire.lining == Lining::Stone {
            0.9
        } else {
            0.55
        };
        self.room_ringing(name, boxes, fire, ev, reverb_s);
    }

    /// A room as [`Builder::room`] that rings for `reverb_s` (a barrow's hall, a cave).
    pub fn room_ringing(
        &mut self,
        name: &str,
        boxes: &[([f64; 3], [f64; 3])],
        fire: FireRoom,
        ev: f32,
        reverb_s: f32,
    ) {
        let (lo, hi) = boxes[0];
        let center = DVec3::new(
            (lo[0] + hi[0]) * 0.5,
            (lo[1] + hi[1]) * 0.5,
            (lo[2] + hi[2]) * 0.5,
        );
        let boxes = boxes
            .iter()
            .map(|(lo, hi)| RoomBox {
                center: Vec3::new(
                    ((lo[0] + hi[0]) * 0.5 - center.x) as f32,
                    ((lo[1] + hi[1]) * 0.5 - center.y) as f32,
                    ((lo[2] + hi[2]) * 0.5 - center.z) as f32,
                ),
                half_extents: Vec3::new(
                    ((hi[0] - lo[0]) * 0.5) as f32,
                    ((hi[1] - lo[1]) * 0.5) as f32,
                    ((hi[2] - lo[2]) * 0.5) as f32,
                ),
            })
            .collect();
        // Named apart from the room itself: the quests find a room by its name in the
        // interiors (its floor's middle), not this entity's mid-air middle.
        self.c.spawn((
            Name::new(format!("room {name}")),
            Transform::from_translation(self.p(center.x, center.y, center.z))
                .with_rotation(self.turn()),
            Room {
                name: name.into(),
                boxes,
                indoor: true,
                reverb_s,
                exposure_ev: ev,
                ..Default::default()
            },
            fire,
        ));
    }

    /// An opening: its middle, which way its front faces (yaw about Y from +Z; `up` lays it
    /// flat with its front up, turned by the yaw), half size, kind, how open, and the rooms in
    /// front and behind.
    #[allow(clippy::too_many_arguments)]
    pub fn portal(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        up: bool,
        half: [f32; 2],
        kind: PortalKind,
        open: f32,
        (front, back): (&str, &str),
    ) -> (Entity, Transform) {
        let rotation = if up {
            self.turn()
                * Quat::from_rotation_y(yaw_deg.to_radians())
                * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
        } else {
            self.turn() * Quat::from_rotation_y(yaw_deg.to_radians())
        };
        let t = Transform::from_translation(self.p(at[0], at[1], at[2])).with_rotation(rotation);
        let e = self
            .c
            .spawn((
                Name::new(name.to_string()),
                t,
                Portal {
                    kind,
                    half_size: Vec2::new(half[0], half[1]),
                    open,
                    glass: if kind == PortalKind::Window { 1.0 } else { 0.0 },
                    front: front.into(),
                    back: back.into(),
                },
            ))
            .id();
        (e, t)
    }

    /// A glazed window: the pane (clear glass) and the portal.
    #[allow(clippy::too_many_arguments)]
    pub fn window(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        half: [f32; 2],
        (front, back): (&str, &str),
    ) {
        let (_, t) = self.portal(
            name,
            at,
            yaw_deg,
            false,
            half,
            PortalKind::Window,
            0.0,
            (front, back),
        );
        prop(
            self.c,
            "window pane",
            t,
            Shape::Cuboid {
                size: [half[0] * 2.0, half[1] * 2.0, 0.03],
            },
            // Clear glass (blended): it mirrors the sky and lamps, a lit room shows through it
            // at night, and it casts no shadow, so firelight goes out and lamplight comes in.
            StandardMaterial::color(0.03, 0.04, 0.04)
                .with_roughness(0.05)
                .with_alpha(0.12),
        );
        // Mullions: a cross of dark timber.
        for (sx, sy) in [(0.05, half[1] * 2.0), (half[0] * 2.0, 0.05)] {
            prop(
                self.c,
                "window mullion",
                t,
                Shape::Cuboid {
                    size: [sx, sy, 0.08],
                },
                timber(),
            );
        }
    }

    /// A spot where people sit, sleep, serve or lean (the NPC module's days use them).
    pub fn spot(&mut self, name: &str, at: [f64; 3], facing: Vec3, s: UseSpot) {
        self.c.spawn((
            Name::new(name.to_string()),
            Transform::from_translation(self.p(at[0], at[1], at[2])).with_rotation({
                let f = self.dir(facing);
                Quat::from_rotation_y((-f.x).atan2(-f.z))
            }),
            s,
        ));
    }

    /// Furniture that burns: a box with its fuel.
    pub fn furniture(
        &mut self,
        name: &str,
        lo: [f64; 3],
        hi: [f64; 3],
        kg: f32,
        solid: bool,
    ) -> Entity {
        let e = if solid {
            self.bx(name, lo, hi, boards())
        } else {
            self.deco(name, lo, hi, boards())
        };
        let (x, y, z) = (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
        if let Some(kind) = Kind::from_name(name) {
            // Drawn as joined timber in its box (the box stays its collider).
            let seed = (lo[0] * 7.0 + lo[2] * 13.0).abs() as u64 % 4;
            self.c.entity(e).insert(FurnitureLook {
                kind,
                size: Vec3::new(x as f32, y as f32, z as f32),
                seed,
            });
        }
        let faces = (2.0 * (x * y + y * z + x * z)) as f32;
        self.c.entity(e).insert((
            Combustible {
                fuel_kg: kg,
                moisture: 0.08,
                ignition_c: 300.0,
                ..Default::default()
            },
            BurnTime::wood(kg, faces),
            FlameShape {
                radius: ((x.max(z)) * 0.5).max(0.3) as f32,
                height: (1.2 + kg / 40.0).min(2.6),
                offset: [0.0, -(y as f32) * 0.5, 0.0],
            },
            Charring {
                shrink: 0.15,
                char_secs: 40.0,
                ..Default::default()
            },
        ));
        e
    }

    /// A light. One named for a flame flickers as that flame does, its shadows as soft as the
    /// flame is big (see [`flame`]).
    pub fn light(&mut self, name: &str, at: [f64; 3], lm: f32, range: f32, color: [f32; 3]) {
        let p = self.p(at[0], at[1], at[2]);
        let (flicker, radius) = flame(name, p);
        let mut e = self.c.spawn((
            Name::new(name.to_string()),
            Transform::from_translation(p),
            PointLight {
                color,
                intensity_lm: lm,
                range,
                radius,
            },
        ));
        if let Some(f) = flicker {
            e.insert(f);
        }
    }

    /// An open fireplace with a kept fire burning in it (`engine_fire::hearth`): a
    /// hearthstone out into the room, stone cheeks either side of a firebox `opening`
    /// ([width, height, depth]) `cheek` wide each, the chimney breast over it up to `top` (from
    /// the floor), a sooty back, and the fire on the firebox floor with its smoke up the chimney
    /// whose top is `chimney`. `at` is the middle of the firebox on the room's floor and `room`
    /// the way into the room, both in this frame. Returns the fire (its light comes with it).
    #[allow(clippy::too_many_arguments)]
    pub fn fireplace(
        &mut self,
        name: &str,
        at: [f64; 3],
        room: Vec3,
        opening: [f64; 3],
        cheek: f64,
        top: f64,
        chimney: [f64; 3],
    ) -> Entity {
        let [w, h, d] = opening;
        // The fireplace's own frame, the fire's too: its middle on the floor, the room to −Z.
        let yaw = self.yaw + (-room.x).atan2(-room.z).to_degrees();
        let o = self.p(at[0], at[1], at[2]);
        let turn = Quat::from_rotation_y(yaw.to_radians());
        let fire_at = o + DVec3::Y * HEARTHSTONE_M;
        let outlet =
            turn.inverse() * (self.p(chimney[0], chimney[1], chimney[2]) - fire_at).as_vec3();
        let mut f = Builder {
            c: &mut *self.c,
            o,
            yaw,
        };
        let (hw, hd, lift, out) = (w * 0.5, d * 0.5, HEARTHSTONE_M, w * 0.5 + cheek);
        f.bx(
            &format!("{name} hearthstone"),
            [-out - 0.1, 0.0, -hd - 0.45],
            [out + 0.1, lift, hd],
            stone(),
        );
        for x in [-1.0, 1.0] {
            let (a, b) = (x * hw, x * out);
            f.bx(
                &format!("{name} cheek"),
                [a.min(b), lift, -hd - 0.05],
                [a.max(b), lift + h, hd],
                stone(),
            );
        }
        f.bx(
            &format!("{name} breast"),
            [-out, lift + h, -hd - 0.05],
            [out, top.max(lift + h + 0.2), hd],
            stone(),
        );
        f.deco(
            &format!("{name} soot"),
            [-hw, lift, hd - 0.03],
            [hw, lift + h, hd - 0.005],
            StandardMaterial::hex(0x17120f).with_roughness(0.97),
        );
        self.c
            .spawn((
                engine_fire::hearth((w * 0.85) as f32, outlet),
                Transform::from_translation(fire_at).with_rotation(turn),
            ))
            .insert(Name::new(format!("{name} fire")))
            .id()
    }

    /// A smithy's forge fire (`engine_fire::forge`) on a forge's top at `at`, its front to
    /// `room`, its smoke up the chimney whose top is `chimney` (this frame).
    pub fn forge_fire(
        &mut self,
        name: &str,
        at: [f64; 3],
        room: Vec3,
        chimney: [f64; 3],
    ) -> Entity {
        let yaw = self.yaw + (-room.x).atan2(-room.z).to_degrees();
        let turn = Quat::from_rotation_y(yaw.to_radians());
        let p = self.p(at[0], at[1], at[2]);
        let outlet = turn.inverse() * (self.p(chimney[0], chimney[1], chimney[2]) - p).as_vec3();
        self.c
            .spawn((
                engine_fire::forge(outlet),
                Transform::from_translation(p).with_rotation(turn),
            ))
            .insert(Name::new(name.to_string()))
            .id()
    }

    /// Something to pick up, kept in saves.
    pub fn item(&mut self, name: &str, id: &str, count: u32, at: [f64; 3], yaw_deg: f32) -> Entity {
        self.c
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(self.p(at[0], at[1], at[2]))
                    .with_rotation(self.turn() * Quat::from_rotation_y(yaw_deg.to_radians())),
                WorldItem::new(id, count),
                stage_id(name),
                Saved,
            ))
            .id()
    }

    /// A lamp ([`crate::lamps`]): a lantern, candle or torch standing at `at` (the bottom of its
    /// case or candle), `scale` times its usual size, lit in `hours`. `lamp` is a [`Lamp`] or a
    /// lamp with its look ([`crate::lamps::votive`]).
    pub fn lamp(
        &mut self,
        name: &str,
        lamp: impl Bundle,
        at: [f64; 3],
        scale: f32,
        hours: LitHours,
    ) -> Entity {
        self.c
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(self.p(at[0], at[1], at[2]))
                    .with_rotation(self.turn())
                    .with_scale(Vec3::splat(scale)),
                lamp,
                LampBody,
                hours,
            ))
            .id()
    }

    /// A lantern hanging by its ring from a hook at `hook`, on an iron arm or a chain
    /// ([`Hook`]), `scale` times its usual size, lit in `hours`.
    pub fn hung_lantern(
        &mut self,
        name: &str,
        hook: [f64; 3],
        on: Hook,
        lamp: Lamp,
        scale: f32,
        hours: LitHours,
    ) -> Entity {
        let [x, y, z] = hook;
        let iron = crate::lamps::iron();
        match on {
            Hook::Arm(w) => {
                debug_assert!(
                    (w[0] - x).abs() < 1e-6 || (w[2] - z).abs() < 1e-6,
                    "{name}: an arm runs along x or z"
                );
                self.deco(
                    &format!("{name} arm"),
                    [w[0].min(x) - 0.015, y, w[2].min(z) - 0.015],
                    [w[0].max(x) + 0.015, y + 0.03, w[2].max(z) + 0.015],
                    iron,
                );
                // The plate it is fixed by.
                self.deco(
                    &format!("{name} plate"),
                    [w[0] - 0.03, y - 0.09, w[2] - 0.03],
                    [w[0] + 0.03, y + 0.09, w[2] + 0.03],
                    iron,
                );
            }
            Hook::Chain(top) => {
                self.deco(
                    &format!("{name} chain"),
                    [x - 0.006, y, z - 0.006],
                    [x + 0.006, top, z + 0.006],
                    iron,
                );
            }
        }
        self.deco(
            &format!("{name} hook"),
            [x - 0.005, y - 0.04, z - 0.005],
            [x + 0.005, y, z + 0.005],
            iron,
        );
        self.lamp(name, lamp, [x, hanging_from(y, scale), z], scale, hours)
    }

    /// A door that opens, hung in a portal, kept in saves. One from the outside (its front)
    /// into a room opens inward, as house doors do: pushed open from the street, the hinge on
    /// the left (the animation's door clips, `crate::doors`).
    #[allow(clippy::too_many_arguments)]
    pub fn door(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        half: [f32; 2],
        swing_deg: f32,
        open: bool,
        rooms: (&str, &str),
    ) -> Entity {
        let swing_deg = if rooms.0.is_empty() && !rooms.1.is_empty() {
            -swing_deg.abs()
        } else {
            swing_deg
        };
        self.hung(name, at, yaw_deg, false, half, swing_deg, open, rooms)
    }

    /// A cell's door of iron bars, hung as [`Builder::door`] is: the story locks it by name
    /// (`game.door {name, locked: true}`). Its open or shut state is kept in saves.
    #[allow(clippy::too_many_arguments)]
    pub fn barred_door(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        half: [f32; 2],
        swing_deg: f32,
        open: bool,
        rooms: (&str, &str),
    ) -> Entity {
        let (e, t) = self.portal(
            name,
            at,
            yaw_deg,
            false,
            half,
            PortalKind::Door,
            if open { 1.0 } else { 0.0 },
            rooms,
        );
        // Shut, bars still let light, sound and sight through: the cell is seen (and drawn) from
        // the guard's room, and the guard's lantern lights it.
        self.c.entity(e).insert((
            stage_id(name),
            Saved,
            Portal {
                kind: PortalKind::Door,
                half_size: Vec2::new(half[0], half[1]),
                open: if open { 1.0 } else { 0.0 },
                glass: 1.0,
                front: rooms.0.into(),
                back: rooms.1.into(),
            },
        ));
        crate::doors::hang_bars(self.c, e, &t, Vec2::new(half[0], half[1]), swing_deg, open);
        e
    }

    /// A wall of fixed bars over the rectangle `half` (X, Y) at `at`, facing `yaw_deg` like a
    /// window: a portal of glass 1.0 between `rooms`, so light, sound and sight pass and people
    /// don't. The bars themselves are the caller's.
    pub fn bars(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        half: [f32; 2],
        rooms: (&str, &str),
    ) {
        self.portal(
            name,
            at,
            yaw_deg,
            false,
            half,
            PortalKind::Window,
            0.0,
            rooms,
        );
    }

    /// A casement window: a glazed leaf in a window's opening, hinged on its left as seen from
    /// the front and swinging `swing_deg` toward the front when open, by the use key or the
    /// story's `game.door` by name. Shut, a board stands in the opening; open, it can be climbed
    /// through. Its open or shut state is kept in saves.
    #[allow(clippy::too_many_arguments)]
    pub fn casement(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        half: [f32; 2],
        swing_deg: f32,
        rooms: (&str, &str),
    ) -> Entity {
        let (e, t) = self.portal(
            name,
            at,
            yaw_deg,
            false,
            half,
            PortalKind::Window,
            0.0,
            rooms,
        );
        self.c.entity(e).insert((stage_id(name), Saved));
        crate::doors::hang_glazed(self.c, e, &t, Vec2::new(half[0], half[1]), swing_deg, false);
        e
    }

    /// A trap door: a door laid flat in a floor with its front up, hinged on the edge the yaw
    /// turns its left to, swinging up `swing_deg` when open.
    #[allow(clippy::too_many_arguments)]
    pub fn hatch(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        half: [f32; 2],
        swing_deg: f32,
        open: bool,
        rooms: (&str, &str),
    ) -> Entity {
        self.hung(name, at, yaw_deg, true, half, swing_deg, open, rooms)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn hung(
        &mut self,
        name: &str,
        at: [f64; 3],
        yaw_deg: f32,
        up: bool,
        half: [f32; 2],
        swing_deg: f32,
        open: bool,
        rooms: (&str, &str),
    ) -> Entity {
        let (e, t) = self.portal(
            name,
            at,
            yaw_deg,
            up,
            half,
            PortalKind::Door,
            if open { 1.0 } else { 0.0 },
            rooms,
        );
        self.c.entity(e).insert((stage_id(name), Saved));
        crate::doors::hang(
            self.c,
            e,
            &t,
            Vec2::new(half[0], half[1]),
            swing_deg,
            timber(),
            open,
        );
        e
    }
}

/// The flame a light named `name` at `at` stands for: how it flickers (a hearth, oven, forge
/// or fire wavers deep and slow, a candle sways, a lantern or lamp barely, a torch gusts),
/// seeded by its name and place so neighbours don't waver together, and its size, m, which
/// sets how soft its shadows are. Anything else burns steady.
pub fn flame(name: &str, at: DVec3) -> (Option<LampFlicker>, f32) {
    let n = name.to_lowercase();
    let seed = name
        .bytes()
        .chain(
            (at * 100.0)
                .round()
                .as_ivec3()
                .to_array()
                .iter()
                .flat_map(|v| v.to_le_bytes()),
        )
        .fold(0x811c_9dc5u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
    let lit = |f: LampFlicker, r: f32| (Some(f.with_seed(seed)), r);
    if ["hearth", "oven", "forge", "fire", "embers"]
        .iter()
        .any(|k| n.contains(k))
    {
        lit(LampFlicker::hearth(), 0.25)
    } else if n.contains("candle") {
        lit(LampFlicker::candle(), 0.01)
    } else if n.contains("lantern") || n.contains("lamp") {
        lit(LampFlicker::lantern(), 0.03)
    } else if n.contains("torch") {
        lit(LampFlicker::torch(), 0.06)
    } else {
        (None, 0.06)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beds are made to the animation module's mattress, so sleepers lie on them.
    #[test]
    fn beds_are_as_high_as_the_animations_mattress() {
        assert_eq!(
            MATTRESS as f32,
            engine_anim::build::humanoid::MATTRESS_HEIGHT
        );
    }

    /// Flames flicker by what they are and where, steady lights stay steady.
    #[test]
    fn flames_flicker_by_their_names() {
        let at = DVec3::new(1.0, 2.0, 3.0);
        let (f, r) = flame("tavern hearth glow", at);
        assert_eq!(f.map(|f| f.depth), Some(LampFlicker::hearth().depth));
        assert_eq!(r, 0.25);
        assert_eq!(flame("mill cellar candle", at).1, 0.01);
        let (a, _) = flame("tavern lamp", at);
        let (b, _) = flame("tavern lamp", at + DVec3::X);
        assert_ne!(
            a.unwrap().seed,
            b.unwrap().seed,
            "two lamps don't flicker in step"
        );
        assert!(flame("mill wheelhouse light", at).0.is_none());
    }
}

/// A piece of furniture's look: drawn as the showcase's joined timber
/// ([`showcase::furniture`]) filling its box instead of the plain box.
#[derive(Component, Clone, Copy, Debug)]
pub struct FurnitureLook {
    pub kind: Kind,
    pub size: Vec3,
    pub seed: u64,
}

/// Give new furniture its joined-timber mesh (one mesh per kind, size and variant, shared).
pub fn furniture_looks(
    mut pieces: Query<(&FurnitureLook, &mut MeshRenderer), Added<FurnitureLook>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for (f, mut r) in &mut pieces {
        let key = format!(
            "rpg/furniture/{:?}/{:.2}x{:.2}x{:.2}/{}",
            f.kind, f.size.x, f.size.y, f.size.z, f.seed
        );
        r.mesh = meshes
            .get_or_insert_keyed(&key, || furniture::mesh(f.kind, f.size, f.seed))
            .into();
    }
}
