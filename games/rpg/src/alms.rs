//! A beggar at the West End chapel's door, and the hero's chit in his bowl.
//!
//! * **Abel Moss** (STAND-IN), the West End's beggar ([`BEGGAR`]; `people.json`: a Beggar, NPC
//!   AI's group `trade.beggar`), sleeps rough in the chapel porch on its east bench ([`BED`]),
//!   his bundle under his head, and keeps about the porch from first light to late evening, sat
//!   on the west bench ([`SEAT`]). NPC AI's alms ([`engine_npc::alms`]) never ran in the West
//!   End: a beggar needs a pitch at a church door, and there was none. [`build`] puts one beside
//!   the porch ([`PITCH`], facing out into the churchyard) and his bed and seat in the porch
//!   ([`PORCH`], his home). On a dry day he sits there from about eight on a rag with his wooden
//!   bowl before him and asks alms of whoever comes up the path; some toss a coin in and he
//!   blesses them. At the hours' end, or when the rain comes, he takes them in.
//! * **The hero.** Coming up to him, the hero is asked too, once a day: cupped hands held up
//!   (the animation's `beg_seated`) and a word ([`ASK_LINES`]). By his bowl, "Give a chit": the
//!   hero stands before it and tosses one in (`toss_coin`), and he nods, blesses them and puts
//!   a hand to his chest (`bless_seated`). The first a day leaves the hero blessed for a while
//!   ([`BLESSING`]: a steadier hand), and a companion who thinks well of charity thinks the
//!   better of them (the rules' `alms_given`).
//!
//! The beggar at the church door with a bowl before him is in every picture of the European
//! town from the Middle Ages on, and alms at the church door after the service were a duty
//! (Bronisław Geremek, *Poverty: A History*, 1994); the old soldier begging is the Tudor poor
//! law's "maimed soldier", licensed to beg. Morrowind to Skyrim let the player give a beggar a
//! coin for a small blessing, Kingdom Come: Deliverance's beggars sit at Rattay's church.

use engine::prelude::*;
use engine::render::{MeshRenderer, Shape, StandardMaterial};
use engine::world::animation::AnimationTrigger;
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, MoveIntent, SpokenLine, SpotKind, StoryEvent, UseSpot};
use engine_anim::build::humanoid as clip;
use engine_movement::MovementSet;
use engine_npc::alms::{ASK_M, Alms, COIN_AT_S, PITCH_KIND, TOSS_S};
use engine_rpg::Belongings;
use engine_rpg::potions::EffectSpec;
use serde::{Deserialize, Serialize};

use crate::chapel::{CHAPEL_YAW, point};
use crate::flow::hero;
use crate::stage::Site;

/// The beggar's record.
pub const BEGGAR: &str = "abel";
/// His home: the chapel porch (no room of its own; his bed and seat name it).
pub const PORCH: &str = "westend.chapel.porch";
/// His pitch, the chapel's frame (+Z out of its door): outside the porch on its west side, his
/// back to the front wall, facing out down the churchyard, clear of the path to the door.
pub const PITCH: [f64; 2] = [-1.9, 6.85];
/// His bed: the middle of the porch's east bench, his feet toward its mouth, his head to the
/// wall (the animation lays a sleeper on a mattress half a metre over the spot's floor).
pub const BED: [f64; 2] = [0.86, 7.2];
const BED_Y: f64 = 0.45 - 0.5;
/// His seat on the west bench, facing across the porch (the spot is the animation's seat
/// depth in front of the bench's middle, on the floor under a seat as high as the bench).
pub const SEAT: [f64; 2] = [-0.86 + 0.38, 7.15];
/// "Give a chit" from this near his pitch (m).
pub const GIVE_M: f64 = 2.6;
/// The first gift of a day: the effect, its power (a steadier hand by a share), game hours.
pub const BLESSING: (&str, f32, f32) = ("blessed", 0.15, 2.0);
/// What he says to the hero coming up.
pub const ASK_LINES: [&str; 4] = [
    "Spare a chit, friend?",
    "A chit for an old soldier, traveller?",
    "Alms, for pity's sake. Just the one chit.",
    "Remember the poor, friend. A chit, no more.",
];
const PROMPT: &str = "Give a chit";
/// The animation's toss into a hat or bowl on the ground ahead.
const TOSS_TRIGGER: &str = "toss_coin";
/// Into the toss his blessing starts (s), after the coin is in and he has nodded.
const BLESS_AT_S: f32 = 1.1;

