//! Evenings round the fire on the West End green: a ring of stones beyond the dancing ground
//! that NPC AI lights of a dry evening and sits the West End round, and the hero with them.
//!
//! * **The fire pit.** NPC AI lights a town's fire pits on dry evenings (`engine_npc::cold`,
//!   from six to eleven) and draws the stones, the wood, the flames and the light; those with
//!   nothing to do come out and sit on the ground round it, cross-legged, knees up or leant
//!   back, poke it, hold their hands to it and tell yarns by turns, and some on their way to
//!   the inn stop a while. The West End had no fire pit, so nobody ever did: [`build`] sets one
//!   on the grass between the dancing ground and the churchyard wall ([`PIT_AT`]), clear of
//!   the worn path round to the lychgate.
//! * **The hero.** By the lit fire, "Sit by the fire": down on the ground, leant back on the
//!   hands, a little behind the ring between two of the places the town sits in (so nobody
//!   comes to sit where the hero is, [`seat_for`]); sat, "Warm your hands" (the animation's
//!   `warm_hands_seated`). The move keys stand them up again (or "Get up" while they sit down
//!   or warm their hands), and the fire going out does. An evening sat by the fire pleases Hob
//!   Garrow ([`DEED`]).
//!
//! The open fire of an evening on the green or the strand, where the day's news and the old
//! stories went round (the shepherds' and the harvesters' fires; Thompson, *Customs in
//! Common*, 1991, on the plebeian evening).

use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::interact::{Interact, Interactable};
use engine::world::{MoveIntent, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::cold::{Cold, LEANT_BACK_M, PIT_M, PIT_MOST};
use engine_npc::street::{Piece, PieceKind, PlanPiece, Street};
use engine_rpg::Party;

use crate::flow::hero;
use crate::stage::Site;
use crate::village::{LANE_YAW, lane};

/// The fire pit's middle (the lane's frame: between the dancing ground and the churchyard's
/// wall, west of the path to the lychgate), the ring of stones' half width and its height (m).
pub const PIT_AT: [f64; 2] = [-3.6, 22.0];
const PIT_HALF: f64 = 0.65;
const PIT_TALL: f64 = 0.25;
/// The hero sits this far from the fire's middle (where one of the town leant back sits) and
/// may sit down from this near the ring (m); the use point's reach.
const SIT_M: f64 = PIT_M + LEANT_BACK_M;
const NEAR_M: f64 = 3.0;
const REACH_M: f32 = 4.5;
/// How the hero sits (`ground_pose`: leant back on the hands, the legs out).
const POSE: f32 = 2.0;
/// The move keys get the hero up once they have been down this long (s).
const SETTLE_S: f32 = 1.0;
/// Sat this long (s), the party sees an evening by the fire.
const EVENING_S: f32 = 20.0;
/// The hero's trigger for warming the hands (`crate::acts` plays the animation's clip).
pub const WARM_TRIGGER: &str = "warm_hands_by_fire";
/// The party's deed for an evening by the fire (engine_rpg's `party::DEEDS`).
const DEED: &str = "merry";
const SIT_PROMPT: &str = "Sit by the fire";
const WARM_PROMPT: &str = "Warm your hands";
const UP_PROMPT: &str = "Get up";

/// The hero by the fire, held there while it lasts.
#[derive(Resource, Debug, Clone, Copy)]
pub struct ByFire {
    /// The fire pit (its index among the street's pieces), the hero's place and the way it
    /// faces (the fire).
    pub pit: usize,
    pub at: DVec3,
    pub face: DVec3,
    /// Sat this long (s); warming the hands this much longer; getting up this long.
    pub t: f32,
    pub warming: f32,
    pub rising: Option<f32>,
}

/// The hero's evenings by the fire.
#[derive(Resource, Debug, Default, Clone)]
pub struct Evenings {
    pub sat_s: f32,
    pub sat: u32,
    /// The days the party has seen the hero by the fire.
    judged: Vec<u64>,
}

/// What E does at the fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Sit,
    Warm,
    Up,
}

/// The hero's use points at the fire: the first to sit down or get up, the second to warm the
/// hands.
#[derive(Component, Debug, Clone, Copy, Default)]
struct Aim {
    slot: u8,
    pick: Option<Pick>,
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

/// The fire pit's middle on the ground, world.
pub fn point(world: &World) -> DVec3 {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let at = site.at(lane(PIT_AT[0], PIT_AT[1]));
    let y = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(at.x, at.y + 2.0, at.z)))
        .filter(|y| (y - at.y).abs() < 1.5)
        .unwrap_or(at.y);
    DVec3::new(at.x, y, at.z)
}

