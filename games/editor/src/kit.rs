//! The building kit in the editor: the palette, the grid, and placed pieces as scene
//! documents. The pieces themselves (their meshes, materials and colliders, laid stone by
//! stone and tile by tile) are `engine_kit`'s: a placed piece is a root with an
//! `engine_kit::KitPiece`, which the kit's plugin builds in the editor and in games alike, so
//! a town file keeps only what each piece is.
//!
//! The grid follows modular kit practice (Skyrim's and Fallout 4's kits, where every footprint
//! is a multiple of the smallest and pieces snap at half of it; Ian London's modular rules: a
//! square footprint, the origin at the footprint's middle, separate corner pieces): one cell is
//! [`CELL`] meters square, one storey [`LEVEL`] meters high. Floors, roofs and stairs fill a
//! cell, walls, gables, fences and chimneys stand on a cell edge, corner posts on a cell corner,
//! and furniture and props go anywhere on a quarter-meter grid.
//!
//! Pieces that people use carry an `engine_world::UseSpot` (a bed to sleep in, a stall to sell
//! at, a field to hoe), door and window walls carry an `engine_world::Portal`, so the game's
//! people find them the way `games/rpg` expects (see `town`).

use engine::core::scene::EntityDoc;
use engine::prelude::*;
use engine::render::LampFlicker;
use engine::world::{PortalKind, SpotKind, UseSpot};
use engine_kit::KitPiece;
use engine_water::{WaterBed, WaterBody};
use serde_json::{Map, Value};

pub use engine_kit::catalog::{GROUPS, PieceInfo as Piece, kinds, spans};
pub use engine_kit::{CATALOG as PIECES, Cover, Mat, Snap, Style, material};

/// One grid cell, meters.
pub const CELL: f64 = 4.0;
/// One storey, meters.
pub const LEVEL: f64 = 3.0;
/// Free pieces move on this grid unless Shift is held, meters.
pub const FINE: f64 = 0.25;

pub fn find(key: &str) -> Option<&'static Piece> {
    engine_kit::catalog::find(key)
}

/// The name a placed piece gets ("Wall (stone)"; timber has no suffix).
pub fn name(piece: &Piece, style: Style) -> String {
    if piece.styled {
        format!("{}{}", piece.label, style.suffix())
    } else {
        piece.label.to_string()
    }
}

/// The piece a placed entity's name says it is, and its style.
pub fn from_name(name: &str) -> Option<(&'static Piece, Style)> {
    for style in Style::ALL {
        let suffix = style.suffix();
        if suffix.is_empty() {
            continue;
        }
        if let Some(base) = name.strip_suffix(suffix) {
            return PIECES
                .iter()
                .find(|p| p.styled && p.label == base)
                .map(|p| (p, style));
        }
    }
    PIECES
        .iter()
        .find(|p| p.label == name)
        .map(|p| (p, Style::Timber))
}

/// Grid pieces that make or join a building (walls, floors, roofs, battlements on a wall).
pub fn joins_building(piece: &Piece) -> bool {
    piece.snap != Snap::Free
        && matches!(
            piece.group,
            engine_kit::catalog::WALLS | engine_kit::catalog::ROOFS | engine_kit::catalog::CASTLE
        )
}

/// Grid pieces of yards (paving, fields, fences).
pub fn joins_yard(piece: &Piece) -> bool {
    piece.snap != Snap::Free && piece.group == engine_kit::catalog::YARD
}

/// The roof covering a new piece gets: shingles for wells and woodpiles, the style's own
/// otherwise.
pub fn default_cover(key: &str, style: Style) -> Cover {
    match key {
        "well" | "woodpile" if style != Style::Lacquer => Cover::Shingle,
        "cone" | "tower" | "gatehouse" if style != Style::Lacquer => Cover::Slate,
        _ => style.cover(),
    }
}

