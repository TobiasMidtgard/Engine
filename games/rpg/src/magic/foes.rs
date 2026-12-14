//! Those who cast back (magic round 21, engine-design/magic/round-21-plan.md).
//!
//! A foe that casts is NPC AI's body and brain: it keeps its range, strafes, guards and
//! staggers as their archers do. This file is the bridge that makes its attack a spell:
//!
//! | NPC AI's body | Magic |
//! |---|---|
//! | starts a windup (`AttackPhase::Windup`) | gathers a spell for the same time, the light at its hand growing |
//! | lets go at `hit_at` | the spell leaves the hand |
//! | is staggered or downed in the windup | the cast breaks: a pop at the hand, nothing flies, shaken a moment |
//! | drops the windup itself (to guard, a feint) | the light goes out, its hands free at once |
//! | raises its guard (`Defense::Block`) | a held ward goes up before it, at once |
//!
//! Which spell is `engine_magic::foe::choose`: by rank, by range, by what its target already
//! carries, and never a blast where one of its own would be caught. Its nerve
//! (`engine_magic::foe::nerve`) follows NPC AI's health for it: a hurt hedge caster fizzles
//! more and some of those go off at its own feet. A hit of 12% of its health breaks a cast,
//! as it does the hero's.
//!
//! Harm lands on the rules' numbers: its weapon's `damage` is its plain bolt's harm, which
//! the rules take as the blow the bestiary's damage stands for (`engine_rpg::foes`), so a
//! bolt does the record's hit and a spill half of one.
//!
//! [`spawn_hexer`] (`game.hexer`) puts a robber hexer in the world for a quest, a film or a
//! test.

use engine::prelude::*;
use engine_magic::caster::BREAK_SHARE;
use engine_magic::foe::{self, FoeCaster, Rank, Sight, TargetState};
use engine_magic::{
    Afflictions, Aim, BreakCast, CastRequest, CastType, Casting, MagicCaster, SpellChoice,
    SpellDesign,
};
use engine_npc::{AttackPhase, Faction, NpcClock, NpcCombat, NpcSkills, NpcVitals, NpcWeapon};
use serde_json::{Value, json};

/// The spell may leave this long after the body's windup ended and still be its release, s
/// (the two clocks tick in different schedules).
pub const RELEASE_SLACK: f64 = 0.08;
/// A ward is not asked for again within this long of the last, s (asking every frame of a
/// guard would only be refused). A hedge caster's ward stands 1.2 s (`Rank::ward_secs`), so
/// it is open for a breath between two wards.
pub const WARD_AGAIN_SECS: f64 = 2.5;
/// A hexer's health beside the bestiary's bandit archer of its level, whose numbers it
/// borrows until the bestiary has a hexer of its own: robes, not a gambeson.
pub const HEXER_HEALTH: f32 = 0.8;
/// A cast refused as the windup began (its hands were held: stunned, frozen, shaken by the
/// last break) is asked for again this often while the windup lasts, s ...
pub const ASK_AGAIN_SECS: f64 = 0.2;
/// ... as long as this much of the windup is left to gather in, s.
pub const LATE_GATHER_SECS: f64 = 0.4;
/// One of its own within this far of its target keeps a blast in its hand, m.
pub const FRIEND_NEAR_M: f64 = 3.0;
/// Magic's sides for foes start here (the hero is side 0).
pub const FOE_SIDE: u32 = 2000;

/// A foe whose attacks are spells: what the bridge remembers of it between frames.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct Hexer {
    /// The windup it gathers for ends at this time of its own clock.
    gathering: Option<f64>,
    /// The cast was asked for; its time is fitted to the windup once it exists.
    fit: bool,
    /// Its own clock when the cast was last asked for.
    asked_at: f64,
    /// Its own clock when it last raised a ward.
    warded_at: Option<f64>,
}

/// The weapon NPC AI fights a caster with (its `spells` preset: an archer's footwork at spell
/// range, empty hands, a ward for a guard, nothing shot from its own crate), with a windup
/// that comes out as long as its rank gathers ([`Rank::gather_secs`]) in the hands of a
/// fighter of the rank's skill ([`caster_skills`]: NPC AI stretches a poor shot's aim). `raw`
/// is its plain bolt's harm (see the module's words on the rules' numbers).
pub fn caster_weapon(rank: Rank, raw: f32) -> NpcWeapon {
    // (`engine_npc`'s ranged windup: the weapon's times 1.4 - 0.7 x accuracy.)
    let stretch = (1.4 - 0.7 * caster_skills(rank).accuracy).max(0.1);
    NpcWeapon {
        damage: raw,
        windup: rank.gather_secs() / stretch,
        ..NpcWeapon::spells()
    }
}