/// The West End's fire pit for NPC AI: a street piece it lights, draws and sits folk round.
pub fn build(world: &mut World) {
    let at = point(world);
    let Some(mut street) = world.get_resource_mut::<Street>() else {
        tracing::warn!("firepit: no street to set the fire pit in");
        return;
    };
    if street
        .pieces
        .iter()
        .any(|p| p.kind == PieceKind::FirePit && flat(p.at, at) < 0.5)
    {
        return;
    }
    street.add(Piece::new(
        &PlanPiece {
            kind: PieceKind::FirePit,
            at,
            yaw: LANE_YAW.to_radians(),
            half: DVec2::splat(PIT_HALF),
            tall: PIT_TALL,
        },
        None,
    ));
}

/// The fire pit: its index among the street's pieces and its middle.
pub fn pit(world: &World) -> Option<(usize, DVec3)> {
    let at = point(world);
    world
        .get_resource::<Street>()?
        .pieces
        .iter()
        .enumerate()
        .find(|(_, p)| p.kind == PieceKind::FirePit && flat(p.at, at) < 0.5)
        .map(|(k, p)| (k, p.at))
}

/// The fire pit, if NPC AI has it lit now.
pub fn lit(world: &World) -> Option<(usize, DVec3)> {
    let (k, at) = pit(world)?;
    world
        .get_resource::<Cold>()?
        .lit
        .contains(&k)
        .then_some((k, at))
}

/// Those of the town sat (or sitting down) round the fire pit `k`.
pub fn sitters(world: &World, k: usize) -> usize {
    world.get_resource::<Cold>().map_or(0, |c| {
        c.warmers
            .iter()
            .filter(|w| w.fire == k && w.pit && w.sat.is_some())
            .count()
    })
}

/// Where the hero sits at the fire pit in the middle `at` (turned `yaw`), nearest `me`, and the
/// way it faces: leant back as far out as one of the town leant back, but between two of the
/// places the town sits in (NPC AI's ring: [`PIT_MOST`] places from the pit's turn), so that
/// nobody comes to sit there.
pub fn seat_for(at: DVec3, yaw: f32, me: DVec3) -> (DVec3, DVec3) {
    let step = std::f64::consts::TAU / PIT_MOST as f64;
    (0..PIT_MOST)
        .map(|k| {
            let a = f64::from(yaw) + (k as f64 + 0.5) * step;
            let out = DVec3::new(a.sin(), 0.0, a.cos());
            (at + out * SIT_M, -out)
        })
        .min_by(|a, b| flat(a.0, me).total_cmp(&flat(b.0, me)))
        .unwrap_or((at + DVec3::Z * SIT_M, DVec3::NEG_Z))
}

fn busy(world: &World, h: Entity) -> bool {
    crate::dining::seated(world, h)
        || crate::beds::abed(world, h)
        || crate::woodcut::at_it(world)
        || crate::wells::at_it(world)
        || crate::stocks::at_it(world)
        || crate::street::at_it(world)
        || crate::dancing::at_it(world)
        || crate::chapel::at_it(world)
        || crate::wedding::at_it(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::reactions::holding(world)
        || crate::rest::fight_on(world)
        || world.get::<crate::riding::Mounted>(h).is_some()
}

/// Whether the hero is sat by the fire (or sitting down, or getting up).
pub fn at_it(world: &World) -> bool {
    world.contains_resource::<ByFire>()
}

fn hold_still(world: &mut World, h: Entity) {
    if world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out)
    {
        let _ =
            engine::core::registry::call_api(world, "rpg.arms", serde_json::json!({"out": false}));
    }
    let mut ent = world.entity_mut(h);
    ent.remove::<PlayerControlled>();
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = ent.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
}

fn let_go(world: &mut World, h: Entity) {
    let mut ent = world.entity_mut(h);
    ent.insert(PlayerControlled::default());
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = false;
        m.reset_motion();
    }
}