/// The use spot a piece carries: kind, the animation played there and its hours.
pub fn spot(key: &str) -> Option<UseSpot> {
    let (kind, action, hours) = match key {
        "bed" => (SpotKind::Bed, "sleep", [0.0, 0.0]),
        "chair" | "bench" | "throne" => (SpotKind::Chair, "sit", [0.0, 0.0]),
        "hearth" => (SpotKind::Hearth, "cook", [0.0, 0.0]),
        "workbench" => (SpotKind::Workbench, "work", [7.0, 18.0]),
        "anvil" => (SpotKind::Anvil, "hammer", [7.0, 18.0]),
        "stall" => (SpotKind::Stall, "sell", [8.0, 18.0]),
        "counter" => (SpotKind::Counter, "serve", [8.0, 22.0]),
        "well" => (SpotKind::Lean, "lean", [0.0, 0.0]),
        "altar" => (SpotKind::Altar, "pray", [0.0, 0.0]),
        "brazier" => (SpotKind::Post, "watch", [0.0, 0.0]),
        "plot" => (SpotKind::Field, "hoe", [6.0, 18.0]),
        _ => return None,
    };
    Some(UseSpot {
        kind,
        owner: String::new(),
        hours,
        action: action.into(),
        room: String::new(),
    })
}

// ------------------------------------------------------------------------------ snapping

/// A snapped place in a building's (or the world's) frame: position and turn about Y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snapped {
    pub at: DVec3,
    pub yaw: f64,
}

/// Snap a point `p` (in the frame) for a piece. `turns` quarter turns (edges: half turns flip
/// the side the piece faces), `level` storeys up for grid pieces; free pieces keep `p.y`
/// and move on the [`FINE`] grid unless `exact`.
pub fn snap(snap: Snap, p: DVec3, turns: u8, level: i32, exact: bool) -> Snapped {
    use std::f64::consts::FRAC_PI_2;
    let y = level as f64 * LEVEL;
    let (u, v) = (p.x / CELL, p.z / CELL);
    let mid = |t: f64| (t.floor() + 0.5) * CELL;
    let quarter = turns as f64 * FRAC_PI_2;
    match snap {
        Snap::Cell => Snapped {
            at: DVec3::new(mid(u), y, mid(v)),
            yaw: quarter,
        },
        Snap::Corner => Snapped {
            at: DVec3::new(u.round() * CELL, y, v.round() * CELL),
            yaw: 0.0,
        },
        Snap::Edge => {
            let half = (turns % 2) as f64 * std::f64::consts::PI;
            let dx = (u - u.round()).abs();
            let dz = (v - v.round()).abs();
            if dx < dz {
                // On a line of constant x: the wall runs along Z.
                Snapped {
                    at: DVec3::new(u.round() * CELL, y, mid(v)),
                    yaw: FRAC_PI_2 + half,
                }
            } else {
                Snapped {
                    at: DVec3::new(mid(u), y, v.round() * CELL),
                    yaw: half,
                }
            }
        }
        Snap::Free => {
            let at = if exact {
                p
            } else {
                DVec3::new(
                    (p.x / FINE).round() * FINE,
                    p.y,
                    (p.z / FINE).round() * FINE,
                )
            };
            Snapped { at, yaw: quarter }
        }
    }
}

/// The cell a frame point is in.
pub fn cell_of(p: DVec3) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.z / CELL).floor() as i32)
}

/// The storey a frame height is on (a hit on top of a wall counts as the storey above).
pub fn level_of(y: f64) -> i32 {
    ((y + 0.35) / LEVEL).floor() as i32
}

/// The two cells beside an edge piece at `at` turned `yaw` (its front, +Z, first).
pub fn edge_cells(at: DVec3, yaw: f64) -> [(i32, i32); 2] {
    let normal = DVec3::new(yaw.sin(), 0.0, yaw.cos());
    let probe = |side: f64| cell_of(at + normal * side * CELL * 0.5);
    [probe(1.0), probe(-1.0)]
}

