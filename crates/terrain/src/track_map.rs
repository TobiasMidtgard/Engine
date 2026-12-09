//! The hand-made ground's roads as a map around the camera, so the shader can lay a road's
//! surface out across it: wheel ruts, the crown between them, loose stones along the sides.
//!
//! An overlay's tracks ([`PlanetTerrain::with_overlay_tracks`]) answer, at a point, the nearest
//! road's signed distance from its center line and its half width. Vertices are too far apart
//! for a rut a hand wide and the paint map's 2 m texels further still, so this map holds
//! them every [`TRACK_TEXEL_M`] over a window around the camera, baked on worker threads and
//! baked again as the camera moves on (the renderer keeps it in a layer of the paint map's
//! texture). A signed distance interpolates exactly between texels on a straight road, so
//! the ruts stay sharp at a few centimeters.
//!
//! [`PlanetTerrain::with_overlay_tracks`]: crate::PlanetTerrain::with_overlay_tracks

use crate::shape::OverlayTracksFn;

/// Size of a texel, meters.
pub const TRACK_TEXEL_M: f64 = 0.25;

/// Distances across a road the map holds, meters either side of the center line (encoded in
/// 16 bits: 2 mm steps).
pub const TRACK_ACROSS_RANGE_M: f64 = 64.0;

/// The roads of a square of hand-made ground in the overlay's frame (x east, z south).
#[derive(Debug, Clone, PartialEq)]
pub struct TrackMap {
    /// Overlay-frame `(x, z)` of texel (0, 0)'s center, meters.
    pub min: [f64; 2],
    pub texel_m: f64,
    /// Texels per side.
    pub size: u32,
    /// Per texel, row by row (rows along +z): the signed distance across the road (high and
    /// low byte of `(across + 64 m) · 512`), the half width (8 a meter) and 255 on a road's
    /// ground (0 where no road is near).
    pub texels: Vec<[u8; 4]>,
}

/// One texel of [`TrackMap::texels`].
pub fn encode_track(across_m: f32, half_width_m: f32) -> [u8; 4] {
    let a = ((across_m as f64 + TRACK_ACROSS_RANGE_M) * 512.0)
        .round()
        .clamp(0.0, 65535.0) as u16;
    let w = (half_width_m * 8.0).round().clamp(0.0, 255.0) as u8;
    [(a >> 8) as u8, (a & 255) as u8, w, 255]
}

/// The signed distance and half width a texel holds, `None` off the roads.
pub fn decode_track(t: [u8; 4]) -> Option<(f32, f32)> {
    (t[3] > 127).then(|| {
        let a = ((t[0] as u32) << 8 | t[1] as u32) as f64 / 512.0 - TRACK_ACROSS_RANGE_M;
        (a as f32, t[2] as f32 / 8.0)
    })
}

impl TrackMap {
    /// Bake `tracks` over a square of `size` texels of `texel_m` centered on overlay-frame
    /// `center`, on half the cores.
    pub fn bake(tracks: &OverlayTracksFn, center: [f64; 2], size: u32, texel_m: f64) -> Self {
        let size = size.max(1);
        let half = (size as f64 - 1.0) * 0.5 * texel_m;
        // Whole texels from the overlay's origin, so the grid stays put as the window moves
        // (texels baked again land where they were).
        let snap = |c: f64| ((c - half) / texel_m).round() * texel_m;
        let min = [snap(center[0]), snap(center[1])];
        let n = size as usize;
        let mut texels = vec![[0u8; 4]; n * n];
        let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1));
        // Blocks of 8×8 texels (2 m) whose corners and middle are all off the roads hold no
        // road: a road's ground with its margin is wider than a block.
        const BLOCK: usize = 8;
        let rows_per = n.div_ceil(threads).div_ceil(BLOCK) * BLOCK;
        std::thread::scope(|scope| {
            for (k, chunk) in texels.chunks_mut(rows_per * n).enumerate() {
                let f = &tracks.0;
                scope.spawn(move || {
                    let row0 = k * rows_per;
                    let rows = chunk.len() / n;
                    let at = |i: usize, j: usize| {
                        f(
                            min[0] + i as f64 * texel_m,
                            min[1] + (row0 + j) as f64 * texel_m,
                        )
                    };
                    for bj in (0..rows).step_by(BLOCK) {
                        for bi in (0..n).step_by(BLOCK) {
                            let (j1, i1) = ((bj + BLOCK).min(rows) - 1, (bi + BLOCK).min(n) - 1);
                            let empty = [
                                (bi, bj),
                                (i1, bj),
                                (bi, j1),
                                (i1, j1),
                                ((bi + i1) / 2, (bj + j1) / 2),
                            ]
                            .iter()
                            .all(|&(i, j)| at(i, j).is_none());
                            if empty {
                                continue;
                            }
                            for j in bj..=j1 {
                                for i in bi..=i1 {
                                    if let Some(t) = at(i, j) {
                                        chunk[j * n + i] = encode_track(t.across_m, t.half_width_m);
                                    }
                                }
                            }
                        }
                    }
                });
            }
        });
        Self {
            min,
            texel_m,
            size,
            texels,
        }
    }

    /// Overlay-frame `(x, z)` of the window's middle.
    pub fn center(&self) -> [f64; 2] {
        let half = (self.size as f64 - 1.0) * 0.5 * self.texel_m;
        [self.min[0] + half, self.min[1] + half]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::OverlayTrack;
    use std::sync::Arc;

    #[test]
    fn a_road_bakes_its_distance_across() {
        // A road 6 m wide along x = 3, its ground reaching 4 m past each edge.
        let tracks = OverlayTracksFn(Arc::new(|x: f64, _z: f64| {
            let across = (x - 3.0) as f32;
            (across.abs() < 7.0).then_some(OverlayTrack {
                across_m: across,
                half_width_m: 3.0,
            })
        }));
        let map = TrackMap::bake(&tracks, [0.0, 0.0], 128, TRACK_TEXEL_M);
        let n = map.size as usize;
        let mut on = 0;
        for j in 0..n {
            for i in 0..n {
                let x = map.min[0] + i as f64 * map.texel_m;
                let got = decode_track(map.texels[j * n + i]);
                if (x - 3.0).abs() < 7.0 - 1e-9 {
                    let (a, w) = got.expect("on the road's ground");
                    assert!((a as f64 - (x - 3.0)).abs() < 0.002, "{a} at x {x}");
                    assert_eq!(w, 3.0);
                    on += 1;
                } else {
                    assert!(got.is_none(), "off the road at x {x}");
                }
            }
        }
        assert!(on > 0);
        // The window is centered where asked, on whole texels.
        let c = map.center();
        assert!(c[0].abs() <= map.texel_m && c[1].abs() <= map.texel_m);
    }

    #[test]
    fn texels_round_trip() {
        for a in [-63.9f32, -1.234, 0.0, 0.5, 12.25, 63.9] {
            let (b, w) = decode_track(encode_track(a, 2.5)).unwrap();
            assert!((a - b).abs() < 0.001, "{a} {b}");
            assert_eq!(w, 2.5);
        }
        assert!(decode_track([0; 4]).is_none());
    }
}
