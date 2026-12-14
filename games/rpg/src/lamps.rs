//! The Valley's small flames: lanterns on the lane's posts, at Halfbell's gate and door and
//! over the tables, candles on the shrine and in the rented rooms, the cellar's lantern on its
//! hook. Each is a real flame of the fire module's ([`engine_fire::lamps`]): its flame drawn
//! where its wick is, its own flickering light, a lantern's glass glowing while it burns. They
//! are lit by the hour ([`LitHours`]): a household lights its lantern at dusk and puts it out
//! at bedtime, the lane's lanterns are lit one after another as the lamplighter goes down the
//! lane, and whoever keeps a lamp keeps it filled.
//!
//! Lanterns, candles and torches lying about to pick up are the same lamps, unlit.
//!
//! The player carries a lantern they have in hand, lit, by night and down in a cellar
//! ([`carry_lantern`]): take the cellar's lantern off its hook and its light goes with you.

use engine::prelude::*;
use engine::world::animation::SkeletonPose;
use engine::world::interior::Indoors;
use engine::world::{GameClock, hour_in};
use engine_fire::lamps::{Lamp, LampKind, LampState, lamp_meshes};
use engine_rpg::Belongings;

use crate::Hero;

/// A lantern's ring, from the bottom of its case to the inside of the ring's top, m (the fire
/// module's lantern mesh): what it hangs by.
pub const LANTERN_RING_M: f64 = 0.336;
/// How bright the game's lanterns burn, lumens: the fire module's lantern gives 160 (a small
/// oil lantern); the lane's and the gates' are big street lanterns with more wick, a tavern's
/// hang over its tables with a reflector.
pub const LANE_LANTERN_LM: f32 = 600.0;
pub const HOUSE_LANTERN_LM: f32 = 300.0;
pub const GATE_LANTERN_LM: f32 = 550.0;
pub const HALL_LANTERN_LM: f32 = 380.0;
pub const ROOM_LANTERN_LM: f32 = 200.0;
pub const CELLAR_LANTERN_LM: f32 = 200.0;

/// A hook's drop below its arm or chain, m.
const HOOK_M: f64 = 0.04;

/// A lamp the game dresses in the fire module's case, candle or torch.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LampBody;

/// A lantern's glass, and whether it is glowing.
#[derive(Component, Debug, Clone, Copy)]
pub struct LanternGlass {
    pub pane: Entity,
    pub lit: bool,
    /// A candle's glass rather than a lantern's panes.
    pub cup: bool,
}

/// The hours a kept lamp burns ([`hour_in`] ranges on the 24-hour clock); while lit it is kept
/// filled. A lamp without it is lit or out as it was left.
#[derive(Component, Debug, Clone, PartialEq, Default)]
pub struct LitHours(pub Vec<[f64; 2]>);

impl LitHours {
    /// Day and night (a cellar's lantern, the shrine's candles, a tavern's lamps).
    pub fn always() -> Self {
        Self(vec![[0.0, 0.0]])
    }

    /// From `from` to `to`.
    pub fn between(from: f64, to: f64) -> Self {
        Self(vec![[from, to]])
    }

    /// A household's: up before light and lit again at dusk until bedtime.
    pub fn household() -> Self {
        Self(vec![[5.0, 7.0], [16.5, 22.5]])
    }

    /// Lit at `hour`?
    pub fn lit_at(&self, hour: f64) -> bool {
        self.0.iter().any(|[a, b]| hour_in(hour, *a, *b))
    }
}

/// A lantern of `lumens`.
pub fn lantern(lumens: f32) -> Lamp {
    Lamp {
        lumens,
        ..Lamp::lantern()
    }
}

/// A candle in a tall glass, out of the wind (the shrine's, out of doors): it burns steady as
/// a lantern does and looks a candle in its glass ([`InGlass`]).
pub fn votive(lumens: f32) -> (Lamp, InGlass) {
    let c = Lamp::candle();
    (
        Lamp {
            kind: LampKind::Lantern,
            flame: c.flame,
            lumens,
            fuel_secs: c.fuel_secs,
            oil_kg: 0.0,
            ..Lamp::lantern()
        },
        InGlass,
    )
}

/// A lamp drawn as a candle standing in a glass cup ([`votive`]).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct InGlass;

/// A candle of `lumens`, burning where it stands (indoors the fire module keeps the outdoor
/// wind off it).
pub fn candle(lumens: f32) -> Lamp {
    Lamp {
        lumens,
        ..Lamp::candle()
    }
}

