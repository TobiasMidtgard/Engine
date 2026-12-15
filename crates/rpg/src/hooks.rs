//! What the rest of the world does to a character: wounds, blows, kills, running, climbing and
//! falling teach skills and move vitals; what is worn sets the combat contract, the look and
//! the derived numbers.

use engine_core::prelude::*;
use engine_world::character::Appearance;
use engine_world::combat::{BodyHit, CombatSkills, ItemClass, Loadout};
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::{DamageEvent, DamageKind, Died, GameClock, TimeSkipped};

use crate::defeat::{Defeats, WentDown};
use crate::items::{
    ArmourWeight, Belongings, CLASSES, CharacterStats, FIST_DAMAGE, Slot, class_skill,
};
use crate::skills::{self, Rank, SkillUse, Skills};
use crate::stats::{self, Attributes, Progress, Vitals};
use crate::{RpgEvent, RpgEvents, RpgRecords, RpgSettings};

fn physical(kind: DamageKind) -> bool {
    matches!(
        kind,
        DamageKind::Blunt | DamageKind::Slash | DamageKind::Pierce | DamageKind::Ballistic
    )
}

fn name_of(names: &Query<&Name>, e: Entity) -> String {
    names
        .get(e)
        .map(|n| n.as_str().to_string())
        .unwrap_or_else(|_| "someone".into())
}

/// The most experience one blow teaches (about a heavy two-handed blow's damage), however
/// much it did.
pub const MOST_A_BLOW_TEACHES: f32 = 60.0;

/// Damage takes health from bodies whose health this module keeps, and teaches: the
/// attacker's weapon skill (a blow's base experience is the damage it did), the defender's
/// armour skill (half the damage taken while wearing armour).
/// What a hit reads and changes on the body it lands on.
type HitBody = (
    &'static mut Vitals,
    Option<&'static CharacterStats>,
    Has<Defeats>,
    Option<&'static crate::titles::TitleGuard>,
    Option<&'static mut crate::ascension::Beyond>,
    Option<&'static crate::afflictions::Afflicted>,
    Option<&'static mut crate::enchanting::Worn>,
    Option<&'static Transform>,
);