/// The two ends of an edge piece.
pub fn edge_ends(at: DVec3, yaw: f64) -> [DVec3; 2] {
    let along = DVec3::new(yaw.cos(), 0.0, -yaw.sin());
    [at - along * CELL * 0.5, at + along * CELL * 0.5]
}

/// Grid cells merged into as few rectangles as a greedy sweep finds: (x0, z0, x1, z1), ends
/// inclusive. Used for a building's room boxes.
pub fn rectangles(cells: &[(i32, i32)]) -> Vec<(i32, i32, i32, i32)> {
    let mut left: std::collections::BTreeSet<(i32, i32)> =
        cells.iter().map(|&(x, z)| (z, x)).collect();
    let mut out = Vec::new();
    while let Some(&(z0, x0)) = left.iter().next() {
        let mut x1 = x0;
        while left.contains(&(z0, x1 + 1)) {
            x1 += 1;
        }
        let mut z1 = z0;
        while (x0..=x1).all(|x| left.contains(&(z1 + 1, x))) {
            z1 += 1;
        }
        for z in z0..=z1 {
            for x in x0..=x1 {
                left.remove(&(z, x));
            }
        }
        out.push((x0, z0, x1, z1));
    }
    out
}

// ------------------------------------------------------------------------- loose meshes

/// One mesh of something drawn from the engine's shapes (roads and streams).
#[derive(Debug, Clone)]
pub struct Part {
    pub name: &'static str,
    pub shape: Shape,
    pub mat: Mat,
    pub at: Vec3,
    pub rot: Quat,
    /// Gets a fixed box collider.
    pub solid: bool,
}

/// The surface (engine_world's SurfaceMaterials name) a material is, for friction, footsteps,
/// fire and destruction.
pub fn surface(m: Mat) -> &'static str {
    m.surface()
}

// ------------------------------------------------------------------- lights, doors, water

/// The light a piece gives, in its frame: where, color, lumens, range, and how it wavers.
pub fn light(key: &str) -> Option<(Vec3, PointLight, LampFlicker)> {
    let (at, color, lm, range, flicker) = match key {
        "hearth" => (
            Vec3::new(0.0, 0.6, 0.05),
            [1.0, 0.55, 0.25],
            1400.0,
            9.0,
            LampFlicker::hearth(),
        ),
        "lamp" => (
            Vec3::new(0.42, 2.62, 0.0),
            [1.0, 0.72, 0.42],
            900.0,
            14.0,
            LampFlicker::lantern(),
        ),
        "lantern" => (
            Vec3::new(0.7, 2.6, 0.0),
            [1.0, 0.62, 0.3],
            700.0,
            11.0,
            LampFlicker::lantern(),
        ),
        "altar" => (
            Vec3::new(0.0, 1.35, -0.1),
            [1.0, 0.7, 0.4],
            160.0,
            5.0,
            LampFlicker::candle(),
        ),
        "chandelier" => (
            Vec3::new(0.0, 2.1, 0.0),
            [1.0, 0.68, 0.38],
            1100.0,
            10.0,
            LampFlicker::candle(),
        ),
        "candle_stand" => (
            Vec3::new(0.0, 1.75, 0.0),
            [1.0, 0.68, 0.38],
            320.0,
            6.0,
            LampFlicker::candle(),
        ),
        "brazier" => (
            Vec3::new(0.0, 1.35, 0.0),
            [1.0, 0.5, 0.22],
            1600.0,
            12.0,
            LampFlicker::torch(),
        ),
        _ => return None,
    };
    Some((
        at,
        PointLight {
            color,
            intensity_lm: lm,
            range,
            radius: 0.08,
        },
        flicker,
    ))
}

