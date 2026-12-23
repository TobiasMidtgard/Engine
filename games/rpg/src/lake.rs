//! The Valley's lake, with water in it.
//!
//! The showcase fills the lake's basin as part of its lake zone's module demo (with the
//! physics module's float test beside it), and the game loads the Valley with only the market
//! square's, so the basin lay dry: a bowl of sand, the jetty's fishing stood over it and the
//! water's ask (`Water::sample`) had nothing to say there. The game fills it itself, with the
//! water module's lake body made as the zone makes it, unless a body already lies there (the
//! zone's own, should a game load it).

use engine::prelude::*;
use engine_water::{WaterBed, WaterBody, WaterOptics};

use crate::GameArgs;

/// The lake's middle (world) and its radius, m: the showcase's lake zone and the body it
/// spawns there (the zone's 85 m × 1.3).
pub const MIDDLE: DVec3 = DVec3::new(240.0, 0.0, -175.0);
pub const RADIUS: f32 = 110.0;

/// The water module's lake for the Valley's basin.
pub fn body() -> WaterBody {
    WaterBody::lake(RADIUS)
        .with_bed(WaterBed::Ground)
        .with_optics(WaterOptics::clear_lake())
}

/// Whether a body of water lies within the lake's reach of its middle already.
fn filled(world: &mut World) -> bool {
    world
        .query_filtered::<&Transform, With<WaterBody>>()
        .iter(world)
        .any(|t| {
            let d = t.translation - MIDDLE;
            DVec2::new(d.x, d.z).length() < f64::from(RADIUS)
        })
}

/// Fill the basin once the Valley is there (`Startup`). `RPG_DRY_LAKE=1` leaves it dry, for
/// tour renders that don't show it: the water module reads a ground-bedded lake's bed again
/// every step there, slower and slower (reported to its thread).
fn fill(world: &mut World) {
    if world.get_resource::<GameArgs>().is_none_or(|a| a.yard) || filled(world) {
        return;
    }
    if std::env::var("RPG_DRY_LAKE").is_ok_and(|v| v == "1") {
        tracing::info!("lake: left dry (RPG_DRY_LAKE)");
        return;
    }
    world.spawn((
        Name::new("Valley lake"),
        Transform::from_translation(MIDDLE),
        body(),
    ));
}

pub fn register(app: &mut App) {
    app.add_systems(Startup, fill);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(yard: bool) -> App {
        let mut app = App::new();
        app.insert_resource(GameArgs {
            yard,
            ..Default::default()
        });
        register(&mut app);
        app
    }

    fn lakes(app: &mut App) -> usize {
        app.world
            .query_filtered::<(), With<WaterBody>>()
            .iter(&app.world)
            .count()
    }

    #[test]
    fn the_valley_gets_its_lake_once_and_the_yard_none() {
        let mut a = app(false);
        a.update();
        a.update();
        assert_eq!(lakes(&mut a), 1);
        let t = a
            .world
            .query_filtered::<&Transform, With<WaterBody>>()
            .single(&a.world)
            .unwrap()
            .translation;
        assert_eq!(t, MIDDLE);
        let mut y = app(true);
        y.update();
        assert_eq!(lakes(&mut y), 0);
    }

    #[test]
    fn a_lake_already_there_is_left_alone() {
        let mut a = app(false);
        a.world.spawn((
            Transform::from_translation(MIDDLE + DVec3::new(10.0, 0.0, 0.0)),
            body(),
        ));
        a.update();
        assert_eq!(lakes(&mut a), 1);
    }
}
