//! Rooms and the doors between them, heard: the reverb of the room the listener stands in
//! (from [`Room::reverb_s`], its RT60), outdoor sound (rain, wind, birds) coming in dull and
//! quiet through the walls and louder through an open door, and sounds in another room heard
//! through the portals between (a shut plank door takes ~14 dB and everything above ~1 kHz,
//! an open doorway a few dB). The rooms come from [`engine_world::Indoors`], which the
//! building's owner fills; a world without rooms sounds as before.
//!
//! The paths between rooms take the clearest way through the portals (Boev's portal
//! propagation in a simple form): the product of each portal's openness along the path,
//! at most [`MAX_HOPS`] portals deep.

use engine_core::math::DVec3;
use engine_world::{Indoors, PortalKind};

/// Deepest chain of portals a sound is followed through.
pub const MAX_HOPS: usize = 4;

/// How much sound one portal lets through, 0 (shut, sealed) .. 1 (wide open).
pub fn portal_transmission(kind: PortalKind, open: f32, glass: f32) -> f32 {
    let open = open.clamp(0.0, 1.0);
    match kind {
        PortalKind::Opening => 1.0,
        // A door's gap opens fast: a door ajar lets through much of what a wide-open one does.
        PortalKind::Door => open.sqrt(),
        // A shut glazed window passes a little (thin glass); shutters almost nothing.
        PortalKind::Window => open.sqrt().max(0.06 * glass.clamp(0.0, 1.0)),
    }
}

/// The clearest way from room `from` to room `to` (`""` = outside) through the portals:
/// the best product of transmissions along a path, `None` when no portals join them.
/// `Some(1.0)` when they are the same room.
pub fn transmission(indoors: &Indoors, from: &str, to: &str) -> Option<f32> {
    if from == to {
        return Some(1.0);
    }
    // Best transmission into each reached room, breadth first by hops.
    let mut best: Vec<(&str, f32)> = vec![(from, 1.0)];
    let mut frontier: Vec<(&str, f32)> = vec![(from, 1.0)];
    let mut found: Option<f32> = None;
    for _ in 0..MAX_HOPS {
        let mut next: Vec<(&str, f32)> = Vec::new();
        for &(room, t) in &frontier {
            for p in indoors.portals_of(room) {
                let other = if p.portal.front == room {
                    p.portal.back.as_str()
                } else {
                    p.portal.front.as_str()
                };
                let tt = t * portal_transmission(p.portal.kind, p.portal.open, p.portal.glass);
                if other == to {
                    found = Some(found.map_or(tt, |f: f32| f.max(tt)));
                    continue;
                }
                match best.iter_mut().find(|(r, _)| *r == other) {
                    Some((_, b)) if *b >= tt => continue,
                    Some((_, b)) => *b = tt,
                    None => best.push((other, tt)),
                }
                next.push((other, tt));
            }
        }
        if next.is_empty() {
            break;
        }
        frontier = next;
    }
    found
}

/// Occlusion (0 clear .. 1 sealed, as [`crate::mixer::Command::SetOcclusion`] takes it) for
/// a sound at `source` heard at `listener`, through the rooms; `None` when both are in the
/// same room or both outside (the raycasts decide then).
pub fn portal_occlusion(indoors: &Indoors, source: DVec3, listener: DVec3) -> Option<f32> {
    if indoors.rooms.is_empty() {
        return None;
    }
    let a = indoors
        .room_at(source)
        .map(|r| r.name.as_str())
        .unwrap_or("");
    let b = indoors
        .room_at(listener)
        .map(|r| r.name.as_str())
        .unwrap_or("");
    if a == b {
        return None;
    }
    // Rooms without a roof are outside for sound leaving them.
    let roofed = |n: &str| n.is_empty() || indoors.room(n).is_none_or(|r| r.indoor);
    if !roofed(a) && b.is_empty() || !roofed(b) && a.is_empty() {
        return None;
    }
    Some(match transmission(indoors, a, b) {
        // An open doorway: −4 dB, highs above ~7 kHz softened; a shut door: −14 dB, ~800 Hz.
        Some(t) => 0.3 + 0.62 * (1.0 - t.clamp(0.0, 1.0)),
        None => 1.0,
    })
}

/// How shut in the listener is (0 outdoors .. 1 a sealed room), for the outdoor beds.
pub fn indoors_amount(indoors: &Indoors, listener: DVec3) -> f32 {
    let Some(room) = indoors.room_at(listener) else {
        return 0.0;
    };
    if !room.indoor {
        return 0.0;
    }
    match transmission(indoors, &room.name, "") {
        // Leaks round a shut door still let the storm be heard; an open door lets much in.
        Some(t) => (0.88 - 0.53 * t.clamp(0.0, 1.0)).clamp(0.0, 1.0),
        None => 1.0,
    }
}

