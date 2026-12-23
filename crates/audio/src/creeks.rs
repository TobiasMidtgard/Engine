//! Creeks heard along their course. The terrain says where its creeks run
//! ([`engine_world::terrain::Creeks`]: reaches of center line with a width, depth and
//! discharge at each point); the water module draws them as ribbons without simulating them,
//! so the water ambience (`water.rs`, which hears what the water query says flows) never hears
//! them. This does: for each of the nearest [`MOST_CREEKS`] reaches, a voice of running water
//! at the point of its center line nearest the listener, gliding along the bank as the
//! listener walks, and fading out beyond [`heard_m`].
//!
//! How it sounds follows how the water runs there (the water module's `creeks.rs`, after
//! Montgomery and Buffington 1997):
//!
//! * **The current**, the discharge over the cross-section, `Q / (w d)`, gives the babble.
//! * **The slope** of the reach there (the drop of its surface over its length) quickens it:
//!   plane beds and riffles (under [`STEP_POOL_SLOPE`]) only run and babble; step-pool reaches
//!   drop over a lip into a pool every few widths, and cascades (over [`CASCADE_SLOPE`]) fall
//!   in a run of small chutes, so more water is heard falling into water the steeper and
//!   bigger the creek.
//! * **The size**: a 7 m stream is heard further and louder than a 1 m brook.
//!
//! Where the water query itself reports flowing water at that point (the water module
//! simulates the stretch of the nearest creek round the camera, which `water.rs` hears), this
//! voice gives way, so it is not heard twice.

use std::collections::HashMap;