/// The lamp a thing to pick up is, unlit (lanterns, candles, torches), or `None`.
pub fn item_lamp(id: &str) -> Option<Lamp> {
    let lamp = match id {
        "lantern" | "dark_lantern" => Lamp::lantern(),
        "candle" => Lamp::candle(),
        "torch" => Lamp::torch(),
        _ => return None,
    };
    Some(Lamp { lit: false, ..lamp })
}

/// What a hung lantern hangs from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hook {
    /// An iron arm out from a wall or post: the point where it is fixed (level with the hook,
    /// along one of the frame's axes from it).
    Arm([f64; 3]),
    /// A chain up to a ceiling or beam this high.
    Chain(f64),
}

/// Where a lantern of `scale` hanging by its ring from a hook whose arm or chain is at
/// `hook_y` has its origin (the bottom of its case).
pub fn hanging_from(hook_y: f64, scale: f32) -> f64 {
    hook_y - HOOK_M - LANTERN_RING_M * f64::from(scale)
}

pub(crate) fn iron() -> StandardMaterial {
    StandardMaterial::hex(0x2b2b2d)
        .with_roughness(0.5)
        .with_metallic(0.8)
}

fn glass(lit: bool, cup: bool) -> StandardMaterial {
    if cup {
        // Clear glass round a candle: barely there, a warm sheen while it burns.
        return StandardMaterial::hex(0xf2e6d0)
            .with_alpha(0.12)
            .with_roughness(0.05)
            .with_emissive([1.0, 0.72, 0.42], if lit { 0.06 } else { 0.0 });
    }
    StandardMaterial::hex(0xe0c08a)
        .with_alpha(0.3)
        .with_roughness(0.1)
        .with_emissive([1.0, 0.72, 0.42], if lit { 0.35 } else { 0.0 })
}

/// A candle's tall glass: round, open at the top, from the candle's foot to over its flame, m.
const CUP_RADIUS: f32 = 0.032;
const CUP_HEIGHT: f32 = 0.21;

/// Lamps not yet given their bodies.
type Undressed = (With<LampBody>, Without<MeshRenderer>);

/// Give lamps their bodies: a lantern's iron case and glass, a candle's wax, a torch's handle
/// and pitch head (`Update`).
pub fn dress_lamps(mut commands: Commands, q: Query<(Entity, &Lamp, Has<InGlass>), Undressed>) {
    let todo: Vec<(Entity, LampKind, bool, bool)> = q
        .iter()
        .map(|(e, l, cup)| (e, l.kind, l.lit, cup))
        .collect();
    if todo.is_empty() {
        return;
    }
    commands.queue(move |world: &mut World| {
        let meshes = lamp_meshes(world);
        let wax = StandardMaterial::hex(0xeadcb8)
            .with_roughness(0.6)
            .with_subsurface(0.6);
        for (e, kind, lit, cup) in todo {
            if world.get_entity(e).is_err() {
                continue;
            }
            let body = match kind {
                _ if cup => MeshRenderer::new(meshes.candle, wax),
                LampKind::Lantern => MeshRenderer::new(meshes.lantern, iron()),
                LampKind::Candle => MeshRenderer::new(meshes.candle, wax),
                LampKind::Torch => MeshRenderer::new(meshes.torch, crate::builder::timber()),
            };
            world.entity_mut(e).insert(body);
            if kind == LampKind::Lantern {
                // A lantern's panes; a tall glass round a candle.
                let pane = if cup {
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: CUP_RADIUS,
                            height: CUP_HEIGHT,
                            segments: 24,
                        },
                        glass(lit, true),
                    )
                    .without_shadows()
                } else {
                    MeshRenderer::new(meshes.lantern_glass, glass(lit, false)).without_shadows()
                };
                let at = Transform::from_xyz(
                    0.0,
                    if cup {
                        f64::from(CUP_HEIGHT) * 0.5
                    } else {
                        0.0
                    },
                    0.0,
                );
                let pane = world
                    .spawn((Name::new("Lantern glass"), at, pane, ChildOf(e)))
                    .id();
                world.entity_mut(e).insert(LanternGlass { pane, lit, cup });
            }
        }
    });
}