/// The opening of a wall piece in a style: kind, middle and half size, in its frame, and how
/// much a window's glass dims what passes.
pub fn opening(key: &str, style: Style) -> Option<(PortalKind, Vec3, Vec2, f32)> {
    let o = engine_kit::pieces::walls::opening(key, style, LEVEL as f32)?;
    let mid = Vec3::new(o.x, (o.low + o.high) * 0.5, 0.0);
    let half = Vec2::new(o.w * 0.5, (o.high - o.low) * 0.5);
    Some(match key {
        "window" => (PortalKind::Window, mid, half, 0.8),
        "shop" => (PortalKind::Window, mid, half, 0.0),
        "arch" => (PortalKind::Opening, mid, half, 0.0),
        _ => (PortalKind::Door, mid, half, 0.0),
    })
}

/// The real water a piece holds, in its frame: where its still surface is, and the body.
pub fn water(key: &str) -> Option<(Vec3, WaterBody)> {
    match key {
        "pond" => {
            let mut body = WaterBody::lake(3.45).with_bed(WaterBed::Bowl {
                depth_m: 1.1,
                shore_m: 1.2,
            });
            body.interactive = false;
            Some((Vec3::new(0.0, 0.1, 0.0), body))
        }
        _ => None,
    }
}

fn to_value(v: &impl Serialize) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

fn entity_doc(name: &str, transform: Transform) -> EntityDoc {
    let mut components = Map::new();
    components.insert("Transform".into(), to_value(&transform));
    EntityDoc {
        name: Some(name.into()),
        components,
        children: Vec::new(),
    }
}

/// A new piece of `key` in `style` on storey `level`, with the cover it gets by default.
pub fn piece(key: &str, style: Style, level: i32) -> KitPiece {
    KitPiece::new(key, style)
        .cover(default_cover(key, style))
        .level(level)
}

/// A spanning piece ([`spans`]: a bridge, a walk on piles, a ferry, a rope line) run from `a`
/// to `b`: the piece at that length, and where its middle stands, turned to lie along the
/// run. It lies level at the first end's height; a rope line climbs or drops to the second.
/// `None` when the two are closer than the piece can be made.
pub fn span(piece: KitPiece, a: DVec3, b: DVec3) -> Option<(KitPiece, Transform)> {
    use engine_kit::catalog::{span_min, span_size};
    let d = DVec3::new(b.x - a.x, 0.0, b.z - a.z);
    let len = d.length();
    if len < span_min(&piece.piece) as f64 {
        return None;
    }
    // A gutter is drawn from the end its water runs to, and hangs from the first click.
    if piece.piece == "rain_gutter" {
        let back = d.z.atan2(-d.x);
        let size = span_size(&piece.piece, len as f32, 0.0);
        let at = Transform::from_translation(a).with_rotation(Quat::from_rotation_y(back as f32));
        return Some((piece.sized(size), at));
    }
    // A piece's length runs along its x.
    let yaw = (-d.z).atan2(d.x);
    let mid = DVec3::new((a.x + b.x) * 0.5, a.y, (a.z + b.z) * 0.5);
    let size = span_size(&piece.piece, len as f32, (b.y - a.y) as f32);
    let at = Transform::from_translation(mid).with_rotation(Quat::from_rotation_y(yaw as f32));
    Some((piece.sized(size), at))
}

