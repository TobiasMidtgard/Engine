//! The smithy and the still room ([`crate::smithy`] plays it): hot iron worked on an anvil with
//! tongs and hammer, the forge's bellows pumped, a blade quenched hissing in the trough; herbs
//! ground in a mortar and a potion poured from a flask into a vial.
//!
//! * The game's params (0..1):
//!   - `forge` eases [`FORGING`] (the whole body): squared up to an anvil, its face
//!     [`ANVIL_TOP`] high [`ANVIL_AHEAD`] ahead, the left fist's tongs holding a bar on it, the
//!     right's hammer lifted and brought down on it three times a [`FORGE_SECS`] loop (event
//!     `hammer_strike` at each of [`HAMMER_BLOWS`]), the bar turned over between.
//!   - `bellows` eases [`BLOWING`] (the whole body): the right hand on the bellows' handle ahead
//!     and to the right, hauled down from [`BELLOWS_UP`] to [`BELLOWS_DOWN`] with the knees and
//!     let rise, once every [`BELLOWS_SECS`] (event `bellows_blow` at [`BELLOWS_BLOW`], the
//!     handle at the bottom).
//!   - `mortar` eases [`GRINDING_HERBS`] (the upper body): at a bench [`BENCH_TOP`] high, the
//!     left hand steadying a mortar at [`MORTAR_AT`], the right grinding round in it with a
//!     pestle held like a dagger (event `pestle_grind` each round).
//! * Triggers:
//!   - `quench` ([`QUENCH_SECS`], over the forging): the bar lifted off the anvil in the tongs,
//!     the smith turning to the left to plunge it into a trough whose water is at
//!     [`QUENCH_AT`] (event `quenched` at [`QUENCHED_AT`]: the game's steam and hiss; the iron
//!     is no longer hot after it), held under, lifted out and back to the anvil.
//!   - `heat_iron`: the iron is hot again (back out of the coals); `forge` coming on does it too.
//!   - `pour_flask` ([`POUR_SECS`]): the right hand takes up a flask from [`FLASK_FROM`] and the
//!     left a vial from [`VIAL_FROM`] at [`TAKEN_UP_AT`], the flask tipped over the vial (event
//!     `poured` at [`POURED_AT`]), the flask set back at [`FLASK_DOWN_AT`], the vial held up to
//!     the light and set back at [`VIAL_DOWN_AT`]. The game hides the bench's flask and vial
//!     between.
//! * The tongs, the bar (glowing while hot), the hammer, the pestle, the flask and the vial are
//!   drawn in the hands by [`crate::tools`].
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, reach};
use super::town::ALL;
use super::water::layer;
use super::*;