/// Light and put out kept lamps by the clock, keep the lit ones filled, and glow a lantern's
/// glass while it burns (`Update`).
pub fn light_by_hour(
    clock: Option<Res<GameClock>>,
    mut lamps: Query<(&mut Lamp, Option<&LitHours>, Option<&mut LanternGlass>)>,
    mut panes: Query<&mut MeshRenderer>,
) {
    let hour = clock.map(|c| c.hour());
    for (mut lamp, hours, glass_of) in &mut lamps {
        if let (Some(hours), Some(hour)) = (hours, hour)
            && !lamp.broken
        {
            let on = hours.lit_at(hour);
            if lamp.lit != on {
                lamp.lit = on;
            }
            if on {
                let full = match lamp.kind {
                    LampKind::Torch => Lamp::torch(),
                    LampKind::Lantern => Lamp::lantern(),
                    LampKind::Candle => Lamp::candle(),
                }
                .fuel_secs;
                if lamp.fuel_secs < full * 0.5 {
                    lamp.fuel_secs = full;
                }
            }
        }
        if let Some(mut g) = glass_of {
            let lit = lamp.lit && !lamp.broken;
            if g.lit != lit {
                g.lit = lit;
                if let Ok(mut r) = panes.get_mut(g.pane) {
                    r.material = glass(lit, g.cup).into();
                }
            }
        }
    }
}

/// The lantern someone carries: the player's, hanging from the left hand by its ring.
#[derive(Component, Debug, Clone, Copy)]
pub struct Carried {
    pub by: Entity,
}

/// Is it dark where `hour` and `room` are: night, or down in a cellar, a coal store, a barrow or
/// a cave?
pub fn dark(hour: f64, room: &str) -> bool {
    !hour_in(hour, 7.0, 17.5)
        || room.ends_with("cellar")
        || room.ends_with("coal_store")
        || room.starts_with("barrow.")
        || room.starts_with("cave.")
}

/// The player carries a lantern they have, lit, when it is dark ([`dark`]); it goes back in
/// the pack by day (`Update`).
pub fn carry_lantern(
    mut commands: Commands,
    clock: Option<Res<GameClock>>,
    indoors: Option<Res<Indoors>>,
    hero: Query<(Entity, &Belongings), With<Hero>>,
    carried: Query<(Entity, &Carried)>,
) {
    let hour = clock.map_or(12.0, |c| c.hour());
    let room = indoors.as_ref().map_or("", |i| i.focus_room.as_str());
    let want = hero
        .iter()
        .find(|(_, bag)| bag.count("lantern") > 0 && dark(hour, room))
        .map(|(e, _)| e);
    for (e, c) in &carried {
        if want != Some(c.by) {
            commands.entity(e).despawn();
        }
    }
    let Some(who) = want else {
        return;
    };
    if carried.iter().any(|(_, c)| c.by == who) {
        return;
    }
    commands.spawn((
        Name::new("Carried lantern"),
        Carried { by: who },
        Transform::default(),
        lantern(CARRIED_LANTERN_LM),
        LampBody,
    ));
}

/// A carried lantern's light, lumens.
pub const CARRIED_LANTERN_LM: f32 = 260.0;
/// Where a fist holds, past the wrist along the forearm, m.
const FIST_M: f32 = 0.08;

/// Where a lantern hangs from `pose`'s left fist by its ring, upright (its origin, the bottom
/// of its case), for a body at `body`; by the left hip when it has no pose.
pub fn hung_from_hand(body: &GlobalTransform, pose: Option<&SkeletonPose>) -> DVec3 {
    let fist = pose
        .and_then(|p| {
            let i = p.index_of("hand_l")?;
            let (hand, _) = p.bone_world(body, i)?;
            let elbow = p.parents[i].and_then(|j| p.bone_world(body, j as usize));
            let along = elbow.map_or(DVec3::NEG_Y, |(e, _)| (hand - e).normalize_or(DVec3::NEG_Y));
            Some(hand + along * f64::from(FIST_M))
        })
        .unwrap_or_else(|| {
            body.translation() + (body.rotation() * Vec3::new(-0.3, -0.05, 0.0)).as_dvec3()
        });
    fist - DVec3::Y * LANTERN_RING_M
}