/// The hero sits down by the lit fire pit. False if busy, at it, no fire lit or too far.
pub fn sit(world: &mut World, h: Entity) -> bool {
    if at_it(world) || busy(world, h) {
        return false;
    }
    let (Some((k, at)), Some(me)) = (lit(world), feet(world, h)) else {
        return false;
    };
    if flat(me, at) > SIT_M + NEAR_M {
        return false;
    }
    let yaw = world
        .get_resource::<Street>()
        .and_then(|s| s.pieces.get(k).map(|p| p.yaw))
        .unwrap_or(0.0);
    let (place, face) = seat_for(at, yaw, me);
    let place = DVec3::new(place.x, at.y, place.z);
    hold_still(world, h);
    crate::flow::place_hero(world, h, place, face.as_vec3());
    param(world, h, clip::GROUND_POSE, POSE);
    param(world, h, clip::SIT_GROUND, 1.0);
    world.insert_resource(ByFire {
        pit: k,
        at: place,
        face,
        t: 0.0,
        warming: 0.0,
        rising: None,
    });
    world.get_resource_or_insert_with(Evenings::default).sat += 1;
    world.write_message(StoryEvent {
        kind: "sat_by_fire".into(),
        actor: Some(h),
        target: None,
        item: String::new(),
        place: crate::village::GREEN.into(),
        amount: 0.0,
    });
    true
}

/// Sat by the fire, the hero holds the hands out to it. False unless down and not at it.
pub fn warm(world: &mut World, h: Entity) -> bool {
    let Some(mut b) = world.get_resource::<ByFire>().copied() else {
        return false;
    };
    if b.rising.is_some() || b.warming > 0.0 || b.t < clip::SIT_TO_GROUND_SECS {
        return false;
    }
    b.warming = clip::WARM_HANDS_SEATED_SECS;
    world.insert_resource(b);
    world.write_message(AnimationTrigger {
        entity: h,
        name: WARM_TRIGGER.into(),
    });
    true
}

/// The hero gets up from the fire (they are let go once up).
pub fn get_up(world: &mut World, h: Entity) {
    let Some(mut b) = world.get_resource::<ByFire>().copied() else {
        return;
    };
    if b.rising.is_some() {
        return;
    }
    b.rising = Some(0.0);
    world.insert_resource(b);
    param(world, h, clip::SIT_GROUND, 0.0);
}

/// Up at once, without getting up (a scene that moves the hero on).
pub fn up_at_once(world: &mut World) {
    let Some(b) = world.get_resource::<ByFire>().copied() else {
        return;
    };
    match hero(world) {
        Some(h) => {
            param(world, h, clip::SIT_GROUND, 0.0);
            up(world, h, b);
        }
        None => {
            world.remove_resource::<ByFire>();
        }
    }
}

/// Up again: the keys back, the time counted, and the party's say once an evening.
fn up(world: &mut World, h: Entity, b: ByFire) {
    world.remove_resource::<ByFire>();
    let_go(world, h);
    let day = world
        .get_resource::<engine::world::GameClock>()
        .map_or(0, |c| c.day());
    let judge = {
        let mut e = world.get_resource_or_insert_with(Evenings::default);
        e.sat_s += b.t;
        let judge = b.t >= EVENING_S && !e.judged.contains(&day);
        if judge {
            e.judged.push(day);
        }
        judge
    };
    world.write_message(StoryEvent {
        kind: "rose_from_fire".into(),
        actor: Some(h),
        target: None,
        item: String::new(),
        place: crate::village::GREEN.into(),
        amount: f64::from(b.t),
    });
    if judge {
        let members: Vec<Entity> = world
            .get::<Party>(h)
            .map(|p| p.members.iter().filter_map(|m| m.who).collect())
            .unwrap_or_default();
        for m in members {
            engine_rpg::party::approve(world, h, m, DEED, None);
        }
    }
}

/// The hero by the fire: held at their place, up on the move keys or when the fire goes out
/// (`Update`).
fn acting(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(mut b) = world.get_resource::<ByFire>().copied() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<ByFire>();
        return;
    };
    b.t += dt;
    b.warming = (b.warming - dt).max(0.0);
    if let Some(r) = b.rising {
        let r = r + dt;
        if r >= clip::STAND_FROM_GROUND_SECS {
            up(world, h, b);
            return;
        }
        b.rising = Some(r);
        world.insert_resource(b);
        return;
    }
    world.insert_resource(b);
    // Held where they sat (nothing else may move them while they are down).
    if feet(world, h).is_some_and(|p| flat(p, b.at) > 0.05) {
        crate::flow::place_hero(world, h, b.at, b.face.as_vec3());
    }
    let moving = world
        .get_resource::<engine::input::ActionState>()
        .is_some_and(|s| s.axis("move").length() > 0.5);
    let out = lit(world).is_none_or(|(k, _)| k != b.pit);
    if out || (moving && b.t > SETTLE_S) {
        get_up(world, h);
    }
}

