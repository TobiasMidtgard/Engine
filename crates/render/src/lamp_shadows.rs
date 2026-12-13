//! Lamps that cast shadows: a cube shadow map for each of the few lamps nearest the camera that
//! can light what it sees (`RenderSettings::lamp_shadows`), so the table, the bed and the
//! people in a lamplit room shadow the floor and the walls, and a hearth's light comes from
//! behind its stones. Every engine with lamps does this; without it a room lit by its lamps
//! reads flat.
//!
//! Each shadowed lamp has six faces of `RenderSettings::lamp_shadow_size` texels in one depth
//! array (`LAMP_SHADOW_FACES` layers a lamp), seen from the lamp with a 90° perspective out to
//! its range, standard depth (1 far). A lamp keeps its slot while it stays shadowed, and its
//! faces are drawn again only when it moves or something in its reach moves, appears or goes
//! (DOOM 2016's cached shadow atlas, Unreal's cached whole-scene point light shadows): a still
//! room costs nothing a frame. The features draw casters into a face with
//! [`crate::RenderFeature::draw_lamp_shadow`] and say when theirs changed with
//! [`crate::RenderFeature::lamp_shadow_changed`].
//!
//! The shading (`lamp_shadow` in lib_frame.wgsl) reads the slot from the lamp's radius bits
//! (`frame::lamp_radius_with_room`), picks the face by the major axis from the lamp, and
//! filters the map with a penumbra as wide as the lamp's radius makes it (a hearth's soft
//! shadows, a candle's sharp ones).
//!
//! Past those few, the next brightest lamps lighting the view (`RenderSettings::far_lamp_shadows`,
//! up to [`FAR_LAMP_SHADOWS`]) get small maps of their own in a second array, cached and drawn
//! the same way, a few lamps a frame ([`FAR_LAMP_DRAWS_PER_FRAME`]), and shaded with a short
//! fixed filter (`far_lamp_shadow`): the lanterns down a street and across a town at night keep
//! their light on their own side of the houses.

use engine_core::math::Frustum;
use engine_core::prelude::*;

/// Most lamps with a shadow map at once.
pub const MAX_LAMP_SHADOWS: usize = 4;
/// Faces of a lamp's cube.
pub const LAMP_SHADOW_FACES: usize = 6;
/// Layers of the lamp shadow array.
pub const LAMP_SHADOW_LAYERS: usize = MAX_LAMP_SHADOWS * LAMP_SHADOW_FACES;
/// Most far lamps with a small shadow map at once (`RenderSettings::far_lamp_shadows`): slots
/// [`MAX_LAMP_SHADOWS`] on, in an array of their own (`RenderSettings::far_lamp_shadow_size`
/// texels a face). A town at night has hundreds of lanterns; with only the nearest few
/// shadowed, the rest lit the houses round them through their walls, and the whole town
/// glowed evenly like a model. 123 fill the seven bits a lamp's radius keeps its slot in
/// (`frame::lamp_radius_with_shadow`); at 128 texels a face they take 48 MB.
pub const FAR_LAMP_SHADOWS: usize = 123;
/// Layers of the far lamps' array.
pub const FAR_LAMP_SHADOW_LAYERS: usize = FAR_LAMP_SHADOWS * LAMP_SHADOW_FACES;
/// Slots of both kinds: near `0..MAX_LAMP_SHADOWS`, far after them.
pub const ALL_LAMP_SHADOWS: usize = MAX_LAMP_SHADOWS + FAR_LAMP_SHADOWS;
/// Faces of both kinds, by `slot * LAMP_SHADOW_FACES + face`.
pub const ALL_LAMP_SHADOW_LAYERS: usize = ALL_LAMP_SHADOWS * LAMP_SHADOW_FACES;
/// Far lamps farther from the camera than this get no shadow map (meters past their range).
pub const FAR_LAMP_SHADOW_REACH_M: f32 = 400.0;
/// Most far lamps whose faces are drawn in one frame: a town coming into view fills its maps
/// over a few frames instead of in one long one. A far lamp waiting its turn lights as if it
/// had no map.
pub const FAR_LAMP_DRAWS_PER_FRAME: usize = 8;

