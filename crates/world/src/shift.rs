//! Re-anchoring the world: a floating origin, or a new reference frame when the focus enters
//! another planet's sphere of influence.
//!
//! Whoever re-anchors (the space module) writes a [`WorldShift`] in [`WorldShiftSet::Write`].
//! In [`WorldShiftSet::Apply`] this crate moves what the shared contracts hold: root
//! `Transform`s and their interpolation, physics and character velocities, forces, move
//! intents, world-anchored joints, gravity, the weather's wind and sun, the environment
//! fields, and the contract messages still waiting to be read (see
//! [`WorldShiftAppExt::shift_messages`]). Both sets run in `PostUpdate` before transforms
//! propagate.
//!
//! Every module or crate that keeps world positions or directions of its own (particle
//! buffers, broadphase and query caches, simulation grids, cloth and rope particles, NPC
//! memories and nav goals, IK targets, audio emitters, sky and planet centers, debug shapes)
//! reads the message and shifts them in `Apply` too, so the frame renders right. Query
//! providers stored here ([`crate::Ground`], [`crate::Water`], [`crate::ForestCover`],
//! [`crate::GroundWear`], [`crate::physics::PhysicsQueries`], [`crate::Obscurance`] sources)
//! answer in the new frame from [`WorldShiftSet::Rebuild`] on. Modules with world-space
//! messages of their own register them with [`WorldShiftAppExt::shift_messages`].
//!
//! A shift with `velocity` or `angular_velocity` adds that motion to everything that has a
//! velocity here. Things without one (static colliders, `Transform`-driven props) keep their
//! mapped place and don't start moving, so before such a shift the writer makes the old
//! frame's static geometry kinematic and drives it, or only uses one once none is left.
//!
//! Not moved: `RigidBody::lock_rotation` (it locks world axes), and the default flat `Ground`
//! (a plane at y = 0 with +Y up; a game that shifts vertically or turns needs a terrain
//! module).

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::math::{DQuat, DVec2, DVec3, Quat, Vec3};
use engine_core::prelude::*;

use crate::events::*;
use crate::locomotion::{LocomotionState, MoveIntent, WheelContacts};
use crate::physics::{
    ApplyImpulse, CharacterMove, CharacterState, ContactEvent, ExternalForce, Joint, Velocity,
};
use crate::terrain::{EditShape, TerrainChanged, TerrainEdit};
use crate::{
    FarSurface, FocusPoints, Gravity, Grid2, GroundCover, HeatField, SurfaceLayers, WeatherState,
    WindField,
};

/// The world moved to a new reference frame this frame: a point at `old` is now at
/// `rotation * old + translation`, and the old frame moves with `velocity` and spins at
/// `angular_velocity`, both seen from the new one (zero for a plain floating-origin shift).
///
/// Several shifts in one frame apply in order; [`WorldShift::then`] combines them.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct WorldShift {
    pub rotation: DQuat,
    /// Meters.
    pub translation: DVec3,
    /// Velocity of the old frame's origin in the new frame, m/s.
    pub velocity: DVec3,
    /// Angular velocity of the old frame in the new frame, rad/s.
    pub angular_velocity: DVec3,
}

impl Default for WorldShift {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl WorldShift {
    pub const IDENTITY: Self = Self {
        rotation: DQuat::IDENTITY,
        translation: DVec3::ZERO,
        velocity: DVec3::ZERO,
        angular_velocity: DVec3::ZERO,
    };

    /// A floating-origin move: everything moves by `translation`.
    pub fn translate(translation: DVec3) -> Self {
        Self {
            translation,
            ..Self::IDENTITY
        }
    }

    /// A position in the new frame.
    pub fn point(&self, old: DVec3) -> DVec3 {
        self.rotation * old + self.translation
    }

    /// A position in the old frame.
    pub fn inverse_point(&self, new: DVec3) -> DVec3 {
        self.rotation.inverse() * (new - self.translation)
    }

