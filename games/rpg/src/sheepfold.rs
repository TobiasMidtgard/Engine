//! The sheepfold east of the farm: a drystone pen 14 by 11 m with its gate toward the yard,
//! the farm's ten sheep in it, and the wolves the Valley opening sends at dawn.
//!
//! The farm's dog takes the flock out to the open grass south of the fold at eight in the
//! morning (after the Valley hand's dawn at the fold) and brings it back in at half past four,
//! while there is still light, through the field gate in the fold's south wall (the NPC
//! module's droves: [`FoldDog`], [`FoldGate`]). At dawn the flock is penned.
//!
//! The raid itself is the NPC module's (`engine_npc::raid`): a pack of [`Raider`]s approaches,
//! circles, strikes (feinting at whoever guards the fold) and drags a sheep off toward the
//! woods, and breaks off when two wolves are hurt. The game builds the fold and sends the pack:
//! `game.wolves {count, from}` (quests call it at their dawn stage).

use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::{SpotKind, UseSpot};
use engine_npc::drove::{FoldDog, FoldGate};
use engine_npc::raid::{Fold, Folded, Raider};
use engine_npc::wildlife::{Animal, Herd, Species};
use serde_json::{Value, json};

use crate::stage::{Site, block, mat};

/// The fold's middle, in the farm's frame (east of the yard's fence, which ends at x 16).
pub const FOLD: DVec3 = DVec3::new(24.5, 0.0, -4.0);
/// Its outer half size (x, z).
pub const FOLD_HALF: [f64; 2] = [7.0, 5.5];
/// Its name: quests and places call it so.
pub const FOLD_NAME: &str = "sheepfold";
/// Where the pack comes from and drags its kill to (the farm's frame): the woods to the east.
pub const WOODS: DVec3 = DVec3::new(75.0, 0.0, -35.0);
/// The shepherd's record id: the owner of his places at the fold.
const SHEPHERD: &str = "npc.shepherd";
/// The flock's herd id (the NPC module keeps herds together by it).
const FLOCK: u32 = 4_100;
/// The pack's.
const PACK: u32 = 4_200;
const WALL: f64 = 0.5;
const WALL_H: f32 = 1.1;
const GATE: f64 = 2.6;
/// The field gate in the south wall the flock goes out to pasture by: its middle along the wall
/// (the fold's frame, x) and how wide it is.
const FIELD_GATE_X: f64 = 2.0;
const FIELD_GATE: f64 = 3.2;
/// The pasture, in the fold's frame (x, z): the open grass south of the fold, away from the yard.
/// The dog runs round the fold's walls (never into them) to get behind the flock.
pub const PASTURE: [f32; 2] = [7.0, 30.0];
/// The dog lets the flock out at this hour and brings it in at this one (game clock).
const OUT_HOUR: f64 = 8.0;
const IN_HOUR: f64 = 16.5;
/// How far the flock roams at pasture, m.
const PASTURE_RANGE: f32 = 13.0;
/// Where the dog keeps when it isn't driving the flock (the farm's frame): in the field by the
/// field gate.
const DOG_HOME: DVec3 = DVec3::new(30.0, 0.0, 6.0);

/// Whether a point (the farm's frame) is on the flock's way out: the grass from the field gate
/// to the pasture, and the pasture itself. The yard's trees keep off it.
pub fn on_the_flocks_way(at: DVec3) -> bool {
    let p = DVec2::new(at.x - FOLD.x, at.z - FOLD.z);
    let gate = DVec2::new(FIELD_GATE_X, FOLD_HALF[1]);
    let pasture = DVec2::new(f64::from(PASTURE[0]), f64::from(PASTURE[1]));
    let along = pasture - gate;
    let t = ((p - gate).dot(along) / along.length_squared()).clamp(0.0, 1.0);
    p.distance(gate + along * t) < 5.0 || p.distance(pasture) < f64::from(PASTURE_RANGE) + 2.0
}

/// Where someone stands outside the gate looking in (the Valley hand's first morning starts
/// here): feet in the world, and the way in.
pub fn outside_gate(site: Site) -> (DVec3, Vec3) {
    let [hx, _] = FOLD_HALF;
    (site.at(FOLD + DVec3::new(-hx - 3.0, 0.0, 0.0)), Vec3::X)
}