#[allow(clippy::too_many_arguments)]
pub fn take_damage(
    mut hits: MessageReader<DamageEvent>,
    mut died: MessageWriter<Died>,
    mut went_down: MessageWriter<WentDown>,
    mut uses: MessageWriter<SkillUse>,
    mut bodies: Query<HitBody>,
    attackers: Query<&Belongings, With<Skills>>,
    learners: Query<(), With<Skills>>,
    names: Query<&Name>,
    mut foes: Query<&mut crate::foes::FoeLevel>,
    difficulty: Option<Res<engine_world::combat::CombatDifficulty>>,
    records: Res<RpgRecords>,
    mut events: ResMut<RpgEvents>,
    clock: Option<Res<GameClock>>,
    (mut moments, mut stories, mut enchant_moments): (
        MessageWriter<crate::ascension::BeyondMoment>,
        MessageWriter<engine_world::StoryEvent>,
        MessageWriter<crate::enchanting::EnchantMoment>,
    ),
    mut body_hits: MessageReader<BodyHit>,
) {
    let tier = difficulty.map_or(Default::default(), |d| d.tier);
    // Blows the combat module judged on its own zones (its armour already counted).
    let judged: Vec<(Entity, Option<Entity>)> =
        body_hits.read().map(|b| (b.target, b.attacker)).collect();
    let today = clock.as_ref().map_or(0, |c| c.day());
    for hit in hits.read() {
        if hit.amount <= 0.0 {
            continue;
        }
        let mut amount = hit.amount;
        // Past the human limit, the one who struck: harder blows, and blows that drink.
        let (hit_scale, drain) = hit
            .source
            .filter(|s| *s != hit.target && hit.kind != DamageKind::Bleed)
            .and_then(|s| bodies.get(s).ok())
            .map(|(.., b, af, _, _)| {
                (
                    crate::afflictions::scale_of(b, af, "hit_scale"),
                    crate::afflictions::bonus_of(b, af, "drain"),
                )
            })
            .unwrap_or((1.0, 0.0));
        amount *= hit_scale;
        let mut dealt = 0.0;
        // A foe on the bestiary's numbers hits for its own damage, whatever its module swung,
        // on a body whose health this module keeps (the player's).
        if let Some(src) = hit.source
            && src != hit.target
            && hit.kind != DamageKind::Bleed
            && bodies.get(hit.target).is_ok_and(|(v, ..)| v.owns_health)
            && let Ok(mut f) = foes.get_mut(src)
        {
            amount = f.rescale(amount, tier);
        }
        // What the blow could teach: no more than a heavy blow's worth, and no more than the
        // health it took (a story's "killed outright" is a blow past all health).
        let mut teaches = amount.min(MOST_A_BLOW_TEACHES);
        if let Ok((mut v, stats, goes_down, guard, mut beyond, afflicted, mut worn, tf)) =
            bodies.get_mut(hit.target)
        {
            // Worn wards (Hushlined, Stormward against magic; Featherfall against a fall).
            if let Some(w) = worn.as_deref() {
                amount *= w.taken(hit.kind);
            }
            // The blood's weaknesses (fire on a vampire).
            if let Some(a) = afflicted {
                amount *= a.taken(hit.kind);
            }
            // Past the human limit: fire, cold and magic resisted (and a price's weakness),
            // nothing at all while Unbroken.
            if let Some(b) = beyond.as_deref() {
                amount *= b.taken(hit.kind);
                if b.unbroken_s > 0.0 {
                    amount = 0.0;
                }
            }
            // Titles worn (Army of One surrounded, Shield of the Weak's ward) take some off.
            if let Some(g) = guard
                && physical(hit.kind)
            {
                amount *= g.taken.clamp(0.0, 1.0);
            }
            // Armour over the part that is hit (crate::wounds), on blows nobody judged on its
            // own zones: bites, arrows, traps. A foe's own hide or plate (the bestiary's
            // armour) where it wears nothing better.
            if physical(hit.kind) && !judged.contains(&(hit.target, hit.source)) {
                let zone = tf.map_or(engine_world::combat::BodyZone::Chest, |t| {
                    if hit.point == DVec3::ZERO || hit.point == t.translation {
                        engine_world::combat::BodyZone::Chest
                    } else {
                        crate::wounds::zone_at(hit.point.y - t.translation.y)
                    }
                });
                let worn = stats.map_or(0.0, |s| s.armour[crate::wounds::piece_of(zone)]);
                let hide = foes
                    .get(hit.target)
                    .ok()
                    .and_then(|f| records.foes.get(&f.kind))
                    .map_or(0.0, |d| crate::wounds::bestiary_armour(&d.armour));
                let rating = worn.max(hide);
                if rating > 0.0 {
                    amount = crate::wounds::armour_cut(amount, rating, hit.kind);
                }
            }
            if let Some(s) = stats {
                amount *= match hit.kind {
                    DamageKind::Fire => 1.0 - s.resist_fire,
                    DamageKind::Cold => 1.0 - s.resist_frost,
                    _ => 1.0,
                };
                if physical(hit.kind)
                    && let Some(skill) = s.armour_weight.skill()
                    && learners.contains(hit.target)
                {
                    let felt = amount.min(MOST_A_BLOW_TEACHES);
                    uses.write(SkillUse::new(hit.target, skill, felt * 0.5).on(format!(
                            "foe:{}",
                            hit.source.map_or("the world".into(), |a| name_of(&names, a))
                        )));
                }
            }
            if v.owns_health && !v.down {
                teaches = teaches.min(v.health.max(0.0));
                // Endurance keeps you standing while the fight lasts (the toll comes after);
                // Step back from death leaves you a breath, once a day.
                if let Some(b) = beyond.as_deref_mut()
                    && v.health - amount < 1.0
                {
                    let breath = (v.health - 1.0).max(0.0);
                    if b.has("unfalling") && b.fighting {
                        b.toll += amount - breath;
                        amount = breath;
                    } else if v.health - amount <= 0.0
                        && b.has("cheat_death")
                        && b.returned_day != Some(today)
                    {
                        b.returned_day = Some(today);
                        amount = breath;
                        moments.write(crate::ascension::BeyondMoment {
                            who: hit.target,
                            what: "cheated_death".into(),
                            id: b.road.clone(),
                            at: hit.point,
                        });
                        stories.write(engine_world::StoryEvent {
                            kind: "cheated_death".into(),
                            actor: Some(hit.target),
                            target: hit.source,
                            item: b.road.clone(),
                            place: String::new(),
                            amount: f64::from(hit.amount),
                        });
                    }
                }
                // Second wind (worn work): once a day a killing blow leaves you standing.
                if let Some(w) = worn.as_deref_mut()
                    && v.health - amount <= 0.0
                    && w.has("second_wind")
                    && w.second_wind_day != Some(today)
                {
                    w.second_wind_day = Some(today);
                    amount = (v.health - 1.0).max(0.0);
                    enchant_moments.write(crate::enchanting::EnchantMoment {
                        who: hit.target,
                        what: "second_wind".into(),
                        id: "second_wind".into(),
                        at: hit.point,
                        to: None,
                        target: hit.source,
                    });
                    stories.write(engine_world::StoryEvent {
                        kind: "second_wind".into(),
                        actor: Some(hit.target),
                        target: hit.source,
                        item: "second_wind".into(),
                        place: String::new(),
                        amount: f64::from(hit.amount),
                    });
                }
                dealt = amount.min(v.health.max(0.0));
                v.health -= amount;
                if hit.kind != DamageKind::Bleed {
                    v.since_hurt_s = 0.0;
                    if physical(hit.kind) {
                        v.poise = (v.poise - amount * 0.5).max(0.0);
                    }
                }
                if v.health <= 0.0 && goes_down {
                    // The player: who did it decides what follows (`defeat`).
                    v.health = 0.0;
                    v.down = true;
                    went_down.write(WentDown {
                        who: hit.target,
                        by: hit.source,
                        cause: hit.kind,
                        point: hit.point,
                        outcome: None,
                    });
                } else if v.health <= 0.0 {
                    v.health = 0.0;
                    v.down = true;
                    died.write(Died {
                        entity: hit.target,
                        killer: hit.source,
                        cause: hit.kind,
                        point: hit.point,
                    });
                    events.push(RpgEvent::Down { who: hit.target });
                }
            }
        }
        let Some(attacker) = hit.source else {
            continue;
        };
        if drain > 0.0
            && dealt > 0.0
            && attacker != hit.target
            && let Ok((mut av, ..)) = bodies.get_mut(attacker)
            && !av.down
        {
            av.health = (av.health + dealt * drain).min(av.max_health);
        }
        if attacker == hit.target || !physical(hit.kind) {
            continue;
        }
        if let Ok(bag) = attackers.get(attacker) {
            let skill = bag
                .main_hand(&records)
                .map(|d| {
                    d.skill
                        .clone()
                        .unwrap_or_else(|| class_skill(d.class).to_string())
                })
                .unwrap_or_else(|| "unarmed".to_string());
            uses.write(
                SkillUse::new(attacker, &skill, teaches)
                    .on(format!("foe:{}", name_of(&names, hit.target))),
            );
        }
    }
}

