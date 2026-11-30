//! The colour and brightness of glowing soot by temperature, as a table the flame shader reads.
//!
//! A flame is yellow because the soot in it glows as a black body does: the colour comes from
//! Planck's law seen through the eye's three responses. The table holds, for each
//! temperature, that colour with its brightest channel at 1 (linear sRGB, in RGB) and how
//! bright soot that hot is next to soot at 1500 K (in A).

/// Coldest temperature in the table, K.
pub const LUT_MIN_K: f32 = 500.0;
/// Hottest temperature in the table, K.
pub const LUT_MAX_K: f32 = 3000.0;
/// Entries in the table.
pub const LUT_SIZE: usize = 256;

/// The white the eye has settled on beside a fire, K: a camera balanced for daylight shows
/// every flame deep orange, one balanced for the fire itself shows it white. Between the two,
/// flames come out orange at their edges and pale gold at their hearts, as they look at dusk.
const ADAPTED_WHITE_K: f64 = 3200.0;

/// One lobe of the fits below: a bell with a different width either side of its peak.
fn lobe(nm: f64, peak: f64, below: f64, above: f64) -> f64 {
    let t = (nm - peak) / if nm < peak { below } else { above };
    (-0.5 * t * t).exp()
}

/// The CIE 1931 2° observer's responses at a wavelength (nm), by the multi-lobe fit of Wyman,
/// Sloan and Shirley, "Simple Analytic Approximations to the CIE XYZ Color Matching
/// Functions", JCGT 2013.
fn observer(nm: f64) -> [f64; 3] {
    [
        1.056 * lobe(nm, 599.8, 37.9, 31.0) + 0.362 * lobe(nm, 442.0, 16.0, 26.7)
            - 0.065 * lobe(nm, 501.1, 20.4, 26.2),
        0.821 * lobe(nm, 568.8, 46.9, 40.5) + 0.286 * lobe(nm, 530.9, 16.3, 31.1),
        1.217 * lobe(nm, 437.0, 11.8, 36.0) + 0.681 * lobe(nm, 459.0, 26.0, 13.8),
    ]
}

/// Linear sRGB of a black body at `kelvin`, in arbitrary units (channels may be negative: a
/// cool body's red lies outside sRGB).
fn planck_rgb(kelvin: f64) -> [f64; 3] {
    // Second radiation constant, nm K.
    const C2: f64 = 1.438_776_877e7;
    let mut xyz = [0.0f64; 3];
    let mut nm = 380.0;
    while nm <= 780.0 {
        // Planck's law by wavelength, less its constant factor; the exponent is shifted by
        // its value at 780 nm so cool bodies don't underflow to nothing.
        let x = C2 / (nm * kelvin);
        let shift = C2 / (780.0 * kelvin);
        let radiance = (nm / 780.0).powi(-5) * (shift - x).exp() / (1.0 - (-x).exp());
        let o = observer(nm);
        for k in 0..3 {
            xyz[k] += radiance * o[k];
        }
        nm += 5.0;
    }
    let [x, y, z] = xyz;
    [
        3.2406 * x - 1.5372 * y - 0.4986 * z,
        -0.9689 * x + 1.8758 * y + 0.0415 * z,
        0.0557 * x - 0.2040 * y + 1.0570 * z,
    ]
}

/// The colour of soot glowing at `kelvin` to an eye settled beside the fire: linear sRGB with
/// its brightest channel at 1.
pub fn glow_color(kelvin: f32) -> [f32; 3] {
    let c = planck_rgb(kelvin as f64);
    let w = planck_rgb(ADAPTED_WHITE_K);
    // The white's own brightness cancels in the normalization below.
    let mut out = [0.0f64; 3];
    for k in 0..3 {
        out[k] = (c[k] / w[k]).max(0.0);
    }
    let peak = out[0].max(out[1]).max(out[2]).max(1e-12);
    out.map(|v| (v / peak) as f32)
}

/// How bright soot at `kelvin` glows next to soot at 1500 K. The eye's response to a black
/// body climbs a hundred-thousand-fold from 1000 K to 2000 K; a picture can't hold that, so
/// this climbs as the fifth power with a soft shoulder (fifteen-fold over that range), and
/// starts from nothing at the Draper point, where things begin to glow.
pub fn glow_strength(kelvin: f32) -> f32 {
    let onset = ((kelvin - 700.0) / 250.0).clamp(0.0, 1.0);
    let onset = onset * onset * (3.0 - 2.0 * onset);
    let p = (kelvin / 1500.0).powi(5);
    onset * p * 1.3 / (1.0 + 0.3 * p)
}

/// The table: [`LUT_SIZE`] RGBA entries from [`LUT_MIN_K`] to [`LUT_MAX_K`].
pub fn glow_table() -> Vec<[f32; 4]> {
    (0..LUT_SIZE)
        .map(|i| {
            let k = LUT_MIN_K + (LUT_MAX_K - LUT_MIN_K) * i as f32 / (LUT_SIZE - 1) as f32;
            let c = glow_color(k);
            [c[0], c[1], c[2], glow_strength(k)]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embers_are_red_and_hearts_are_gold() {
        let [r, g, b] = glow_color(900.0);
        assert!(r > 0.99 && g < 0.2 && b < 0.02, "900 K: {r} {g} {b}");
        let [r, g, b] = glow_color(1400.0);
        assert!(
            r > 0.99 && (0.2..0.55).contains(&g) && b < 0.1,
            "1400 K: {r} {g} {b}"
        );
        let [r, g, b] = glow_color(2100.0);
        assert!(
            r > 0.99 && (0.5..0.9).contains(&g) && b < 0.45,
            "2100 K: {r} {g} {b}"
        );
        // At the white the eye settled on, white.
        let [r, g, b] = glow_color(ADAPTED_WHITE_K as f32);
        assert!((r - 1.0).abs() < 1e-3 && (g - 1.0).abs() < 1e-3 && (b - 1.0).abs() < 1e-3);
    }

    #[test]
    fn hotter_soot_is_brighter_and_yellower() {
        let t = glow_table();
        assert_eq!(t.len(), LUT_SIZE);
        for w in t.windows(2) {
            assert!(
                w[1][3] >= w[0][3],
                "strength falls: {:?} then {:?}",
                w[0],
                w[1]
            );
            assert!(
                w[1][1] >= w[0][1] - 1e-4,
                "green falls: {:?} then {:?}",
                w[0],
                w[1]
            );
        }
        assert_eq!(glow_strength(650.0), 0.0);
        assert!((glow_strength(1500.0) - 1.0).abs() < 1e-3);
        assert!(glow_strength(1000.0) < 0.2 && glow_strength(2000.0) > 2.2);
    }
}