/// The fold in the world: its walls, the gate posts, the sheep. Built after the farm has been
/// moved to the [`Site`], in world coordinates (the sheep's home is a world point).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        build_at(&mut commands, site);
    }
    queue.apply(world);
}

fn build_at(commands: &mut Commands, site: Site) {
    let c = site.at(FOLD);
    let [hx, hz] = FOLD_HALF;
    let stone = mat(MaterialPreset::Cobblestone, [0.62, 0.6, 0.56]);
    let y = f64::from(WALL_H) * 0.5;
    // North and east walls whole; the west wall (toward the yard) split by the gate, the south
    // wall by the field gate.
    let (f0, f1) = (
        FIELD_GATE_X - FIELD_GATE * 0.5,
        FIELD_GATE_X + FIELD_GATE * 0.5,
    );
    let walls: [(DVec3, [f32; 3]); 4] = [
        (
            DVec3::new(0.0, y, -hz + WALL * 0.5),
            [(hx * 2.0) as f32, WALL_H, WALL as f32],
        ),
        (
            DVec3::new((-hx + f0) * 0.5, y, hz - WALL * 0.5),
            [(f0 + hx) as f32, WALL_H, WALL as f32],
        ),
        (
            DVec3::new((f1 + hx) * 0.5, y, hz - WALL * 0.5),
            [(hx - f1) as f32, WALL_H, WALL as f32],
        ),
        (
            DVec3::new(hx - WALL * 0.5, y, 0.0),
            [WALL as f32, WALL_H, (hz * 2.0) as f32],
        ),
    ];
    // The solids; the walls, posts and hurdles are drawn by `drystone` round them.
    let hide = |commands: &mut Commands, e: Entity| {
        commands.entity(e).remove::<MeshRenderer>();
    };
    for (at, size) in walls {
        let e = block(commands, "sheepfold wall", c + at, size, 0.0, stone);
        hide(commands, e);
    }
    // The field gate: a post either side, its two hurdles swung back flat against the wall
    // outside.
    let bark = mat(MaterialPreset::Bark, [0.6, 0.52, 0.42]);
    let hurdle = mat(MaterialPreset::WoodPlanks, [0.5, 0.4, 0.29]);
    for (s, x) in [(-1.0, f0), (1.0, f1)] {
        let e = block(
            commands,
            "sheepfold field gate post",
            c + DVec3::new(x - s * 0.15, 0.7, hz - WALL * 0.5),
            [0.26, 1.4, 0.26],
            0.0,
            bark,
        );
        hide(commands, e);
        let leaf = FIELD_GATE * 0.5 - 0.1;
        let e = block(
            commands,
            "sheepfold field gate hurdle",
            c + DVec3::new(x + s * (leaf * 0.5 + 0.05), 0.55, hz + 0.06),
            [leaf as f32, 0.9, 0.06],
            0.0,
            hurdle,
        );
        hide(commands, e);
    }
    let side = hz - GATE * 0.5;
    for s in [-1.0, 1.0] {
        let z = s * (GATE * 0.5 + side * 0.5);
        let e = block(
            commands,
            "sheepfold wall",
            c + DVec3::new(-hx + WALL * 0.5, y, z),
            [WALL as f32, WALL_H, side as f32],
            0.0,
            stone,
        );
        hide(commands, e);
        // A taller post either side of the gate.
        let e = block(
            commands,
            "sheepfold gate post",
            c + DVec3::new(-hx + WALL * 0.5, 0.75, s * (GATE * 0.5 + 0.15)),
            [0.3, 1.5, 0.3],
            0.0,
            mat(MaterialPreset::Bark, [0.6, 0.52, 0.42]),
        );
        hide(commands, e);
    }
    drystone(commands, c);
    // A hay rack against the east wall.
    block(
        commands,
        "sheepfold hay rack",
        c + DVec3::new(hx - 1.2, 0.5, 0.0),
        [0.9, 1.0, 3.0],
        0.0,
        mat(MaterialPreset::WoodPlanks, [0.55, 0.45, 0.32]),
    );
    // The shepherd's places: inside by the hay rack by day, outside the gate on watch by night.
    for (name, at, facing, kind) in [
        (
            "shepherd's place",
            DVec3::new(hx - 2.4, 0.0, 2.2),
            Vec3::X,
            SpotKind::Field,
        ),
        (
            "shepherd's watch",
            DVec3::new(-hx - 1.2, 0.0, 1.6),
            Vec3::NEG_X,
            SpotKind::Post,
        ),
    ] {
        commands.spawn((
            Name::new(name),
            Transform::from_translation(c + at)
                .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z))),
            UseSpot {
                kind,
                owner: SHEPHERD.into(),
                ..Default::default()
            },
        ));
    }
    let fold = commands
        .spawn((
            Name::new(FOLD_NAME),
            Transform::from_translation(c),
            Fold {
                half_extents: Vec2::new((hx - WALL) as f32, (hz - WALL) as f32),
            },
            FoldGate {
                at: Vec2::new(FIELD_GATE_X as f32, (hz - WALL) as f32),
                width: FIELD_GATE as f32,
            },
        ))
        .id();
    for k in 0..10u32 {
        let (i, j) = (k % 5, k / 5);
        let at = c + DVec3::new(-4.0 + f64::from(i) * 1.8, 0.0, -1.5 + f64::from(j) * 3.0);
        commands.spawn((
            Name::new(format!("sheep {}", k + 1)),
            Transform::from_translation(at),
            Animal {
                home: Some(c),
                range: 4.0,
                ..Animal::new(Species::Sheep)
            },
            Herd(FLOCK),
            Folded(fold),
        ));
    }
    // The farm's dog, waiting outside the field gate for seven.
    commands.spawn((
        Name::new("Farm dog"),
        Transform::from_translation(c + DVec3::new(FIELD_GATE_X + 2.5, 0.0, hz + 2.5))
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
        Animal {
            home: Some(site.at(DOG_HOME)),
            range: 5.0,
            ..Animal::new(Species::Dog)
        },
        FoldDog {
            range: PASTURE_RANGE,
            out_hour: OUT_HOUR,
            in_hour: IN_HOUR,
            ..FoldDog::new(fold, Vec2::from_array(PASTURE))
        },
    ));
}

