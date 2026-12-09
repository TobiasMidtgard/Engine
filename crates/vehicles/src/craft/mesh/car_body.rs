//! A car body by its style: the road bodies are sculpted shells ([`super::car_sculpt`]), the
//! buggy an open tube frame with skins ([`super::car_buggy`]).

use super::parts::{Drawn, Paint};
use crate::craft::Params;

/// Style number of the buggy (`BODY_STYLES`).
const BUGGY: usize = 4;

pub fn draw(d: &mut Drawn, p: &Params, paint: Paint) {
    if p.choice("style") == BUGGY {
        super::car_buggy::draw(d, p, paint)
    } else {
        super::car_sculpt::draw(d, p, paint)
    }
}