/// The game's params.
pub const FORGE: &str = "forge";
pub const BELLOWS: &str = "bellows";
pub const MORTAR: &str = "mortar";
/// Their eased layer weights.
pub const FORGING: &str = "forging";
pub const BLOWING: &str = "blowing_bellows";
pub const GRINDING_HERBS: &str = "grinding_herbs";
pub const FORGE_CLIP: &str = "forge_blows";
pub const FORGE_SECS: f32 = 2.4;
/// When the hammer comes down on the bar, s into each [`FORGE_CLIP`] loop.
pub const HAMMER_BLOWS: [f32; 3] = [0.5, 1.05, 1.6];
/// The anvil's face: its height and how far ahead its middle is (m).
pub const ANVIL_TOP: f32 = 0.8;
pub const ANVIL_AHEAD: f32 = 0.55;
/// The tongs from the left fist along its thumb to their jaws, the bar on past the jaws, and
/// the hammer from the right fist along the thumb to its head's middle (its face on the
/// palm's side, the hand's -X) (m).
pub const TONGS_LENGTH: f32 = 0.32;
pub const BAR_LENGTH: f32 = 0.24;
/// The bar runs on past the jaws lifted out of the tongs' line by this much (the sine of the
/// angle, toward the back of the fist), so it lies flat on the anvil's face while the tongs
/// come down to it from the fist.
pub const BAR_LIFT: f32 = 0.32;
pub const SMITH_HAMMER_REACH: f32 = 0.3;
/// How far the hammer's face stands out from the middle of its head (m).
pub const HAMMER_FACE: f32 = 0.045;
pub const BELLOWS_CLIP: &str = "bellows_pump";
pub const BELLOWS_SECS: f32 = 1.8;
pub const BELLOWS_BLOW: f32 = 0.75;
/// The bellows' handle at the top and the bottom of its stroke (its middle, m).
pub const BELLOWS_UP: Vec3 = Vec3::new(0.3, 1.38, -0.44);
pub const BELLOWS_DOWN: Vec3 = Vec3::new(0.3, 0.9, -0.42);
pub const QUENCH_CLIP: &str = "quench";
pub const QUENCH_SECS: f32 = 3.4;
pub const QUENCHED_AT: f32 = 1.1;
/// Where the bar goes into the trough's water (the surface, m).
pub const QUENCH_AT: Vec3 = Vec3::new(-0.53, 0.6, -0.37);
pub const MORTAR_CLIP: &str = "mortar_grind";
pub const MORTAR_SECS: f32 = 1.6;
/// The bench's top, and the middle of the mortar's mouth on it (m).
pub const BENCH_TOP: f32 = 0.84;
pub const MORTAR_AT: Vec3 = Vec3::new(0.0, BENCH_TOP + 0.09, -0.42);
/// The pestle from the right fist down out of its heel to the tip (m).
pub const PESTLE_LENGTH: f32 = 0.17;
pub const POUR_CLIP: &str = "pour_flask";
pub const POUR_SECS: f32 = 3.4;
pub const TAKEN_UP_AT: f32 = 0.55;
pub const POURED_AT: f32 = 1.55;
pub const FLASK_DOWN_AT: f32 = 2.3;
pub const VIAL_DOWN_AT: f32 = 3.0;
/// Where the flask and the vial stand on the bench (their feet, m).
pub const FLASK_FROM: Vec3 = Vec3::new(0.27, BENCH_TOP, -0.42);
pub const VIAL_FROM: Vec3 = Vec3::new(-0.24, BENCH_TOP, -0.38);

/// `v` with its part along `u` taken out, normalized.
fn across(v: Vec3, u: Vec3) -> Vec3 {
    (v - u * v.dot(u)).normalize()
}

/// A fist round something running along `thumb` at `p`, the fingers as near `fingers` as
/// that allows (the right thumb is fingers × palm, the left palm × fingers).
fn grip(t: f32, p: Vec3, thumb: Vec3, fingers: Vec3, right: bool) -> Waypoint {
    let u = thumb.normalize();
    let f = across(fingers, u);
    let palm = if right { u.cross(f) } else { f.cross(u) };
    (t, p - f * 0.085, f, palm)
}

/// An open hand placed by where its fist would close.
fn open(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    (t, p - f * 0.085, f, across(palm, f))
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![forge(s), bellows(s), quench(s), mortar(s), pour(s)]
}

pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, FORGE_CLIP, &["hips"], FORGING);
    let base = layer(base, BELLOWS_CLIP, &["hips"], BLOWING);
    layer(base, MORTAR_CLIP, &["spine"], GRINDING_HERBS)
}

/// The way the tongs run from the left fist to the anvil while forging.
const TONGS_ON_ANVIL: Vec3 = Vec3::new(0.62, -0.32, -0.72);

/// The left fist holding the tongs with their jaws at `jaws`, running `dir`; `turn` rolls the
/// fist (turning the bar over).
fn tongs(t: f32, jaws: Vec3, dir: Vec3, turn: f32) -> Waypoint {
    let d = dir.normalize();
    grip(
        t,
        jaws - d * TONGS_LENGTH,
        d,
        Vec3::new(turn, -1.0, 0.0),
        false,
    )
}

/// The tongs' jaws on the anvil's face while forging (the bar on past them across it).
pub fn jaws_on_anvil() -> Vec3 {
    Vec3::new(-0.12, ANVIL_TOP + 0.012, -ANVIL_AHEAD + 0.05)
}