/// Whether `slot` is a far lamp's (its maps in the far array, at layer
/// `(slot - MAX_LAMP_SHADOWS) * 6 + face`).
pub fn is_far(slot: usize) -> bool {
    slot >= MAX_LAMP_SHADOWS
}
/// The faces' near plane, meters (`LAMP_SHADOW_NEAR` in lib_frame.wgsl).
pub const LAMP_SHADOW_NEAR_M: f32 = 0.05;
/// Lamps farther from the camera than this get no shadow map (meters past their range).
pub const LAMP_SHADOW_REACH_M: f32 = 30.0;
/// A caster this small (bounding radius, meters) holding a lamp is the lamp's own housing: a
/// lantern's frame and glass, a candle's holder, a sconce. It casts no shadow from its own lamp
/// ([`LampShadow::casts`]).
pub const LAMP_HOUSING_M: f32 = 0.5;

/// Each face's right, up and forward axes (`lamp_face_axes` in lib_frame.wgsl): +x, -x, +y,
/// -y, +z, -z, right = forward × up.
pub const FACES: [[Vec3; 3]; LAMP_SHADOW_FACES] = [
    [Vec3::Z, Vec3::Y, Vec3::X],
    [Vec3::NEG_Z, Vec3::Y, Vec3::NEG_X],
    [Vec3::NEG_X, Vec3::NEG_Z, Vec3::Y],
    [Vec3::NEG_X, Vec3::Z, Vec3::NEG_Y],
    [Vec3::NEG_X, Vec3::Y, Vec3::Z],
    [Vec3::X, Vec3::Y, Vec3::NEG_Z],
];

/// One shadowed lamp this frame.
#[derive(Debug, Clone)]
pub struct LampShadow {
    /// Its slot in the array (faces `slot * 6 ..`), kept while the lamp stays shadowed.
    pub slot: usize,
    /// Where it is (world, and camera-relative) and how far it reaches (meters).
    pub world: DVec3,
    pub center: Vec3,
    pub range: f32,
    /// The light's own radius (meters): the flame's or the bulb's size.
    pub light_radius: f32,
    /// Each face's camera-relative view-projection, and its frustum.
    pub faces: [Mat4; LAMP_SHADOW_FACES],
    pub frusta: [Frustum; LAMP_SHADOW_FACES],
    /// It stands where it stood when its faces were last drawn (the renderer draws them again
    /// when it doesn't, or when a feature's casters in its reach changed).
    pub still: bool,
}

impl LampShadow {
    pub fn new(
        slot: usize,
        world: DVec3,
        origin: DVec3,
        range: f32,
        light_radius: f32,
        still: bool,
    ) -> Self {
        let center = (world - origin).as_vec3();
        let faces = std::array::from_fn(|f| face_view_proj(f, center, range));
        let frusta = faces.map(|m| Frustum::from_view_proj(&m));
        Self {
            slot,
            world,
            center,
            range,
            light_radius,
            faces,
            frusta,
            still,
        }
    }

    /// Whether a caster with this camera-relative bounding sphere is in the lamp's reach.
    pub fn reaches(&self, center: Vec3, radius: f32) -> bool {
        (center - self.center).length_squared() < (self.range + radius) * (self.range + radius)
    }

    /// Whether a caster with this camera-relative bounding sphere goes in the lamp's map: in its
    /// reach, and not its housing (smaller than [`LAMP_HOUSING_M`] and holding the lamp, or
    /// reaching within the light's own radius of it). The map sees out from the flame's middle,
    /// so a lantern's frame round it would hide all but its open top: a hanging lantern lit its
    /// ceiling and left the floor under it dark. And a torch's stick or its bracket right under
    /// the flame laid a hard black wedge down the wall below every torch, where a flame wider
    /// than the stick leaves at most a faint soft shade.
    pub fn casts(&self, center: Vec3, radius: f32) -> bool {
        let holds = radius + self.light_radius.max(0.0);
        self.reaches(center, radius)
            && !(radius < LAMP_HOUSING_M && (center - self.center).length_squared() < holds * holds)
    }

    /// Whether a caster with this camera-relative bounding sphere shows in face `face`.
    pub fn face_holds(&self, face: usize, center: Vec3, radius: f32) -> bool {
        self.casts(center, radius) && self.frusta[face].intersects_sphere(center, radius)
    }
}

/// Face `face`'s camera-relative view-projection of a lamp at camera-relative `at` reaching
/// `range`: a 90° square perspective, standard depth from `LAMP_SHADOW_NEAR_M` (0) to `range`
/// (1).
pub fn face_view_proj(face: usize, at: Vec3, range: f32) -> Mat4 {
    let [r, u, f] = FACES[face];
    let rotation = Mat4::from_mat3(Mat3::from_cols(r, u, -f).transpose());
    let view = rotation * Mat4::from_translation(-at);
    let (n, far) = (LAMP_SHADOW_NEAR_M, range.max(LAMP_SHADOW_NEAR_M * 2.0));
    let proj = Mat4::from_cols(
        Vec4::new(1.0, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 1.0, 0.0, 0.0),
        Vec4::new(0.0, 0.0, far / (n - far), -1.0),
        Vec4::new(0.0, 0.0, n * far / (n - far), 0.0),
    );
    proj * view
}