/// What the hero has given, saved: chits in all, and the day they were last blessed for it.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct Given {
    pub chits: u32,
    pub blessed_on: Option<u64>,
}

/// The beggars who have asked the hero today.
#[derive(Resource, Debug, Clone, Default)]
pub struct Asked {
    pub day: u64,
    pub by: Vec<Entity>,
}

/// The hero tossing a chit into a beggar's bowl: how far in (s), the way to the bowl, whether
/// the coin is in and the blessing begun.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Tossing {
    pub beggar: Entity,
    pub t: f32,
    pub face: Vec3,
    pub given: bool,
    pub blessed: bool,
}

/// The use point at a beggar's bowl.
#[derive(Component, Debug, Clone, Copy)]
struct GivePoint;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn today(world: &World) -> u64 {
    world.get_resource::<GameClock>().map_or(0, |c| c.day())
}

fn ground(world: &World, at: DVec3) -> DVec3 {
    let y = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(at.x, at.y + 2.0, at.z)));
    y.map_or(at, |y| DVec3::new(at.x, y, at.z))
}

/// The chapel's frame in the world: its +Z (out of the door) and its +X.
fn axes() -> (DVec3, DVec3) {
    let q = Quat::from_rotation_y(CHAPEL_YAW.to_radians());
    ((q * Vec3::Z).as_dvec3(), (q * Vec3::X).as_dvec3())
}

/// The pitch, world: on the ground beside the porch.
pub fn pitch_at(world: &World) -> DVec3 {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    ground(world, point(&site, PITCH[0], 0.0, PITCH[1]))
}

fn sacking() -> StandardMaterial {
    StandardMaterial::hex(0x5e5140).with_roughness(0.97)
}

/// One of the beggar's spots, its user facing `facing`.
fn spot(world: &mut World, name: &str, at: DVec3, facing: DVec3, kind: SpotKind, action: &str) {
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z) as f32));
    world.spawn((
        Name::new(name.to_string()),
        t,
        GlobalTransform::from(t),
        UseSpot {
            kind,
            owner: format!("npc.{BEGGAR}"),
            hours: [0.0, 0.0],
            action: action.into(),
            room: PORCH.into(),
        },
    ));
}

/// The beggar's pitch by the chapel porch, his bed and seat in it, and the bundle he sleeps
/// on (world frame, after the chapel).
pub fn build(world: &mut World) {
    let built = world
        .query::<&UseSpot>()
        .iter(world)
        .any(|s| s.room == PORCH);
    if built {
        return;
    }
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let (out, across) = axes();
    let pitch = pitch_at(world);
    spot(
        world,
        "westend chapel alms pitch",
        pitch,
        out,
        SpotKind::Other(PITCH_KIND.into()),
        "",
    );
    let bed = point(&site, BED[0], BED_Y, BED[1]);
    spot(
        world,
        "westend chapel porch bed",
        bed,
        out,
        SpotKind::Bed,
        "sleep",
    );
    let seat = point(&site, SEAT[0], 0.0, SEAT[1]);
    spot(
        world,
        "westend chapel porch seat",
        seat,
        across,
        SpotKind::Chair,
        "sit",
    );
    // His bundle at the bench's wall end, under his head at night.
    let at = point(&site, BED[0], 0.5, 6.47);
    world.spawn((
        Name::new("westend chapel porch bundle"),
        Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_y(CHAPEL_YAW.to_radians())),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.26, 0.1, 0.2],
            },
            sacking(),
        ),
    ));
}

/// The beggar sat begging within `m` of `at`, if one is, and where his bowl lies and one giving
/// stands; `None` while someone else is stopped to give.
fn begging(world: &World, at: DVec3, m: f64) -> Option<(Entity, DVec3, DVec3)> {
    let a = world.get_resource::<Alms>()?;
    let b = a.beggar_near(at, m)?;
    let x = a.beggar(b)?;
    x.giver.is_none().then(|| (b, x.bowl(), x.give_stand()))
}

/// The beggar sat at the West End's pitch, if he is.
pub fn sat(world: &World) -> Option<Entity> {
    world
        .get_resource::<Alms>()?
        .beggar_near(pitch_at(world), 1.0)
}