    /// A direction, normal, force or torque in the new frame (rotation only).
    pub fn direction(&self, v: Vec3) -> Vec3 {
        (self.rotation * v.as_dvec3()).as_vec3()
    }

    /// An orientation in the new frame.
    pub fn orientation(&self, q: Quat) -> Quat {
        (self.rotation * q.as_dquat()).normalize().as_quat()
    }

    /// The new-frame velocity of something moving at `v` (old frame) that is now at
    /// `new_position`: rotated, plus the old frame's own motion at that point.
    pub fn velocity_at(&self, new_position: DVec3, v: Vec3) -> Vec3 {
        let lever = new_position - self.translation;
        (self.rotation * v.as_dvec3() + self.velocity + self.angular_velocity.cross(lever))
            .as_vec3()
    }

    /// An angular velocity in the new frame.
    pub fn spin(&self, w: Vec3) -> Vec3 {
        (self.rotation * w.as_dvec3() + self.angular_velocity).as_vec3()
    }

    /// This shift followed by `next`, as one shift.
    pub fn then(&self, next: &WorldShift) -> WorldShift {
        let moved = next.rotation * self.translation;
        WorldShift {
            rotation: (next.rotation * self.rotation).normalize(),
            translation: moved + next.translation,
            velocity: next.rotation * self.velocity
                + next.velocity
                + next.angular_velocity.cross(moved),
            angular_velocity: next.rotation * self.angular_velocity + next.angular_velocity,
        }
    }

    /// True if the shift has no rotation (to within a nanoradian).
    pub fn is_translation_only(&self) -> bool {
        self.rotation.angle_between(DQuat::IDENTITY) < 1e-9
    }

    /// How far the shift turns things about the vertical (+Y), radians: the part of the
    /// rotation that changes a heading or a footprint's yaw.
    pub fn yaw(&self) -> f32 {
        let q = self.rotation;
        (2.0 * q.y.atan2(q.w)) as f32
    }

    /// A root transform in the new frame.
    pub fn transform(&self, t: &Transform) -> Transform {
        Transform {
            translation: self.point(t.translation),
            rotation: self.orientation(t.rotation),
            scale: t.scale,
        }
    }
}

/// Where world shifts happen inside `PostUpdate`, in this order, before transforms propagate.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorldShiftSet {
    /// Write [`WorldShift`] here.
    Write,
    /// The shared state moves here; shift module caches here too.
    Apply,
    /// Rebuild what is derived from the moved state (query snapshots such as
    /// [`crate::physics::PhysicsQueries`]). Queries answer in the new frame from here on.
    Rebuild,
}

/// The ground under parked things moved without a [`WorldShift`]: when the focus leaves a
/// turning frame (a trip to the Moon), the space module parks the home body's surface roots in
/// its frame and puts them back where the body is now when the focus returns. Their transforms
/// are moved already; world points that modules keep for them (demo paths, anchors, homes, sim
/// caches) take `shift` as one more [`WorldShift`], after this frame's shifts.
///
/// `shift` maps a point as the shifts since parking left it to where the surface puts it now
/// (`P1 · P0⁻¹ · S⁻¹`: the body's pose at unpark, the inverse of its pose at park, the inverse
/// of the shifts between). Its `velocity` and `angular_velocity` are zero: nothing starts
/// moving. Registered [`WorldShiftAppExt`] components, resources and pending messages follow it
/// on their own; caches of a module's own read it as they read [`WorldShift`]. Things not on
/// that body (orbiting ships, the camera, the sun) don't move with it, so the writer only sends
/// it while nothing of the kind keeps world points (in practice: on the way home).
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct SurfaceMoved {
    /// The body whose surface moved (its `engine_space` entity).
    pub body: Entity,
    pub shift: WorldShift,
}