/// A placed piece as a scene document: the root (named, with its `KitPiece` and use spot) at
/// `transform`, with a light, water and a portal as children where it has them. The kit's
/// plugin builds its meshes and colliders.
pub fn doc(piece: &KitPiece, transform: Transform) -> EntityDoc {
    let key = piece.piece.as_str();
    let label = find(key).map_or_else(|| key.to_string(), |p| name(p, piece.style));
    let mut root = entity_doc(&label, transform);
    root.components.insert("KitPiece".into(), to_value(piece));
    if let Some(spot) = spot(key) {
        root.components.insert("UseSpot".into(), to_value(&spot));
    }
    if let Some((at, lamp, flicker)) = light(key) {
        let mut d = entity_doc("Light", Transform::from_translation(at.as_dvec3()));
        d.components.insert("PointLight".into(), to_value(&lamp));
        d.components
            .insert("LampFlicker".into(), to_value(&flicker));
        root.children.push(d);
    }
    if let Some((at, body)) = water(key) {
        let mut d = entity_doc("Pond water", Transform::from_translation(at.as_dvec3()));
        d.components.insert("WaterBody".into(), to_value(&body));
        root.children.push(d);
    }
    if let Some((kind, at, half, glass)) = opening(key, piece.style) {
        let mut d = entity_doc(
            match kind {
                PortalKind::Door => "Doorway",
                PortalKind::Opening => "Archway",
                _ => "Window opening",
            },
            Transform::from_translation(at.as_dvec3()),
        );
        d.components.insert(
            "Portal".into(),
            to_value(&engine::world::Portal {
                kind,
                half_size: half,
                glass,
                ..Default::default()
            }),
        );
        root.children.push(d);
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_runs_from_the_first_click_to_the_second() {
        let bridge = || piece("pile_bridge", Style::Lacquer, 0);
        // East: no turn, its middle between the two, level at the first end's height.
        let (p, t) = span(
            bridge(),
            DVec3::new(2.0, 0.6, 1.0),
            DVec3::new(14.0, 0.0, 1.0),
        )
        .expect("12 m is long enough");
        assert_eq!(p.size[0], 12.0);
        assert!(p.size[1] > 1.0, "a 12 m pile bridge humps over a meter");
        assert!((t.translation - DVec3::new(8.0, 0.6, 1.0)).length() < 1e-9);
        let along = t.rotation * Vec3::X;
        assert!((along - Vec3::X).length() < 1e-5);
        // North (toward -z): the piece's length turned to run there.
        let (_, t) = span(bridge(), DVec3::ZERO, DVec3::new(0.0, 0.0, -9.0)).expect("9 m");
        let along = t.rotation * Vec3::X;
        assert!((along - Vec3::NEG_Z).length() < 1e-5, "{along:?}");
        // Too close: nothing.
        assert!(span(bridge(), DVec3::ZERO, DVec3::new(0.5, 0.0, 0.5)).is_none());
        assert!(
            span(
                piece("ferry", Style::Lacquer, 0),
                DVec3::ZERO,
                DVec3::X * 5.0
            )
            .is_none()
        );
        // A rope line's far end is as high as the second click.
        let line = piece("line", Style::Lacquer, 0).flags(3);
        let (p, t) =
            span(line, DVec3::new(0.0, 20.0, 0.0), DVec3::new(30.0, 8.0, 0.0)).expect("30 m");
        assert_eq!((p.size[0], p.size[2], p.flags), (30.0, -12.0, 3));
        assert_eq!(t.translation.y, 20.0);
        // So is a roof plank's: from an eave up to the next roof, as wide as it comes.
        let plank = piece("roof_plank", Style::Lacquer, 0);
        let wide = plank.size()[1];
        let (p, t) =
            span(plank, DVec3::new(0.0, 7.0, 0.0), DVec3::new(0.0, 8.5, 4.0)).expect("4 m");
        assert_eq!(p.size, [4.0, wide, 1.5]);
        assert_eq!(t.translation.y, 7.0);
    }

    #[test]
    fn every_piece_has_a_unique_name_that_reads_back() {
        let mut names = std::collections::HashSet::new();
        for p in PIECES {
            assert!(names.insert(p.label), "two pieces named {}", p.label);
            for style in Style::ALL {
                let (back, s) = from_name(&name(p, style)).expect("name reads back");
                assert_eq!(back.key, p.key);
                assert_eq!(s, if p.styled { style } else { Style::Timber });
            }
        }
    }

    #[test]
    fn a_piece_doc_carries_its_kit_piece_spot_light_and_portal() {
        let d = doc(&piece("door", Style::Stone, 0), Transform::IDENTITY);
        assert_eq!(d.name.as_deref(), Some("Door wall (stone)"));
        let k: KitPiece = serde_json::from_value(d.components["KitPiece"].clone()).unwrap();
        assert_eq!(k.piece, "door");
        assert!(
            d.children
                .iter()
                .any(|c| c.components.contains_key("Portal"))
        );
        let lamp = doc(&piece("lantern", Style::Lacquer, 0), Transform::IDENTITY);
        assert!(
            lamp.children
                .iter()
                .any(|c| c.components.contains_key("PointLight"))
        );
        let bed = doc(&piece("bed", Style::Timber, 0), Transform::IDENTITY);
        assert!(bed.components.contains_key("UseSpot"));
    }

    #[test]
    fn walls_snap_to_the_nearest_cell_edge() {
        // Near the line x = 4 between z 0 and 4: a wall along Z.
        let s = snap(Snap::Edge, DVec3::new(4.3, 0.0, 1.0), 0, 0, false);
        assert_eq!(s.at, DVec3::new(4.0, 0.0, 2.0));
        assert!((s.yaw - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        // Near the line z = 0: a wall along X, one storey up.
        let s = snap(Snap::Edge, DVec3::new(5.0, 0.0, 0.4), 0, 1, false);
        assert_eq!(s.at, DVec3::new(6.0, 3.0, 0.0));
        assert_eq!(s.yaw, 0.0);
        // Its ends are the cell corners; its sides the cells either side.
        let [a, b] = edge_ends(s.at, s.yaw);
        assert!((a - DVec3::new(4.0, 3.0, 0.0)).length() < 1e-9, "{a}");
        assert!((b - DVec3::new(8.0, 3.0, 0.0)).length() < 1e-9, "{b}");
        assert_eq!(edge_cells(s.at, s.yaw), [(1, 0), (1, -1)]);
        // Cells and corners.
        let c = snap(Snap::Cell, DVec3::new(-0.5, 0.0, 9.0), 0, 0, false);
        assert_eq!(c.at, DVec3::new(-2.0, 0.0, 10.0));
        let k = snap(Snap::Corner, DVec3::new(5.1, 0.0, 2.2), 0, 0, false);
        assert_eq!(k.at, DVec3::new(4.0, 0.0, 4.0));
        // Free pieces keep their height and move on the fine grid.
        let f = snap(Snap::Free, DVec3::new(1.13, 0.4, 2.61), 1, 0, false);
        assert_eq!(f.at, DVec3::new(1.25, 0.4, 2.5));
    }

    #[test]
    fn cells_merge_into_few_rectangles() {
        // An L of five cells: a 3x1 row and a 2-cell leg.
        let cells = [(0, 0), (1, 0), (2, 0), (0, 1), (0, 2)];
        let r = rectangles(&cells);
        let covered: usize = r
            .iter()
            .map(|(x0, z0, x1, z1)| ((x1 - x0 + 1) * (z1 - z0 + 1)) as usize)
            .sum();
        assert_eq!(covered, 5);
        assert_eq!(r.len(), 2, "{r:?}");
        assert_eq!(rectangles(&[(0, 0), (1, 0), (0, 1), (1, 1)]).len(), 1);
    }

    #[test]
    fn hit_heights_pick_the_storey() {
        assert_eq!(level_of(0.0), 0);
        assert_eq!(level_of(2.9), 1, "the top of a wall is the next storey");
        assert_eq!(level_of(1.5), 0);
        assert_eq!(level_of(3.1), 1);
    }

    #[test]
    fn pieces_people_use_carry_spots() {
        assert_eq!(spot("bed").unwrap().kind, SpotKind::Bed);
        assert_eq!(spot("stall").unwrap().hours, [8.0, 18.0]);
        assert_eq!(spot("plot").unwrap().kind, SpotKind::Field);
        assert!(spot("wall").is_none());
    }
}