/// One of the hero's use points: spawned the first time it is wanted, moved to `point` and
/// shown with `verb` while `pick` is some.
fn aim(world: &mut World, slot: u8, pick: Option<Pick>, point: Option<DVec3>, verb: &str) {
    let found = world
        .query::<(Entity, &Aim)>()
        .iter(world)
        .find(|(_, a)| a.slot == slot)
        .map(|(e, _)| e);
    let e = match (found, pick) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("by the fire"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                Aim { slot, pick: None },
                Interactable {
                    enabled: false,
                    ..Interactable::new(SIT_PROMPT).reach(REACH_M)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some(p) = point {
        let t = Transform::from_translation(p);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut a) = world.get_mut::<Aim>(e) {
        a.pick = pick;
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        if i.enabled != pick.is_some() {
            i.enabled = pick.is_some();
        }
        if i.verb != verb {
            i.verb = verb.to_string();
        }
    }
}

/// The use points: "Sit by the fire" over a lit fire pit near the hero; sat, "Warm your hands"
/// over the fire, or "Get up" just before the hero while they sit down or warm their hands
/// (the nearer would always win, `engine::world::interact::pick`) (`Update`).
fn prompts(world: &mut World) {
    let h = hero(world);
    let me = h.and_then(|h| feet(world, h));
    let by = world.get_resource::<ByFire>().copied();
    let free = h.is_some_and(|h| !at_it(world) && !busy(world, h));
    let fire = lit(world);
    let mut first = (None, None, SIT_PROMPT);
    let mut second = (None, None, WARM_PROMPT);
    match (by, me, fire) {
        (Some(b), _, Some((_, at))) if b.rising.is_none() => {
            if b.warming <= 0.0 && b.t >= clip::SIT_TO_GROUND_SECS {
                second = (Some(Pick::Warm), Some(at + DVec3::Y * 0.4), WARM_PROMPT);
            } else {
                let p = b.at + b.face * 0.4 + DVec3::Y * 0.7;
                first = (Some(Pick::Up), Some(p), UP_PROMPT);
            }
        }
        (None, Some(me), Some((_, at))) if free && flat(me, at) < SIT_M + NEAR_M => {
            first = (Some(Pick::Sit), Some(at + DVec3::Y * 0.6), SIT_PROMPT);
        }
        _ => {}
    }
    aim(world, 0, first.0, first.1, first.2);
    aim(world, 1, second.0, second.1, second.2);
}

/// The use key at the fire (`Update`).
fn use_aim(mut commands: Commands, mut used: MessageReader<Interact>, aims: Query<&Aim>) {
    for u in used.read() {
        let Ok(a) = aims.get(u.target) else { continue };
        let Some(pick) = a.pick else { continue };
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            match pick {
                Pick::Sit => {
                    sit(world, actor);
                }
                Pick::Warm => {
                    warm(world, actor);
                }
                Pick::Up => get_up(world, actor),
            }
        });
    }
}

/// The fire pit, who sits round it, and the hero, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let pit = pit(world);
    let lit = lit(world).is_some();
    let sat = pit.map_or(0, |(k, _)| sitters(world, k));
    let going = pit.map_or(0, |(k, _)| {
        world
            .get_resource::<Cold>()
            .map_or(0, |c| c.warmers.iter().filter(|w| w.fire == k).count())
    });
    let feels = world.get_resource::<Cold>().and_then(|c| c.feels);
    let by = world.get_resource::<ByFire>().map(|b| (b.t, b.rising));
    let e = world
        .get_resource::<Evenings>()
        .cloned()
        .unwrap_or_default();
    let prompts: Vec<(bool, String)> = world
        .query::<(&Aim, &Interactable)>()
        .iter(world)
        .map(|(_, i)| (i.enabled, i.verb.clone()))
        .collect();
    format!(
        "fire pit {pit:?} lit {lit}, round it {going} ({sat} sat), feels {feels:?} C; hero by \
         the fire {by:?}, evenings {} for {:.0} s; prompts {prompts:?}",
        e.sat, e.sat_s
    )
}

