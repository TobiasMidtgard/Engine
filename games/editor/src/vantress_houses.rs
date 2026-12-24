//! Vantress's houses out of parts (`engine_kit::house`, look "oak"): how a raft's row is
//! built wall to wall, no two houses of it alike.
//!
//! `VANTRESS_HOUSES=models` builds the city of whole house models alone, as it was; so does a
//! machine that has not got the parts.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use engine::core::math::Vec3;
use engine_kit::house::{self, BALCONY, Fill, PARTY_LEFT, PARTY_RIGHT, SHOP};
use engine_kit::{Cover, KitPiece, Style};

use crate::vantress_eaves::Hook;

/// The height of a storey, meters.
const STOREY: f32 = 2.8;

/// A house merged out of parts: the piece that builds it and where its walls and roof are.
#[derive(Debug, Clone)]
pub struct Made {
    pub piece: KitPiece,
    pub plan: Arc<house::Plan>,
}

impl Made {
    pub fn new(piece: KitPiece) -> Made {
        let plan = Arc::new(house::plan(&piece, &house::traits(&piece.look)));
        Made { piece, plan }
    }

    /// Its width, its height to the ridge and its depth.
    pub fn size(&self) -> [f64; 3] {
        let [w, _, d] = self.piece.size;
        [w as f64, self.plan.ridge as f64, d as f64]
    }

    pub fn shop(&self) -> bool {
        self.piece.flags & SHOP != 0
    }

    /// Where along its front the window of its shop is, and where its doors are: the middle of
    /// each, from the middle of the house.
    pub fn shop_front(&self) -> (Option<f64>, Vec<f64>) {
        let bays = self.plan.bays.iter();
        let front = bays.filter(|b| b.spot.floor == 0 && b.out.z > 0.9);
        let mid = |b: &house::Bay| (b.low.x + b.across.x * 0.5) as f64;
        let of = |part: &str, b: &house::Bay| {
            let mut parts = self.plan.parts.iter();
            parts.any(|p| p.part == part && p.of == Some(b.spot))
        };
        let window = front.clone().find(|b| of("shop", b)).map(mid);
        // (A shop's own door is in the second of its two bays.)
        let doors = front.filter(|b| match self.plan.fill(b.spot) {
            Fill::Door => true,
            Fill::Shop => !of("shop", b),
            _ => false,
        });
        (window, doors.map(mid).collect())
    }

    /// Where a rain chain can hang from it, as `vantress_eaves` has it for the models: from
    /// either end of every gutter that no balcony hangs under.
    pub fn hooks(&self) -> Vec<Hook> {
        let mut ends: HashMap<u8, [(f32, Hook); 2]> = HashMap::new();
        for p in self.plan.parts.iter().filter(|p| p.part == "eaves") {
            let out = p.axes.z_axis;
            let (side, along, far) = if out.x.abs() > out.z.abs() {
                (u8::from(out.x < 0.0), p.at.z, (p.at.x + out.x * 0.52).abs())
            } else {
                (
                    2 + u8::from(out.z < 0.0),
                    p.at.x,
                    (p.at.z + out.z * 0.52).abs(),
                )
            };
            // (A quarter of a meter in from the end of the wall, clear of its windows.)
            let half = p.axes.x_axis.length() - 0.25;
            let hook = |e: f32| {
                let gap = Vec3::new(out.x, 0.0, out.z).length() * 0.5;
                (
                    e * along + half,
                    (side, along + e * half, far, p.at.y + 0.1, gap, 0.0),
                )
            };
            let run = ends.entry(side).or_insert([hook(-1.0), hook(1.0)]);
            for (best, e) in run.iter_mut().zip([-1.0, 1.0]) {
                if hook(e).0 > best.0 {
                    *best = hook(e);
                }
            }
        }
        let below = |h: &Hook| {
            self.plan.parts.iter().any(|p| {
                let along = if h.0 < 2 { p.at.z } else { p.at.x };
                matches!(p.part, "balcony" | "awning" | "hoist" | "sign")
                    && (along - h.1).abs() < 1.3
            })
        };
        let mut hooks: Vec<Hook> = ends.into_values().flatten().map(|(_, h)| h).collect();
        // (Nor under a gutter as low as a shed's: a barrel stands under it as it is.)
        hooks.retain(|h| h.3 > 1.9 && !below(h));
        hooks.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        hooks
    }
}

