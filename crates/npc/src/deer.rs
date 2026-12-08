//! Red deer between the woods and the open: a herd lies up and feeds in cover by day, walks
//! out in file at dusk to open grass to feed through the night, and goes back to cover at
//! dawn; outside the rut the stags keep to bachelor groups of their own, away from the hinds.
//!
//! - Deer pick productive forest by day and pasture most in the dark (Godvik et al. 2009,
//!   Ecology 90; Norway); across five European populations 63 to 67% of GPS fixes are in
//!   forest, much less at night (Salvatori et al. 2022, Landsc. Ecol.); by day they pick denser
//!   cover, away from trails, and at night the reverse (Rempfler et al. 2025, Ecol. Evol. 15;
//!   the Alps; Coppes et al. 2017, PLoS ONE 12; the Black Forest). Hourly moves reach some
//!   600 m (Náhlik et al. 2009, Hungary); stags move some 300 to 365 m in two hours (Sibbald et
//!   al. 2011, Eur. J. Wildl. Res. 57; Cairngorms), and keep some 420 m from a busy path by
//!   day against 266 m at night.
//! - Activity peaks at dawn and dusk (Georgii 1981, Oecologia 49; Georgii & Schröder 1983,
//!   Oecologia 58), a little after civil twilight (Ensing et al. 2014, PLoS ONE 9).
//! - Hinds spend 80 to 90% of their time in groups with no stag over three; only 10 to 20% of
//!   grown stags keep with hinds outside the rut; stag groups run to a median of 7 in summer
//!   and 4 in winter (Clutton-Brock, Guinness & Albon 1982, Rum). The sexes keep apart most
//!   around calving and least in the rut (Bonenfant et al. 2004, Proc. R. Soc. B 271); the
//!   stags are pushed onto the rougher grazing (Clutton-Brock et al. 1987, J. Zool.).

/// The open ground a herd goes out to: looked for this far (m, rings) round its cover, no
/// more wooded than this (forest density, 0..1).
pub const FIELD_RINGS_M: [f64; 5] = [120.0, 220.0, 320.0, 440.0, 560.0];
pub const FIELD_LOOKS: usize = 12;
pub const OPEN_MAX: f32 = 0.2;
/// A field is worth this much less for every 100 m further (it goes to the nearest good one).
pub const FIELD_PER_100M: f32 = 0.12;
/// Stags keep their field this far (m) from any hinds'.
pub const STAGS_APART_M: f64 = 300.0;
/// Further than this (m) beyond its range from where it means to be, a herd walks there in
/// file, each this far (m) behind the one ahead.
pub const COMMUTE_M: f64 = 25.0;
pub const FILE_M: f64 = 3.2;

/// It keeps this round only where it knows woods within this far (m) of where it lives.
pub const WOODS_LOOK_M: f64 = 150.0;

/// Is it out in the open at this part of the day (dusk and night), or in cover (dawn, when it
/// walks back, and through the day)?
pub fn out(part: crate::wildlife::DayPart) -> bool {
    use crate::wildlife::DayPart as D;
    matches!(part, D::Dusk | D::Night)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wildlife::DayPart as D;

    #[test]
    fn out_from_dusk_and_back_in_cover_from_dawn() {
        assert!(out(D::Dusk) && out(D::Night));
        assert!(!out(D::Dawn) && !out(D::Morning) && !out(D::Midday) && !out(D::Afternoon));
    }
}
