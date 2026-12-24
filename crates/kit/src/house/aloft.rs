//! What stands on the roof of a house of parts ([`crate::pieces::aloft`]): one thing on the
//! ridge at most, a thing or two on each slope, clear of its chimneys, its dormers and each
//! other. Like what hangs on its walls ([`super::hangings`]) they are pieces of their own.

use std::f32::consts::FRAC_PI_2;

use engine_core::math::{Quat, Vec3};
use engine_core::transform::Transform;

use super::Plan;
use super::merge::bend;
use crate::pieces::aloft::{CISTERN, FLOOR, KINDS, LIGHT, LOFT, NEST, PATCH, PIPE, TERRACE, VANE};
use crate::{KitPiece, Style};

/// How far a thing on a slope reaches from its middle, along the ridge and up and down the
/// slope, meters.
const REACH: [f32; 2] = [0.62, 0.72];

/// Half of what the thing with this seed takes of a roof, along the ridge and across it, and
/// how high it stands, meters.
pub fn takes(seed: u32) -> ([f32; 2], f32) {
    match seed % KINDS {
        TERRACE => ([FLOOR[0] + 0.1, FLOOR[1] + 0.1], 2.3),
        VANE => ([0.5, 0.5], 1.9),
        NEST => ([0.7, 0.7], 1.5),
        LIGHT | PATCH => ([REACH[0] + 0.1, REACH[1]], 0.5),
        _ => (REACH, 1.8),
    }
}

/// What stands on the roof of the house laid out in `plan`, each thing in the house's own
/// frame: on `share` in a hundred of the places there are for it. `roll` are the dice: any
/// number of them, the same ones each time.
pub fn toppings(plan: &Plan, share: u32, roll: impl Fn(u32) -> u32) -> Vec<(KitPiece, Transform)> {
    let mut out: Vec<(KitPiece, Transform)> = Vec::new();
    // Along the ridge, across it: what is taken already, with how much of it.
    let mut taken: Vec<([f32; 2], [f32; 2])> = Vec::new();
    let Some(r) = plan.roof else {
        return level(plan, share, roll);
    };
    let (along, across) = if r.a == 0 {
        (Vec3::X, Vec3::Z)
    } else {
        (Vec3::Z, Vec3::X)
    };
    let steep = r.pitch.tan();
    let place = |p: Vec3| [p.dot(along), p.dot(across)];
    taken.extend(plan.flues.iter().map(|&f| (place(f), [0.6, 0.6])));
    taken.extend(plan.parts.iter().filter(|p| p.part == "dormer").map(|p| {
        // (From its front, a little in from the wall, back to where it meets the slope.)
        let [x, z] = place(p.at);
        let deep = p.axes.z_axis.length();
        ([x, z - z.signum() * deep], [1.05, deep + 0.1])
    }));
    let free = |taken: &[([f32; 2], [f32; 2])], at: [f32; 2], half: [f32; 2]| {
        !taken
            .iter()
            .any(|(q, h)| (0..2).all(|k| (at[k] - q[k]).abs() < half[k] + h[k]))
    };
    let mut put = |seed: u32, at: [f32; 2], out_way: Vec3, y: f32| {
        // (A pitch to the nearest tenth: the legs make up for the rest, and houses share what
        // stands on them.)
        let steep = (steep * 10.0).round().max(0.1) / 10.0;
        let piece = KitPiece::new("roof_things", Style::Timber)
            .sized([1.6, steep, 1.6])
            .seed(seed);
        let own = along * at[0] + across * at[1] + Vec3::Y * y;
        out.push((
            piece,
            Transform {
                translation: bend(own, plan).as_dvec3(),
                rotation: Quat::from_rotation_y(out_way.x.atan2(out_way.z)),
                ..Transform::default()
            },
        ));
    };
    // How far the ridge runs to either side of the middle.
    let run = if r.hipped { r.run - r.half } else { r.run };
    if roll(0) % 100 < share && run > 0.9 {
        // (A stork is a rare guest, and many a narrow ridge has nothing.)
        let roomy = run > 1.9 && (0.35..1.7).contains(&steep) && r.half > 1.9;
        let pick = (roll(1) >> 3) % 12;
        let kind = match pick {
            0..=6 if roomy => Some(TERRACE),
            7..=10 if roomy => Some(VANE),
            0..=4 => Some(VANE),
            11 => Some(NEST),
            _ => None,
        };
        if let Some(kind) = kind {
            let (half, _) = takes(kind);
            let room = (run - half[0] - 0.1).max(0.0);
            let at = (0..7u32).find_map(|n| {
                let x = (((roll(2) >> 2) + n * 3) % 7) as f32 / 3.0 - 1.0;
                let at = [x * room, 0.0];
                free(&taken, at, half).then_some(at)
            });
            if let Some(at) = at {
                let own = along * at[0];
                let top = plan.roof_at(own.x, own.z).unwrap_or(plan.ridge);
                put(kind + KINDS * (roll(3) % 2), at, across, top + RIDGE);
                taken.push((at, half));
            }
        }
    }
    // The slopes: a place for every three and a half meters or so.
    let places = ((run * 2.0 / 3.6).round() as u32).max(1);
    for e in [1.0f32, -1.0] {
        for n in 0..places {
            let k = 10 + n * 8 + if e < 0.0 { 200 } else { 0 };
            // (Half as many: a slope has more places than a ridge.)
            if roll(k) % 100 >= share * 2 / 3 || r.half < 1.9 {
                continue;
            }
            let kinds = [LIGHT, PATCH, PIPE, LOFT, CISTERN, PATCH, LIGHT, PIPE];
            let kind = kinds[(roll(k + 1) >> 3) as usize % kinds.len()];
            let (half, _) = takes(kind);
            let (top, foot) = (half[1] + 0.2, r.half - half[1]);
            let end = run - half[0] - 0.25;
            if end <= 0.0 || foot < top {
                continue;
            }
            let at = (0..6u32).find_map(|n2| {
                let a = ((roll(k + 2) >> 2) + n2 * 5) % 12;
                let (x, z) = ((a % 4) as f32 / 3.0 - 0.5, (a / 4) as f32 / 2.0);
                let wide = run * 2.0 / places as f32;
                let x = ((n as f32 + 0.5) / places as f32 - 0.5) * run * 2.0 + x * wide * 0.8;
                let at = [x.clamp(-end, end), (top + (foot - top) * z) * e];
                free(&taken, at, half).then_some(at)
            });
            let Some(at) = at else {
                continue;
            };
            let own = along * at[0] + across * at[1];
            let Some(y) = plan.roof_at(own.x, own.z) else {
                continue;
            };
            put(kind + KINDS * (roll(k + 3) % 2), at, across * e, y);
            taken.push((at, half));
        }
    }
    out
}