/// Where the hammer strikes the bar: a little way along it from the jaws.
pub fn hammer_strikes() -> Vec3 {
    jaws_on_anvil() + TONGS_ON_ANVIL.normalize() * 0.12 + Vec3::Y * 0.012
}

/// The right fist on the hammer, its head's middle at `head`, the handle back along `back`,
/// the face toward `face`.
fn hammer(t: f32, head: Vec3, back: Vec3, face: Vec3) -> Waypoint {
    let b = back.normalize();
    let p = across(face, b);
    grip(t, head + b * SMITH_HAMMER_REACH, -b, p.cross(-b), true)
}

/// The hammer down on the bar.
fn struck(t: f32) -> Waypoint {
    hammer(
        t,
        hammer_strikes() + Vec3::Y * HAMMER_FACE,
        Vec3::new(0.45, 0.25, 0.86),
        Vec3::NEG_Y,
    )
}

/// The hammer lifted for the next blow, `high` (0..1) how far.
fn lifted(t: f32, high: f32) -> Waypoint {
    hammer(
        t,
        hammer_strikes() + Vec3::new(0.1, 0.25 + 0.35 * high, 0.12 + 0.08 * high),
        Vec3::new(0.35, -0.2 - 0.3 * high, 0.9),
        Vec3::new(0.0, -0.4 + 0.5 * high, -1.0),
    )
}

/// Squared up to the anvil, bent over it by `bend`.
fn at_anvil(at: f32, bend: f32, yaw: f32) -> Key {
    Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.0, -0.03 * bend, 0.04 * bend),
        pitch: -8.0 - 10.0 * bend,
        yaw,
        spine: [
            -4.0 - 4.0 * bend,
            -4.0 - 3.0 * bend,
            2.0,
            -12.0 - 4.0 * bend,
        ],
        leg: [[10.0 * bend, 4.0, 14.0 * bend, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.18, 0.08, -0.06)),
            Some(Vec3::new(0.2, 0.08, 0.1)),
        ],
        effort: 0.3 + 0.4 * bend,
        ..Key::STAND
    }
}

/// Forging (looping): three blows on the bar, the hammer lifted between, the bar turned over
/// with the tongs after the third.
fn forge(s: &Skeleton) -> AnimationClip {
    let secs = FORGE_SECS;
    let k = |t: f32| t / secs;
    let jaws = jaws_on_anvil();
    let mut right = vec![lifted(0.0, 0.6)];
    for (i, &b) in HAMMER_BLOWS.iter().enumerate() {
        right.push(lifted(b - 0.22, 1.0));
        right.push(struck(b));
        right.push(lifted(b + 0.12, 0.2));
        if i + 1 == HAMMER_BLOWS.len() {
            right.push(lifted(2.0, 0.3));
        }
    }
    right.push(lifted(secs, 0.6));
    let left = vec![
        tongs(0.0, jaws, TONGS_ON_ANVIL, 0.0),
        tongs(1.8, jaws, TONGS_ON_ANVIL, 0.0),
        // Lifted a little and turned over, and back down.
        tongs(1.95, jaws + Vec3::Y * 0.05, TONGS_ON_ANVIL, 0.6),
        tongs(2.15, jaws + Vec3::Y * 0.05, TONGS_ON_ANVIL, -0.6),
        tongs(2.3, jaws, TONGS_ON_ANVIL, 0.0),
        tongs(secs, jaws, TONGS_ON_ANVIL, 0.0),
    ];
    let mut keys = vec![at_anvil(0.0, 0.4, -4.0)];
    for &b in &HAMMER_BLOWS {
        keys.push(at_anvil(k(b - 0.22), 0.2, -8.0));
        keys.push(at_anvil(k(b), 1.0, 2.0));
    }
    keys.push(at_anvil(1.0, 0.4, -4.0));
    let clip = reach(
        s,
        FORGE_CLIP,
        secs,
        true,
        keys,
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.8, -0.5, 0.2)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 31, |ph| {
        let t = ph * FORGE_SECS;
        HAMMER_BLOWS
            .iter()
            .map(|&b| (1.0 - ((t - b) / 0.2).powi(2)).max(0.0))
            .fold(0.3, f32::max)
    });
    HAMMER_BLOWS.iter().fold(clip, |c, &b| {
        c.with_event(k(b), "hammer_strike", Some("hand_r"))
    })
}