/// The hero comes up to a beggar sat begging: asked for a chit, once a day each (`Update`).
fn ask(world: &mut World) {
    if world.contains_resource::<Tossing>() {
        return;
    }
    let Some(h) = hero(world) else { return };
    let Some(me) = feet(world, h) else { return };
    let Some((b, _, _)) = begging(world, me, ASK_M) else {
        return;
    };
    let day = today(world);
    let n = {
        let mut asked = world.resource_mut::<Asked>();
        if asked.day != day {
            asked.day = day;
            asked.by.clear();
        }
        if asked.by.contains(&b) {
            return;
        }
        asked.by.push(b);
        asked.by.len() + day as usize
    };
    world.write_message(AnimationTrigger {
        entity: b,
        name: clip::BEG_SEATED.into(),
    });
    let name = name_of(world, b);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(h),
        ..SpokenLine::new(b, name, ASK_LINES[n % ASK_LINES.len()])
    });
    world.write_message(StoryEvent {
        kind: "alms_asked".into(),
        actor: Some(b),
        target: Some(h),
        ..Default::default()
    });
}

/// The hero gives the beggar by them a chit: stood before his bowl, tossing it in. False with
/// none sat near, someone else giving, or not a chit in the purse.
pub fn give(world: &mut World, h: Entity) -> bool {
    if world.contains_resource::<Tossing>()
        || world.get::<Belongings>(h).is_none_or(|b| b.chits < 1)
    {
        return false;
    }
    let Some(me) = feet(world, h) else {
        return false;
    };
    let Some((b, bowl, stand)) = begging(world, me, GIVE_M) else {
        return false;
    };
    let at = ground(world, stand);
    let face = (bowl - stand).with_y(0.0).normalize_or(DVec3::Z).as_vec3();
    crate::flow::place_hero(world, h, at, face);
    world.write_message(AnimationTrigger {
        entity: h,
        name: TOSS_TRIGGER.into(),
    });
    world.insert_resource(Tossing {
        beggar: b,
        t: 0.0,
        face,
        given: false,
        blessed: false,
    });
    true
}

/// The toss: the chit into the bowl as it lands (from the purse, the beggar nodding and
/// blessing them, the first a day a blessing on them), his hand to his chest, the hero let go
/// (`Update`).
fn toss(world: &mut World) {
    let Some(mut t) = world.get_resource::<Tossing>().copied() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<Tossing>();
        return;
    };
    t.t += world.resource::<Time>().delta_secs();
    if !t.given && f64::from(t.t) >= COIN_AT_S {
        t.given = true;
        let mut told = Vec::new();
        let took = world.get::<Belongings>(h).is_some_and(|b| b.chits >= 1)
            && world
                .get_resource_mut::<Alms>()
                .is_some_and(|mut a| a.give(t.beggar, h, &mut told));
        for e in told {
            world.write_message(e);
        }
        if took {
            if let Some(mut b) = world.get_mut::<Belongings>(h)
                && b.pay(1).is_err()
            {
                tracing::warn!("alms: the chit wasn't there");
            }
            let day = today(world);
            let first = {
                let mut g = world.resource_mut::<Given>();
                g.chits += 1;
                let first = g.blessed_on != Some(day);
                g.blessed_on = Some(day);
                first
            };
            if first {
                let (effect, power, hours) = BLESSING;
                let spec = EffectSpec {
                    effect: effect.into(),
                    power,
                    hours,
                    ..Default::default()
                };
                engine_rpg::potions::affect(world, h, spec, Some(t.beggar), 0.0);
            }
        } else {
            // He got up, or someone else was quicker: no blessing to give.
            t.blessed = true;
        }
    }
    if t.given && !t.blessed && t.t >= BLESS_AT_S {
        t.blessed = true;
        world.write_message(AnimationTrigger {
            entity: t.beggar,
            name: clip::BLESS_SEATED.into(),
        });
    }
    if f64::from(t.t) >= TOSS_S {
        world.remove_resource::<Tossing>();
    } else {
        world.insert_resource(t);
    }
}

/// The hero stands still through the toss, facing the bowl (`FixedUpdate`, between the
/// movement's intent and its act).
fn steer(world: &mut World) {
    let Some(face) = world.get_resource::<Tossing>().map(|t| t.face) else {
        return;
    };
    let Some(h) = hero(world) else { return };
    if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
        i.direction = Vec3::ZERO;
        i.look = Some(face);
        i.sprint = false;
        i.jump = false;
        i.crouch = false;
        i.dash_to = None;
        i.block = false;
        i.attack = None;
    }
}

