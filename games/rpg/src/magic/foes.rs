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
//!
//! **Callings** (round 26, `engine_magic::foe::Vocation`): the same bridge casts for a
//! necromancer and a stormcaller ([`spawn_mage`], `game.mage`). What they cast is
//! `foe::choose_for`; this file tells it what the foe sees (its dead and the piles that wait
//! to get up, the sky over the fight, whether its foe is soaked), puts the spell where the
//! choice says (a raise on the ground between the two, a blink straight back), and tells a
//! necromancer's dead when their raiser has fallen. And since the rules' melee strikes only
//! people and beasts, [`hero_cuts_the_dead`] lands the hero's swing on magic's own creatures
//! and scatters a pile of bones the blade passes through.

use engine::prelude::*;
use engine_magic::caster::BREAK_SHARE;
use engine_magic::foe::{self, FoeCaster, Put, Rank, Sight, TargetState, Vocation};
use engine_magic::sky::{Sky, Soaked};
use engine_magic::summon::Minion;
use engine_magic::undead::{self, Knitter, Pile};
use engine_magic::{
    Afflictions, Aim, BreakCast, CastRequest, CastType, Casting, Living, MagicCaster, SpellChoice,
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
/// A cast refused as the windup began (its hands were held: stunned, frozen, shaken by the
/// last break) is asked for again this often while the windup lasts, s ...
pub const ASK_AGAIN_SECS: f64 = 0.2;
/// ... as long as this much of the windup is left to gather in, s.
pub const LATE_GATHER_SECS: f64 = 0.4;
/// One of its own within this far of its target keeps a blast in its hand, m.
pub const FRIEND_NEAR_M: f64 = 3.0;
/// Magic's sides for foes start here (the hero is side 0).
pub const FOE_SIDE: u32 = 2000;
/// A trained caster blinks out of a crowd no more often than this, s.
pub const BLINK_AGAIN_SECS: f64 = 6.0;
/// A swing that passes this near a pile of bones scatters it, m.
pub const KICK_M: f64 = 1.5;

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
    /// Its own clock when it last blinked away.
    blinked_at: Option<f64>,
}

/// The weapon NPC AI fights a caster with (its `spells` preset: an archer's footwork at spell
/// range, empty hands, a ward for a guard, nothing shot from its own crate), with a windup
/// that comes out as long as its rank gathers ([`Rank::gather_secs`]) in the hands of a
/// fighter of the rank's skill ([`caster_skills`]: NPC AI stretches a poor shot's aim). `raw`
/// is its plain bolt's harm (see the module's words on the rules' numbers). A necromancer's
/// gathers are longer ([`Vocation::gather_k`]), so its raise is a tell there is time to break.
pub fn caster_weapon_for(calling: Vocation, rank: Rank, raw: f32) -> NpcWeapon {
    // (`engine_npc`'s ranged windup: the weapon's times 1.4 - 0.7 x accuracy.)
    let stretch = (1.4 - 0.7 * caster_skills(rank).accuracy).max(0.1);
    NpcWeapon {
        damage: raw,
        windup: rank.gather_secs() * calling.gather_k() / stretch,
        ..NpcWeapon::spells()
    }
}

/// How a caster of this rank fights ([`Rank::skill`] on NPC AI's scale): a hedge caster is
/// slower to react and guards less than a soldier, and does not drop a spell it has begun.
pub fn caster_skills(rank: Rank) -> NpcSkills {
    NpcSkills::at_level(rank.skill())
}

/// What a plain bolt of `caster` does, for [`caster_weapon_for`].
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
    Option<&'a mut Knitter>,
);

/// What the bridge looks at beside the foes themselves.
#[derive(bevy_ecs::system::SystemParam)]
pub struct FoeWorld<'w, 's> {
    minions: Query<'w, 's, &'static Minion>,
    piles: Query<'w, 's, &'static Pile>,
    soaked: Query<'w, 's, &'static Soaked>,
    sky: Option<Res<'w, Sky>>,
    indoors: Option<Res<'w, engine::world::Indoors>>,
}