/// The right fist on the bellows' handle (a bar across) at `p`.
fn on_bellows(t: f32, p: Vec3) -> Waypoint {
    grip(t, p, Vec3::NEG_X, Vec3::new(0.0, -0.5, -0.85), true)
}

/// The bellows' handle `down` (0..1) of the way down its stroke.
pub fn bellows_handle(down: f32) -> Vec3 {
    BELLOWS_UP.lerp(BELLOWS_DOWN, down.clamp(0.0, 1.0))
}

/// Facing the forge, sinking with the stroke by `down`.
fn pumping(at: f32, down: f32) -> Key {
    Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.02, -0.1 * down, 0.03 * down),
        pitch: -4.0 - 10.0 * down,
        yaw: -8.0,
        roll: 3.0 * down,
        spine: [-2.0 - 3.0 * down, -2.0 - 3.0 * down, 2.0, -6.0],
        leg: [[22.0 * down, 4.0, 34.0 * down, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.16, 0.08, 0.02)),
            Some(Vec3::new(0.18, 0.08, -0.06)),
        ],
        effort: 0.3 + 0.5 * down,
        ..Key::STAND
    }
}

/// Pumping the bellows (looping): hauled down with the weight, let rise.
fn bellows(s: &Skeleton) -> AnimationClip {
    let secs = BELLOWS_SECS;
    let k = |t: f32| t / secs;
    let right = vec![
        on_bellows(0.0, bellows_handle(0.0)),
        on_bellows(0.35, bellows_handle(0.35)),
        on_bellows(BELLOWS_BLOW, bellows_handle(1.0)),
        on_bellows(0.9, bellows_handle(1.0)),
        on_bellows(1.4, bellows_handle(0.35)),
        on_bellows(secs, bellows_handle(0.0)),
    ];
    // The left hand on the hip.
    let left = vec![
        open(
            0.0,
            Vec3::new(-0.2, 0.98, -0.02),
            Vec3::new(0.3, -0.3, -0.9),
            Vec3::X,
        ),
        open(
            secs,
            Vec3::new(-0.2, 0.98, -0.02),
            Vec3::new(0.3, -0.3, -0.9),
            Vec3::X,
        ),
    ];
    reach(
        s,
        BELLOWS_CLIP,
        secs,
        true,
        vec![
            pumping(0.0, 0.0),
            pumping(k(0.35), 0.3),
            pumping(k(BELLOWS_BLOW), 1.0),
            pumping(k(0.9), 0.95),
            pumping(k(1.4), 0.3),
            pumping(1.0, 0.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.8, -0.3, 0.4), Vec3::new(0.8, -0.6, 0.2)],
        &ALL,
    )
    .with_event(k(BELLOWS_BLOW), "bellows_blow", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 1.0)
}