/// Something holding world positions or directions: a message, a component or a resource.
///
/// Messages written before a shift and read after it would land in the wrong place (an
/// impulse applied 50 km from its body), so registered message types still waiting to be read
/// are moved into the new frame in [`WorldShiftSet::Apply`]. Components and resources that keep
/// world points of their own (a demo's path points, pivots, targets and homes; a cached goal)
/// register the same way, or a jump that re-anchors the world (`showcase.goto`) leaves them at
/// the old coordinates: a hoist then lowered the yard's cloth sheet into its statue and
/// crushed it into a ball.
///
/// Positions take [`WorldShift::point`]; implemented here for `DVec3` (a point), and for
/// `Vec`, `Option` and arrays of anything that follows. Write the impl by hand for types with
/// directions (`WorldShift::direction`) or velocities (`WorldShift::velocity_at`).
pub trait FollowsWorldShift {
    /// Move this value's positions, directions and velocities into the new frame.
    fn follow(&mut self, s: &WorldShift);
}

/// A `DVec3` follows as a point. Store directions in `Vec3` and turn them by hand.
impl FollowsWorldShift for DVec3 {
    fn follow(&mut self, s: &WorldShift) {
        *self = s.point(*self);
    }
}

impl<T: FollowsWorldShift> FollowsWorldShift for Vec<T> {
    fn follow(&mut self, s: &WorldShift) {
        for v in self {
            v.follow(s);
        }
    }
}

impl<T: FollowsWorldShift> FollowsWorldShift for Option<T> {
    fn follow(&mut self, s: &WorldShift) {
        if let Some(v) = self {
            v.follow(s);
        }
    }
}

impl<T: FollowsWorldShift, const N: usize> FollowsWorldShift for [T; N] {
    fn follow(&mut self, s: &WorldShift) {
        for v in self {
            v.follow(s);
        }
    }
}

/// Registers messages, components and resources that follow world shifts. Each runs in
/// [`WorldShiftSet::Apply`].
pub trait WorldShiftAppExt {
    /// Move messages of type `M` that are still waiting to be read into the new frame when
    /// the world shifts. Call it after `add_message::<M>()`.
    fn shift_messages<M: Message + FollowsWorldShift>(&mut self) -> &mut Self;
    /// Move every component `C` into the new frame when the world shifts.
    fn shift_components<C>(&mut self) -> &mut Self
    where
        C: Component<Mutability = bevy_ecs::component::Mutable> + FollowsWorldShift;
    /// Move resource `R` (when present) into the new frame when the world shifts.
    fn shift_resource<R>(&mut self) -> &mut Self
    where
        R: Resource + Component<Mutability = bevy_ecs::component::Mutable> + FollowsWorldShift;
}

impl WorldShiftAppExt for App {
    fn shift_messages<M: Message + FollowsWorldShift>(&mut self) -> &mut Self {
        self.add_systems(
            PostUpdate,
            shift_pending_messages::<M>.in_set(WorldShiftSet::Apply),
        )
    }

    fn shift_components<C>(&mut self) -> &mut Self
    where
        C: Component<Mutability = bevy_ecs::component::Mutable> + FollowsWorldShift,
    {
        self.add_systems(
            PostUpdate,
            shift_components::<C>.in_set(WorldShiftSet::Apply),
        )
    }

    fn shift_resource<R>(&mut self) -> &mut Self
    where
        R: Resource + Component<Mutability = bevy_ecs::component::Mutable> + FollowsWorldShift,
    {
        self.add_systems(PostUpdate, shift_resource::<R>.in_set(WorldShiftSet::Apply))
    }
}

fn shift_components<C>(
    mut shifts: MessageReader<WorldShift>,
    mut surface: MessageReader<SurfaceMoved>,
    mut all: Query<&mut C>,
) where
    C: Component<Mutability = bevy_ecs::component::Mutable> + FollowsWorldShift,
{
    let Some(s) = with_surface(&mut shifts, &mut surface) else {
        return;
    };
    for mut c in &mut all {
        c.follow(&s);
    }
}

fn shift_resource<R>(
    mut shifts: MessageReader<WorldShift>,
    mut surface: MessageReader<SurfaceMoved>,
    resource: Option<ResMut<R>>,
) where
    R: Resource + Component<Mutability = bevy_ecs::component::Mutable> + FollowsWorldShift,
{
    let Some(s) = with_surface(&mut shifts, &mut surface) else {
        return;
    };
    if let Some(mut r) = resource {
        r.follow(&s);
    }
}