/// How a caster of this rank fights ([`Rank::skill`] on NPC AI's scale): a hedge caster is
/// slower to react and guards less than a soldier, and does not drop a spell it has begun.
pub fn caster_skills(rank: Rank) -> NpcSkills {
    NpcSkills::at_level(rank.skill())
}

/// What a plain bolt of `caster` does, for [`caster_weapon`].
pub fn plain_bolt_harm(caster: &MagicCaster) -> f32 {
    caster
        .compile(&SpellDesign::new(&["fire"], CastType::Bolt), 0.0)
        .map_or(0.0, |s| s.payload.damage)
}

type FoeItem<'a> = (
    Entity,
    &'a mut Hexer,
    &'a mut FoeCaster,
    &'a mut MagicCaster,
    &'a NpcCombat,
    &'a NpcClock,
    &'a NpcVitals,
    &'a GlobalTransform,
    Option<&'a Faction>,
    Option<&'a mut Casting>,
);

/// The bridge (`Update`): windups gather spells, early ends break them, guards raise wards,
/// and a foe's nerve and poise follow its health.
pub fn cast_for_foes(
    mut foes: Query<FoeItem>,
    bodies: Query<(&GlobalTransform, Option<&Afflictions>)>,
    others: Query<(Entity, &GlobalTransform, Option<&Faction>), With<NpcCombat>>,
    mut requests: MessageWriter<CastRequest>,
    mut breaks: MessageWriter<BreakCast>,
) {
    for (e, mut hexer, mut fc, mut caster, combat, clock, vitals, t, faction, casting) in &mut foes
    {
        let now = clock.now;
        // Its hands are as steady as its health; a heavy hit is a share of that health.
        let share = if vitals.max_health > 0.0 {
            (vitals.health / vitals.max_health).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let (fizzle, spill) = foe::nerve(fc.rank, share);
        let poise = vitals.max_health.max(1.0) * BREAK_SHARE;
        if caster.fizzle_add != fizzle || caster.spill != spill || caster.poise != poise {
            caster.fizzle_add = fizzle;
            caster.spill = spill;
            caster.poise = poise;
        }
        if vitals.downed {
            if hexer.gathering.take().is_some() {
                breaks.write(BreakCast {
                    caster: e,
                    let_go: false,
                });
            }
            continue;
        }
        if let AttackPhase::Windup {
            target,
            hit_at,
            aim,
            ..
        } = combat.phase
        {
            // The spell is asked for as the windup begins; one that was refused then (its
            // hands were held) is asked for again while there is windup left to gather in.
            let fresh = hexer.gathering.is_none();
            let again = hexer.fit
                && casting.is_none()
                && now - hexer.asked_at >= ASK_AGAIN_SECS
                && hit_at - now >= LATE_GATHER_SECS
                && caster.mana > 0.0;
            if fresh || again {
                let (at, state) = target
                    .and_then(|x| bodies.get(x).ok())
                    .map_or((aim, TargetState::default()), |(g, a)| {
                        (g.translation(), TargetState::of(a))
                    });
                let friend_near = others.iter().any(|(o, g, f)| {
                    o != e
                        && Some(o) != target
                        && f == faction
                        && g.translation().distance(at) < FRIEND_NEAR_M
                });
                let sight = Sight {
                    range_m: t.translation().distance(at) as f32,
                    target: state,
                    friend_near,
                };
                let roll = fc.roll();
                requests.write(CastRequest {
                    caster: e,
                    spell: SpellChoice::Design(foe::choose(fc.rank, &sight, roll)),
                    aim: target.map_or(Aim::Point(aim), Aim::Entity),
                    charge: 0.0,
                    gathered: false,
                    off_hand: false,
                });
                hexer.gathering = Some(hit_at);
                hexer.fit = true;
                hexer.asked_at = now;
            } else if hexer.fit
                && let Some(mut c) = casting
            {
                // The spell leaves when the body lets go, whatever its own cast time.
                c.release_at = c.t + ((hit_at - now) as f32).max(0.05);
                hexer.fit = false;
            }
            continue;
        }
        if let Some(planned) = hexer.gathering.take() {
            hexer.fit = false;
            let released = matches!(combat.phase, AttackPhase::Recovery { .. })
                && now + RELEASE_SLACK >= planned;
            if !released {
                // Knocked out of it, or it dropped the cast itself (to guard, a feint).
                breaks.write(BreakCast {
                    caster: e,
                    let_go: !matches!(combat.phase, AttackPhase::Staggered { .. }),
                });
            }
        }
        if combat.is_blocking(now)
            && casting.is_none()
            && hexer.warded_at.is_none_or(|w| now - w >= WARD_AGAIN_SECS)
        {
            // Toward whoever it guards against; else the way it faces.
            let aim = combat
                .incoming
                .iter()
                .min_by(|a, b| a.lands_at.total_cmp(&b.lands_at))
                .map_or(Aim::Direction(t.rotation() * Vec3::NEG_Z), |i| {
                    Aim::Entity(i.attacker)
                });
            requests.write(CastRequest {
                caster: e,
                spell: SpellChoice::Design(foe::ward(fc.rank)),
                aim,
                charge: 0.0,
                gathered: true,
                off_hand: false,
            });
            hexer.warded_at = Some(now);
        }
    }
}

/// The light a caster gathers sits at its own hand (`Update`): the drawing module hangs it at
/// a standing body's hand height, which is beside the hero's raised palm rather than in it
/// (the game moves `MagicCaster::hand` with the casting arm).
pub fn seat_charges(
    casters: Query<(Entity, &MagicCaster, &engine_vfx::spells::DrawnSpellLook)>,
    mut lights: Query<&mut Transform>,
) {
    for (e, caster, drawn) in &casters {
        if drawn.on == e {
            continue;
        }
        if let Ok(mut t) = lights.get_mut(drawn.on) {
            let at = caster.hand.as_dvec3();
            if t.translation.distance_squared(at) > 1e-6 {
                t.translation = at;
            }
        }
    }
}

/// The dice of a hexer that stands at `at` and is called `name` (what it picks, whether it
/// fizzles): from where it is put and what it is, never from its entity id, which moves with
/// every entity made before it (the same duel drawn at another picture size threw other
/// spells). NPC AI seeds its bodies the same way (`engine_npc::Seed`).
pub fn hexer_seed(at: DVec3, name: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    let mut eat = |b: u8| {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    };
    for v in [at.x, at.y, at.z] {
        // To the centimetre.
        for b in ((v * 100.0).round() as i64).to_le_bytes() {
            eat(b);
        }
    }
    for b in name.bytes() {
        eat(b);
    }
    h
}

/// A robber hexer at `at` (the ground under its feet), facing `face`, of the level the place
/// gives robbers unless `level` says (a hedge caster to 14, guild-trained above:
/// [`Rank::of_level`]). It is one of the bandits (their outlook, the archer's numbers in the
/// bestiary until the wiki has a hexer of its own) and fights as NPC AI's archers do. Its
/// dice are `seed`, or [`hexer_seed`] of where it stands.
pub fn spawn_hexer(
    world: &mut World,
    at: DVec3,
    face: DVec3,
    level: Option<u32>,
    name: &str,
    seed: Option<u32>,
) -> Result<Entity, String> {
    use engine::core::registry::{call_api, resolve_entity};
    let v = call_api(
        world,
        "npc.spawn",
        json!({"position": [at.x, at.y, at.z], "skills": "soldier", "weapon": "spells",
               "faction": "enemy", "name": name, "face": [face.x, face.y, face.z]}),
    )
    .map_err(|e| e.to_string())?;
    let e = resolve_entity(world, &v["id"]).map_err(|e| e.to_string())?;
    let said = level;
    let level = said.unwrap_or(4);
    let fc = FoeCaster::new(
        Rank::of_level(level),
        seed.unwrap_or_else(|| hexer_seed(at, name)),
    );
    let caster = fc.caster(level, FOE_SIDE + Faction::ENEMY.0);
    let weapon = caster_weapon(fc.rank, plain_bolt_harm(&caster));
    world.entity_mut(e).insert((
        Hexer::default(),
        caster_skills(fc.rank),
        fc,
        caster,
        weapon,
        engine_rpg::Opinion {
            outlook: "bandits".into(),
            faction: "bandit".into(),
            ..Default::default()
        },
        crate::foes::FoeAs("bandit_archer".into()),
    ));
    // The bestiary's numbers now, at the level that is said or the zone's (as the game's own
    // fitting would give it), under its own name: the rules would call it by the record's,
    // an archer.
    if world.contains_resource::<engine_rpg::RpgRecords>() {
        let raw = world.get::<NpcWeapon>(e).map_or(0.0, |w| w.damage);
        let site = world
            .get_resource::<crate::stage::Site>()
            .copied()
            .unwrap_or_default();
        let zone = said.is_none().then(|| crate::foes::zone_at(&site, at));
        let health = engine_rpg::foes::fit(world, e, "bandit_archer", zone, said, raw)
            .ok()
            .map(|stats| stats.health * HEXER_HEALTH);
        if let Some(health) = health
            && let Some(mut v) = world.get_mut::<NpcVitals>(e)
        {
            v.max_health = health;
            v.health = health;
        }
        if let Some(mut f) = world.get_mut::<engine_rpg::foes::FoeLevel>(e) {
            f.name = name.to_string();
            if let Some(health) = health {
                f.health = health;
            }
        }
        world.entity_mut(e).insert(crate::foes::FoeLooked);
    }
    Ok(e)
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (cast_for_foes, seat_charges));
    app.register_api(
        "game.hexer",
        "Brings a robber hexer (a foe that casts): {at: [x, y, z] (the ground it stands on), \
         face: [x, y, z]?, level: 1..100?, name?, seed? (its dice; else from where it \
         stands), attack: true? (it goes for the player at once)}. Answers its id and \
         hero_seen: NPC AI's bodies fight only a hero that carries a Faction. For quests, \
         films and tests.",
        r#"{"at": [12.0, 0.0, -8.0], "level": 4, "attack": true}"#,
        |world, args| {
            let point = |key: &str| {
                args.get(key).and_then(Value::as_array).and_then(|a| {
                    Some(DVec3::new(
                        a.first()?.as_f64()?,
                        a.get(1)?.as_f64()?,
                        a.get(2)?.as_f64()?,
                    ))
                })
            };
            let at = point("at").ok_or("\"at\" is required: [x, y, z]")?;
            let face = point("face").unwrap_or(at + DVec3::NEG_Z);
            let level = args.get("level").and_then(Value::as_u64).map(|l| l as u32);
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Bandit hexer");
            let seed = args.get("seed").and_then(Value::as_u64).map(|s| s as u32);
            let e = spawn_hexer(world, at, face, level, name, seed)?;
            if args.get("attack").and_then(Value::as_bool).unwrap_or(false)
                && let Some(h) = crate::flow::hero(world)
            {
                let _ = engine::core::registry::call_api(
                    world,
                    "npc.order",
                    json!({"ids": [e.to_bits()], "order": {"attack": h.to_bits()}}),
                );
            }
            // (NPC AI's bodies see only what carries a side; a hero without one is never
            // looked at, whatever the order.)
            let seen = crate::flow::hero(world).is_some_and(|h| world.get::<Faction>(h).is_some());
            Ok(json!({"id": e.to_bits(), "hero_seen": seen}))
        },
    );
}