/// Quenching: the bar lifted off the anvil, turned to the trough on the left and plunged,
/// held under while it hisses, lifted out and back onto the anvil.
fn quench(s: &Skeleton) -> AnimationClip {
    let secs = QUENCH_SECS;
    let k = |t: f32| t / secs;
    let jaws = jaws_on_anvil();
    // Into the water: the tongs pointing down and on, the bar's middle at the surface.
    let down = Vec3::new(-0.1, -0.78, -0.6);
    // The jaws just over the water, the bar down in it.
    let plunged = QUENCH_AT - down.normalize() * 0.04;
    let over = QUENCH_AT + Vec3::new(0.06, 0.32, 0.08);
    let left = vec![
        tongs(0.0, jaws, TONGS_ON_ANVIL, 0.0),
        tongs(0.35, jaws + Vec3::new(0.0, 0.2, 0.06), TONGS_ON_ANVIL, 0.0),
        tongs(0.8, over, Vec3::new(-0.2, -0.6, -0.75), 0.0),
        tongs(QUENCHED_AT, plunged, down, 0.0),
        tongs(1.9, plunged + Vec3::new(0.0, 0.03, 0.0), down, 0.2),
        tongs(2.3, over, Vec3::new(-0.2, -0.6, -0.75), 0.0),
        tongs(2.85, jaws + Vec3::new(0.0, 0.08, 0.04), TONGS_ON_ANVIL, 0.0),
        tongs(3.1, jaws, TONGS_ON_ANVIL, 0.0),
        tongs(secs, jaws, TONGS_ON_ANVIL, 0.0),
    ];
    // The hammer down by the right side meanwhile.
    let right = vec![
        lifted(0.0, 0.6),
        at(0.5, REST_R),
        at(2.6, REST_R),
        lifted(3.1, 0.5),
        lifted(secs, 0.6),
    ];
    let turned = |at: f32, bend: f32| Key {
        hips: Key::STAND.hips + Vec3::new(-0.04, -0.06 * bend, 0.03),
        pitch: -8.0 - 16.0 * bend,
        roll: 6.0 * bend,
        ..at_anvil(at, bend, 22.0)
    };
    reach(
        s,
        QUENCH_CLIP,
        secs,
        false,
        vec![
            at_anvil(0.0, 0.4, -4.0),
            at_anvil(k(0.35), 0.1, 4.0),
            turned(k(0.8), 0.3),
            turned(k(QUENCHED_AT), 1.0),
            turned(k(1.9), 0.9),
            turned(k(2.3), 0.2),
            at_anvil(k(2.85), 0.3, 0.0),
            at_anvil(1.0, 0.4, -4.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.6, -0.8, 0.2)],
        &ALL,
    )
    .with_event(k(QUENCHED_AT), "quenched", Some("hand_l"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 1.0)
}

/// The right fist on the pestle, `a` (radians) round the mortar, the pestle tipped out that
/// way as it grinds round the bowl's side.
fn pestle(t: f32, a: f32) -> Waypoint {
    let round = Vec3::new(a.cos(), 0.0, a.sin()) * 0.025;
    // The pestle's tip low in the bowl, the fist above it leaning out over the rim.
    let tip = MORTAR_AT + Vec3::new(0.0, -0.06, 0.0) - round;
    let up = (Vec3::Y + round * 6.0 + Vec3::new(0.12, 0.0, 0.1)).normalize();
    grip(
        t,
        tip + up * PESTLE_LENGTH,
        up,
        Vec3::new(-0.2, 0.0, -1.0),
        true,
    )
}

/// The left hand round the mortar's left side, steadying it.
fn steadying(t: f32) -> Waypoint {
    open(
        t,
        MORTAR_AT + Vec3::new(-0.08, -0.03, 0.01),
        Vec3::new(0.25, -0.3, -1.0),
        Vec3::new(1.0, 0.0, -0.2),
    )
}

/// Leaned over the bench by `bend`.
fn at_bench(at: f32, bend: f32) -> Key {
    Key {
        at,
        spine: [
            -6.0 - 4.0 * bend,
            -4.0 - 3.0 * bend,
            2.0,
            -16.0 - 6.0 * bend,
        ],
        ..Key::STAND
    }
}

/// Grinding in the mortar (looping, the upper body): the pestle round the bowl once, pressed.
fn mortar(s: &Skeleton) -> AnimationClip {
    let secs = MORTAR_SECS;
    let right: Vec<Waypoint> = (0..=8)
        .map(|i| {
            let u = i as f32 / 8.0;
            pestle(u * secs, u * std::f32::consts::TAU)
        })
        .collect();
    reach(
        s,
        MORTAR_CLIP,
        secs,
        true,
        vec![
            at_bench(0.0, 0.5),
            at_bench(0.25, 1.0),
            at_bench(0.5, 0.5),
            at_bench(0.75, 1.0),
            at_bench(1.0, 0.5),
        ],
        [Some(vec![steadying(0.0), steadying(secs)]), Some(right)],
        [Vec3::new(-0.8, -0.5, 0.2), Vec3::new(0.8, -0.6, 0.2)],
        &UPPER,
    )
    .with_event(0.5, "pestle_grind", Some("hand_r"))
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 2, |_| 0.35)
}