/// A blocked blow teaches the shield (or the parrying weapon).
pub fn blocks(
    mut hits: MessageReader<BodyHit>,
    mut uses: MessageWriter<SkillUse>,
    bags: Query<&Belongings, With<Skills>>,
    records: Res<RpgRecords>,
    names: Query<&Name>,
) {
    for hit in hits.read() {
        if hit.blocked_by.is_none() {
            continue;
        }
        let Ok(bag) = bags.get(hit.target) else {
            continue;
        };
        let skill = match bag.off_hand(&records) {
            Some(d) if d.class == ItemClass::Shield => "shields".to_string(),
            _ => bag
                .main_hand(&records)
                .map(|d| {
                    d.skill
                        .clone()
                        .unwrap_or_else(|| class_skill(d.class).to_string())
                })
                .unwrap_or_else(|| "unarmed".into()),
        };
        let xp = 4.0 + (hit.energy_j / 20.0).min(16.0);
        let foe = hit
            .attacker
            .map_or("someone".into(), |a| name_of(&names, a));
        uses.write(SkillUse::new(hit.target, &skill, xp).on(format!("foe:{foe}")));
    }
}

/// Killing teaches the killer: character experience for the victim's level (deeds count, not
/// only skill points: wiki play/progression.md, "Experience").
///
/// A foe on the bestiary's numbers ([`crate::foes::FoeLevel`]) is worth its own experience instead,
/// more for the first of its kind and less for each repeat at its level ([`crate::foes`]).
pub fn kills(
    mut deaths: MessageReader<Died>,
    mut killers: Query<(&mut Progress, Option<&mut crate::foes::Bestiary>)>,
    foes: Query<&crate::foes::FoeLevel>,
    settings: Res<RpgSettings>,
    mut events: ResMut<RpgEvents>,
    mut commands: Commands,
) {
    for d in deaths.read() {
        let Some(k) = d.killer else { continue };
        if k == d.entity {
            continue;
        }
        let foe = foes.get(d.entity).ok().cloned();
        let level = killers.get(d.entity).map_or(1, |(p, _)| p.level).max(1);
        let Ok((mut p, book)) = killers.get_mut(k) else {
            continue;
        };
        let mut out = Vec::new();
        match foe {
            Some(f) => {
                let mut fresh = crate::foes::Bestiary::default();
                let had = book.is_some();
                let b = match book {
                    Some(b) => b.into_inner(),
                    None => &mut fresh,
                };
                crate::foes::credit(k, &f, b, &mut p, &mut out);
                if !had {
                    commands.entity(k).insert(fresh);
                }
            }
            None => p.gain_xp(k, settings.kill_xp * level as f32, &mut out),
        }
        events.0.extend(out);
    }
}

/// Every [`SkillUse`] this frame, applied.
pub fn skill_uses(
    mut uses: MessageReader<SkillUse>,
    mut bodies: Query<(
        &mut Skills,
        Option<&mut Progress>,
        Option<&crate::ascension::Beyond>,
    )>,
    records: Res<RpgRecords>,
    settings: Res<RpgSettings>,
    mut events: ResMut<RpgEvents>,
) {
    for u in uses.read() {
        let Ok((mut skills, progress, beyond)) = bodies.get_mut(u.who) else {
            continue;
        };
        let mut out = Vec::new();
        let mut p = progress;
        // A borrowed spark learns faster (a road's gift).
        let mut u = u.clone();
        u.xp *= beyond.map_or(1.0, |b| b.scale("learn_scale"));
        skills::apply_use(
            u.who,
            &mut skills,
            p.as_deref_mut(),
            &u,
            &records,
            &settings,
            &mut out,
        );
        events.0.extend(out);
    }
}