/// How high what stands on a ridge stands over the place where the slopes' coverings meet: the
/// caps lie on that.
const RIDGE: f32 = 0.04;

/// The same on a flat roof, behind its parapet: what stands on legs.
fn level(plan: &Plan, share: u32, roll: impl Fn(u32) -> u32) -> Vec<(KitPiece, Transform)> {
    let mut out: Vec<(KitPiece, Transform)> = Vec::new();
    let room = plan.half.map(|h| h - 1.15);
    if room[0] < 0.0 || room[1] < 0.0 {
        return out;
    }
    for (n, corner) in [[-1.0f32, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]]
        .into_iter()
        .enumerate()
    {
        let k = 10 + n as u32 * 8;
        let at = Vec3::new(corner[0] * room[0], plan.eaves, corner[1] * room[1]);
        let near = |p: Vec3| (p - at).with_y(0.0).length() < 1.5;
        if roll(k) % 100 >= share / 2
            || plan.flues.iter().any(|&f| near(f))
            || out.iter().any(|(_, t)| near(t.translation.as_vec3()))
        {
            continue;
        }
        let kind = [LOFT, CISTERN, PIPE][(roll(k + 1) >> 3) as usize % 3];
        let piece = KitPiece::new("roof_things", Style::Timber)
            .sized([1.6, 0.01, 1.6])
            .seed(kind + KINDS * (roll(k + 2) % 2));
        out.push((
            piece,
            Transform {
                translation: bend(at, plan).as_dvec3(),
                rotation: Quat::from_rotation_y((roll(k + 3) % 4) as f32 * FRAC_PI_2),
                ..Transform::default()
            },
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house::{FLAT, HIPPED, plan, traits};

    /// What stands on a roof stands on it: at its height, inside its edges, clear of its
    /// chimneys; most roofs get something and every kind is used.
    #[test]
    fn it_stands_clear_on_the_roof() {
        let mut found = [0usize; KINDS as usize];
        let (mut roofs, mut bare) = (0, 0);
        for look in ["oak", "orath"] {
            for seed in 0..80u32 {
                let wide = [5.8, 7.8, 9.8, 11.8][seed as usize % 4];
                let mut piece = KitPiece::new("house", Style::Timber)
                    .sized([wide, 5.6, 8.0])
                    .seed(seed)
                    .flags([0, HIPPED, 0, FLAT][seed as usize / 4 % 4]);
                piece.look = look.into();
                let laid = plan(&piece, &traits(look));
                let dice = |k: u32| (seed * 977 + k * 31).wrapping_mul(0x9e37_79b9) >> 7;
                let things = toppings(&laid, 70, dice);
                roofs += 1;
                bare += usize::from(things.is_empty());
                for (thing, t) in &things {
                    found[(thing.seed % KINDS) as usize] += 1;
                    let at = t.translation.as_vec3();
                    let roof = laid.roof_at(at.x, at.z).expect("over the roof");
                    assert!(
                        (at.y - roof).abs() < 0.45,
                        "{look} {seed}: {} at {at}, the roof at {roof}",
                        thing.seed
                    );
                    for f in &laid.flues {
                        let off = (*f - at).with_y(0.0).length();
                        assert!(off > 0.6, "{look} {seed}: {} in a chimney", thing.seed);
                    }
                    for (other, q) in &things {
                        let apart = (q.translation - t.translation).length();
                        assert!(
                            q == t || apart > 1.0,
                            "{look} {seed}: {} on {}",
                            thing.seed,
                            other.seed
                        );
                    }
                }
                assert_eq!(things, toppings(&laid, 70, dice), "the same again");
            }
        }
        println!("{found:?}, {bare} of {roofs} roofs bare");
        assert!(found.iter().all(|&n| n > 0), "one never stands: {found:?}");
        assert!(bare * 3 < roofs, "{bare} of {roofs} roofs bare");
    }
}