/// The fist round a bottle standing at `foot` on the bench (its neck up along the thumb).
fn bottle(t: f32, foot: Vec3, high: f32, right: bool) -> Waypoint {
    let fingers = if right {
        Vec3::new(-0.3, 0.0, -1.0)
    } else {
        Vec3::new(0.3, 0.0, -1.0)
    };
    grip(t, foot + Vec3::Y * high, Vec3::Y, fingers, right)
}

/// The vial held up to be poured into, its fist (the mouth [`VIAL_MOUTH`] above it).
const VIAL_HELD: Vec3 = Vec3::new(-0.1, 1.02, -0.34);
/// The vial's and the flask's mouths from the fist along the thumb (m).
pub const VIAL_MOUTH: f32 = 0.06;
pub const FLASK_MOUTH: f32 = 0.075;

/// The flask's neck tipped toward the vial by `tip` (0..1), its mouth just over the vial's.
fn pouring(t: f32, tip: f32) -> Waypoint {
    let tipped = Vec3::new(-0.72, -0.62, -0.12).normalize();
    let thumb = Vec3::Y.lerp(tipped, tip).normalize();
    let mouth = VIAL_HELD + Vec3::new(0.012, VIAL_MOUTH + 0.03 + 0.06 * (1.0 - tip), 0.0);
    grip(
        t,
        mouth - thumb * FLASK_MOUTH,
        thumb,
        Vec3::new(-0.3, 0.0, -1.0),
        true,
    )
}