/// Experience per meter of each kind of movement (see [`motion`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionRates {
    /// Athletics, per meter sprinted and swum.
    pub sprint: f32,
    pub swim: f32,
    /// Climbing, per meter climbed up or down and per meter across.
    pub climb_up: f32,
    pub climb_across: f32,
    /// Acrobatics, per meter of wall run and per meter mantled up.
    pub wall_run: f32,
    pub mantle_up: f32,
    /// Sneak, per meter moved crouched.
    pub crouch: f32,
}

/// The rates [`motion`] teaches at.
pub const MOTION_XP: MotionRates = MotionRates {
    sprint: 1.1,
    swim: 1.6,
    climb_up: 11.0,
    climb_across: 2.0,
    wall_run: 3.0,
    mantle_up: 5.0,
    crouch: 1.5,
};

/// Distance and height a body has moved, per kind of movement, until it is worth a lesson.
#[derive(Component, Debug, Clone, Default)]
pub struct MotionTally {
    last: Option<DVec3>,
    was_air: bool,
    air_top: f64,
    athletics: f32,
    climbing: f32,
    acrobatics: f32,
    sneak: f32,
}

/// Sprinting and swimming teach Athletics, climbing Climbing, wall runs, mantles and long
/// falls landed Acrobatics, moving while crouched Sneak.
///
/// The rates per meter ([`MOTION_XP`]) are set so a body skill reaches Apprentice (25, from an
/// origin's 10) in about as much play as a weapon skill does from its blows (some 260): about
/// 4 km sprinted, 400 m climbed, 1.5 km of wall runs or 3 km crept. The editor's Balance view
/// found the first rates 10 to 75 times slower (44 km of sprinting, 222 km of creeping).
#[allow(clippy::type_complexity)]
pub fn motion(
    mut commands: Commands,
    mut bodies: Query<
        (
            Entity,
            &Transform,
            &LocomotionState,
            Option<&mut MotionTally>,
            Option<&CharacterStats>,
        ),
        With<Skills>,
    >,
    mut uses: MessageWriter<SkillUse>,
    settings: Res<RpgSettings>,
) {
    if !settings.motion_xp {
        return;
    }
    for (e, t, loc, tally, stats) in &mut bodies {
        let Some(mut tally) = tally else {
            commands.entity(e).insert(MotionTally {
                last: Some(t.translation),
                ..Default::default()
            });
            continue;
        };
        let p = t.translation;
        let Some(last) = tally.last.replace(p) else {
            continue;
        };
        let step = p - last;
        // Teleports and world shifts are not walks.
        if step.length() > 20.0 {
            tally.was_air = false;
            continue;
        }
        let h = (step.x * step.x + step.z * step.z).sqrt() as f32;
        let dy = step.y as f32;
        let r = &MOTION_XP;
        match loc.mode {
            LocomotionMode::Sprint => tally.athletics += r.sprint * h,
            LocomotionMode::Swim => tally.athletics += r.swim * h,
            LocomotionMode::Climb => tally.climbing += r.climb_up * dy.abs() + r.climb_across * h,
            LocomotionMode::WallRun => tally.acrobatics += r.wall_run * h,
            LocomotionMode::Mantle => tally.acrobatics += r.mantle_up * dy.max(0.0),
            LocomotionMode::Crouch if h > 0.0 => tally.sneak += r.crouch * h,
            _ => {}
        }
        let air = !loc.grounded && matches!(loc.mode, LocomotionMode::Air);
        if air {
            if !tally.was_air {
                tally.air_top = p.y;
            }
            tally.air_top = tally.air_top.max(p.y);
        } else if tally.was_air {
            let fall = (tally.air_top - p.y) as f32;
            if fall > 2.5 {
                let safe = stats.map_or(3.0, |s| s.safe_fall_m).max(1.0);
                uses.write(
                    SkillUse::new(e, "acrobatics", 3.0 * fall).difficulty(50.0 * fall / safe),
                );
            }
        }
        let t = &mut *tally;
        t.was_air = air;
        for (skill, bucket) in [
            ("athletics", &mut t.athletics),
            ("climbing", &mut t.climbing),
            ("acrobatics", &mut t.acrobatics),
            ("sneak", &mut t.sneak),
        ] {
            if *bucket >= 2.0 {
                uses.write(SkillUse::new(e, skill, *bucket));
                *bucket = 0.0;
            }
        }
    }
}