/// How far a shadowed lamp may stray from where its faces were drawn, as a share of its
/// radius, before they are drawn again: a fire's light dancing about its flames or a swinging
/// lantern would redraw six faces every frame, while its own penumbra (as wide as its
/// radius) hides the map being drawn from a little aside.
pub const LAMP_SHADOW_SLACK: f32 = 0.5;

/// Which lamps were shadowed last frame, and where: a lamp keeps its slot while it stays
/// among the shadowed ones, so its faces need not be drawn again.
#[derive(Resource, Debug, Clone, Default)]
pub struct LampShadowSlots {
    /// Each slot's lamp: its entity, where its faces were drawn from and its range then.
    pub slots: [Option<(Entity, DVec3, f32)>; MAX_LAMP_SHADOWS],
    /// The far lamps' slots alike (slot `MAX_LAMP_SHADOWS + i`).
    pub far: Vec<Option<(Entity, DVec3, f32)>>,
}

impl LampShadowSlots {
    /// Slots for this frame's `picked` lamps (entity, world position, range, how far it may
    /// stray, meters), most important first, at most `count`: a lamp shadowed last frame keeps
    /// its slot; the rest take the free ones. Each with whether it stands where its faces were
    /// drawn (within its slack, and with the same range: the shading measures depth by the
    /// lamp's range now). [`Self::drawn_from`] says where
    /// that was.
    pub fn assign(
        &mut self,
        picked: &[(Entity, DVec3, f32, f32)],
        count: usize,
    ) -> Vec<(usize, bool)> {
        let mut slots = self.slots.to_vec();
        let out = assign_slots(&mut slots, picked, count);
        self.slots.copy_from_slice(&slots);
        out
    }

    /// Far slots for this frame's `picked` far lamps, as [`Self::assign`] (the slots it returns
    /// count from [`MAX_LAMP_SHADOWS`]).
    pub fn assign_far(
        &mut self,
        picked: &[(Entity, DVec3, f32, f32)],
        count: usize,
    ) -> Vec<(usize, bool)> {
        self.far.resize(FAR_LAMP_SHADOWS, None);
        assign_slots(&mut self.far, picked, count)
            .into_iter()
            .map(|(s, still)| (s + MAX_LAMP_SHADOWS, still))
            .collect()
    }

    /// Where slot `slot`'s faces were drawn from (world) and their range.
    pub fn drawn_from(&self, slot: usize) -> Option<(DVec3, f32)> {
        let kept = if is_far(slot) {
            self.far.get(slot - MAX_LAMP_SHADOWS)
        } else {
            self.slots.get(slot)
        };
        kept.copied().flatten().map(|(_, p, r)| (p, r))
    }
}

