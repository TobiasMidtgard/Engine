//! A water caster on the cove's beach, for films: someone who draws a ball of water up out
//! of the surf and lets it go ([`crate::held`]).
//!
//! Two scenes, started by `water.bend`: `ball`, one ball drawn up, carried in over the
//! beach and dropped at the water's edge beside some empty crates, a drift log and a
//! hauled-up rowboat, which its wave carries up the sand; and `clash`, two balls hurled at
//! each other along the shallows from twenty meters apart, each landing as a wave: the two
//! run together over clear water and meet head-on.
//! The caster is a person the animation module builds ([`BodyRequest`]); the casting itself
//! is ours.

use engine_core::prelude::*;
use engine_world::animation::{AnimationTrigger, BodyRequest};
use engine_world::character::{Appearance, Outfit};

use super::cove::{CoveSea, LEVEL, SWELL_M, height, waterline};
use super::materials::Surface;
use super::props::{self, Part};
use super::scenery::spawn_prop;
use super::{art, srgb};
use crate::buoyancy::{Buoyancy, Floating};
use crate::held::{HeldMove, HeldWater};
use crate::interact::WaterInteractor;

/// Where the caster stands: meters up the beach from the waterline, and along it (z from
/// the area's center).
const CASTER: (f32, f32) = (4.6, 0.6);

/// How long after a scene's last act the sea stays as the scene set it, s.
const AFTER_S: f32 = 14.0;

/// A scene the caster plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Ball,
    Clash,
}