/// Whether the city is built of parts. (The tests plan it so on every machine: where a house
/// stands takes no files.)
pub fn there() -> bool {
    static THERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *THERE.get_or_init(|| {
        std::env::var("VANTRESS_HOUSES").as_deref() != Ok("models")
            && (cfg!(test) || Path::new("assets/fetched/city/house/oak.glb").is_file())
    })
}

/// How many storeys the houses of a ward have, the likelier numbers named more than once.
fn storeys(letter: u8) -> &'static [u32] {
    match letter {
        b'K' | b'T' => &[2, 3, 2, 3, 4, 2],
        b'W' | b'P' | b'Y' => &[1, 2, 1, 2, 1, 3, 1],
        b'F' => &[2, 1, 2, 3, 1],
        b'R' => &[2, 2, 1, 3, 2],
        _ => &[2, 3, 2, 1, 2, 3, 1, 2, 4],
    }
}

/// A house of `bays` bays each `bay` meters wide, `deep` at most from back to front. `roll`
/// gives a number for each question asked of it.
///
/// Every house that differs in anything is a mesh of its own, and a city has room for a hundred
/// of those, not for four hundred: so of each size there are two or three houses and no more,
/// a shop among them, and what a row is made of is which of them stand side by side.
pub fn pick(letter: u8, bays: u32, bay: f64, deep: f64, roll: impl Fn(u32) -> u32) -> KitPiece {
    let list = storeys(letter);
    let floors = list[roll(0) as usize % list.len()].min(bays + 1).min(4);
    let trade = match letter {
        b'K' | b'T' => 56,
        b'R' => 40,
        _ => 20,
    };
    let (kind, flags) = if bays > 2 && roll(1) % 100 < trade {
        (0, SHOP)
    } else if bays < 4 && floors > 1 && roll(2) % 100 < 45 {
        (1, BALCONY)
    } else {
        (2, 0)
    };
    // (Some are a room less deep than the rest: the street's back is as uneven as its roofs.)
    let depth = match (kind + bays + floors) % 3 {
        0 if deep > 7.0 => 5.6,
        _ if deep > 9.0 && bays > 2 => 9.0,
        _ => 7.0f64.min(deep) as f32,
    };
    // (Of the low ones, which there are most of, there are two of each.)
    let twin = if floors < 3 { roll(3) % 2 } else { 0 };
    KitPiece::new("house", Style::Lacquer)
        .cover(Cover::Slate)
        .look("oak")
        .sized([(bays as f64 * bay) as f32, floors as f32 * STOREY, depth])
        .seed(1 + kind + bays * 3 + floors * 17 + twin * 41)
        .flags(flags)
}

/// Splits a row of `bays` bays into houses of two to four, `roll` as in [`pick`].
pub fn split(bays: u32, roll: impl Fn(u32) -> u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut left = bays;
    while left > 0 {
        let n = match roll(out.len() as u32) % 100 {
            0..50 => 2,
            50..90 => 3,
            _ => 4,
        };
        // (Nothing is one bay wide.)
        let n = if left < n + 2 { left } else { n };
        out.push(n);
        left -= n;
    }
    out
}

/// Says which of a row's houses lean on their neighbours: `ends` are what lies past the
/// first and the last.
pub fn lean_together(row: &mut [Option<KitPiece>], ends: [bool; 2]) {
    let there: Vec<bool> = row.iter().map(Option::is_some).collect();
    for (k, house) in row.iter_mut().enumerate() {
        let Some(house) = house else { continue };
        let left = if k == 0 { ends[0] } else { there[k - 1] };
        let right = there.get(k + 1).copied().unwrap_or(ends[1]);
        if left {
            house.flags |= PARTY_LEFT;
        }
        if right {
            house.flags |= PARTY_RIGHT;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_built_up_from_end_to_end() {
        for bays in 2..=8 {
            for salt in 0..40u32 {
                let row = split(bays, |k| (salt * 7 + k).wrapping_mul(2_654_435_761) >> 5);
                assert_eq!(row.iter().sum::<u32>(), bays);
                assert!(row.iter().all(|n| (2..=5).contains(n)), "{row:?}");
            }
        }
    }

    #[test]
    fn neighbours_share_their_walls() {
        let house = || Some(KitPiece::new("house", Style::Lacquer));
        let mut row = vec![house(), house(), None, house()];
        lean_together(&mut row, [false, true]);
        let flags: Vec<u32> = row
            .iter()
            .map(|p| p.as_ref().map_or(0, |p| p.flags))
            .collect();
        assert_eq!(flags, [PARTY_RIGHT, PARTY_LEFT, 0, PARTY_RIGHT]);
    }
}