/// Every message still stored is from before this shift (the ones written since the last
/// shift are in the old frame; older ones were moved by that shift), so move them all.
fn shift_pending_messages<M: Message + FollowsWorldShift>(
    mut shifts: MessageReader<WorldShift>,
    mut surface: MessageReader<SurfaceMoved>,
    messages: Option<ResMut<Messages<M>>>,
) {
    let Some(s) = with_surface(&mut shifts, &mut surface) else {
        return;
    };
    let Some(mut messages) = messages else {
        return;
    };
    let mut cursor = MessageCursor::<M>::default();
    for m in cursor.read_mut(&mut messages) {
        m.follow(&s);
    }
}

pub(crate) fn register(app: &mut App) {
    app.add_message::<WorldShift>()
        .add_message::<SurfaceMoved>()
        .configure_sets(
            PostUpdate,
            (
                WorldShiftSet::Write,
                WorldShiftSet::Apply,
                WorldShiftSet::Rebuild,
            )
                .chain()
                .before(UpdateSet::Propagate),
        )
        .add_systems(
            PostUpdate,
            (shift_entities_system, shift_resources_system).in_set(WorldShiftSet::Apply),
        );
}

/// All shifts written this frame, combined.
fn combined(shifts: &mut MessageReader<WorldShift>) -> Option<WorldShift> {
    shifts.read().copied().reduce(|acc, next| acc.then(&next))
}

/// This frame's shifts, then its [`SurfaceMoved`]s, combined: what a kept world point takes.
pub fn with_surface(
    shifts: &mut MessageReader<WorldShift>,
    surface: &mut MessageReader<SurfaceMoved>,
) -> Option<WorldShift> {
    let shifts = combined(shifts);
    let moved = surface
        .read()
        .map(|m| m.shift)
        .reduce(|acc, next| acc.then(&next));
    match (shifts, moved) {
        (Some(s), Some(m)) => Some(s.then(&m)),
        (s, m) => s.or(m),
    }
}

type RootQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Transform,
        Option<&'static mut TransformInterpolation>,
    ),
    Without<ChildOf>,
>;