/// Vital maxima follow attributes, level, magic and armour; stamina mirrors the movement
/// module's while it keeps one; the rest regenerate; food and potions heal over time.
#[allow(clippy::type_complexity)]
pub fn vitals(
    time: Res<Time>,
    clock: Option<Res<GameClock>>,
    settings: Res<RpgSettings>,
    records: Res<RpgRecords>,
    mut bodies: Query<(
        &mut Vitals,
        &Attributes,
        Option<&mut Progress>,
        Option<&mut Skills>,
        Option<&CharacterStats>,
        Option<&LocomotionState>,
        Option<&crate::survival::Needs>,
        Option<&crate::ascension::Beyond>,
        Option<&crate::afflictions::Afflicted>,
        Option<&crate::enchanting::Worn>,
        Option<&engine_world::combat::BodyInjuries>,
        Option<&crate::potions::Effects>,
    )>,
) {
    // The maxima follow the level and attributes even while the game is paused (a level
    // gained in a menu shows on the sheet, and a save made there keeps the new tops); the
    // pools only fill while time runs.
    let dt = time.delta_secs();
    let game_dt = match &clock {
        Some(c) => c.game_seconds(f64::from(dt)) as f32,
        None => dt * settings.timescale,
    };
    for (mut v, a, progress, skills, stats, loc, needs, beyond, afflicted, worn, wounds, fx) in
        &mut bodies
    {
        let numb = fx.is_some_and(crate::potions::Effects::numb);
        let hurt = wounds
            .filter(|_| !numb)
            .map(crate::wounds::effects)
            .unwrap_or_default();
        let potion_regen = fx.map_or(1.0, crate::potions::Effects::stamina_regen);
        let scale = |k: &str| crate::afflictions::scale_of(beyond, afflicted, k);
        // A fever counts the constitution lower.
        let mut a = *a;
        a.endurance = (a.endurance
            + crate::afflictions::bonus_of(beyond, afflicted, "endurance").round() as i32)
            .max(1);
        let a = &a;
        let (level, being) = progress
            .as_ref()
            .map_or((1, Default::default()), |p| (p.level, p.being));
        let best_magic = skills.as_ref().map_or(0, |s| s.best_magic(&records));
        let poise = stats.map_or(0.0, |s| s.armour_poise);
        let mut max = stats::maxima(a, level, being, best_magic, poise);
        // A road's gift or price past the human limit.
        max[0] *= scale("health_scale");
        max[1] *= scale("stamina_scale");
        max[3] *= scale("poise_scale");
        // Cold, heat, hunger and weariness take the stamina ceiling down (Skyrim's survival).
        if let Some(n) = needs {
            max[1] *= n.stamina_factor();
        }
        let v = &mut *v;
        for (cur, top, new) in [
            (&mut v.health, &mut v.max_health, max[0]),
            (&mut v.stamina, &mut v.max_stamina, max[1]),
            (&mut v.mana, &mut v.max_mana, max[2]),
            (&mut v.poise, &mut v.max_poise, max[3]),
        ] {
            if new > *top {
                *cur += new - *top;
            }
            *top = new;
            *cur = cur.clamp(0.0, new);
        }
        if dt <= 0.0 {
            continue;
        }
        v.since_hurt_s += dt;
        if settings.regen {
            match loc {
                Some(l) => v.stamina = l.stamina.clamp(0.0, 1.0) * v.max_stamina,
                None => {
                    let k = (1.0 + stats.map_or(0.0, |s| s.costs.stamina_regen))
                        * needs.map_or(1.0, |n| n.stamina_regen())
                        * hurt.stamina_regen
                        * potion_regen;
                    v.stamina = (v.stamina + 0.25 * v.max_stamina * k * dt).min(v.max_stamina);
                }
            }
            if v.since_hurt_s > 3.0 {
                v.poise = (v.poise + 0.5 * v.max_poise * dt).min(v.max_poise);
            }
            // Worn work: Clarity quickens mana's return; every worn enchantment draws on it.
            let worn_mana = worn.map_or(1.0, |w| w.scale("mana_regen_scale") * (1.0 - w.draw));
            let mana_rate = (0.01 + 0.002 * a.attunement as f32)
                * scale("mana_regen_scale")
                * worn_mana
                * hurt.mana_regen;
            v.mana = (v.mana + mana_rate * v.max_mana * dt).min(v.max_mana);
            if !v.down && v.since_hurt_s > 10.0 {
                let rate = 0.004 * (1.0 + a.endurance as f32 / 10.0) * scale("regen_scale");
                v.health = (v.health + rate * v.max_health * dt).min(v.max_health);
            }
        }
        if v.healing > 0.0 && !v.down {
            let h = v.healing.min(v.healing_rate.max(1.0) * dt);
            v.healing -= h;
            v.health = (v.health + h * scale("healed_scale")).min(v.max_health);
        }
        if v.down && v.health > 0.0 {
            v.down = false;
        }
        if let Some(mut p) = progress
            && p.rested_s > 0.0
        {
            p.rested_s = (p.rested_s - game_dt).max(0.0);
        }
        if let Some(mut s) = skills
            && !s.heat.is_empty()
        {
            skills::cool(&mut s, dt, settings.novelty_half_life_s);
        }
    }
}