/// The fire pit's systems.
pub fn register(app: &mut App) {
    app.init_resource::<Evenings>();
    app.add_systems(Update, (prompts, use_aim, acting).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_rpg::RpgRecords;

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.add_message::<AnimationTrigger>()
            .add_message::<StoryEvent>();
        app.insert_resource(Site::default());
        app.init_resource::<Street>();
        app.init_resource::<Cold>();
        register(&mut app);
        build(&mut app.world);
        app
    }

    /// The fire pit stands once, on the green between the dancing ground and the churchyard
    /// wall, clear of the worn path to the lychgate and of the kitchen gardens.
    #[test]
    fn the_fire_pit_stands_clear_on_the_green() {
        let mut app = app();
        build(&mut app.world);
        let pits = app
            .world
            .resource::<Street>()
            .pieces
            .iter()
            .filter(|p| p.kind == PieceKind::FirePit)
            .count();
        assert_eq!(pits, 1, "one fire pit, built twice");
        let at = lane(PIT_AT[0], PIT_AT[1]);
        let seg = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| {
            let (ab, ap) = (
                DVec2::new(b[0] - a[0], b[1] - a[1]),
                DVec2::new(p[0] - a[0], p[1] - a[1]),
            );
            let k = (ap.dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            (ap - ab * k).length()
        };
        for (way, half) in crate::chapel::ways() {
            for w in way.windows(2) {
                let d = seg([at.x, at.z], w[0], w[1]);
                assert!(d > SIT_M + half + 0.5, "clear of the path: {d:.2}");
            }
        }
        let ground = crate::dancing::GROUND_AT;
        let from_dance = DVec2::new(PIT_AT[0] - ground[0], PIT_AT[1] - ground[1]).length();
        assert!(from_dance > 5.0, "clear of the dance: {from_dance:.2}");
        // The churchyard's front wall (lane z 25, its face half a meter in).
        const { assert!(25.0 - 0.55 - PIT_AT[1] > SIT_M + 0.5) };
        // The reeve's kitchen garden (x up to -6, z up to 18.5).
        const { assert!(PIT_AT[0] + 6.0 > SIT_M || PIT_AT[1] - 18.5 > SIT_M + 0.5) };
    }

    /// The hero sits as far out as one of the town leant back, between two of their places,
    /// facing the fire, on the side nearest them.
    #[test]
    fn the_heros_seat_is_between_the_towns_places() {
        let at = DVec3::new(3.0, 0.5, -2.0);
        let yaw = 0.7_f32;
        let me = at + DVec3::new(4.0, 0.0, 1.0);
        let (seat, face) = seat_for(at, yaw, me);
        assert!((flat(seat, at) - SIT_M).abs() < 1e-6);
        assert!(
            face.dot((at - seat).with_y(0.0).normalize()) > 0.999,
            "facing the fire"
        );
        let step = std::f64::consts::TAU / PIT_MOST as f64;
        for k in 0..PIT_MOST {
            let a = f64::from(yaw) + k as f64 * step;
            let place = at + DVec3::new(a.sin(), 0.0, a.cos()) * PIT_M;
            let (u, v) = ((seat - at).with_y(0.0), (place - at).with_y(0.0));
            let cos = u.normalize().dot(v.normalize());
            assert!(cos < (step * 0.4).cos(), "clear of place {k}");
        }
        assert!(
            (seat - at).with_y(0.0).dot(me - at) > 0.0,
            "on the hero's side"
        );
    }

    /// By the lit fire the hero sits down on the ground, warms the hands once down, and gets
    /// up again: the keys back once up.
    #[test]
    fn the_hero_sits_by_the_fire_and_gets_up() {
        let mut app = app();
        let (k, at) = pit(&app.world).expect("the fire pit");
        let t = Transform::from_translation(at + DVec3::new(2.5, 0.95, 0.0));
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                PlayerControlled::default(),
                Mover::default(),
                t,
                GlobalTransform::from(t),
            ))
            .id();
        assert!(!sit(&mut app.world, h), "not lit");
        app.world.resource_mut::<Cold>().lit.push(k);
        assert!(sit(&mut app.world, h));
        assert!(app.world.get::<PlayerControlled>(h).is_none(), "held");
        let p = app.world.get::<AnimationParams>(h).expect("params");
        assert!(p.get(clip::SIT_GROUND) > 0.5 && (p.get(clip::GROUND_POSE) - POSE).abs() < 1e-6);
        let seat = feet(&app.world, h).expect("feet");
        assert!((flat(seat, at) - SIT_M).abs() < 0.01, "at the ring");
        assert!(!warm(&mut app.world, h), "not down yet");
        for _ in 0..60 {
            app.update();
        }
        assert!(warm(&mut app.world, h), "down: hands to the fire");
        get_up(&mut app.world, h);
        let p = app.world.get::<AnimationParams>(h).expect("params");
        assert!(p.get(clip::SIT_GROUND) < 0.5, "getting up");
        for _ in 0..((clip::STAND_FROM_GROUND_SECS * 20.0) as usize + 4) {
            app.update();
        }
        assert!(!at_it(&app.world), "up");
        assert!(
            app.world.get::<PlayerControlled>(h).is_some(),
            "the keys back"
        );
        let e = app.world.resource::<Evenings>();
        assert_eq!(e.sat, 1);
        assert!(e.sat_s > 3.0);
    }
}