#[allow(clippy::too_many_arguments)]
fn shift_entities_system(
    mut shifts: MessageReader<WorldShift>,
    mut roots: RootQuery,
    mut velocities: Query<(Entity, &mut Velocity, Option<&GlobalTransform>)>,
    mut forces: Query<&mut ExternalForce>,
    mut characters: Query<(Entity, &mut CharacterState, Option<&GlobalTransform>)>,
    mut character_moves: Query<&mut CharacterMove>,
    mut intents: Query<&mut MoveIntent>,
    mut locomotion: Query<(Entity, &mut LocomotionState, Option<&GlobalTransform>)>,
    mut joints: Query<&mut Joint>,
    mut wheels: Query<&mut WheelContacts>,
) {
    let Some(s) = combined(&mut shifts) else {
        return;
    };
    // Velocities first: they need each entity's old position. A root's own `Transform` is
    // current (its `GlobalTransform` lags a frame, and is the origin if it spawned this
    // frame); a child's `GlobalTransform` is the best there is before transforms propagate.
    let at = |e: Entity, g: Option<&GlobalTransform>| {
        let old = match roots.get(e) {
            Ok((t, _)) => t.translation,
            Err(_) => g.map_or(DVec3::ZERO, |g| g.translation()),
        };
        s.point(old)
    };
    for (e, mut v, g) in &mut velocities {
        let p = at(e, g);
        v.linear = s.velocity_at(p, v.linear);
        v.angular = s.spin(v.angular);
    }
    for (e, mut c, g) in &mut characters {
        let p = at(e, g);
        c.velocity = s.velocity_at(p, c.velocity);
        c.ground_normal = s.direction(c.ground_normal);
        c.wall_normal = c.wall_normal.map(|n| s.direction(n));
    }
    for (e, mut l, g) in &mut locomotion {
        let p = at(e, g);
        l.velocity = s.velocity_at(p, l.velocity);
    }
    for (mut t, interpolation) in &mut roots {
        *t = s.transform(&t);
        if let Some(mut i) = interpolation
            && let Some(previous) = i.previous
        {
            i.previous = Some(s.transform(&previous));
        }
    }
    for mut f in &mut forces {
        f.force = s.direction(f.force);
        f.torque = s.direction(f.torque);
        f.at = f.at.map(|p| s.point(p));
    }
    // Wanted velocities are set again every step; only their direction carries over.
    for mut m in &mut character_moves {
        m.velocity = s.direction(m.velocity);
    }
    for mut i in &mut intents {
        i.direction = s.direction(i.direction);
        i.look = i.look.map(|l| s.direction(l));
        i.dash_to = i.dash_to.map(|p| s.point(p));
    }
    for mut j in &mut joints {
        if j.body_b.is_none() {
            j.anchor_b = s.point(j.anchor_b);
        }
    }
    for mut w in &mut wheels {
        for c in &mut w.wheels {
            c.position = s.point(c.position);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn shift_resources_system(
    mut shifts: MessageReader<WorldShift>,
    mut gravity: ResMut<Gravity>,
    mut focus: ResMut<FocusPoints>,
    mut surface: ResMut<SurfaceLayers>,
    mut heat: ResMut<HeatField>,
    mut wind: ResMut<WindField>,
    mut weather: ResMut<WeatherState>,
    mut far: ResMut<FarSurface>,
    mut cover: ResMut<GroundCover>,
) {
    let Some(s) = combined(&mut shifts) else {
        return;
    };
    gravity.uniform = s.direction(gravity.uniform);
    // The wind field copies the weather's wind every step, so both turn.
    weather.wind = s.direction(weather.wind);
    weather.sun_direction = s.direction(weather.sun_direction);
    for body in &mut gravity.bodies {
        body.center = s.point(body.center);
    }
    for p in &mut focus.points {
        *p = s.point(*p);
    }
    wind.prevailing = s.direction(wind.prevailing);
    wind.gust_origin = s.point(wind.gust_origin);
    // Gust fronts turn with the world (the weather points them down the wind again next step).
    let waves = &mut wind.waves;
    for wave in [&mut waves.broad, &mut waves.fine] {
        let d = s.direction(Vec3::new(wave.dir.x, 0.0, wave.dir.y));
        let flat = engine_core::math::Vec2::new(d.x, d.z);
        if flat.length_squared() > 1e-6 {
            wave.dir = flat.normalize();
        }
    }
    if s.is_translation_only() {
        // Exact: the grids keep their data and move their origin.
        let xz = DVec2::new(s.translation.x, s.translation.z);
        surface.grid.origin += xz;
        heat.grid.origin += xz;
        far.grid.origin += xz;
        far.snow_line_m += s.translation.y;
        cover.grid.origin += xz;
        wind.local.origin += s.translation;
    } else {
        // A horizontal grid can't turn with the world: resample it around the focus, or
        // where its middle went if nothing is in focus.
        let center = if focus.points.is_empty() {
            s.point(grid_center(&surface.grid))
        } else {
            focus.primary()
        };
        surface.grid = resampled(&surface.grid, &s, center);
        heat.grid = resampled(&heat.grid, &s, center);
        far.grid = resampled(&far.grid, &s, center);
        if !cover.grid.is_empty() {
            cover.grid = resampled(&cover.grid, &s, center);
        }
        // A turn that re-homes the world far round a planet (travel, a re-anchor under a ship
        // coming home) leaves the turned wind tilted against the new up: a breeze level at
        // the Cape came out a 2.5 m/s downdraft over the Pacific. Level it again under the new
        // up, keeping its speed.
        let up = gravity.up_at(center);
        weather.wind = level(weather.wind, up);
        wind.prevailing = level(wind.prevailing, up);
        // The snow line is a height in the old frame; after a turned shift (a new planet's
        // frame) the weather works it out again.
        // Gusts are short-lived: start the local wind afresh, as recentering does.
        let size = DVec3::from_array(wind.local.dims.map(|d| d as f64)) * wind.local.cell as f64;
        wind.local = crate::Grid3::new(
            center - size * 0.5,
            wind.local.cell,
            wind.local.dims,
            Vec3::ZERO,
        );
    }
}

/// `v` in the plane square to `up`, at its own speed (unchanged when it points along `up`).
fn level(v: Vec3, up: Vec3) -> Vec3 {
    let flat = v - up * v.dot(up);
    match flat.try_normalize() {
        Some(d) if flat.length_squared() > 1e-8 => d * v.length(),
        _ => v,
    }
}

/// `old` (in the old frame) as a grid of the same size and cell centered on `center` (new
/// frame), sampling the nearest old cell under each new cell center at the focus height.
fn resampled<T: Copy>(old: &Grid2<T>, s: &WorldShift, center: DVec3) -> Grid2<T> {
    let size = DVec2::new(old.width as f64, old.height as f64) * old.cell as f64;
    let mut next = Grid2::new(
        DVec2::new(center.x, center.z) - size * 0.5,
        old.cell,
        old.width,
        old.height,
        old.default,
    );
    for y in 0..next.height as i32 {
        for x in 0..next.width as i32 {
            let c = engine_core::math::IVec2::new(x, y);
            let p = s.inverse_point(next.cell_center3(c, center.y));
            if old.contains(p) {
                next.set(c, old.sample_nearest(p));
            }
        }
    }
    next
}

/// Middle of a grid at height 0, in world meters.
fn grid_center<T: Copy>(g: &Grid2<T>) -> DVec3 {
    let c = g.origin + DVec2::new(g.width as f64, g.height as f64) * g.cell as f64 * 0.5;
    DVec3::new(c.x, 0.0, c.y)
}

impl FollowsWorldShift for ProjectileTrace {
    fn follow(&mut self, s: &WorldShift) {
        self.from = s.point(self.from);
        self.to = s.point(self.to);
    }
}

impl FollowsWorldShift for WorldImpulse {
    fn follow(&mut self, s: &WorldShift) {
        self.center = s.point(self.center);
    }
}

impl FollowsWorldShift for GroundContact {
    fn follow(&mut self, s: &WorldShift) {
        self.position = s.point(self.position);
        self.normal = s.direction(self.normal);
        self.yaw += s.yaw();
    }
}

impl FollowsWorldShift for IgniteRequest {
    fn follow(&mut self, s: &WorldShift) {
        self.position = s.point(self.position);
    }
}

impl FollowsWorldShift for Douse {
    fn follow(&mut self, s: &WorldShift) {
        self.at = s.point(self.at);
        self.velocity = s.direction(self.velocity);
    }
}

impl FollowsWorldShift for DamageEvent {
    fn follow(&mut self, s: &WorldShift) {
        self.point = s.point(self.point);
        self.impulse = s.direction(self.impulse);
    }
}

impl FollowsWorldShift for NoiseEvent {
    fn follow(&mut self, s: &WorldShift) {
        self.position = s.point(self.position);
    }
}

impl FollowsWorldShift for AnimalCall {
    fn follow(&mut self, s: &WorldShift) {
        self.position = s.point(self.position);
    }
}

impl FollowsWorldShift for SmokeEmission {
    fn follow(&mut self, s: &WorldShift) {
        self.position = s.point(self.position);
        self.velocity = s.velocity_at(self.position, self.velocity);
    }
}

impl FollowsWorldShift for WaterSplash {
    fn follow(&mut self, s: &WorldShift) {
        self.position = s.point(self.position);
        // Relative to the water, which moves with the world.
        self.velocity = s.direction(self.velocity);
    }
}

impl FollowsWorldShift for WaterPour {
    fn follow(&mut self, s: &WorldShift) {
        self.position = s.point(self.position);
    }
}

impl FollowsWorldShift for WaterDisturbance {
    fn follow(&mut self, s: &WorldShift) {
        self.position = s.point(self.position);
        // Relative to the water, which moves with the world.
        self.velocity = s.direction(self.velocity);
    }
}

impl FollowsWorldShift for LightningStrike {
    fn follow(&mut self, s: &WorldShift) {
        self.from = s.point(self.from);
        self.to = s.point(self.to);
    }
}

impl FollowsWorldShift for ApplyImpulse {
    fn follow(&mut self, s: &WorldShift) {
        self.impulse = s.direction(self.impulse);
        self.at = self.at.map(|p| s.point(p));
        self.angular = s.direction(self.angular);
    }
}

impl FollowsWorldShift for ContactEvent {
    fn follow(&mut self, s: &WorldShift) {
        self.point = s.point(self.point);
        self.normal = s.direction(self.normal);
    }
}

impl FollowsWorldShift for TerrainEdit {
    fn follow(&mut self, s: &WorldShift) {
        self.center = s.point(self.center);
        match &mut self.shape {
            EditShape::Box { rotation, .. } => *rotation = s.orientation(*rotation),
            EditShape::Capsule { to, .. } => *to = s.direction(*to),
            EditShape::Sphere { .. } => {}
        }
    }
}

impl FollowsWorldShift for FreezeRequest {
    fn follow(&mut self, s: &WorldShift) {
        self.center = s.point(self.center);
    }
}

impl FollowsWorldShift for GrowthPulse {
    fn follow(&mut self, s: &WorldShift) {
        self.center = s.point(self.center);
    }
}

impl FollowsWorldShift for Died {
    fn follow(&mut self, s: &WorldShift) {
        self.point = s.point(self.point);
    }
}

impl FollowsWorldShift for crate::magic::SpellCue {
    fn follow(&mut self, s: &WorldShift) {
        use crate::magic::SpellCue;
        match self {
            SpellCue::Impact { at, normal, .. } | SpellCue::Mark { at, normal, .. } => {
                *at = s.point(*at);
                *normal = s.direction(*normal);
            }
            SpellCue::Cone { at, dir, .. } => {
                *at = s.point(*at);
                *dir = s.direction(*dir);
            }
            SpellCue::Beam { from, to, .. } => {
                *from = s.point(*from);
                *to = s.point(*to);
            }
            SpellCue::Fizzle { at, .. } => *at = s.point(*at),
        }
    }
}

impl FollowsWorldShift for TerrainChanged {
    fn follow(&mut self, s: &WorldShift) {
        self.center = s.point(self.center);
    }
}

/// The contract messages with world positions in them.
pub(crate) fn register_messages(app: &mut App) {
    app.shift_messages::<ProjectileTrace>()
        .shift_messages::<WorldImpulse>()
        .shift_messages::<GroundContact>()
        .shift_messages::<IgniteRequest>()
        .shift_messages::<Douse>()
        .shift_messages::<DamageEvent>()
        .shift_messages::<NoiseEvent>()
        .shift_messages::<AnimalCall>()
        .shift_messages::<SmokeEmission>()
        .shift_messages::<WaterSplash>()
        .shift_messages::<WaterDisturbance>()
        .shift_messages::<WaterPour>()
        .shift_messages::<LightningStrike>()
        .shift_messages::<ApplyImpulse>()
        .shift_messages::<ContactEvent>()
        .shift_messages::<TerrainEdit>()
        .shift_messages::<TerrainChanged>()
        .shift_messages::<FreezeRequest>()
        .shift_messages::<GrowthPulse>()
        .shift_messages::<Died>()
        .shift_messages::<crate::magic::SpellCue>();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tilted() -> WorldShift {
        WorldShift {
            rotation: DQuat::from_euler(engine_core::math::EulerRot::YXZ, 0.7, -0.3, 0.2),
            translation: DVec3::new(1.0e6, -20.0, 3.5e5),
            velocity: DVec3::new(30.0, 0.0, -12.0),
            angular_velocity: DVec3::new(0.0, 7.3e-5, 1.0e-5),
        }
    }

    #[derive(Component)]
    struct Kept(DVec3);

    #[derive(Resource)]
    struct KeptHome(DVec3);

    impl FollowsWorldShift for Kept {
        fn follow(&mut self, s: &WorldShift) {
            self.0.follow(s);
        }
    }

    impl FollowsWorldShift for KeptHome {
        fn follow(&mut self, s: &WorldShift) {
            self.0.follow(s);
        }
    }

    #[test]
    fn kept_points_follow_a_moved_surface_after_the_shift() {
        let mut app = App::new();
        app.add_plugins(crate::WorldPlugin);
        app.shift_components::<Kept>().shift_resource::<KeptHome>();
        let kept = app.world.spawn(Kept(DVec3::new(10.0, 0.0, 0.0))).id();
        app.insert_resource(KeptHome(DVec3::new(0.0, 0.0, 5.0)));
        let body = app.world.spawn_empty().id();
        let shift = WorldShift::translate(DVec3::new(100.0, 0.0, 0.0));
        let moved = WorldShift {
            rotation: DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2),
            ..WorldShift::translate(DVec3::new(0.0, 11.0, 0.0))
        };
        app.world.write_message(shift);
        app.world.write_message(SurfaceMoved { body, shift: moved });
        app.update();
        let want = |p: DVec3| moved.point(shift.point(p));
        let got = app.world.get::<Kept>(kept).unwrap().0;
        assert!(
            (got - want(DVec3::new(10.0, 0.0, 0.0))).length() < 1e-9,
            "{got}"
        );
        let got = app.world.resource::<KeptHome>().0;
        assert!(
            (got - want(DVec3::new(0.0, 0.0, 5.0))).length() < 1e-9,
            "{got}"
        );

        // A surface move alone, without a shift.
        app.world.write_message(SurfaceMoved { body, shift: moved });
        let before = app.world.get::<Kept>(kept).unwrap().0;
        app.update();
        let got = app.world.get::<Kept>(kept).unwrap().0;
        assert!((got - moved.point(before)).length() < 1e-9, "{got}");
    }

    #[test]
    fn points_round_trip() {
        let s = tilted();
        let p = DVec3::new(12.0, -4.0, 1.0e4);
        assert!((s.inverse_point(s.point(p)) - p).length() < 1e-6);
    }

    #[test]
    fn something_at_rest_moves_with_the_old_frame() {
        let s = tilted();
        let old = DVec3::new(100.0, 0.0, -50.0);
        let p = s.point(old);
        let v = s.velocity_at(p, Vec3::ZERO).as_dvec3();
        let want = s.velocity + s.angular_velocity.cross(s.rotation * old);
        assert!((v - want).length() < 1e-4, "{v} vs {want}");
    }

    #[test]
    fn two_shifts_combine_into_one() {
        let a = tilted();
        let b = WorldShift {
            rotation: DQuat::from_rotation_z(-1.1),
            translation: DVec3::new(-3.0, 4.0e4, 9.0),
            velocity: DVec3::new(0.0, -5.0, 2.0),
            angular_velocity: DVec3::new(2.0e-4, 0.0, 0.0),
        };
        let ab = a.then(&b);
        let p = DVec3::new(7.0, 8.0, -9.0);
        let v = Vec3::new(1.0, -2.0, 3.0);
        let w = Vec3::new(0.1, 0.2, -0.3);
        let (mid, new) = (a.point(p), b.point(a.point(p)));
        assert!((ab.point(p) - new).length() < 1e-6);
        let stepwise = b.velocity_at(new, a.velocity_at(mid, v));
        assert!((ab.velocity_at(new, v) - stepwise).length() < 1e-3);
        assert!((ab.spin(w) - b.spin(a.spin(w))).length() < 1e-6);
        for same in [WorldShift::IDENTITY.then(&a), a.then(&WorldShift::IDENTITY)] {
            assert!((same.point(p) - a.point(p)).length() < 1e-6);
            assert!((same.velocity_at(new, v) - a.velocity_at(new, v)).length() < 1e-4);
        }
    }
}