/// What is worn sets the combat contract (`Loadout`, `CombatSkills`), the look
/// (`Appearance`) and the derived numbers ([`CharacterStats`]).
#[allow(clippy::type_complexity)]
pub fn equipment(
    mut commands: Commands,
    records: Res<RpgRecords>,
    mut bodies: Query<(
        Entity,
        &mut Belongings,
        Option<&Skills>,
        Option<&Attributes>,
        Option<&Progress>,
        Option<&mut Loadout>,
        Option<&mut CombatSkills>,
        Option<&mut Appearance>,
        Option<&mut CharacterStats>,
        Option<&crate::keepsakes::Honed>,
        Option<&crate::horses::CarryExtra>,
        Option<&crate::ascension::Beyond>,
        Option<&mut crate::enchanting::Worn>,
        Option<&engine_world::combat::BodyInjuries>,
        Option<&crate::potions::Effects>,
    )>,
    clock: Option<Res<engine_world::GameClock>>,
) {
    let no_skills = Skills::default();
    let no_attributes = Attributes::default();
    let now = clock.as_ref().map(|c| c.total_hours());
    for (
        e,
        mut bag,
        skills,
        attrs,
        progress,
        loadout,
        combat,
        look,
        stats,
        honed,
        extra,
        beyond,
        worn,
        wounds,
        effects,
    ) in &mut bodies
    {
        let skills = skills.unwrap_or(&no_skills);
        let a = attrs.unwrap_or(&no_attributes);
        let being = progress.map_or(Default::default(), |p| p.being);
        let edge = crate::keepsakes::honed_mult(honed, now);
        let mut new_stats = derive_edged(&bag, skills, a, being, &records, edge);
        // A horse's saddlebags near (crate::horses).
        if let Some(x) = extra
            && x.kg > 0.0
        {
            new_stats.carry_limit_kg += x.kg;
            new_stats.overloaded = new_stats.carried_kg > new_stats.carry_limit_kg;
        }
        // A road's frame or burden past the human limit.
        if let Some(kg) = beyond.map(|b| b.bonus("carry_kg")).filter(|kg| *kg != 0.0) {
            new_stats.carry_limit_kg = (new_stats.carry_limit_kg + kg).max(0.0);
            new_stats.overloaded = new_stats.carried_kg > new_stats.carry_limit_kg;
        }
        // Enchanted work worn and tools carried (crate::enchanting).
        let has_work = bag.stacks.iter().any(|s| s.enchant.is_some());
        match (worn, has_work) {
            (Some(mut w), _) => {
                let mut new_worn = crate::enchanting::worn_of(&bag, &records, Some(skills));
                new_worn.second_wind_day = w.second_wind_day;
                new_worn.apply(&mut new_stats);
                if *w != new_worn {
                    *w = new_worn;
                }
            }
            (None, true) => {
                let new_worn = crate::enchanting::worn_of(&bag, &records, Some(skills));
                new_worn.apply(&mut new_stats);
                commands.entity(e).insert(new_worn);
            }
            (None, false) => {}
        }
        // Wounds: a hurt head fizzles spells, a hurt sword arm hits softer (crate::wounds);
        // numbed, they don't count.
        if let Some(w) = wounds
            && !effects.is_some_and(crate::potions::Effects::numb)
        {
            crate::wounds::effects(w).apply(&mut new_stats);
        }
        // Potions and poisons on the body (crate::potions).
        if let Some(f) = effects {
            f.apply(&mut new_stats);
        }
        match stats {
            Some(mut s) => {
                if *s != new_stats {
                    *s = new_stats;
                }
            }
            None => {
                commands.entity(e).insert(new_stats);
            }
        }
        let main = bag.main_hand(&records);
        let off = bag.off_hand(&records);
        let new_loadout = Loadout {
            main: main.map_or(ItemClass::None, |d| d.class),
            off: off.map_or(ItemClass::None, |d| d.class),
            two_handed: main.is_some_and(|d| d.two_handed || d.class.needs_both_hands()),
        };
        match loadout {
            Some(mut l) => {
                if *l != new_loadout {
                    *l = new_loadout;
                }
            }
            None => {
                commands.entity(e).insert(new_loadout);
            }
        }
        let best_magic = skills.best_magic(&records);
        let new_combat = CombatSkills {
            weapons: CLASSES
                .iter()
                .map(|&c| {
                    let level = if c == ItemClass::SpellFocus {
                        best_magic
                    } else {
                        skills.level(class_skill(c))
                    };
                    (c, level as f32 / 100.0)
                })
                .collect(),
            off_hand: skills.level("off_hand") as f32 / 100.0,
        };
        match combat {
            Some(mut c) => {
                if *c != new_combat {
                    *c = new_combat;
                }
            }
            None => {
                commands.entity(e).insert(new_combat);
            }
        }
        if bag.dirty {
            bag.dirty = false;
            if let Some(mut look) = look {
                dress(&bag, &records, &mut look);
            }
        }
    }
}

