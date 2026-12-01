//! Drawn parts (placeholder while the detailed meshes are written).

use engine_core::prelude::*;

use super::CraftDesign;
use super::resolve::Placed;

/// Spawn the drawn parts of a craft under `body`.
pub fn spawn_visuals(
    _commands: &mut Commands,
    _body: Entity,
    _design: &CraftDesign,
    _placed: &[Placed],
) {
}