use engine_core::math::{DVec2, DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::terrain::{CreekReach, Creeks};
use engine_world::{Env, WorldShift};

use crate::ambience::{WaterSound, WaterTakes};
use crate::recordings::Recordings;
use crate::{Audio, AudioSettings, PlayOptions, VoiceId};

/// The box searched round the listener for reaches, meters each way.
pub const CREEK_M: f64 = 120.0;
/// The nearest this many reaches are heard.
pub const MOST_CREEKS: usize = 3;
/// How often the voices follow the listener, s.
const SCAN_S: f64 = 0.4;
/// Surface slopes where a creek starts to step into pools, and where it cascades (the water
/// module's `creeks.rs`: 0.03 and 0.065).
pub const STEP_POOL_SLOPE: f32 = 0.03;
pub const CASCADE_SLOPE: f32 = 0.065;
const _: () = assert!(STEP_POOL_SLOPE < CASCADE_SLOPE);
/// Water slower than this, the water query's own, is still (`water.rs` FLOWING).
const FLOWING: f32 = 0.25;

/// How far a creek `width_m` wide is heard, meters.
pub fn heard_m(width_m: f32) -> f64 {
    f64::from(30.0 + 12.0 * width_m.clamp(0.3, 12.0))
}

/// How a stretch of creek sounds: the water sound's `flow` (m/s of babble), its `spray`
/// (kg/s falling into water) and a gain (dB) for its size.
pub fn creek_voice(width_m: f32, depth_m: f32, flow_m3_s: f32, slope: f32) -> (f32, f32, f32) {
    let w = width_m.max(0.2);
    let d = depth_m.max(0.05);
    let current = (flow_m3_s.max(0.0) / (w * d)).min(3.0);
    // Steeper beds run quicker and whiter over their lips.
    let steep = (slope / CASCADE_SLOPE).clamp(0.0, 2.0);
    let flow = (current * (1.0 + 1.4 * steep)).clamp(0.12, 2.6);
    // Water falling over steps: a share of the discharge, more in cascades.
    let falls = if slope < STEP_POOL_SLOPE {
        0.0
    } else {
        let k = ((slope - STEP_POOL_SLOPE) / (CASCADE_SLOPE - STEP_POOL_SLOPE)).clamp(0.0, 1.5);
        0.012 + 0.05 * k
    };
    let spray = (flow_m3_s.max(0.0) * 1_000.0 * falls).min(60.0);
    let gain = (5.0 * (w / 1.1).log10() - 2.0).clamp(-6.0, 3.0);
    (flow, spray, gain)
}

/// The point of `reach` nearest `p` (on the ground, X and Z), at the water surface: the point,
/// the creek's width, depth and discharge there, and the slope of the surface round it.
pub fn nearest_on(reach: &CreekReach, p: DVec3) -> Option<(DVec3, f32, f32, f32, f32)> {
    let pts = &reach.points;
    if pts.is_empty() {
        return None;
    }
    if pts.len() == 1 {
        let c = pts[0];
        return Some((c.at, c.width_m, c.depth_m, c.flow_m3_s, 0.0));
    }
    let flat = |v: DVec3| DVec2::new(v.x, v.z);
    let q = flat(p);
    let mut best = (f64::MAX, 0usize, 0.0f64);
    for i in 0..pts.len() - 1 {
        let (a, b) = (flat(pts[i].at), flat(pts[i + 1].at));
        let ab = b - a;
        let t = if ab.length_squared() > 1e-9 {
            ((q - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = (a + ab * t).distance_squared(q);
        if d < best.0 {
            best = (d, i, t);
        }
    }
    let (_, i, t) = best;
    let (a, b) = (pts[i], pts[i + 1]);
    let tf = t as f32;
    let at = a.at.lerp(b.at, t);
    let lerp = |x: f32, y: f32| x + (y - x) * tf;
    // The slope over the segment and its neighbours, so a single short segment doesn't jump.
    let lo = i.saturating_sub(1);
    let hi = (i + 2).min(pts.len() - 1);
    let mut run = 0.0;
    for k in lo..hi {
        run += flat(pts[k].at).distance(flat(pts[k + 1].at));
    }
    let drop = (pts[lo].at.y - pts[hi].at.y).abs();
    let slope = if run > 1e-6 { (drop / run) as f32 } else { 0.0 };
    Some((
        at,
        lerp(a.width_m, b.width_m),
        lerp(a.depth_m, b.depth_m),
        lerp(a.flow_m3_s, b.flow_m3_s),
        slope,
    ))
}

#[derive(Clone, Copy, Default)]
struct Slot {
    id: VoiceId,
    position: DVec3,
    /// Whether it plays the water recordings.
    recorded: bool,
}

/// The creeks being heard, by reach id.
#[derive(Resource, Default)]
pub struct CreekVoices {
    slots: HashMap<u64, Slot>,
    next_scan: f64,
    /// When modelled creeks next look for the recordings, s.
    next_takes: f64,
    reaches: Vec<CreekReach>,
}

impl CreekVoices {
    /// How many creeks are heard now.
    pub fn heard(&self) -> usize {
        self.slots.len()
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn creek_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    creeks: Option<Res<Creeks>>,
    env: Env,
    time: Res<Time>,
    mut shifts: MessageReader<WorldShift>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<CreekVoices>,
) {
    let st = &mut *state;
    for s in shifts.read() {
        for slot in st.slots.values_mut() {
            slot.position = s.point(slot.position);
        }
    }
    let running = audio.is_running() && settings.water;
    let Some(creeks) = creeks.filter(|_| running) else {
        for (_, slot) in st.slots.drain() {
            audio.stop(slot.id, 1.5);
        }
        return;
    };
    let now = time.elapsed_secs_f64();
    if now < st.next_scan {
        return;
    }
    st.next_scan = now + SCAN_S;
    let ears = audio.listener_position();
    let r = DVec2::splat(CREEK_M);
    let c = DVec2::new(ears.x, ears.z);
    st.reaches.clear();
    creeks.0.reaches(c - r, c + r, &mut st.reaches);
    // The nearest point of each reach within hearing, nearest first.
    let mut near: Vec<(f64, u64, DVec3, f32, f32, f32, f32)> = st
        .reaches
        .iter()
        .filter_map(|reach| {
            let (at, w, d, q, slope) = nearest_on(reach, ears)?;
            let dist = at.distance(ears);
            (dist < heard_m(w)).then_some((dist, reach.id, at, w, d, q, slope))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MOST_CREEKS);
    // Give way where the water query already runs there (heard by water.rs).
    near.retain(|&(_, _, at, ..)| {
        env.water(at + DVec3::Y * 0.05)
            .is_none_or(|w| w.velocity.length() <= FLOWING)
    });
    let keep: Vec<u64> = near.iter().map(|n| n.1).collect();
    st.slots.retain(|id, slot| {
        let kept = keep.contains(id);
        if !kept {
            audio.stop(slot.id, 2.0);
        }
        kept
    });
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let mut takes: Option<WaterTakes> = None;
    let look = now >= st.next_takes;
    if look {
        st.next_takes = now + 2.0;
    }
    for (_, id, at, w, d, q, slope) in near {
        let (flow, spray, gain) = creek_voice(w, d, q, slope);
        let slot = st.slots.entry(id).or_default();
        // A creek that started before the recordings loaded hands over to recorded water.
        let mut handover = false;
        if audio.is_playing(slot.id) && !slot.recorded && look {
            let t = takes.get_or_insert_with(|| WaterTakes::gather(&mut recordings, wait));
            if !t.is_empty() {
                audio.stop(slot.id, 3.0);
                slot.id = VoiceId::NONE;
                handover = true;
            }
        }
        if audio.is_playing(slot.id) {
            // Glide along the bank, so walking beside it doesn't make the water jump.
            let p = if slot.position.distance(at) < 15.0 {
                slot.position.lerp(at, 0.35)
            } else {
                at
            };
            slot.position = p;
            audio.set_position(slot.id, p, Vec3::ZERO);
            audio.set_last(slot.id, p);
        } else {
            let seed = audio.next_seed();
            let t = takes
                .get_or_insert_with(|| WaterTakes::gather(&mut recordings, wait))
                .clone();
            slot.recorded = !t.is_empty();
            slot.id = audio.play(
                WaterSound::new(fs, seed).with_takes(t, seed),
                PlayOptions::at(at)
                    .range(1.5 + w * 0.5, heard_m(w) as f32)
                    .gain_db(gain)
                    .fade_in(if handover { 3.0 } else { 2.0 }),
            );
            slot.position = at;
        }
        audio.set_param(slot.id, "waves", 0.0);
        audio.set_param(slot.id, "flow", flow);
        audio.set_param(slot.id, "spray", spray);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::terrain::CreekPoint;

    fn reach(slope: f64) -> CreekReach {
        CreekReach {
            id: 1,
            order: 1,
            points: (0..6)
                .map(|i| CreekPoint {
                    at: DVec3::new(i as f64 * 10.0, 50.0 - slope * i as f64 * 10.0, 0.0),
                    width_m: 1.1,
                    depth_m: 0.25,
                    flow_m3_s: 0.12,
                })
                .collect(),
        }
    }

    #[test]
    fn the_nearest_point_is_on_the_center_line_with_its_slope() {
        let (at, w, _, q, slope) = nearest_on(&reach(0.05), DVec3::new(23.0, 49.0, 6.0)).unwrap();
        assert!((at.x - 23.0).abs() < 1e-6 && at.z.abs() < 1e-6, "{at}");
        assert!((at.y - (50.0 - 0.05 * 23.0)).abs() < 1e-6);
        assert!((w - 1.1).abs() < 1e-6 && (q - 0.12).abs() < 1e-6);
        assert!((slope - 0.05).abs() < 1e-4, "{slope}");
        // Off the end, the end.
        let (at, ..) = nearest_on(&reach(0.0), DVec3::new(-20.0, 50.0, 0.0)).unwrap();
        assert!(at.x.abs() < 1e-6);
    }

    #[test]
    fn steeper_and_bigger_creeks_run_louder_and_fall_more() {
        let (calm, calm_spray, brook) = creek_voice(1.1, 0.25, 0.12, 0.005);
        let (step, step_spray, _) = creek_voice(1.1, 0.25, 0.12, 0.045);
        let (cascade, cascade_spray, _) = creek_voice(1.1, 0.25, 0.12, 0.09);
        assert_eq!(calm_spray, 0.0);
        assert!(calm < step && step < cascade, "{calm} {step} {cascade}");
        assert!(0.0 < step_spray && step_spray < cascade_spray);
        let (_, _, stream) = creek_voice(7.0, 0.7, 3.0, 0.003);
        assert!(stream > brook + 3.0, "{brook} {stream}");
        assert!(stream <= 3.0);
        assert!(heard_m(7.0) > heard_m(1.1));
    }
}