/// Puts what is worn on the body's look. Leaves the look alone when nothing worn has one.
pub fn dress(bag: &Belongings, records: &RpgRecords, a: &mut Mut<Appearance>) {
    let worn: Vec<_> = bag.worn(records).collect();
    if !worn.iter().any(|(_, d)| d.look.is_some()) {
        return;
    }
    let look_in = |slot: Slot| {
        worn.iter()
            .find(|(s, d)| {
                s.worn == Some(slot) || (slot == Slot::Body && d.slots.contains(&Slot::Body))
            })
            .and_then(|(_, d)| d.look.as_ref())
    };
    let clothes = look_in(Slot::Clothes);
    let body = look_in(Slot::Body);
    let legs = worn
        .iter()
        .find(|(_, d)| d.slots.contains(&Slot::Legs))
        .and_then(|(_, d)| d.look.as_ref());
    let head = worn
        .iter()
        .find(|(_, d)| d.slots.contains(&Slot::Head))
        .and_then(|(_, d)| d.look.as_ref());
    let pick = |f: &dyn Fn(&crate::items::ItemLook) -> Option<String>,
                order: &[Option<&crate::items::ItemLook>]| {
        order.iter().flatten().find_map(|l| f(l))
    };
    let top = pick(&|l| l.top.clone(), &[body, clothes]).unwrap_or_else(|| "none".into());
    let top_color = [body, clothes].iter().flatten().find_map(|l| l.top_color);
    let bottom =
        pick(&|l| l.bottom.clone(), &[legs, clothes, body]).unwrap_or_else(|| "shorts".into());
    let bottom_color = [legs, clothes, body]
        .iter()
        .flatten()
        .find_map(|l| l.bottom_color);
    let headgear = pick(&|l| l.headgear.clone(), &[head]).unwrap_or_else(|| "none".into());
    let accent_on = pick(&|l| l.accent_on.clone(), &[clothes, body]);
    let accent = [clothes, body].iter().flatten().find_map(|l| l.accent);
    let mut hide: Vec<String> = Vec::new();
    for (_, d) in &worn {
        for h in d.look.iter().flat_map(|l| l.hide.iter()) {
            if !hide.contains(h) {
                hide.push(h.clone());
            }
        }
    }
    let o = &a.outfit;
    let changed = o.top != top
        || o.bottom != bottom
        || top_color.is_some_and(|c| c != o.top_color)
        || bottom_color.is_some_and(|c| c != o.bottom_color)
        || accent_on.as_ref().is_some_and(|x| *x != o.accent_on)
        || accent.is_some_and(|c| c != o.accent)
        || a.headgear != headgear
        || a.hide != hide;
    if !changed {
        return;
    }
    let a = &mut **a;
    a.outfit.top = top;
    a.outfit.bottom = bottom;
    if let Some(c) = top_color {
        a.outfit.top_color = c;
    }
    if let Some(c) = bottom_color {
        a.outfit.bottom_color = c;
    }
    a.outfit.accent_on = accent_on.unwrap_or_else(|| "none".into());
    if let Some(c) = accent {
        a.outfit.accent = c;
    }
    a.headgear = headgear;
    a.hide = hide;
}

/// The derived numbers of a body.
pub fn derive(
    bag: &Belongings,
    skills: &Skills,
    a: &Attributes,
    being: stats::Being,
    records: &RpgRecords,
) -> CharacterStats {
    derive_edged(bag, skills, a, being, records, 1.0)
}