/// The fold drawn round its solids in the village's materials: dry stone walls with their
/// cope stones on edge, split-log gate posts and the field gate's two hurdles.
fn drystone(commands: &mut Commands, c: DVec3) {
    use showcase::cottage::{Cottage, CottageLook};
    use showcase::outbuilding::{self as ob, Kit, RubbleWall};
    let mut k = Kit::new();
    let [hx, hz] = FOLD_HALF.map(|v| v as f32);
    let wall = WALL as f32;
    let t = wall + 0.05;
    let h = WALL_H - 0.16;
    let dry = |len: f32, ends: [bool; 2], seed: u64| {
        let mut w = RubbleWall::new(len, t, h, 0x0f01_d000 + seed);
        w.dry = true;
        w.coping = true;
        w.bottom = -0.2;
        w.ends = ends;
        w
    };
    let along_x = |k: &mut Kit, x: f32, z: f32, w: &RubbleWall| {
        k.place(ob::at(Vec3::new(x, 0.0, z), 0.0), |k| ob::rubble_wall(k, w));
    };
    let along_z = |k: &mut Kit, x: f32, z: f32, w: &RubbleWall| {
        k.place(
            ob::at(Vec3::new(x, 0.0, z), -std::f32::consts::FRAC_PI_2),
            |k| {
                ob::rubble_wall(k, w);
            },
        );
    };
    // North and south run through the corners; the south is split by the field gate.
    along_x(
        &mut k,
        0.0,
        -hz + wall * 0.5,
        &dry(2.0 * hx + 0.05, [true, true], 1),
    );
    let (f0, f1) = (
        (FIELD_GATE_X - FIELD_GATE * 0.5) as f32,
        (FIELD_GATE_X + FIELD_GATE * 0.5) as f32,
    );
    let zs = hz - wall * 0.5;
    along_x(
        &mut k,
        (-hx - 0.025 + f0) * 0.5,
        zs,
        &dry(f0 + hx + 0.025, [true, true], 2),
    );
    along_x(
        &mut k,
        (f1 + hx + 0.025) * 0.5,
        zs,
        &dry(hx + 0.025 - f1, [true, true], 3),
    );
    // East whole between them; west split by the gate.
    let inner = hz - wall;
    along_z(
        &mut k,
        hx - wall * 0.5,
        0.0,
        &dry(2.0 * inner, [false, false], 4),
    );
    let g = GATE as f32 * 0.5;
    let xw = -hx + wall * 0.5;
    along_z(
        &mut k,
        xw,
        (g + inner) * 0.5,
        &dry(inner - g, [true, false], 5),
    );
    along_z(
        &mut k,
        xw,
        -(g + inner) * 0.5,
        &dry(inner - g, [false, true], 6),
    );
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        ob::log_post(
            &mut k,
            Vec3::new(xw, 0.0, s * (g + 0.15)),
            1.55,
            0.15,
            0x0f01_d100 + i as u64,
        );
        let x = if s < 0.0 { f0 } else { f1 };
        ob::log_post(
            &mut k,
            Vec3::new(x - s * 0.15, 0.0, zs),
            1.42,
            0.13,
            0x0f01_d200 + i as u64,
        );
        let leaf = FIELD_GATE as f32 * 0.5 - 0.1;
        k.place(
            ob::at(Vec3::new(x + s * (leaf * 0.5 + 0.05), 0.1, hz + 0.1), 0.0),
            |k| ob::hurdle(k, leaf, 0.9, 0x0f01_d300 + i as u64),
        );
    }
    commands.spawn((
        Name::new("sheepfold drystone"),
        Transform::from_translation(c),
        Cottage {
            parts: k.finish(),
            look: CottageLook {
                plaster: 0,
                timber: 4,
                roof: 0,
                slate: false,
            },
        },
    ));
}