#[cfg(test)]
mod tests {
    use engine::core::time::TimeSource;
    use engine_magic::{CastOutcome, SpellCast};

    use super::*;

    /// Every cast's end, as it happened.
    #[derive(Resource, Default)]
    struct Outcomes(Vec<(Entity, CastOutcome)>);

    fn collect(mut out: ResMut<Outcomes>, mut casts: MessageReader<SpellCast>) {
        out.0.extend(casts.read().map(|c| (c.caster, c.outcome)));
    }

    /// Magic and the bridge, with a body whose NPC AI state the test sets by hand.
    fn app() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((engine::world::WorldPlugin, engine_magic::MagicPlugin));
        app.add_systems(Update, cast_for_foes);
        let fc = FoeCaster::new(Rank::Hedge, 11);
        let caster = fc.caster(4, FOE_SIDE + 1);
        app.world.init_resource::<Outcomes>();
        app.add_systems(Update, collect);
        let foe = app
            .world
            .spawn((
                Name::new("Bandit hexer"),
                Transform::default(),
                Hexer::default(),
                fc,
                caster,
                NpcCombat::default(),
                NpcClock {
                    now: 10.0,
                    dt: 1.0 / 60.0,
                    rate: 1.0,
                },
                NpcVitals::default(),
                Faction::ENEMY,
            ))
            .id();
        let hero = app
            .world
            .spawn((
                Name::new("Wren"),
                Transform::from_translation(DVec3::new(0.0, 0.0, -12.0)),
            ))
            .id();
        app.update();
        (app, foe, hero)
    }

    /// One frame, the body's own clock ticking with the world's.
    fn step(app: &mut App, foe: Entity, frames: usize) {
        for _ in 0..frames {
            app.world.get_mut::<NpcClock>(foe).unwrap().now += 1.0 / 60.0;
            app.update();
        }
    }

    fn windup(app: &mut App, foe: Entity, hero: Entity, secs: f64) -> f64 {
        let hit_at = app.world.get::<NpcClock>(foe).unwrap().now + secs;
        app.world.get_mut::<NpcCombat>(foe).unwrap().phase = AttackPhase::Windup {
            target: Some(hero),
            hit_at,
            heavy: false,
            feint: false,
            aim: DVec3::new(0.0, 1.0, -12.0),
        };
        hit_at
    }

    fn outcomes(app: &App, foe: Entity) -> Vec<CastOutcome> {
        app.world
            .resource::<Outcomes>()
            .0
            .iter()
            .filter(|(e, _)| *e == foe)
            .map(|(_, o)| *o)
            .collect()
    }

    #[test]
    fn a_windup_gathers_a_spell_that_leaves_when_the_body_lets_go() {
        let (mut app, foe, hero) = app();
        // Make sure of the cast (an Apprentice fizzles one in seven).
        app.world.get_mut::<MagicCaster>(foe).unwrap().steady = true;
        let hit_at = windup(&mut app, foe, hero, 0.9);
        step(&mut app, foe, 6);
        let c = app.world.get::<Casting>(foe).expect("gathering").clone();
        assert!(c.spell.design.cast == CastType::Bolt, "far: a bolt");
        let now = app.world.get::<NpcClock>(foe).unwrap().now;
        assert!(
            ((c.release_at - c.t) as f64 - (hit_at - now)).abs() < 0.06,
            "fitted to the windup: {} left of the cast, {} of the windup",
            c.release_at - c.t,
            hit_at - now
        );
        // The body lets go on time.
        step(&mut app, foe, 46);
        assert!(outcomes(&app, foe).is_empty(), "not before the windup ends");
        app.world.get_mut::<NpcCombat>(foe).unwrap().phase = AttackPhase::Recovery {
            until: hit_at + 0.5,
        };
        step(&mut app, foe, 20);
        assert_eq!(outcomes(&app, foe), vec![CastOutcome::Released]);
        assert!(app.world.get::<Casting>(foe).is_none());
    }

    #[test]
    fn a_stagger_breaks_the_cast_it_was_gathering() {
        let (mut app, foe, hero) = app();
        app.world.get_mut::<MagicCaster>(foe).unwrap().steady = false;
        windup(&mut app, foe, hero, 0.9);
        step(&mut app, foe, 20);
        assert!(app.world.get::<Casting>(foe).is_some());
        let now = app.world.get::<NpcClock>(foe).unwrap().now;
        app.world.get_mut::<NpcCombat>(foe).unwrap().phase =
            AttackPhase::Staggered { until: now + 0.9 };
        step(&mut app, foe, 12);
        assert_eq!(outcomes(&app, foe), vec![CastOutcome::Interrupted]);
        assert!(app.world.get::<Casting>(foe).is_none());
        assert!(app.world.get::<MagicCaster>(foe).unwrap().shaken > 0.0);
    }

    #[test]
    fn a_hexers_dice_come_from_where_it_stands_and_its_name() {
        let at = DVec3::new(12.0, 0.0, -8.0);
        assert_eq!(
            hexer_seed(at, "Bandit hexer"),
            hexer_seed(at, "Bandit hexer")
        );
        assert_ne!(
            hexer_seed(at, "Bandit hexer"),
            hexer_seed(at + DVec3::X, "Bandit hexer")
        );
        assert_ne!(hexer_seed(at, "Bandit hexer"), hexer_seed(at, "Old Sorrel"));
    }

    #[test]
    fn a_windup_it_drops_to_guard_lets_the_light_go_and_raises_a_ward() {
        use engine_magic::wards::HeldShield;
        let (mut app, foe, hero) = app();
        windup(&mut app, foe, hero, 1.6);
        step(&mut app, foe, 20);
        assert!(app.world.get::<Casting>(foe).is_some());
        let mana = app.world.get::<MagicCaster>(foe).unwrap().mana;
        // As NPC AI's `defend` does for a fighter with the wits to: the windup is dropped and
        // the guard goes up.
        let now = app.world.get::<NpcClock>(foe).unwrap().now;
        {
            let mut c = app.world.get_mut::<NpcCombat>(foe).unwrap();
            c.phase = AttackPhase::Ready;
            c.defense = engine_npc::Defense::Block { until: now + 1.2 };
        }
        app.world.get_mut::<MagicCaster>(foe).unwrap().steady = true;
        step(&mut app, foe, 30);
        assert!(
            !outcomes(&app, foe).contains(&CastOutcome::Interrupted),
            "nobody broke it: {:?}",
            outcomes(&app, foe)
        );
        let c = app.world.get::<MagicCaster>(foe).unwrap();
        assert_eq!(c.shaken, 0.0);
        assert!(
            c.mana >= mana - 0.01 - foe::ward_cost(c, Rank::Hedge),
            "the dropped bolt cost nothing"
        );
        let mut q = app.world.query::<&HeldShield>();
        assert_eq!(q.iter(&app.world).count(), 1, "the ward is up");
    }

    #[test]
    fn a_guard_raises_a_ward_once() {
        use engine_magic::wards::HeldShield;
        let (mut app, foe, hero) = app();
        app.world.get_mut::<MagicCaster>(foe).unwrap().steady = true;
        let now = app.world.get::<NpcClock>(foe).unwrap().now;
        {
            let mut c = app.world.get_mut::<NpcCombat>(foe).unwrap();
            c.defense = engine_npc::Defense::Block { until: now + 1.5 };
            c.incoming.push(engine_npc::agent::IncomingAttack {
                attacker: hero,
                lands_at: now + 0.6,
                react_at: now,
                ranged: true,
                reach: 20.0,
                handled: false,
            });
        }
        step(&mut app, foe, 40);
        let mut q = app.world.query::<&HeldShield>();
        let held: Vec<Entity> = q.iter(&app.world).map(|h| h.holder).collect();
        assert_eq!(held, vec![foe], "one ward, held by the hexer");
    }

    #[test]
    fn its_nerve_and_poise_follow_its_health() {
        let (mut app, foe, _) = app();
        step(&mut app, foe, 2);
        let c = app.world.get::<MagicCaster>(foe).unwrap().clone();
        assert_eq!((c.fizzle_add, c.spill), (0.0, 0.0));
        assert!((c.poise - 12.0).abs() < 1e-4, "12% of 100: {}", c.poise);
        app.world.get_mut::<NpcVitals>(foe).unwrap().health = 30.0;
        step(&mut app, foe, 2);
        let c = app.world.get::<MagicCaster>(foe).unwrap().clone();
        assert_eq!(
            (c.fizzle_add, c.spill),
            (foe::PANIC_FIZZLE, foe::PANIC_SPILL)
        );
    }

    #[test]
    fn a_hexers_weapon_keeps_an_archers_distance_and_its_bolts_harm() {
        let fc = FoeCaster::new(Rank::Hedge, 3);
        let caster = fc.caster(4, FOE_SIDE);
        let raw = plain_bolt_harm(&caster);
        assert!(raw > 0.0);
        let w = caster_weapon(fc.rank, raw);
        assert_eq!(w.damage, raw);
        assert_eq!(w.style, engine_npc::WeaponStyle::Ranged);
        assert!(
            w.spell,
            "NPC AI lets nothing fly for it: the spell is magic's"
        );
        // (What NPC AI makes of the windup in this fighter's hands is the rank's gathering.)
        let gathers = w.windup * (1.4 - 0.7 * caster_skills(fc.rank).accuracy);
        assert!(
            w.range >= 12.0 && (gathers - fc.rank.gather_secs()).abs() < 1e-3 && gathers >= 1.5,
            "room and time to read it: {gathers}"
        );
        assert!(
            caster_skills(fc.rank).logic < 0.4,
            "a hedge caster finishes what it began (NPC AI drops a windup to guard above 0.4)"
        );
        assert!(caster_weapon(Rank::Master, raw).windup < w.windup);
        assert!(w.can_block, "it can raise a ward");
    }
}