/// [`derive`] with `edge` the honed edge's damage on a blade in hand
/// ([`crate::keepsakes::honed_mult`], 1 for none).
pub fn derive_edged(
    bag: &Belongings,
    skills: &Skills,
    a: &Attributes,
    being: stats::Being,
    records: &RpgRecords,
    edge: f32,
) -> CharacterStats {
    let mut s = CharacterStats {
        carried_kg: bag.weight(records),
        carry_limit_kg: stats::carry_limit(a),
        followers: stats::followers(a),
        safe_fall_m: stats::safe_fall_m(a, skills.level("acrobatics"), being),
        ..Default::default()
    };
    let mut keep = [1.0f32; 3];
    let mut clothes = 0.0f32;
    for (stack, d) in bag.worn(records) {
        s.carry_limit_kg += d.carry_bonus_kg;
        s.sneak_bonus += d.sneak;
        s.spell_power += d.spell_power;
        s.fizzle += d.fizzle;
        for (k, el) in ["fire", "frost", "storm"].into_iter().enumerate() {
            if let Some(r) = d.resist.get(el) {
                keep[k] *= 1.0 - r.clamp(0.0, 1.0);
            }
        }
        let Some(arm) = d.armour else { continue };
        // Battered stops a quarter less, broken nothing (crate::wounds); well made adds 15% or
        // 30% (crafting).
        let condition = crate::wounds::condition_keeps(stack.condition) * stack.quality.gear();
        if d.slots.contains(&Slot::Clothes) {
            clothes = clothes.max(arm.rating * condition);
            continue;
        }
        if arm.weight > ArmourWeight::Clothing {
            s.armour_weight = s.armour_weight.max(arm.weight);
        }
        s.armour_poise += arm.poise;
        for (k, piece) in Slot::PIECES.into_iter().enumerate() {
            if !d.slots.contains(&piece) {
                continue;
            }
            let first = d.slots.first() == Some(&piece) || piece == Slot::Body;
            let r = if first || arm.rating_elsewhere <= 0.0 {
                arm.rating
            } else {
                arm.rating_elsewhere
            };
            s.armour[k] = s.armour[k].max(r * condition);
        }
    }
    // Clothes under armour: their rating on the body, half on arms and legs, where bare.
    for (k, f) in [(2usize, 1.0f32), (3, 0.5), (5, 0.5)] {
        if s.armour[k] <= 0.0 {
            s.armour[k] = clothes * f;
        }
    }
    s.resist_fire = 1.0 - keep[0];
    s.resist_frost = 1.0 - keep[1];
    s.resist_storm = 1.0 - keep[2];
    let mut costs = s.armour_weight.costs();
    if s.armour_weight >= ArmourWeight::Medium {
        let cut = match skills.rank("heavy_armour") {
            Rank::Adept => 0.25,
            r if r >= Rank::Expert => 0.5,
            _ => 0.0,
        };
        costs.stamina_regen *= 1.0 - cut;
        costs.sprint *= 1.0 - cut;
        costs.fizzle *= 1.0 - cut;
    }
    s.costs = costs;
    s.fizzle += costs.fizzle;
    s.overloaded = s.carried_kg > s.carry_limit_kg;
    let main = bag.main_hand(records);
    let skill = main
        .map(|d| {
            d.skill
                .clone()
                .unwrap_or_else(|| class_skill(d.class).to_string())
        })
        .unwrap_or_else(|| "unarmed".into());
    let rank = skills.rank(&skill);
    let made = bag
        .stacks
        .iter()
        .find(|st| st.worn == Some(Slot::MainHand))
        .map_or(1.0, |st| {
            st.quality.gear() * crate::wounds::condition_keeps(st.condition)
        });
    let edge = if crate::keepsakes::sharp(records, bag) {
        edge
    } else {
        1.0
    };
    let base = main.map_or(FIST_DAMAGE, |d| d.damage * made * edge);
    let melee = main.is_none_or(|d| !matches!(d.class, ItemClass::Bow | ItemClass::Firearm));
    s.damage_mult = rank.damage_mult() * if melee { stats::strength_mult(a) } else { 1.0 };
    s.melee_damage = base * s.damage_mult;
    s.weapon_skill = skill;
    s.swing_speed = 1.0 + rank.speed_bonus();
    s
}

/// The bodies the hours act on: vitals, progress, skills, and whether they lay knocked out.
type Waiters<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Vitals,
        Option<&'static mut Progress>,
        Option<&'static mut Skills>,
        Option<&'static crate::defeat::Defeats>,
    ),
>;

/// The clock jumped (a wait, a sleep, a ride): the hours heal, rest and cool as if lived.
pub fn waited(
    mut skips: MessageReader<TimeSkipped>,
    mut bodies: Waiters,
    settings: Res<RpgSettings>,
) {
    let hours: f64 = skips.read().map(|s| s.hours.max(0.0)).sum();
    if hours <= 0.0 {
        return;
    }
    let h = hours as f32;
    for (mut v, progress, skills, defeats) in &mut bodies {
        // Hours lying knocked out heal nothing: you wake as hurt as `defeat::wake` says.
        let knocked_out = defeats.is_some_and(|d| d.down.is_some());
        if !v.down && !knocked_out {
            // A night's sleep (8 hours) brings health all the way back.
            let heal = v.max_health * (h / 8.0).min(1.0);
            v.health = (v.health + heal).min(v.max_health);
        }
        v.stamina = v.max_stamina;
        v.mana = v.max_mana;
        v.poise = v.max_poise;
        v.healing = 0.0;
        if let Some(mut p) = progress {
            p.rested_s = (p.rested_s - h * 3600.0).max(0.0);
        }
        if let Some(mut s) = skills {
            skills::cool(&mut s, h * 3600.0, settings.novelty_half_life_s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body skill reaches Apprentice from an origin's 10 in a few kilometers of its movement,
    /// not tens or hundreds (the editor's Balance view, 2026-12-05).
    #[test]
    fn body_skills_reach_apprentice_in_an_evenings_play() {
        let settings = RpgSettings::default();
        let need: f32 = (10..25).map(|l| crate::skills::cost(l, &settings)).sum();
        let r = MOTION_XP;
        for (what, per_m, lo, hi) in [
            ("sprinting", r.sprint, 2_000.0, 6_000.0),
            ("climbing up", r.climb_up, 200.0, 800.0),
            ("wall running", r.wall_run, 800.0, 3_000.0),
            ("creeping", r.crouch, 1_500.0, 5_000.0),
        ] {
            let m = need / per_m;
            assert!((lo..hi).contains(&m), "{what}: {m:.0} m to Apprentice");
        }
    }
}