/// Pouring: the flask and the vial taken up, the flask tipped over the vial, set back; the
/// vial held up to the light, set back.
fn pour(s: &Skeleton) -> AnimationClip {
    let secs = POUR_SECS;
    let k = |t: f32| t / secs;
    let vial_up = VIAL_HELD;
    let right = vec![
        at(0.0, REST_R),
        bottle(0.35, FLASK_FROM, 0.12, true),
        bottle(TAKEN_UP_AT, FLASK_FROM, 0.12, true),
        pouring(0.95, 0.1),
        pouring(1.3, 0.85),
        pouring(1.8, 0.85),
        pouring(2.0, 0.1),
        bottle(FLASK_DOWN_AT, FLASK_FROM, 0.12, true),
        at(2.7, REST_R),
        at(secs, REST_R),
    ];
    let left = vec![
        at(0.0, REST_L),
        bottle(0.35, VIAL_FROM, 0.05, false),
        bottle(TAKEN_UP_AT, VIAL_FROM, 0.05, false),
        grip(0.95, vial_up, Vec3::Y, Vec3::new(0.3, 0.0, -1.0), false),
        grip(2.0, vial_up, Vec3::Y, Vec3::new(0.3, 0.0, -1.0), false),
        // Up to the light at the eyes, a little shake.
        grip(
            2.4,
            Vec3::new(-0.06, 1.44, -0.36),
            Vec3::new(0.15, 1.0, 0.0),
            Vec3::new(0.3, 0.0, -1.0),
            false,
        ),
        grip(
            2.6,
            Vec3::new(-0.06, 1.45, -0.36),
            Vec3::new(-0.15, 1.0, 0.0),
            Vec3::new(0.3, 0.0, -1.0),
            false,
        ),
        bottle(VIAL_DOWN_AT, VIAL_FROM, 0.05, false),
        at(secs, REST_L),
    ];
    let look = |at: f32, up: f32| Key {
        at,
        spine: [-6.0 + 6.0 * up, -4.0 + 4.0 * up, 2.0, -16.0 + 18.0 * up],
        ..Key::STAND
    };
    reach(
        s,
        POUR_CLIP,
        secs,
        false,
        vec![
            look(0.0, 0.5),
            look(k(TAKEN_UP_AT), 0.0),
            look(k(POURED_AT), 0.2),
            look(k(2.0), 0.3),
            look(k(2.5), 1.0),
            look(k(VIAL_DOWN_AT), 0.0),
            look(1.0, 0.5),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.8, -0.6, 0.2), Vec3::new(0.8, -0.6, 0.2)],
        &UPPER,
    )
    .with_event(k(POURED_AT), "poured", Some("hand_r"))
    .with_curve("grip", 2, move |ph| {
        let t = ph * secs;
        if (0.4..VIAL_DOWN_AT).contains(&t) {
            0.8
        } else {
            0.2
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::weapons::{GRIP, HANDLE_AXIS};
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, clip: &AnimationClip, secs: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(secs, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        clips(s).into_iter().find(|c| c.name == name).unwrap()
    }

    fn fist(p: &[Xf], s: &Skeleton, bone: &str) -> (Vec3, Vec3, Quat) {
        let h = p[s.bone(bone)];
        (h.t + h.r * GRIP, h.r * HANDLE_AXIS, h.r)
    }

    #[test]
    fn the_hammer_meets_the_bar_the_tongs_hold_it_and_it_goes_into_the_water() {
        let s = super::super::skeleton();
        let forge = clip(&s, FORGE_CLIP);
        for &b in &HAMMER_BLOWS {
            let p = posed(&s, &forge, b);
            let (r, thumb, rot) = fist(&p, &s, "hand_r");
            let face = r + thumb * SMITH_HAMMER_REACH + rot * Vec3::NEG_X * HAMMER_FACE;
            assert!(
                face.distance(hammer_strikes()) < 0.08,
                "the hammer's face at {face} ({b})"
            );
            let (l, thumb, rot) = fist(&p, &s, "hand_l");
            let jaws = l + thumb * TONGS_LENGTH;
            assert!(jaws.distance(jaws_on_anvil()) < 0.06, "the jaws at {jaws}");
            // The bar flat on the face, not down into the anvil.
            let bar = thumb * (1.0 - BAR_LIFT * BAR_LIFT).sqrt() + rot * Vec3::Y * BAR_LIFT;
            assert!(bar.y.abs() < 0.08, "the bar runs {bar}");
        }
        let p = posed(&s, &clip(&s, QUENCH_CLIP), QUENCHED_AT + 0.1);
        let (l, thumb, rot) = fist(&p, &s, "hand_l");
        let bar =
            (thumb * (1.0 - BAR_LIFT * BAR_LIFT).sqrt() + rot * Vec3::Y * BAR_LIFT).normalize();
        let tip = l + thumb * TONGS_LENGTH + bar * BAR_LENGTH;
        assert!(tip.y < QUENCH_AT.y - 0.05, "the bar's end at {tip}");
        assert!((l + thumb * TONGS_LENGTH).y > QUENCH_AT.y - 0.02);
        // The flask's mouth just over the vial's as it pours.
        let p = posed(&s, &clip(&s, POUR_CLIP), POURED_AT);
        let (r, thumb, _) = fist(&p, &s, "hand_r");
        let (l, up, _) = fist(&p, &s, "hand_l");
        let (flask, vial) = (r + thumb * FLASK_MOUTH, l + up * VIAL_MOUTH);
        assert!(
            (flask - vial).with_y(0.0).length() < 0.035 && flask.y > vial.y,
            "the flask's mouth at {flask}, the vial's at {vial}"
        );
        // The pestle's tip down in the mortar, the bellows' handle in the fist.
        let p = posed(&s, &clip(&s, MORTAR_CLIP), 0.4);
        let (r, thumb, _) = fist(&p, &s, "hand_r");
        let tip = r - thumb * PESTLE_LENGTH;
        assert!(tip.distance(MORTAR_AT) < 0.1, "the pestle at {tip}");
        let p = posed(&s, &clip(&s, BELLOWS_CLIP), BELLOWS_BLOW);
        let r = fist(&p, &s, "hand_r").0;
        assert!(r.distance(BELLOWS_DOWN) < 0.06, "the fist at {r}");
        const { assert!(TAKEN_UP_AT < POURED_AT && POURED_AT < FLASK_DOWN_AT) };
        const { assert!(FLASK_DOWN_AT < VIAL_DOWN_AT && VIAL_DOWN_AT < POUR_SECS) };
    }
}