/// Freeverb settings (room size, damping, wet) for a room of reverberation time `rt60`
/// seconds. Freeverb's combs average ~31 ms, so its feedback `0.7 + 0.28 room` decays 60 dB
/// in `3 · 0.031 / −log10(feedback)` seconds; the room size is solved from that. Rooms
/// shorter than ~0.6 s (the reverb's floor) get less wet instead.
pub fn reverb_for_rt60(rt60: f32) -> (f32, f32, f32) {
    let rt = rt60.clamp(0.05, 12.0);
    let feedback = 10f32.powf(-0.0937 / rt);
    let room = ((feedback - 0.7) / 0.28).clamp(0.0, 1.0);
    // Short rooms are soft (furnishings, people), long ones hard (stone).
    let damping = (0.75 - 0.15 * rt).clamp(0.2, 0.7);
    let floor = (rt / 0.6).min(1.0);
    let wet = (0.12 + 0.11 * (1.0 + rt).ln()) * floor;
    (room, damping, wet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::math::{Vec2, Vec3};
    use engine_core::prelude::*;
    use engine_world::{Portal, Room};

    fn indoors(door_open: f32, cellar_open: f32) -> Indoors {
        let mut app = App::new();
        app.add_plugins(engine_world::WorldPlugin);
        let w = &mut app.world;
        w.spawn((
            Room::new("inn.taproom", Vec3::new(5.0, 2.0, 5.0)),
            Transform::from_translation(DVec3::new(0.0, 2.0, 0.0)),
        ));
        w.spawn((
            Room::new("inn.cellar", Vec3::new(4.0, 1.5, 4.0)),
            Transform::from_translation(DVec3::new(0.0, -2.0, 0.0)),
        ));
        // Front door: taproom (back) to outside (front, +Z).
        w.spawn((
            Portal {
                kind: PortalKind::Door,
                half_size: Vec2::new(0.5, 1.05),
                open: door_open,
                front: String::new(),
                back: "inn.taproom".into(),
                ..Default::default()
            },
            Transform::from_translation(DVec3::new(0.0, 1.0, 5.0)),
        ));
        w.spawn((
            Portal {
                kind: PortalKind::Door,
                open: cellar_open,
                front: "inn.taproom".into(),
                back: "inn.cellar".into(),
                ..Default::default()
            },
            Transform::from_translation(DVec3::new(3.0, 0.0, 0.0)),
        ));
        app.update();
        app.world.resource::<Indoors>().clone()
    }

    #[test]
    fn the_clearest_path_through_the_doors() {
        let shut = indoors(0.0, 0.0);
        assert_eq!(transmission(&shut, "inn.cellar", ""), Some(0.0));
        let open = indoors(1.0, 1.0);
        assert_eq!(transmission(&open, "inn.cellar", ""), Some(1.0));
        let half = indoors(1.0, 0.25);
        assert!((transmission(&half, "inn.cellar", "").unwrap() - 0.5).abs() < 1e-6);
        assert_eq!(transmission(&half, "inn.cellar", "nowhere"), None);
    }

    #[test]
    fn a_shut_door_muffles_more_than_an_open_one() {
        let inside = DVec3::new(0.0, 1.5, 0.0);
        let outside = DVec3::new(0.0, 1.5, 12.0);
        let cellar = DVec3::new(0.0, -2.0, 0.0);
        let shut = indoors(0.0, 0.0);
        let open = indoors(1.0, 1.0);
        let o_shut = portal_occlusion(&shut, outside, inside).unwrap();
        let o_open = portal_occlusion(&open, outside, inside).unwrap();
        assert!(o_shut > 0.85 && o_open < 0.35, "{o_shut} {o_open}");
        assert_eq!(portal_occlusion(&shut, inside, inside), None);
        assert!(portal_occlusion(&shut, cellar, inside).unwrap() > 0.85);
        assert!(indoors_amount(&shut, inside) > 0.85);
        assert!(indoors_amount(&open, inside) < 0.4);
        assert!(indoors_amount(&open, cellar) < 0.4);
        assert_eq!(indoors_amount(&open, outside), 0.0);
    }

    #[test]
    fn longer_rooms_ring_longer() {
        let (tap, _, tap_wet) = reverb_for_rt60(0.7);
        let (cellar, _, _) = reverb_for_rt60(1.0);
        let (cave, cave_damp, cave_wet) = reverb_for_rt60(3.0);
        assert!(tap < cellar && cellar < cave, "{tap} {cellar} {cave}");
        assert!(tap_wet < cave_wet && cave_damp < 0.4);
        let (small, _, small_wet) = reverb_for_rt60(0.3);
        assert_eq!(small, 0.0);
        assert!(small_wet < tap_wet);
    }
}