/// The bridge (`Update`): windups gather spells, early ends break them, guards raise wards,
/// and a foe's nerve and poise follow its health.
pub fn cast_for_foes(
    mut foes: Query<FoeItem>,
    bodies: Query<(&GlobalTransform, Option<&Afflictions>)>,
    others: Query<(Entity, &GlobalTransform, Option<&Faction>), With<NpcCombat>>,
    seen: FoeWorld,
    mut requests: MessageWriter<CastRequest>,
    mut breaks: MessageWriter<BreakCast>,
) {
    for (e, mut hexer, mut fc, mut caster, combat, clock, vitals, t, faction, casting, knitter) in
        &mut foes
    {
        let now = clock.now;
        // Its dead stand while it does.
        if let Some(mut k) = knitter
            && k.alive == vitals.downed
        {
            k.alive = !vitals.downed;
        }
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
                let me = t.translation();
                let dead = seen
                    .minions
                    .iter()
                    .filter(|m| m.cast.caster == Some(e) && m.kind.skeletal())
                    .count()
                    + seen.piles.iter().filter(|p| p.master == e).count();
                let sky = seen.sky.as_deref().filter(|s| s.present);
                let sight = Sight {
                    range_m: me.distance(at) as f32,
                    target: state,
                    friend_near,
                    hurt: 1.0 - share,
                    dead: dead as u32,
                    // (A raise put between the two finds a body lying there by itself.)
                    corpse_near: false,
                    open_sky: sky.is_some() && engine_magic::sky::open(seen.indoors.as_deref(), me),
                    // (A storm on its way counts as here: it is not called twice.)
                    storm: sky.map_or(0.0, |s| {
                        let coming = s.working.as_ref().is_some_and(|w| {
                            !w.letting_go
                                && matches!(
                                    w.calling,
                                    engine_magic::sky::Calling::Storm
                                        | engine_magic::sky::Calling::Blizzard
                                )
                        });
                        if coming { 1.0 } else { s.storm }
                    }),
                    soaked: target.is_some_and(|x| seen.soaked.get(x).is_ok_and(|s| s.soaked())),
                    can_blink: hexer.blinked_at.is_none_or(|b| now - b >= BLINK_AGAIN_SECS),
                };
                let roll = fc.roll();
                let choice = foe::choose_for(fc.calling, fc.rank, &sight, roll);
                if choice.put == Put::Away {
                    hexer.blinked_at = Some(now);
                }
                let put = match foe::put_at(choice.put, me, at) {
                    Some(point) => Aim::Point(point),
                    None => target.map_or(Aim::Point(aim), Aim::Entity),
                };
                requests.write(CastRequest {
                    caster: e,
                    spell: SpellChoice::Design(choice.design),
                    aim: put,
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
/// [`Rank::of_level`]). It is one of the bandits (their outlook, the bestiary's
/// `bandit_hexer`) and fights as NPC AI's archers do. Its dice are `seed`, or
/// [`hexer_seed`] of where it stands.
pub fn spawn_hexer(
    world: &mut World,
    at: DVec3,
    face: DVec3,
    level: Option<u32>,
    name: &str,
    seed: Option<u32>,
) -> Result<Entity, String> {
    spawn_mage(world, Vocation::Hexer, at, face, level, name, seed)
}

/// The name a foe of `calling` goes by when none is said, and the level it is met at when
/// neither the call nor the place says.
pub fn calling_defaults(calling: Vocation) -> (&'static str, u32) {
    match calling {
        Vocation::Hexer => ("Bandit hexer", 4),
        Vocation::Necromancer => ("Necromancer", 30),
        Vocation::Stormcaller => ("Stormcaller", 20),
    }
}

/// The bestiary's record a foe of `calling` takes its numbers from (the rules' own: a
/// necromancer is met from level 30, an unlicensed mage from 15, and a level said below
/// that is raised to it).
pub fn bestiary_key(calling: Vocation) -> &'static str {
    match calling {
        Vocation::Hexer => "bandit_hexer",
        Vocation::Necromancer => "necromancer",
        Vocation::Stormcaller => "unlicensed_mage",
    }
}

/// A foe that casts, of `calling` ([`spawn_hexer`]'s body and bridge, another list): a
/// necromancer keeps its dead between itself and you, and they get up again while it lives;
/// a stormcaller calls the storm over the fight first.
#[allow(clippy::too_many_arguments)]
pub fn spawn_mage(
    world: &mut World,
    calling: Vocation,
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
    let level = said.unwrap_or(calling_defaults(calling).1);
    let fc = FoeCaster::of(
        calling,
        Rank::of_level(level),
        seed.unwrap_or_else(|| hexer_seed(at, name)),
    );
    let caster = fc.caster(level, FOE_SIDE + Faction::ENEMY.0);
    let weapon = caster_weapon_for(calling, fc.rank, plain_bolt_harm(&caster));
    if calling.knits() {
        world.entity_mut(e).insert(Knitter::default());
    }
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
        crate::foes::FoeAs(bestiary_key(calling).into()),
    ));
    // The bestiary's numbers now (its own record: robes, not a gambeson), at the level that
    // is said or the zone's, as the game's own fitting would give it, under its own name.
    if world.contains_resource::<engine_rpg::RpgRecords>() {
        let raw = world.get::<NpcWeapon>(e).map_or(0.0, |w| w.damage);
        let site = world
            .get_resource::<crate::stage::Site>()
            .copied()
            .unwrap_or_default();
        let zone = said.is_none().then(|| crate::foes::zone_at(&site, at));
        let health = engine_rpg::foes::fit(world, e, bestiary_key(calling), zone, said, raw)
            .ok()
            .map(|stats| stats.health);
        if let Some(health) = health
            && let Some(mut v) = world.get_mut::<NpcVitals>(e)
        {
            v.max_health = health;
            v.health = health;
        }
        if let Some(mut f) = world.get_mut::<engine_rpg::foes::FoeLevel>(e) {
            f.name = name.to_string();
        }
        world.entity_mut(e).insert(crate::foes::FoeLooked);
    }
    Ok(e)
}

/// The hero's swing on magic's own creatures (`Update`). The rules' melee strikes people and
/// beasts (`strikes.rs`); a raised skeleton is neither, so here the moment the swing comes
/// out it lands on every creature of magic's that is not the hero's own, with the rules'
/// melee damage and the main hand's kind. A swing that meets none of them scatters a pile
/// of bones in its path for good (a knitter's fallen skeleton gets up again otherwise).
pub fn hero_cuts_the_dead(
    world: &mut World,
    mut was: Local<Option<engine_movement::combat::AttackPhase>>,
) {
    use engine::world::DamageEvent;
    use engine_movement::combat::{AttackPhase, CombatState, Fighter};
    let Some(h) = crate::flow::hero(world) else {
        return;
    };
    let attack = world.get::<CombatState>(h).and_then(|c| c.attack);
    let phase = attack.map(|a| a.phase);
    let began = phase == Some(AttackPhase::Strike) && *was != Some(AttackPhase::Strike);
    *was = phase;
    let (Some(attack), true) = (attack, began) else {
        return;
    };
    let (Some(f), Some(mid)) = (
        world.get::<Fighter>(h).cloned(),
        world.get::<Transform>(h).map(|t| t.translation),
    ) else {
        return;
    };
    let feet = mid - DVec3::Y * 0.95;
    let dir = if attack.dir.length_squared() > 0.5 {
        attack.dir
    } else {
        world
            .get::<engine_movement::mover::Mover>(h)
            .map_or(Vec3::NEG_Z, |m| m.facing)
    };
    let bodies: Vec<(Entity, DVec3, f32)> = {
        let mut q = world.query::<(Entity, &Transform, &Minion, &engine_magic::Vitality)>();
        q.iter(world)
            .filter(|(_, _, m, v)| m.cast.caster != Some(h) && !v.down())
            .map(|(e, t, _, _)| (e, t.translation, 0.3))
            .filter(|(_, p, _)| p.distance(feet) < 6.0)
            .collect()
    };
    let struck = crate::strikes::in_swing(&bodies, feet, dir, f.reach, f.arc_deg);
    if struck.is_empty() {
        // A swing that meets nothing standing breaks the bones that lie in its path: a cut
        // spent on a pile, not one that passes over it in a fight.
        undead::scatter(world, feet + (dir * (f.reach * 0.6)).as_dvec3(), KICK_M);
        return;
    }
    let (_, kind) = crate::strikes::main_hand(world, h);
    let amount = world
        .get::<engine_rpg::items::CharacterStats>(h)
        .map_or(f.damage, |s| s.melee_damage);
    for (e, p) in struck {
        world.write_message(DamageEvent {
            target: e,
            amount,
            kind,
            point: p + DVec3::Y * 1.1,
            impulse: dir * f.knockback,
            source: Some(h),
        });
    }
}

/// What magic's creatures need to know of the bodies whose health the rules and NPC AI keep
/// (`Update`): while any creature of magic's walks, the hero and every NPC body carry
/// [`Living`] (a raised skeleton sees no body without it: the necromancer's dead walked past
/// the hero, and the hero's own stood by while the wolves came). The winds ask the same of
/// what they carry: a cyclone lets its dead go, and held four it could not know were dead.
#[allow(clippy::type_complexity)]
pub fn report_living(
    creatures: Query<
        (),
        Or<(
            With<Minion>,
            With<undead::Thrall>,
            With<engine_magic::wind::Aloft>,
            With<engine_magic::wind::Cyclone>,
            With<engine_magic::wind::Updraft>,
            With<engine_magic::wind::WindWall>,
        )>,
    >,
    heroes: Query<(Entity, &engine_rpg::Vitals, Option<&Living>), With<crate::Hero>>,
    npcs: Query<(Entity, &NpcVitals, Option<&Living>), Without<crate::Hero>>,
    mut commands: Commands,
) {
    if creatures.is_empty() {
        return;
    }
    let mut say = |e: Entity, now: Living, was: Option<&Living>| {
        if was != Some(&now) {
            commands.entity(e).try_insert(now);
        }
    };
    for (e, v, was) in &heroes {
        let share = v.health / v.max_health.max(1e-3);
        say(e, Living::new(share, v.health <= 0.0), was);
    }
    for (e, v, was) in &npcs {
        let share = v.health / v.max_health.max(1e-3);
        say(e, Living::new(share, v.downed || v.health <= 0.0), was);
    }
}

fn point_arg(args: &Value, key: &str) -> Option<DVec3> {
    let a = args.get(key)?.as_array()?;
    Some(DVec3::new(
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ))
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (
            cast_for_foes,
            seat_charges,
            hero_cuts_the_dead,
            report_living,
        ),
    );
    app.register_api(
        "game.mage",
        "Brings a foe that casts, of a calling: {calling: \"hexer\" | \"necromancer\" | \
         \"stormcaller\", at: [x, y, z] (the ground it stands on), face: [x, y, z]?, level: \
         1..100?, name?, seed?, attack: true?}. A necromancer raises the dead between itself \
         and you, and they get up again until it falls or their bones are scattered; a \
         stormcaller calls the storm over the fight first. Their numbers are the bestiary's \
         (bandit_hexer, necromancer, unlicensed_mage). Answers its id.",
        r#"{"calling": "necromancer", "at": [12.0, 0.0, -8.0], "level": 30, "attack": true}"#,
        |world, args| {
            let key = args
                .get("calling")
                .and_then(Value::as_str)
                .unwrap_or("hexer");
            let calling = Vocation::from_key(key).ok_or_else(|| {
                format!("no calling \"{key}\": hexer, necromancer or stormcaller")
            })?;
            let at = point_arg(&args, "at").ok_or("\"at\" is required: [x, y, z]")?;
            let face = point_arg(&args, "face").unwrap_or(at + DVec3::NEG_Z);
            let level = args.get("level").and_then(Value::as_u64).map(|l| l as u32);
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(calling_defaults(calling).0);
            let seed = args.get("seed").and_then(Value::as_u64).map(|s| s as u32);
            let e = spawn_mage(world, calling, at, face, level, name, seed)?;
            if args.get("attack").and_then(Value::as_bool).unwrap_or(false)
                && let Some(h) = crate::flow::hero(world)
            {
                let _ = engine::core::registry::call_api(
                    world,
                    "npc.order",
                    json!({"ids": [e.to_bits()], "order": {"attack": h.to_bits()}}),
                );
            }
            Ok(json!({"id": e.to_bits(), "calling": calling.key()}))
        },
    );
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
        let w = caster_weapon_for(Vocation::Hexer, fc.rank, raw);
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
        assert!(caster_weapon_for(Vocation::Hexer, Rank::Master, raw).windup < w.windup);
        assert!(w.can_block, "it can raise a ward");
    }

    /// The test's body with another calling: a guild-trained caster of it, sure of its casts.
    fn called(app: &mut App, foe: Entity, calling: Vocation) {
        let fc = FoeCaster::of(calling, Rank::Journeyman, 11);
        let mut caster = fc.caster(16, FOE_SIDE + 1);
        caster.steady = true;
        app.world.entity_mut(foe).insert((fc, caster));
        if calling.knits() {
            app.world.entity_mut(foe).insert(Knitter::default());
        }
    }

    fn dead_of(app: &mut App, foe: Entity) -> usize {
        let mut q = app.world.query::<&Minion>();
        q.iter(&app.world)
            .filter(|m| m.cast.caster == Some(foe))
            .count()
    }

    #[test]
    fn a_necromancer_raises_its_dead_first_and_they_fall_with_it() {
        let (mut app, foe, hero) = app();
        called(&mut app, foe, Vocation::Necromancer);
        let hit_at = windup(&mut app, foe, hero, 1.2);
        step(&mut app, foe, 6);
        let c = app.world.get::<Casting>(foe).expect("gathering").clone();
        assert!(
            c.spell.design.cast == CastType::Summon,
            "its dead before anything else: {:?}",
            c.spell.design
        );
        step(&mut app, foe, 70);
        app.world.get_mut::<NpcCombat>(foe).unwrap().phase = AttackPhase::Recovery {
            until: hit_at + 0.5,
        };
        step(&mut app, foe, 90);
        assert!(dead_of(&mut app, foe) >= 1, "a skeleton stands for it");
        assert!(app.world.get::<Knitter>(foe).unwrap().alive);
        // It falls, and its dead with it.
        app.world.get_mut::<NpcVitals>(foe).unwrap().downed = true;
        step(&mut app, foe, 60);
        assert!(!app.world.get::<Knitter>(foe).unwrap().alive);
        assert_eq!(dead_of(&mut app, foe), 0, "they fall with their raiser");
    }

    #[test]
    fn the_dead_a_necromancer_raises_go_for_the_hero() {
        let (mut app, foe, hero) = app();
        app.add_systems(Update, report_living);
        // The hero as the game has them: the rules keep their health, on the player's side.
        app.world.entity_mut(hero).insert((
            crate::Hero,
            engine_rpg::Vitals::default(),
            Faction::PLAYER,
        ));
        step(&mut app, foe, 3);
        assert!(
            app.world.get::<Living>(hero).is_none(),
            "nothing is kept while no creature of magic's walks"
        );
        called(&mut app, foe, Vocation::Necromancer);
        let hit_at = windup(&mut app, foe, hero, 1.2);
        step(&mut app, foe, 76);
        app.world.get_mut::<NpcCombat>(foe).unwrap().phase = AttackPhase::Recovery {
            until: hit_at + 0.5,
        };
        step(&mut app, foe, 300);
        let fares = *app.world.get::<Living>(hero).expect("the hero is reported");
        assert!(!fares.down && fares.health > 0.99);
        assert!(app.world.get::<Living>(foe).is_some(), "and every NPC body");
        let mut q = app.world.query::<&Minion>();
        let dead: Vec<&Minion> = q
            .iter(&app.world)
            .filter(|m| m.cast.caster == Some(foe))
            .collect();
        assert!(!dead.is_empty());
        assert!(
            dead.iter().all(|m| m.target == Some(hero)),
            "its dead go for the hero, not past them"
        );
    }

    #[test]
    fn a_stormcaller_indoors_or_with_no_sky_throws_lightning_instead() {
        let (mut app, foe, hero) = app();
        called(&mut app, foe, Vocation::Stormcaller);
        windup(&mut app, foe, hero, 1.2);
        step(&mut app, foe, 6);
        let c = app.world.get::<Casting>(foe).expect("gathering").clone();
        assert!(
            c.spell.design.effects.iter().any(|e| e == "storm")
                && c.spell.design.cast != CastType::Rain,
            "no sky to call: {:?}",
            c.spell.design
        );
    }

    #[test]
    fn a_necromancers_gather_is_the_long_tell() {
        let hexer = caster_weapon_for(Vocation::Hexer, Rank::Journeyman, 10.0);
        let necro = caster_weapon_for(Vocation::Necromancer, Rank::Journeyman, 10.0);
        assert!(necro.windup > hexer.windup * 1.3);
        assert_eq!(calling_defaults(Vocation::Necromancer).0, "Necromancer");
        assert!(Vocation::Necromancer.knits() && !Vocation::Hexer.knits());
    }
}