/// The fold's entity, if built.
pub fn fold(world: &mut World) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Name, &Fold)>();
    q.iter(world)
        .find(|(_, n, _)| n.as_str() == FOLD_NAME)
        .map(|(e, _, _)| e)
}

/// Sends a pack at the fold from the woods' edge: `count` wolves (3 when not given), from
/// `from` (a world point) or 45 m east of the fold. Their ids.
pub fn send_wolves(
    world: &mut World,
    count: u32,
    from: Option<DVec3>,
) -> Result<Vec<Entity>, String> {
    let f = fold(world).ok_or("there is no sheepfold")?;
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let start = from.unwrap_or_else(|| site.at(FOLD + DVec3::new(45.0, 0.0, -12.0)));
    let woods = site.at(WOODS);
    let ids = (0..count.max(1))
        .map(|k| {
            let a = f64::from(k) * 2.1;
            let at = start + DVec3::new(a.cos() * 3.0, 0.0, a.sin() * 3.0);
            world
                .spawn((
                    Name::new(format!("wolf {}", k + 1)),
                    Transform::from_translation(at),
                    Animal::new(Species::Wolf),
                    Herd(PACK),
                    Raider::new(f).toward(woods),
                ))
                .id()
        })
        .collect();
    Ok(ids)
}

/// `game.wolves`.
pub fn register(app: &mut App) {
    app.register_api(
        "game.wolves",
        "Sends a wolf pack to raid the sheepfold: {count (3), from: [x, y, z] (the woods' edge)}. Their ids.",
        r#"{"count": 3}"#,
        |world, args: Value| {
            let count = args.get("count").and_then(Value::as_u64).unwrap_or(3) as u32;
            let from = args.get("from").and_then(Value::as_array).and_then(|a| {
                let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
                (v.len() == 3).then(|| DVec3::new(v[0], v[1], v[2]))
            });
            let ids = send_wolves(world, count, from)?;
            Ok(json!({"ids": ids.iter().map(|e| e.to_bits()).collect::<Vec<_>>()}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    #[test]
    fn the_fold_holds_ten_sheep_and_a_pack_can_be_sent_at_it() {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        app.insert_resource(Site::VALLEY);
        register(&mut app);
        build(&mut app.world);
        let f = fold(&mut app.world).expect("the fold");
        let sheep = app
            .world
            .query::<&Folded>()
            .iter(&app.world)
            .filter(|x| x.0 == f)
            .count();
        assert_eq!(sheep, 10);
        let r =
            engine::core::registry::call_api(&mut app.world, "game.wolves", json!({"count": 3}))
                .unwrap();
        let ids = r["ids"].as_array().unwrap();
        assert_eq!(ids.len(), 3);
        let fold_at = Site::VALLEY.at(FOLD);
        for id in ids {
            let e = Entity::from_bits(id.as_u64().unwrap());
            assert!(app.world.get::<Raider>(e).is_some());
            let d = app.world.get::<Transform>(e).unwrap().translation - fold_at;
            assert!(
                (40.0..55.0).contains(&d.with_y(0.0).length()),
                "off at the woods' edge"
            );
        }
    }

    /// The dog lets the flock out through the field gate at seven and takes it to the pasture,
    /// and brings it back in at dusk, none of them over a wall.
    #[test]
    fn the_dog_takes_the_flock_to_pasture_and_pens_it_at_dusk() {
        use engine::world::GameClock;
        use engine_npc::drove::Drove;
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((engine::world::WorldPlugin, engine_npc::NpcPlugin));
        app.insert_resource(Site::VALLEY)
            .insert_resource(GameClock {
                timescale: 1.0,
                ..GameClock::at(0, OUT_HOUR + 0.05)
            });
        build(&mut app.world);
        let f = fold(&mut app.world).expect("the fold");
        let c = Site::VALLEY.at(FOLD);
        let [hx, hz] = FOLD_HALF;
        let sheep: Vec<Entity> = app
            .world
            .query::<(Entity, &Folded)>()
            .iter(&app.world)
            .map(|(e, _)| e)
            .collect();
        let dog = app
            .world
            .query_filtered::<Entity, With<FoldDog>>()
            .single(&app.world)
            .expect("the farm dog");
        let at = |app: &App| -> Vec<DVec3> {
            sheep
                .iter()
                .map(|e| app.world.get::<Transform>(*e).unwrap().translation)
                .collect()
        };
        let inside = |p: DVec3| (p.x - c.x).abs() < hx - WALL && (p.z - c.z).abs() < hz - WALL;
        // Through the field gate: on the south wall, between its posts.
        let through_gate = |p: DVec3| {
            p.z - c.z > hz - WALL - 1.0 && (p.x - c.x - FIELD_GATE_X).abs() < FIELD_GATE * 0.5 + 0.3
        };
        let run = |app: &mut App, last: &mut Vec<DVec3>| -> (bool, usize) {
            let mut started = false;
            let mut over = 0;
            for _ in 0..60 * 400 {
                app.update();
                let now = at(app);
                for (l, p) in last.iter_mut().zip(&now) {
                    if inside(*l) != inside(*p) && !through_gate((*l + *p) * 0.5) {
                        over += 1;
                    }
                    *l = *p;
                }
                let driving = app.world.get::<Drove>(dog).is_some();
                started |= driving;
                if started && !driving {
                    return (true, over);
                }
            }
            (false, over)
        };
        let mut last = at(&app);
        let (done, over) = run(&mut app, &mut last);
        let pasture = c + DVec3::new(f64::from(PASTURE[0]), 0.0, f64::from(PASTURE[1]));
        let far: Vec<f64> = at(&app)
            .iter()
            .map(|p| (*p - pasture).with_y(0.0).length())
            .collect();
        assert!(done, "the flock was taken out: {far:?}");
        assert_eq!(over, 0, "out through the field gate, none over a wall");
        assert!(
            far.iter().all(|d| *d < f64::from(PASTURE_RANGE) + 4.0),
            "all at pasture: {far:?}"
        );
        // Dusk: back in.
        app.world
            .resource_mut::<GameClock>()
            .set_hour(IN_HOUR + 0.1);
        let (done, over) = run(&mut app, &mut last);
        let out: Vec<DVec3> = at(&app).into_iter().filter(|p| !inside(*p)).collect();
        assert!(done, "the flock was brought in: {out:?} still out");
        assert_eq!(over, 0, "in through the field gate, none over a wall");
        assert!(out.is_empty(), "every sheep penned: {out:?}");
        for e in &sheep {
            assert_eq!(app.world.get::<Folded>(*e).map(|x| x.0), Some(f));
        }
    }

    /// The yard's trees keep off the grass from the field gate to the pasture and the pasture
    /// itself, and nowhere else is held clear for the flock.
    #[test]
    fn the_flocks_way_runs_from_the_field_gate_to_the_pasture() {
        let local = |x: f64, z: f64| FOLD + DVec3::new(x, 0.0, z);
        assert!(on_the_flocks_way(local(FIELD_GATE_X, FOLD_HALF[1] + 1.0)));
        assert!(on_the_flocks_way(local(3.6, 18.1)), "a tree stood here");
        assert!(on_the_flocks_way(local(7.0, 30.0)));
        assert!(!on_the_flocks_way(local(0.0, -12.0)), "north of the fold");
        assert!(!on_the_flocks_way(DVec3::ZERO), "the yard");
    }
}