/// The use point: "Give a chit" over the bowl of a beggar sat near the hero, while they have one
/// (`Update`).
fn prompts(world: &mut World) {
    let h = hero(world);
    let want = match h {
        Some(h)
            if !world.contains_resource::<Tossing>()
                && world.get::<Belongings>(h).is_some_and(|b| b.chits >= 1) =>
        {
            feet(world, h)
                .and_then(|me| begging(world, me, GIVE_M))
                .map(|(_, bowl, _)| bowl + DVec3::Y * 0.5)
        }
        _ => None,
    };
    let found = world
        .query_filtered::<Entity, With<GivePoint>>()
        .iter(world)
        .next();
    let e = match (found, want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("alms use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                GivePoint,
                Interactable {
                    enabled: false,
                    ..Interactable::new(PROMPT).reach(GIVE_M as f32)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some(at) = want {
        let t = Transform::from_translation(at);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        let on = want.is_some();
        if i.enabled != on {
            i.enabled = on;
        }
    }
}

/// The use key on the bowl's use point (`Update`).
fn use_give(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    points: Query<(), With<GivePoint>>,
) {
    for u in used.read() {
        if points.get(u.target).is_err() {
            continue;
        }
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) == Some(actor) && !give(world, actor) {
                tracing::debug!("alms: nobody to give to");
            }
        });
    }
}