/// Hang each carried lantern from its bearer's hand. It swings with the hand and never breaks,
/// an arm taking up a landing (`Update`, before the fire module steps its lamps).
pub fn hang_carried(
    bodies: Query<(&GlobalTransform, Option<&SkeletonPose>)>,
    mut lanterns: Query<(&Carried, &mut Transform, Option<&mut LampState>)>,
) {
    for (c, mut t, state) in &mut lanterns {
        let Ok((body, pose)) = bodies.get(c.by) else {
            continue;
        };
        t.translation = hung_from_hand(body, pose);
        t.rotation = body.rotation();
        // How fast it was going, forgotten: it can't stop hard while falling, so it can't break.
        if let Some(mut s) = state {
            s.velocity = Vec3::ZERO;
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (carry_lantern, hang_carried, dress_lamps, light_by_hour)
            .chain()
            .before(engine_fire::lamps::step_lamps),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn households_light_at_dusk_and_the_lane_at_night() {
        let h = LitHours::household();
        assert!(!h.lit_at(12.0) && !h.lit_at(23.5) && !h.lit_at(3.0));
        assert!(h.lit_at(6.0) && h.lit_at(18.0) && h.lit_at(22.0));
        let lane = LitHours::between(17.0, 7.0);
        assert!(lane.lit_at(23.0) && lane.lit_at(2.0) && !lane.lit_at(12.0));
        assert!(LitHours::always().lit_at(12.0) && LitHours::always().lit_at(0.0));
    }

    #[test]
    fn a_lantern_hangs_by_its_ring() {
        // A lantern at 1.25x hangs its ring's top 4 cm under the hook's arm.
        let y = hanging_from(2.45, 1.25);
        assert!((y + 1.25 * LANTERN_RING_M + HOOK_M - 2.45).abs() < 1e-9);
        assert_eq!(
            item_lamp("lantern").map(|l| (l.kind, l.lit)),
            Some((LampKind::Lantern, false))
        );
        assert!(item_lamp("apple").is_none());
    }

    /// Kept lamps go out by day and are lit at night, kept filled; their glass glows only while
    /// they burn; things lying about get their bodies.
    #[test]
    fn kept_lamps_burn_by_the_clock() {
        let mut app = App::new();
        app.init_resource::<engine::assets::Assets<engine::render::Mesh>>()
            .insert_resource(GameClock::at(0, 12.0))
            .add_systems(Update, (dress_lamps, light_by_hour).chain());
        let lane = app
            .world
            .spawn((
                Transform::default(),
                lantern(300.0),
                LampBody,
                LitHours::between(17.0, 7.0),
            ))
            .id();
        let shrine = app
            .world
            .spawn((
                Transform::default(),
                votive(13.0),
                LampBody,
                LitHours::always(),
            ))
            .id();
        app.update();
        app.update();
        assert!(
            !app.world.get::<Lamp>(lane).unwrap().lit,
            "the lane's lantern burns at noon"
        );
        assert!(app.world.get::<Lamp>(shrine).unwrap().lit);
        let g = *app
            .world
            .get::<LanternGlass>(lane)
            .expect("the lantern has its glass");
        assert!(!g.lit);
        assert!(
            app.world.get::<MeshRenderer>(shrine).is_some(),
            "the candle has its wax"
        );
        app.world.get_mut::<Lamp>(lane).unwrap().fuel_secs = 10.0;
        app.world.resource_mut::<GameClock>().set_hour(21.0);
        app.update();
        let l = *app.world.get::<Lamp>(lane).unwrap();
        assert!(
            l.lit && l.fuel_secs > 3600.0,
            "lit at nine and filled: {l:?}"
        );
        let g = *app.world.get::<LanternGlass>(lane).unwrap();
        assert!(g.lit);
        let pane = app.world.get::<MeshRenderer>(g.pane).unwrap();
        match &pane.material {
            engine::render::MaterialRef::Inline(m) => assert!(m.emissive_strength > 0.0),
            other => panic!("{other:?}"),
        }
    }

    /// A carried lantern hangs by its ring from the fist past the wrist, upright; with no pose
    /// it hangs by the left hip.
    #[test]
    fn a_carried_lantern_hangs_from_the_left_hand() {
        use engine::world::animation::BonePose;
        use std::sync::Arc;
        let names: Arc<[String]> = ["lowerarm_l", "hand_l"].map(String::from).into();
        let pose = SkeletonPose {
            names,
            parents: vec![None, Some(0)].into(),
            bones: vec![
                BonePose {
                    translation: Vec3::new(-0.25, 1.05, 0.0),
                    ..Default::default()
                },
                BonePose {
                    translation: Vec3::new(-0.25, 0.8, 0.0),
                    ..Default::default()
                },
            ],
        };
        let body = GlobalTransform::from(Transform::from_xyz(10.0, 0.0, 5.0));
        let at = hung_from_hand(&body, Some(&pose));
        let want = DVec3::new(9.75, 0.8 - f64::from(FIST_M) - LANTERN_RING_M, 5.0);
        assert!(at.distance(want) < 1e-4, "{at} vs {want}");
        let hip = hung_from_hand(&body, None);
        assert!(hip.x < 10.0 && hip.y < 0.0, "{hip}");
    }

    #[test]
    fn dark_is_night_or_a_cellar() {
        assert!(dark(22.0, "") && dark(5.0, "westend.lowe"));
        assert!(!dark(12.0, "") && !dark(12.0, "tavern.common"));
        assert!(dark(12.0, "tavern.cellar") && dark(12.0, "mill.cellar"));
        assert!(dark(12.0, "tavern.coal_store"));
    }
}