/// [`LampShadowSlots::assign`] over `slots` (as many as there are).
fn assign_slots(
    slots: &mut [Option<(Entity, DVec3, f32)>],
    picked: &[(Entity, DVec3, f32, f32)],
    count: usize,
) -> Vec<(usize, bool)> {
    let n = slots.len();
    let picked = &picked[..picked.len().min(count.min(n))];
    let mut out = vec![(usize::MAX, false); picked.len()];
    let mut taken = vec![false; n];
    for (k, (e, p, r, slack)) in picked.iter().enumerate() {
        if let Some(s) = slots
            .iter()
            .position(|s| s.is_some_and(|(se, _, _)| se == *e))
        {
            let (_, was, range) = slots[s].unwrap();
            let still = (was - *p).length() < f64::from(slack.max(1e-4))
                && (range - *r).abs() <= 1e-3 * range;
            out[k] = (s, still);
            taken[s] = true;
        }
    }
    for o in out.iter_mut().filter(|o| o.0 == usize::MAX) {
        let s = (0..n).find(|&s| !taken[s]).unwrap_or(0);
        taken[s] = true;
        *o = (s, false);
    }
    let last = slots.to_vec();
    slots.fill(None);
    for (k, &(e, p, r, _)) in picked.iter().enumerate() {
        let (slot, still) = out[k];
        // A still lamp keeps where its faces were drawn from; the others are drawn anew.
        slots[slot] = match (still, last[slot]) {
            (true, Some(kept)) => Some(kept),
            _ => Some((e, p, r)),
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lantern's frame round its flame casts nothing from it; the table under it, a jug
    /// beside it and a small bulb's bracket just outside it still do. A torch's bracket within
    /// the flame's radius doesn't.
    #[test]
    fn a_lamps_own_housing_casts_no_shadow() {
        let lamp = LampShadow::new(0, DVec3::new(2.0, 1.7, 0.0), DVec3::ZERO, 8.0, 0.005, true);
        let at = lamp.center;
        // The lantern: 0.2 m round, the flame a little under its middle.
        assert!(!lamp.casts(at + Vec3::new(0.0, 0.05, 0.0), 0.2));
        // The table under it, larger than a housing though the flame is in its sphere.
        assert!(lamp.casts(at - Vec3::new(0.0, 0.9, 0.0), 1.2));
        // A jug beside it, and a bracket the flame sits just outside of.
        assert!(lamp.casts(at + Vec3::new(0.4, -0.2, 0.0), 0.12));
        assert!(lamp.casts(at + Vec3::new(0.0, 0.0, 0.16), 0.15));
        // Out of reach.
        assert!(!lamp.casts(at + Vec3::new(20.0, 0.0, 0.0), 1.0));
        // A torch's flame 8 cm round over its bracket: the bracket is its holder; the jug still
        // casts.
        let torch = LampShadow::new(0, DVec3::new(2.0, 1.7, 0.0), DVec3::ZERO, 8.0, 0.08, true);
        assert!(!torch.casts(at + Vec3::new(0.0, -0.17, 0.0), 0.156));
        assert!(torch.casts(at + Vec3::new(0.4, -0.2, 0.0), 0.12));
        for face in 0..LAMP_SHADOW_FACES {
            assert!(!lamp.face_holds(face, at + Vec3::new(0.0, 0.05, 0.0), 0.2));
        }
    }

    /// A point seen by a face lands where lamp_shadow in lib_frame.wgsl looks for it: the
    /// face by the major axis, (right, up) / forward for its place, standard depth from the
    /// distance along the forward axis.
    #[test]
    fn a_face_sees_what_the_shader_looks_up_there() {
        let at = Vec3::new(1.0, 2.0, 3.0);
        let range = 9.0;
        for (face, [r, u, f]) in FACES.iter().enumerate() {
            assert!((f.cross(*u) - *r).length() < 1e-6, "{face}");
            let d = *f * 2.0 + *r * 0.7 - *u * 0.4;
            let clip = face_view_proj(face, at, range) * (at + d).extend(1.0);
            let ndc = clip.truncate() / clip.w;
            let ma = d.dot(*f);
            assert!((ndc.x - d.dot(*r) / ma).abs() < 1e-5, "{face}: {ndc}");
            assert!((ndc.y - d.dot(*u) / ma).abs() < 1e-5, "{face}: {ndc}");
            let n = LAMP_SHADOW_NEAR_M;
            let z = range / (range - n) * (1.0 - n / ma);
            assert!((ndc.z - z).abs() < 1e-5, "{face}: {} {z}", ndc.z);
        }
    }

    /// A flame wavers about its lamp's brightness (its mean stays the light's), stays near its
    /// place, and two seeds don't waver together.
    #[test]
    fn a_flame_wavers_about_its_mean() {
        use crate::components::LampFlicker;
        for f in [
            LampFlicker::candle(),
            LampFlicker::hearth(),
            LampFlicker::torch(),
            LampFlicker::lantern(),
        ] {
            let samples: Vec<(f32, Vec3)> = (0..6000).map(|i| f.at(i as f32 * 0.01)).collect();
            let mean = samples.iter().map(|s| s.0).sum::<f32>() / samples.len() as f32;
            assert!((mean - 1.0).abs() < 0.08, "{f:?}: mean {mean}");
            let (lo, hi) = samples.iter().fold((f32::MAX, f32::MIN), |(lo, hi), s| {
                (lo.min(s.0), hi.max(s.0))
            });
            // A gutter dips it well below the waver.
            assert!(
                hi - lo > f.depth * 0.5 && hi - lo < f.depth * 5.0,
                "{f:?}: {lo}..{hi}"
            );
            assert!(
                samples.iter().all(|s| s.1.length() <= f.wander_m * 1.8),
                "{f:?}"
            );
            // Smooth: no jumps between 10 ms steps bigger than a share of its depth.
            let jump = samples
                .windows(2)
                .map(|w| (w[1].0 - w[0].0).abs())
                .fold(0.0f32, f32::max);
            assert!(jump < f.depth * 0.5, "{f:?}: jump {jump}");
        }
        let (a, b) = (LampFlicker::hearth(), LampFlicker::hearth().with_seed(3));
        let apart = (0..500)
            .filter(|&i| (a.at(i as f32 * 0.05).0 - b.at(i as f32 * 0.05).0).abs() > 0.02)
            .count();
        assert!(apart > 300, "{apart}");
    }

    #[test]
    fn a_lamp_keeps_its_slot_and_moved_lamps_redraw() {
        let mut slots = LampShadowSlots::default();
        let mut world = World::new();
        let (a, b, c) = (
            world.spawn_empty().id(),
            world.spawn_empty().id(),
            world.spawn_empty().id(),
        );
        let p = DVec3::new(1.0, 2.0, 3.0);
        assert_eq!(
            slots.assign(&[(a, p, 5.0, 0.0), (b, p, 5.0, 0.0)], 4),
            vec![(0, false), (1, false)]
        );
        // b first now, c new, a moved.
        let q = p + DVec3::X;
        assert_eq!(
            slots.assign(&[(b, p, 5.0, 0.0), (c, p, 5.0, 0.0), (a, q, 5.0, 0.0)], 4),
            vec![(1, true), (2, false), (0, false)]
        );
        // Only two allowed: c is dropped.
        assert_eq!(
            slots.assign(&[(a, q, 5.0, 0.0), (b, p, 5.0, 0.0), (c, p, 5.0, 0.0)], 2),
            vec![(0, true), (1, true)]
        );
    }

    /// Far lamps take slots after the near ones, keep them while they stay picked, and fill at
    /// most as many as allowed.
    #[test]
    fn far_lamps_keep_their_slots_after_the_near_ones() {
        let mut slots = LampShadowSlots::default();
        let mut world = World::new();
        let lamps: Vec<Entity> = (0..130).map(|_| world.spawn_empty().id()).collect();
        let at = |i: usize| DVec3::new(i as f64 * 3.0, 2.0, 0.0);
        let pick = |range: std::ops::Range<usize>| -> Vec<(Entity, DVec3, f32, f32)> {
            range.map(|i| (lamps[i], at(i), 6.0, 0.05)).collect()
        };
        let first = slots.assign_far(&pick(0..130), FAR_LAMP_SHADOWS);
        assert_eq!(first.len(), FAR_LAMP_SHADOWS);
        assert!(first.iter().all(|&(s, still)| is_far(s) && !still));
        assert!(first.iter().all(|&(s, _)| s < ALL_LAMP_SHADOWS));
        // The same lamps a frame later, in another order: same slots, still.
        let again = slots.assign_far(&pick(10..30), FAR_LAMP_SHADOWS);
        for (k, &(s, still)) in again.iter().enumerate() {
            assert_eq!(s, first[10 + k].0);
            assert!(still);
        }
        assert_eq!(slots.drawn_from(first[12].0), Some((at(12), 6.0)));
        // The near slots are their own.
        assert_eq!(slots.assign(&pick(0..2), 4), vec![(0, false), (1, false)]);
        assert_eq!(slots.drawn_from(again[0].0), Some((at(10), 6.0)));
    }

    /// A fire's light dancing a little about its flames keeps its faces; one that strays past
    /// its slack, or whose reach changes, has them drawn again from where it is.
    #[test]
    fn a_lamp_dancing_within_its_slack_keeps_its_faces() {
        let mut slots = LampShadowSlots::default();
        let mut world = World::new();
        let a = world.spawn_empty().id();
        let p = DVec3::new(1.0, 2.0, 3.0);
        assert_eq!(slots.assign(&[(a, p, 8.0, 0.25)], 4), vec![(0, false)]);
        // Dancing about p: still, and still drawn from p.
        for d in [0.1, -0.2, 0.24, 0.05] {
            let at = p + DVec3::new(d, d * 0.25, 0.0);
            assert_eq!(
                slots.assign(&[(a, at, 8.0, 0.25)], 4),
                vec![(0, true)],
                "{d}"
            );
            assert_eq!(slots.drawn_from(0), Some((p, 8.0)));
        }
        // Past its slack: drawn again, from there.
        let q = p + DVec3::new(0.3, 0.0, 0.0);
        assert_eq!(slots.assign(&[(a, q, 8.0, 0.25)], 4), vec![(0, false)]);
        assert_eq!(slots.drawn_from(0), Some((q, 8.0)));
        // Its reach changed: drawn again.
        assert_eq!(slots.assign(&[(a, q, 9.6, 0.25)], 4), vec![(0, false)]);
    }
}