impl Scene {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "ball" => Some(Self::Ball),
            "clash" => Some(Self::Clash),
            _ => None,
        }
    }

    /// The swell the scene plays in, m: the cove's own for the ball, so its wave runs into
    /// the surf; a gentle one for the two waves, so they meet on clear water and not in a
    /// bore's white.
    fn swell_m(self) -> f32 {
        match self {
            Self::Ball => SWELL_M,
            Self::Clash => 0.15,
        }
    }

    /// What happens when, seconds from the scene's start. Places are (meters up the beach
    /// from the waterline, meters over the still sea, z along the beach).
    fn acts(self) -> Vec<(f32, Act)> {
        match self {
            Self::Ball => vec![
                (0.0, Act::Stand(CASTER)),
                (0.4, Act::Gesture("reach")),
                (
                    0.6,
                    Act::Gather {
                        ball: 0,
                        from: (-5.5, 1.5),
                        to: (-3.0, 3.0, 1.0),
                        volume_m3: 4.5,
                        secs: 2.6,
                    },
                ),
                (
                    3.6,
                    Act::Carry {
                        ball: 0,
                        to: (-0.6, 3.2, 0.8),
                        secs: 1.9,
                    },
                ),
                (5.3, Act::Gesture("heavy_swing")),
                (
                    5.75,
                    Act::Drop {
                        ball: 0,
                        push: Vec3::new(3.0, -3.0, 1.6),
                    },
                ),
            ],
            Self::Clash => vec![
                (0.0, Act::Stand((3.4, 7.5))),
                (0.4, Act::Gesture("reach")),
                (
                    0.6,
                    Act::Gather {
                        ball: 0,
                        from: (-5.5, 1.5),
                        to: (-3.2, 3.4, -3.0),
                        volume_m3: 14.0,
                        secs: 2.8,
                    },
                ),
                (
                    0.6,
                    Act::Gather {
                        ball: 1,
                        from: (-5.5, 13.5),
                        to: (-3.2, 3.4, 18.0),
                        volume_m3: 14.0,
                        secs: 2.8,
                    },
                ),
                (4.3, Act::Gesture("heavy_swing")),
                // Hurled at each other along the beach from twenty meters apart: each lands
                // as a front across its way, and the two waves run together over clear
                // water and meet head-on in front of the caster.
                (
                    4.75,
                    Act::Drop {
                        ball: 0,
                        push: Vec3::new(0.0, -0.5, 5.5),
                    },
                ),
                (
                    4.75,
                    Act::Drop {
                        ball: 1,
                        push: Vec3::new(0.0, -0.5, -5.5),
                    },
                ),
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    /// The caster takes their place, facing the sea.
    Stand((f32, f32)),
    /// The caster's body plays a one-shot.
    Gesture(&'static str),
    /// A ball is drawn up out of the sea at `from` (up the beach, along it) and rises to
    /// `to`.
    Gather {
        ball: usize,
        from: (f32, f32),
        to: (f32, f32, f32),
        volume_m3: f32,
        secs: f32,
    },
    /// A held ball is carried to `to`.
    Carry {
        ball: usize,
        to: (f32, f32, f32),
        secs: f32,
    },
    /// A held ball is let go, with a push (m/s).
    Drop { ball: usize, push: Vec3 },
}

/// The caster and what a scene has in the air.
#[derive(Resource, Debug)]
pub struct BendStage {
    origin: DVec3,
    caster: Entity,
    playing: Option<(Scene, f32, usize)>,
    balls: [Option<Entity>; 2],
}

impl BendStage {
    /// Play `scene` from its start, `lead_s` seconds from now.
    pub fn play(&mut self, scene: Scene, lead_s: f32) {
        self.playing = Some((scene, -lead_s.max(0.0), 0));
    }
}

/// Something of the stage that a scene's start puts back where it began.
#[derive(Component, Debug, Clone, Copy)]
pub struct StageProp {
    home: Transform,
}

/// World place of a point `up` m up the beach from the waterline at `z`, `over` m above the
/// still sea (`None`: on the sand).
fn place(origin: DVec3, up: f32, over: Option<f32>, z: f32) -> DVec3 {
    let x = waterline(z) + up;
    let y = over.map_or_else(|| height(x, z), |o| LEVEL + o);
    origin + DVec3::new(x as f64, y as f64, z as f64)
}

/// Build the stage on the cove's beach of the test area centered at `origin`.
pub fn spawn(commands: &mut Commands, origin: DVec3) {
    let sea = [0.03, 0.16, 0.36];
    let caster = commands
        .spawn((
            Name::new("Water caster"),
            Transform::from_translation(place(origin, CASTER.0, None, CASTER.1))
                // A body faces -z: turned to face the sea (-x).
                .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            BodyRequest::human(41),
            Appearance {
                seed: 4127,
                sex: 0.15,
                age: 26.0,
                outfit: Outfit {
                    top: "shirt".into(),
                    top_color: sea,
                    bottom: "skirt".into(),
                    bottom_color: sea.map(|c| c * 0.7),
                    accent: [0.82, 0.86, 0.9],
                    accent_on: "collar".into(),
                },
                ..Default::default()
            },
        ))
        .id();
    commands.insert_resource(BendStage {
        origin,
        caster,
        playing: None,
        balls: [None; 2],
    });
    let mut prop = |name: &str, home: Transform, parts: Vec<Part>, b: Buoyancy| {
        let e = spawn_prop(commands, name, home, parts);
        commands
            .entity(e)
            .insert((b, Floating::default(), StageProp { home }));
        e
    };
    // Crates left at the top of the swash, where only a big wave reaches.
    let crates = [
        (2.4, 2.6, 0.3),
        (3.1, 3.5, -0.4),
        (2.2, 4.3, 0.9),
        (3.5, 2.5, 0.2),
    ];
    for (k, (up, z, turn)) in crates.into_iter().enumerate() {
        let size = 0.62 - 0.05 * (k % 2) as f32;
        let mut mesh = props::block(size);
        // Weathered crate wood, each a little different.
        let tone = srgb([0xB9B3A6, 0xA39C8E, 0xC4BEB2, 0x979083][k % 4]);
        for v in &mut mesh.vertices {
            v.color = [tone.x, tone.y, tone.z, 1.0];
        }
        let home = Transform::from_translation(
            place(origin, up, None, z) + DVec3::Y * (size * 0.5) as f64,
        )
        .with_rotation(Quat::from_rotation_y(turn));
        prop(
            "Beach crate",
            home,
            vec![Part::new(mesh, Surface::Pine)],
            // Empty slatted crates, light enough to float in a hand's depth of water, and
            // boxes the flow hits square on: the whole of its drag.
            Buoyancy {
                drag: 1.0,
                ..Buoyancy::new(Vec3::splat(size * 0.5), [200.0, 260.0, 180.0, 240.0][k % 4])
            },
        );
    }
    // A drift log, and a rowboat hauled up beside it.
    let home = Transform::from_translation(place(origin, 1.9, None, 6.3) + DVec3::Y * 0.2)
        .with_rotation(Quat::from_rotation_y(1.25));
    prop(
        "Drift log",
        home,
        art::stream_log(5),
        Buoyancy::new(Vec3::new(1.4, 0.16, 0.16), 520.0).with_probes(3, 1),
    );
    let (parts, _, _) = art::rowboat();
    let home = Transform::from_translation(place(origin, 2.9, None, 9.0) + DVec3::Y * 0.3)
        .with_rotation(Quat::from_rotation_y(0.35));
    let boat = prop(
        "Hauled-up rowboat",
        home,
        parts,
        Buoyancy::new(Vec3::new(1.7, 0.3, 0.6), 420.0)
            .with_fill(0.45)
            .with_probes(3, 2),
    );
    commands
        .entity(boat)
        .insert(WaterInteractor::new(0.6).with_length(1.7));
}

/// Play the scene: the caster's gestures, the balls drawn up, carried and let go.
#[allow(clippy::too_many_arguments)]
pub fn bender_system(
    mut commands: Commands,
    time: Res<Time>,
    stage: Option<ResMut<BendStage>>,
    mut props: Query<(Entity, &StageProp, &mut Floating), Without<HeldWater>>,
    bodies: Query<&Transform, (Without<StageProp>, Without<HeldWater>)>,
    mut held: Query<(&Transform, &mut HeldWater)>,
    mut gestures: MessageWriter<AnimationTrigger>,
    mut sea: Query<&mut crate::WaterBody, With<CoveSea>>,
) {
    let Some(mut stage) = stage else {
        return;
    };
    let Some((scene, t0, mut next)) = stage.playing else {
        return;
    };
    let t = t0 + time.delta_secs();
    let origin = stage.origin;
    let acts = scene.acts();
    // The sea as the scene wants it from the moment it is asked for, and the cove's own
    // again a while after its last act.
    let over = acts.last().is_some_and(|a| t > a.0 + AFTER_S);
    let swell = if over { SWELL_M } else { scene.swell_m() };
    // (A sea takes its time to build and calm; a scene has a few seconds.)
    let response = if over {
        crate::body::WaveSettings::default().response_s
    } else {
        1.5
    };
    for mut body in &mut sea {
        let waves = &body.waves;
        if waves.swell_height_m != swell || waves.response_s != response {
            body.waves.swell_height_m = swell;
            body.waves.response_s = response;
        }
    }
    if over {
        stage.playing = None;
        return;
    }
    while let Some(&(when, act)) = acts.get(next).filter(|a| a.0 <= t) {
        next += 1;
        match act {
            Act::Stand((up, z)) => {
                // A fresh take: the caster in place, everything back where it began, nothing
                // left in the air. (Placed through commands: this system holds no write on
                // `Transform`, so it runs beside the others that move things in the fixed step.)
                if let Ok(body) = bodies.get(stage.caster) {
                    commands.entity(stage.caster).insert(Transform {
                        translation: place(origin, up, None, z),
                        ..*body
                    });
                }
                for (e, prop, mut floating) in &mut props {
                    commands.entity(e).insert(prop.home);
                    *floating = Floating::default();
                }
                for ball in std::mem::take(&mut stage.balls).into_iter().flatten() {
                    if held.get(ball).is_ok() {
                        commands.entity(ball).despawn();
                    }
                }
            }
            Act::Gesture(name) => {
                gestures.write(AnimationTrigger {
                    entity: stage.caster,
                    name: name.into(),
                });
            }
            Act::Gather {
                ball,
                from,
                to,
                volume_m3,
                secs,
            } => {
                let from = place(origin, from.0, Some(0.0), from.1);
                let start = from + DVec3::Y * 0.3;
                let e = commands
                    .spawn((
                        Name::new("Held water"),
                        Transform::from_translation(start),
                        HeldWater::gathered(from, volume_m3, secs)
                            .with_seed(3.7 + 5.3 * ball as f32),
                        HeldMove {
                            from: start,
                            to: place(origin, to.0, Some(to.1), to.2),
                            secs: secs + 0.3,
                            age: t - when,
                        },
                    ))
                    .id();
                stage.balls[ball] = Some(e);
            }
            Act::Carry { ball, to, secs } => {
                if let Some(e) = stage.balls[ball]
                    && let Ok((at, _)) = held.get(e)
                {
                    commands.entity(e).insert(HeldMove {
                        from: at.translation,
                        to: place(origin, to.0, Some(to.1), to.2),
                        secs,
                        age: t - when,
                    });
                }
            }
            Act::Drop { ball, push } => {
                if let Some(e) = stage.balls[ball]
                    && let Ok((_, mut water)) = held.get_mut(e)
                {
                    water.drop_with(push);
                }
            }
        }
    }
    stage.playing = Some((scene, t, next));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_run_in_order_and_let_go_of_what_they_lift() {
        for scene in [Scene::Ball, Scene::Clash] {
            let acts = scene.acts();
            assert!(acts.windows(2).all(|w| w[0].0 <= w[1].0), "{scene:?}");
            let lifted = acts
                .iter()
                .filter(|a| matches!(a.1, Act::Gather { .. }))
                .count();
            let dropped = acts
                .iter()
                .filter(|a| matches!(a.1, Act::Drop { .. }))
                .count();
            assert!(lifted > 0 && lifted == dropped, "{scene:?}");
            // Drawn up out of the sea, not off the sand.
            for a in &acts {
                if let Act::Gather { from, .. } = a.1 {
                    assert!(from.0 < -2.0, "{scene:?} gathers at {from:?}");
                }
            }
        }
        assert_eq!(Scene::parse("clash"), Some(Scene::Clash));
        assert_eq!(Scene::parse("tide"), None);
    }

    #[test]
    fn the_caster_and_the_crates_stand_on_dry_sand() {
        let origin = DVec3::ZERO;
        let caster = place(origin, CASTER.0, None, CASTER.1);
        assert!(
            caster.y > LEVEL as f64 + 0.3,
            "the caster's feet at {}",
            caster.y
        );
        // A place over the sea is over it.
        let ball = place(origin, -3.0, Some(3.0), 1.0);
        assert!((ball.y - (LEVEL + 3.0) as f64).abs() < 1e-5);
    }
}