/// The beggar at his pitch, what the hero has given and their blessing, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let pitch = pitch_at(world);
    let out = world
        .get_resource::<Alms>()
        .and_then(|a| a.beggars.iter().find(|b| flat(b.pitch.at, pitch) < 1.0))
        .map_or("nobody at the pitch".to_string(), |b| {
            format!(
                "{} out (sat {}, coins {}, a giver {})",
                name_of(world, b.who),
                b.sat.is_some(),
                b.coins,
                match b.giver {
                    Some(g) if g.at_bowl.is_some() => "at the bowl",
                    Some(_) => "coming",
                    None => "none",
                }
            )
        });
    let given = world.resource::<Given>().clone();
    let asked = world.resource::<Asked>().by.len();
    let h = hero(world);
    let chits = h.and_then(|h| world.get::<Belongings>(h).map(|b| b.chits));
    let blessed = h.is_some_and(|h| engine_rpg::potions::has(world, h, BLESSING.0));
    format!(
        "{out}; the hero asked by {asked}, gave {} (blessed on {:?}, blessed now {blessed}), \
         chits {chits:?}, tossing {}",
        given.chits,
        given.blessed_on,
        world.contains_resource::<Tossing>()
    )
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Given>()
        .init_resource::<Asked>()
        .init_resource::<Alms>()
        .save_resource::<Given>()
        .add_systems(Update, (ask, toss, prompts, use_give).chain())
        .add_systems(
            FixedUpdate,
            steer.after(MovementSet::Intent).before(MovementSet::Act),
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::physics::CharacterController;
    use engine_movement::mover::Mover;
    use engine_movement::player::PlayerControlled;
    use engine_npc::alms::{Asker, DOWN_S, GROUP, Pitch};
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
        app.add_message::<StoryEvent>()
            .add_message::<SpokenLine>()
            .add_message::<AnimationTrigger>();
        app.insert_resource(Site::default());
        app.world.insert_resource(crate::archery::Arms::default());
        register(&mut app);
        build(&mut app.world);
        app
    }

    /// The pitch faces out of the churchyard beside the porch, clear of its posts and of the
    /// path to the door; the bed and the seat are in the porch, all three his; his record keeps
    /// a beggar's day in it.
    #[test]
    fn the_beggar_has_a_pitch_a_bed_and_a_seat_by_the_porch() {
        let mut app = app();
        let me = format!("npc.{BEGGAR}");
        let spots: Vec<(UseSpot, GlobalTransform)> = app
            .world
            .query::<(&UseSpot, &GlobalTransform)>()
            .iter(&app.world)
            .filter(|(s, _)| s.room == PORCH)
            .map(|(s, g)| (s.clone(), *g))
            .collect();
        assert_eq!(spots.len(), 3, "{spots:?}");
        assert!(spots.iter().all(|(s, _)| s.owner == me));
        let (out, _) = axes();
        let (_, g) = spots
            .iter()
            .find(|(s, _)| matches!(&s.kind, SpotKind::Other(k) if k == PITCH_KIND))
            .expect("the pitch");
        let facing = (g.rotation() * Vec3::NEG_Z).as_dvec3();
        assert!(facing.dot(out) > 0.99, "{facing}");
        // Outside the porch (its posts 1.1 m either side of the door), off the path, and with
        // room before it for the bowl and one giving, inside the churchyard wall.
        assert!(PITCH[0].abs() > 1.1 + 0.6 && PITCH[0].abs() < 4.0);
        const { assert!(PITCH[1] + 0.5 + 0.55 + 0.5 < 10.0) };
        for kind in [SpotKind::Bed, SpotKind::Chair] {
            assert!(spots.iter().any(|(s, _)| s.kind == kind), "{kind:?}");
        }
        // His record: a beggar of the porch, sleeping and keeping about it.
        let file: serde_json::Value = serde_json::from_str(crate::people::BASE).unwrap();
        let abel = file["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == BEGGAR)
            .expect("his record");
        assert!(
            abel["groups"]
                .as_array()
                .is_some_and(|g| g.iter().any(|x| x == GROUP))
        );
        assert_eq!(abel["home"], PORCH);
        let blocks = abel["day"]["blocks"].as_array().unwrap();
        assert!(blocks.iter().all(|b| b["room"] == PORCH));
        assert!(blocks.iter().any(|b| b["activity"] == "sleep"));
        assert!(blocks.iter().any(|b| b["activity"] == "wander"));
        assert!(crate::people::place(&Site::VALLEY, PORCH).is_some());
    }

    /// Sat begging, he asks the hero coming up once a day; "Give a chit" over his bowl stands
    /// the hero before it, the chit goes in (out of the purse, into his coins), and the first a
    /// day blesses them.
    #[test]
    fn the_hero_gives_a_beggar_a_chit_and_is_blessed() {
        let mut app = app();
        let pitch = pitch_at(&app.world);
        let (out, _) = axes();
        let abel = app
            .world
            .spawn((Name::new("Abel Moss"), Transform::from_translation(pitch)))
            .id();
        let pitches = [Pitch {
            at: pitch,
            face: out,
            owner: Some(format!("npc.{BEGGAR}")),
        }];
        let folk = [Asker {
            who: abel,
            id: format!("npc.{BEGGAR}"),
            pos: pitch,
            free: true,
            calm: true,
        }];
        // NPC AI's alms: out to the pitch, sat, down.
        let mut told = Vec::new();
        for now in [100.0, 101.0, 101.0 + DOWN_S + 0.5] {
            app.world.resource_mut::<Alms>().tend(
                &folk,
                &[],
                &pitches,
                0,
                10.0,
                true,
                false,
                now,
                &mut told,
            );
        }
        assert!(app.world.resource::<Alms>().beggar_near(pitch, 1.0) == Some(abel));
        let start = pitch + out * 2.2 + DVec3::Y * 0.95;
        let t = Transform::from_translation(start);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                Belongings {
                    chits: 3,
                    ..Default::default()
                },
                CharacterController::default(),
                PlayerControlled::default(),
                Mover::default(),
                MoveIntent::default(),
                t,
                GlobalTransform::from(t),
            ))
            .id();
        app.update();
        assert_eq!(app.world.resource::<Asked>().by, vec![abel]);
        let verb = app
            .world
            .query::<(&GivePoint, &Interactable)>()
            .iter(&app.world)
            .find(|(_, i)| i.enabled)
            .map(|(_, i)| i.verb.clone());
        assert_eq!(verb.as_deref(), Some(PROMPT));
        assert!(give(&mut app.world, h));
        assert!(!give(&mut app.world, h), "one toss at a time");
        let stand = app
            .world
            .resource::<Alms>()
            .beggar(abel)
            .unwrap()
            .give_stand();
        let me = feet(&app.world, h).unwrap();
        assert!(flat(me, stand) < 0.3, "{me} {stand}");
        for _ in 0..40 {
            app.update();
        }
        assert!(!app.world.contains_resource::<Tossing>());
        assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 2);
        assert_eq!(app.world.resource::<Alms>().beggar(abel).unwrap().coins, 1);
        assert_eq!(app.world.resource::<Given>().chits, 1);
        assert!(engine_rpg::potions::has(&app.world, h, BLESSING.0));
        // Asked once a day only.
        app.update();
        assert_eq!(app.world.resource::<Asked>().by.len(), 1);
    }
}
