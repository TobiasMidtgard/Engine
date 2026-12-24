//! The story rounds from 74 on of the Scripts tab's shot scripts (kept apart from
//! `rounds_64_73.rs`, which git keeps under 1 MiB).

use super::*;

/// A moment's shape: its name ("" for a step without a picture), when, and its camera.
macro_rules! mc_moment {
    ($name:expr, $when:expr, $camera:expr) => {
        LiveMoment {
            name: $name,
            when: $when,
            camera: $camera,
            layout: story_layout,
        }
    };
}

// ------------------------------------------------------------- round 74: Michaelmas

const MC_YARN: &str = "dialogue/shared/michaelmas.yarn";
/// Michaelmas, the court's day, and its day of the year (29 September).
const MC_DAY: u64 = 192;
const MC_DAY_OF_YEAR: f64 = 272.0;

/// The court under R72's woodmote oak (SHOT-ONLY): the trestle south-west of the trunk, its
/// long side east to west, the auditor behind it facing the meadow, the homage before it.
const MC_TABLE: DVec3 = DVec3::new(31.6, 0.0, 12.7);
const MC_TOP: f64 = 0.68;
const MC_TABLE_SIZE: (f64, f64) = (1.9, 0.82);
/// The lord's coffer by the reeve's end.
const MC_COFFER: DVec3 = DVec3::new(30.05, 0.0, 12.1);
/// The hiring on the green (SHOT-ONLY): the servants in a row on its north side facing south,
/// the hirers walking before them; two stalls at the green's edge.
const MC_FAIR: DVec3 = DVec3::new(12.8, 0.0, 12.6);
const MC_LINE_Z: f64 = 11.2;
const MC_STALLS: [(DVec3, f32); 2] = [
    (DVec3::new(7.9, 0.0, 10.3), 0.5),
    (DVec3::new(18.0, 0.0, 9.9), -0.4),
];

/// The auditor the yard has no body for (stand-in body, a dark gown).
const MC_FOLK: [(&str, &str, u32); 8] = [
    ("Master Odo Brent", "auditor", 0x283048),
    ("Joss Arn", "shepherd", 0x7a7460),
    ("Ewan Dray", "carter", 0x5a4a3a),
    ("Wat Saddler", "field_hand", 0x6e5a3c),
    ("Bee Lowe", "field_hand", 0x7a5a4a),
    ("Ash Lowe", "field_hand", 0x7a6446),
    ("Cobb Marsh", "field_hand", 0x5e6a48),
    ("Brannoc Tull", "constable", 0x4a3e36),
];

fn mc_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in MC_FOLK.iter().enumerate() {
        if named_entity(world, name).is_some() {
            continue;
        }
        let feet = DVec3::new(170.0 + 2.0 * i as f64, 0.0, 92.0);
        let e = editor::spawn_with(
            world,
            editor,
            (*name).into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(*hex),
            ),
            ChildOf(e),
        ));
    }
}

fn mc_cube(x: f64, y: f64, z: f64) -> Shape {
    Shape::Cuboid {
        size: [x as f32, y as f32, z as f32],
    }
}

/// Hazel, peeled and dried: the tally sticks.
fn mc_hazel() -> StandardMaterial {
    StandardMaterial::hex(0xa88a5c).with_roughness(0.75)
}

/// A split tally (SHOT-ONLY) lying at `at` along +x, `len` long: one half of a hazel stick,
/// its bark on the side `back` (+1 south, -1 north) away from the split face, a notch cut
/// across it for each loaf, from its west end; the stock (`handle`) runs on past the notches.
fn mc_tally(
    world: &mut World,
    name: &str,
    at: DVec3,
    len: f64,
    notches: u64,
    handle: bool,
    back: f64,
) {
    let hazel = mc_hazel();
    let cut = StandardMaterial::hex(0x3a2a18).with_roughness(0.9);
    let (w, h) = (0.034, 0.03);
    let full = if handle { len + 0.16 } else { len };
    let x0 = at.x - len * 0.5;
    necro_part(
        world,
        &format!("{name} stick"),
        DVec3::new(x0 + full * 0.5, at.y + h * 0.5, at.z),
        Quat::IDENTITY,
        Vec3::ONE,
        mc_cube(full, h, w),
        hazel,
    );
    // The bark left on its round back, away from the split face.
    necro_part(
        world,
        &format!("{name} bark"),
        DVec3::new(
            x0 + full * 0.5,
            at.y + h * 0.45,
            at.z + back * (w * 0.5 + 0.002),
        ),
        Quat::IDENTITY,
        Vec3::ONE,
        mc_cube(full, h * 0.9, 0.004),
        StandardMaterial::hex(0x5e4630).with_roughness(0.9),
    );
    let pitch = len / 12.0;
    for k in 0..notches {
        let x = x0 + pitch * (k as f64 + 0.8);
        // A V cut across the top: two dark faces leaning in.
        for (j, s) in [(0, -1.0f32), (1, 1.0)] {
            necro_part(
                world,
                &format!("{name} notch {k} {j}"),
                DVec3::new(x + s as f64 * 0.0045, at.y + h + 0.0005, at.z),
                Quat::from_rotation_z(s * 0.6),
                Vec3::ONE,
                mc_cube(0.009, 0.004, w * 1.02),
                cut,
            );
        }
    }
}

/// The court's trestle under the oak (SHOT-ONLY), set out as the day stands: `stage` 1 the
/// roll read (the tallies in the reeve's and the hayward's hands), 2 the stock and the foil
/// laid together on the cloth, 3 and the vill's pennies counted out, 4 the choosing (the roll
/// rolled, the book open for the oath). The trestle, its chequered cloth and the coffer from
/// 1 on; nothing before the court (0).
fn mc_court(world: &mut World, stage: u8, loaves: (u64, u64)) {
    static KEY: std::sync::Mutex<(u8, u64, u64)> = std::sync::Mutex::new((255, 0, 0));
    {
        let Ok(mut k) = KEY.lock() else {
            return;
        };
        if *k == (stage, loaves.0, loaves.1) {
            return;
        }
        *k = (stage, loaves.0, loaves.1);
    }
    use engine::render::MaterialPreset;
    arms_despawn(world, "Mc court");
    if stage == 0 {
        return;
    }
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let t = MC_TABLE;
    let (lx, lz) = MC_TABLE_SIZE;
    let one = Vec3::ONE;
    // Boards on two trestles.
    necro_part(
        world,
        "Mc court board",
        t + DVec3::Y * (MC_TOP - 0.03),
        Quat::IDENTITY,
        one,
        mc_cube(lx, 0.05, lz),
        wood,
    );
    for (i, s) in [-1.0f64, 1.0].into_iter().enumerate() {
        for (j, lean) in [-1.0f64, 1.0].into_iter().enumerate() {
            let foot = t + DVec3::new(s * (lx * 0.5 - 0.22), 0.0, lean * 0.3);
            let head = t + DVec3::new(s * (lx * 0.5 - 0.22), MC_TOP - 0.06, lean * 0.08);
            sa_rod(
                world,
                &format!("Mc court trestle {i}{j}"),
                foot,
                head,
                0.03,
                wood,
            );
        }
        sa_rod(
            world,
            &format!("Mc court trestle bar {i}"),
            t + DVec3::new(s * (lx * 0.5 - 0.22), MC_TOP - 0.07, -0.1),
            t + DVec3::new(s * (lx * 0.5 - 0.22), MC_TOP - 0.07, 0.1),
            0.035,
            wood,
        );
    }
    // The counting cloth: dark green, chequered in lighter lines, hanging over the edges.
    let cloth = StandardMaterial::hex(0x24381e).with_roughness(0.95);
    let line = StandardMaterial::hex(0x6a7a4a).with_roughness(0.95);
    let (cx, cz) = (lx - 0.1, lz + 0.06);
    necro_part(
        world,
        "Mc court cloth",
        t + DVec3::Y * (MC_TOP - 0.003),
        Quat::IDENTITY,
        one,
        mc_cube(cx, 0.006, cz),
        cloth,
    );
    for (i, s) in [-1.0f64, 1.0].into_iter().enumerate() {
        necro_part(
            world,
            &format!("Mc court cloth drop {i}"),
            t + DVec3::new(0.0, MC_TOP - 0.13, s * (cz * 0.5)),
            Quat::IDENTITY,
            one,
            mc_cube(cx, 0.26, 0.006),
            cloth,
        );
    }
    let n = 9;
    for k in 1..n {
        let x = -cx * 0.5 + cx * k as f64 / n as f64;
        necro_part(
            world,
            &format!("Mc court cloth line x{k}"),
            t + DVec3::new(x, MC_TOP + 0.0005, 0.0),
            Quat::IDENTITY,
            one,
            mc_cube(0.008, 0.002, cz),
            line,
        );
    }
    for k in 1..4 {
        let z = -cz * 0.5 + cz * k as f64 / 4.0;
        necro_part(
            world,
            &format!("Mc court cloth line z{k}"),
            t + DVec3::new(0.0, MC_TOP + 0.0005, z),
            Quat::IDENTITY,
            one,
            mc_cube(cx, 0.002, 0.008),
            line,
        );
    }
    // The lord's coffer: oak, iron-bound, its lid shut.
    let iron = StandardMaterial::hex(0x2c2c30)
        .with_metallic(0.7)
        .with_roughness(0.5);
    let c = MC_COFFER;
    necro_part(
        world,
        "Mc court coffer",
        c + DVec3::Y * 0.2,
        Quat::from_rotation_y(0.2),
        one,
        mc_cube(0.62, 0.4, 0.4),
        StandardMaterial::hex(0x4a3420).with_roughness(0.8),
    );
    for (i, dx) in [-0.2f64, 0.2].into_iter().enumerate() {
        necro_part(
            world,
            &format!("Mc court coffer band {i}"),
            c + DVec3::new(dx * 0.98, 0.2, dx * -0.2),
            Quat::from_rotation_y(0.2),
            one,
            mc_cube(0.04, 0.41, 0.41),
            iron,
        );
    }
    let parchment = StandardMaterial::hex(0xd2c4a0).with_roughness(0.9);
    let ink = StandardMaterial::hex(0x3a2e24).with_roughness(0.9);
    // The roll before the auditor: open and read (rolled up at the choosing).
    let roll = t + DVec3::new(-0.35, MC_TOP, -0.12);
    if stage < 4 {
        necro_part(
            world,
            "Mc court roll sheet",
            roll + DVec3::Y * 0.003,
            Quat::from_rotation_y(0.12),
            one,
            mc_cube(0.3, 0.004, 0.46),
            parchment,
        );
        for k in 0..9 {
            let w = 0.22 - (k % 3) as f64 * 0.04;
            necro_part(
                world,
                &format!("Mc court roll line {k}"),
                roll + DVec3::new(-0.02 * (k % 2) as f64, 0.0058, -0.17 + k as f64 * 0.04),
                Quat::from_rotation_y(0.12),
                one,
                mc_cube(w, 0.001, 0.008),
                ink,
            );
        }
        necro_part(
            world,
            "Mc court roll rolled",
            roll + DVec3::new(0.03, 0.03, -0.25),
            Quat::from_rotation_y(0.12) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            one,
            Shape::Cylinder {
                radius: 0.03,
                height: 0.32,
                segments: 0,
            },
            parchment,
        );
    } else {
        necro_part(
            world,
            "Mc court roll rolled",
            roll + DVec3::new(-0.1, 0.035, -0.12),
            Quat::from_rotation_y(0.3) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            one,
            Shape::Cylinder {
                radius: 0.035,
                height: 0.34,
                segments: 0,
            },
            parchment,
        );
    }
    // The inkhorn and a quill.
    let horn = t + DVec3::new(-0.72, MC_TOP, -0.22);
    necro_part(
        world,
        "Mc court inkhorn",
        horn + DVec3::Y * 0.05,
        Quat::IDENTITY,
        one,
        Shape::Cone {
            radius: 0.035,
            height: 0.1,
            segments: 0,
        },
        StandardMaterial::hex(0x6a5a40).with_roughness(0.5),
    );
    sa_rod(
        world,
        "Mc court quill",
        horn + DVec3::new(0.0, 0.08, 0.0),
        horn + DVec3::new(0.06, 0.26, 0.05),
        0.006,
        StandardMaterial::hex(0xe8e2d4).with_roughness(0.8),
    );
    // The tallies laid side by side on the cloth before the auditor, notch against notch: the
    // reeve's stock (south) and the hayward's foil (north), a finger apart so they read as two
    // sticks and the stock's odd notches stand alone.
    if (2..4).contains(&stage) {
        let at = t + DVec3::new(0.22, MC_TOP, 0.06);
        mc_tally(
            world,
            "Mc court stock",
            at + DVec3::Z * 0.032,
            0.56,
            loaves.0,
            true,
            1.0,
        );
        mc_tally(
            world,
            "Mc court foil",
            at - DVec3::Z * 0.032,
            0.56,
            loaves.1,
            false,
            -1.0,
        );
    }
    // The vill's pennies counted out in rows on the chequers.
    if stage == 3 {
        let silver = StandardMaterial::hex(0xb8b8b0)
            .with_metallic(0.9)
            .with_roughness(0.35);
        for k in 0..14 {
            let (row, col) = (k / 7, k % 7);
            necro_part(
                world,
                &format!("Mc court penny {k}"),
                t + DVec3::new(
                    0.25 + col as f64 * 0.045,
                    MC_TOP + 0.003 + (k % 3) as f64 * 0.0005,
                    0.22 + row as f64 * 0.05,
                ),
                Quat::IDENTITY,
                one,
                Shape::Cylinder {
                    radius: 0.016,
                    height: 0.003,
                    segments: 0,
                },
                silver,
            );
        }
    }
    // The book for the oath, open, its boards dark.
    if stage == 4 {
        let at = t + DVec3::new(0.0, MC_TOP, 0.2);
        for (k, s) in [(0, -1.0f32), (1, 1.0)] {
            let leaf = Quat::from_rotation_z(s * 0.1);
            necro_part(
                world,
                &format!("Mc court book board {k}"),
                at + DVec3::new(s as f64 * 0.12, 0.008, 0.0),
                leaf,
                one,
                mc_cube(0.24, 0.014, 0.32),
                StandardMaterial::hex(0x3e2618).with_roughness(0.7),
            );
            necro_part(
                world,
                &format!("Mc court book leaf {k}"),
                at + DVec3::new(s as f64 * 0.115, 0.02, 0.0),
                leaf,
                one,
                mc_cube(0.22, 0.012, 0.3),
                parchment,
            );
        }
    }
}

/// The hiring's stalls at the green's edge (SHOT-ONLY), on the fair day only: four posts, a
/// counter and a striped awning each.
fn mc_stalls(world: &mut World, up: bool) {
    use engine::render::MaterialPreset;
    let there = named_entity(world, "Mc fair stall 0 counter").is_some();
    if there == up {
        return;
    }
    arms_despawn(world, "Mc fair stall");
    if !up {
        return;
    }
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let bark = StandardMaterial::preset(MaterialPreset::Bark).with_triplanar_world();
    let stripes = [
        StandardMaterial::hex(0x8a2a24).with_roughness(0.9),
        StandardMaterial::hex(0xd8ccae).with_roughness(0.9),
    ];
    for (i, (at, turn)) in MC_STALLS.into_iter().enumerate() {
        let rot = Quat::from_rotation_y(turn);
        let w = |v: DVec3| at + (rot * v.as_vec3()).as_dvec3();
        for (j, (x, z, h)) in [
            (-0.9, -0.5, 1.75),
            (0.9, -0.5, 1.75),
            (-0.9, 0.5, 1.45),
            (0.9, 0.5, 1.45),
        ]
        .into_iter()
        .enumerate()
        {
            sa_rod(
                world,
                &format!("Mc fair stall {i} post {j}"),
                w(DVec3::new(x, 0.0, z)),
                w(DVec3::new(x, h, z)),
                0.04,
                bark,
            );
        }
        necro_part(
            world,
            &format!("Mc fair stall {i} counter"),
            w(DVec3::new(0.0, 0.62, 0.45)),
            rot,
            Vec3::ONE,
            mc_cube(1.9, 0.05, 0.4),
            wood,
        );
        necro_part(
            world,
            &format!("Mc fair stall {i} front"),
            w(DVec3::new(0.0, 0.31, 0.6)),
            rot,
            Vec3::ONE,
            mc_cube(1.9, 0.6, 0.03),
            wood,
        );
        // The awning sloping to the front, in eight stripes.
        for k in 0..8 {
            let x = -0.875 + k as f64 * 0.25;
            necro_part(
                world,
                &format!("Mc fair stall {i} awning {k}"),
                w(DVec3::new(x, 1.64, 0.0)),
                rot * Quat::from_rotation_x(0.27),
                Vec3::ONE,
                mc_cube(0.25, 0.02, 1.2),
                stripes[k % 2],
            );
        }
        // Wares: a cask and a basket of apples on the counter.
        necro_part(
            world,
            &format!("Mc fair stall {i} cask"),
            w(DVec3::new(-0.5, 0.8, 0.42)),
            rot * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            Vec3::ONE,
            Shape::Cylinder {
                radius: 0.14,
                height: 0.32,
                segments: 0,
            },
            StandardMaterial::hex(0x6a4a2a).with_roughness(0.8),
        );
        necro_part(
            world,
            &format!("Mc fair stall {i} basket"),
            w(DVec3::new(0.35, 0.71, 0.44)),
            rot,
            Vec3::ONE,
            Shape::Cylinder {
                radius: 0.17,
                height: 0.14,
                segments: 0,
            },
            StandardMaterial::hex(0x7a5a34).with_roughness(0.9),
        );
        for k in 0..7 {
            let a = k as f64 * 0.9;
            necro_part(
                world,
                &format!("Mc fair stall {i} apple {k}"),
                w(DVec3::new(
                    0.35 + a.cos() * 0.09 * ((k % 2) as f64 + 0.4),
                    0.81,
                    0.44 + a.sin() * 0.09 * ((k % 2) as f64 + 0.4),
                )),
                Quat::IDENTITY,
                Vec3::ONE,
                Shape::Sphere {
                    radius: 0.045,
                    segments: 0,
                },
                StandardMaterial::hex(if k % 3 == 0 { 0x8a7a2a } else { 0x8a2e1e })
                    .with_roughness(0.6),
            );
        }
    }
}

/// Where someone stands and how they're turned (their feet), or None when they're parked.
fn mc_body(world: &mut World, who: &str) -> Option<(DVec3, Quat)> {
    let e = named_entity(world, who)?;
    let t = world.get::<Transform>(e)?;
    if t.translation.y < -100.0 {
        return None;
    }
    Some((t.translation, t.rotation))
}

/// What someone has about them at a moment (SHOT-ONLY), words split by spaces: `hat` a felt
/// hat (`cap` the auditor's dark one), `crook` the shepherd's, `whipcord` coiled round the
/// hat with a whip in hand (the carter's), `broom` (the maid's), `straw` a tuft in the hat
/// (the cowman's), `mop` a mop head on a staff (no trade), `ribbons` from the brim (hired),
/// `stock` and `foil` the halves of the tally in hand, `staff` the constable's.
fn mc_carry(world: &mut World, carry: &[(&str, String)]) {
    arms_despawn(world, "Mc hand");
    if case_before(world) {
        return;
    }
    let felt = [0x3a3026, 0x4a3c2c, 0x2e2a26, 0x52432e, 0x3e3830];
    let straw = StandardMaterial::hex(0xb89a52).with_roughness(0.9);
    for (n, (who, what)) in carry.iter().enumerate() {
        let Some((feet, rot)) = mc_body(world, who) else {
            continue;
        };
        let w = |v: Vec3| feet + (rot * v).as_dvec3();
        for item in what.split_whitespace() {
            let name = format!("Mc hand {who} {item}");
            match item {
                "hat" | "cap" => {
                    let m = if item == "cap" {
                        StandardMaterial::hex(0x18181c).with_roughness(0.7)
                    } else {
                        StandardMaterial::hex(felt[n % felt.len()]).with_roughness(0.95)
                    };
                    necro_part(
                        world,
                        &format!("{name} brim"),
                        w(Vec3::new(0.0, 1.12, 0.0)),
                        rot,
                        Vec3::ONE,
                        Shape::Cylinder {
                            radius: if item == "cap" { 0.25 } else { 0.33 },
                            height: 0.018,
                            segments: 0,
                        },
                        m,
                    );
                    necro_part(
                        world,
                        &format!("{name} crown"),
                        w(Vec3::new(0.0, 1.2, 0.0)),
                        rot,
                        Vec3::ONE,
                        Shape::Cylinder {
                            radius: if item == "cap" { 0.23 } else { 0.21 },
                            height: 0.15,
                            segments: 0,
                        },
                        m,
                    );
                }
                "whipcord" => {
                    // Whipcord coiled round the hat's crown.
                    for k in 0..2 {
                        necro_part(
                            world,
                            &format!("{name} coil {k}"),
                            w(Vec3::new(0.0, 1.15 + k as f32 * 0.03, 0.0)),
                            rot,
                            Vec3::ONE,
                            Shape::Torus {
                                radius: 0.215,
                                tube: 0.012,
                                segments: 0,
                            },
                            StandardMaterial::hex(0xc8a872).with_roughness(0.8),
                        );
                    }
                }
                "whip" => {
                    let hand = Vec3::new(0.38, 0.88, -0.14);
                    let tip = Vec3::new(0.46, 1.62, -0.4);
                    sa_rod(
                        world,
                        &format!("{name} stock"),
                        w(hand - Vec3::new(0.0, 0.06, 0.0)),
                        w(tip),
                        0.016,
                        StandardMaterial::hex(0x4a3420),
                    );
                    sa_rod(
                        world,
                        &format!("{name} lash"),
                        w(tip),
                        w(Vec3::new(0.62, 1.2, -0.55)),
                        0.007,
                        StandardMaterial::hex(0xc8a872),
                    );
                }
                "crook" => {
                    let wood = StandardMaterial::hex(0x5a4228).with_roughness(0.8);
                    let x = 0.4;
                    let top = Vec3::new(x, 1.5, -0.18);
                    sa_rod(
                        world,
                        &format!("{name} staff"),
                        w(Vec3::new(x, 0.02, -0.16)),
                        w(top),
                        0.018,
                        wood,
                    );
                    // The hook: a half round over the top, opening forward.
                    let c = top + Vec3::new(0.0, 0.0, -0.075);
                    let mut prev = top;
                    for k in 1..=6 {
                        let a = k as f32 / 6.0 * std::f32::consts::PI;
                        let p = c + Vec3::new(0.0, a.sin() * 0.075, a.cos() * 0.075);
                        sa_rod(
                            world,
                            &format!("{name} hook {k}"),
                            w(prev),
                            w(p),
                            0.016,
                            wood,
                        );
                        prev = p;
                    }
                }
                "broom" => {
                    let x = 0.4;
                    sa_rod(
                        world,
                        &format!("{name} handle"),
                        w(Vec3::new(x, 0.28, -0.16)),
                        w(Vec3::new(x, 1.32, -0.18)),
                        0.016,
                        StandardMaterial::hex(0x6a5034),
                    );
                    necro_part(
                        world,
                        &format!("{name} besom"),
                        w(Vec3::new(x, 0.16, -0.16)),
                        rot,
                        Vec3::ONE,
                        Shape::Cone {
                            radius: 0.1,
                            height: 0.3,
                            segments: 0,
                        },
                        StandardMaterial::hex(0x8a7244).with_roughness(1.0),
                    );
                    sa_rod(
                        world,
                        &format!("{name} binding"),
                        w(Vec3::new(x, 0.25, -0.16)),
                        w(Vec3::new(x, 0.29, -0.16)),
                        0.035,
                        StandardMaterial::hex(0x4a3a2a),
                    );
                }
                "straw" => {
                    for k in 0..5 {
                        let a = k as f32 * 0.5 - 1.0;
                        sa_rod(
                            world,
                            &format!("{name} {k}"),
                            w(Vec3::new(0.16, 1.17, 0.06)),
                            w(Vec3::new(0.2 + a * 0.03, 1.42, 0.08 + a * 0.06)),
                            0.006,
                            straw,
                        );
                    }
                }
                "mop" => {
                    let x = 0.4;
                    sa_rod(
                        world,
                        &format!("{name} staff"),
                        w(Vec3::new(x, 0.02, -0.16)),
                        w(Vec3::new(x, 1.3, -0.18)),
                        0.018,
                        StandardMaterial::hex(0x6a5034),
                    );
                    let head = Vec3::new(x, 1.4, -0.18);
                    necro_part(
                        world,
                        &format!("{name} head"),
                        w(head),
                        rot,
                        Vec3::new(1.0, 0.8, 1.0),
                        Shape::Sphere {
                            radius: 0.12,
                            segments: 0,
                        },
                        StandardMaterial::hex(0x9a948a).with_roughness(1.0),
                    );
                    for k in 0..8 {
                        let a = k as f32 * std::f32::consts::TAU / 8.0;
                        let o = Vec3::new(a.cos() * 0.1, -0.02, a.sin() * 0.1);
                        sa_rod(
                            world,
                            &format!("{name} strand {k}"),
                            w(head + o),
                            w(head + o * 1.5 + Vec3::new(0.0, -0.17, 0.0)),
                            0.012,
                            StandardMaterial::hex(0x8a847a).with_roughness(1.0),
                        );
                    }
                }
                "ribbons" => {
                    // Eight streamers hanging from the brim's edge all round, so they show
                    // from any side.
                    let cols = [0xc02a24, 0x2a4ab0, 0xe0b020, 0x2a8a3a];
                    for k in 0..8 {
                        let a = 0.2 + k as f32 * std::f32::consts::TAU / 8.0;
                        let at = Vec3::new(a.cos() * 0.345, 1.12, a.sin() * 0.345);
                        necro_part(
                            world,
                            &format!("{name} {k}"),
                            w(at - Vec3::new(0.0, 0.16, 0.0)),
                            rot * Quat::from_rotation_y(-a) * Quat::from_rotation_z(0.1),
                            Vec3::ONE,
                            mc_cube(0.006, 0.32, 0.05),
                            StandardMaterial::hex(cols[k % cols.len()]).with_roughness(0.5),
                        );
                    }
                    // The knot on the hat band.
                    necro_part(
                        world,
                        &format!("{name} knot"),
                        w(Vec3::new(0.2, 1.16, 0.12)),
                        Quat::IDENTITY,
                        Vec3::ONE,
                        Shape::Sphere {
                            radius: 0.03,
                            segments: 0,
                        },
                        StandardMaterial::hex(0xb02a2a).with_roughness(0.5),
                    );
                }
                "stock" | "foil" => {
                    // Held out before them in the right hand, along their facing.
                    let hand = w(Vec3::new(0.3, 0.86, -0.3));
                    let d = (rot * Vec3::NEG_Z).as_dvec3();
                    let len = if item == "stock" { 0.66 } else { 0.5 };
                    sa_rod(
                        world,
                        &format!("{name} stick"),
                        hand - d * 0.08,
                        hand + d * (len - 0.08),
                        0.018,
                        mc_hazel(),
                    );
                }
                "staff" => {
                    sa_rod(
                        world,
                        &format!("{name} staff"),
                        w(Vec3::new(0.4, 0.02, -0.12)),
                        w(Vec3::new(0.4, 1.62, -0.14)),
                        0.024,
                        StandardMaterial::hex(0x3a2a1c),
                    );
                    necro_part(
                        world,
                        &format!("{name} crown"),
                        w(Vec3::new(0.4, 1.64, -0.14)),
                        Quat::IDENTITY,
                        Vec3::ONE,
                        Shape::Sphere {
                            radius: 0.04,
                            segments: 0,
                        },
                        StandardMaterial::hex(0x9a8040)
                            .with_metallic(0.7)
                            .with_roughness(0.4),
                    );
                }
                _ => {}
            }
        }
    }
}

/// Where Michaelmas stands at a moment (SHOT-ONLY: their walks between skipped): the folk,
/// what they face, what's on the court's trestle, the stalls, the player.
struct McSpot {
    folk: &'static [(&'static str, DVec3)],
    face: DVec3,
    turned: &'static [(&'static str, DVec3)],
    /// What's on the court's trestle (see [`mc_court`]).
    table: u8,
    /// The tally halves still in the reeve's and the hayward's hands.
    sticks: bool,
    fair: bool,
    me: DVec3,
    me_face: DVec3,
}

/// The servants' tokens of their trades and the hirers' hats (the auditor's dark cap).
const MC_TOKENS: &[(&str, &str)] = &[
    ("Master Odo Brent", "cap"),
    ("Joss Arn", "hat crook"),
    ("Ewan Dray", "hat whipcord whip"),
    ("Bee Lowe", "hat broom"),
    ("Wat Saddler", "hat straw"),
    ("Ash Lowe", "hat mop"),
    ("Brannoc Tull", "staff"),
];

/// Two days before: the reeve under the oak where the court will sit, the player before them.
const MC_REEVE_ASKS: DVec3 = DVec3::new(31.5, 0.0, 13.4);
const MC_AT_ASKS: DVec3 = DVec3::new(29.4, 0.6, 14.8);

/// Nine: the auditor behind the trestle under the oak, the reeve at its west end with the
/// stock, the hayward at the east with the foil, the keeper by the auditor, the homage in a
/// half ring before it, the constable aside with the staff; the player at the ring's edge.
const MC_ME_COURT: DVec3 = DVec3::new(29.95, 0.6, 15.95);

const MC_AT_COURT: McSpot = McSpot {
    folk: &[
        ("Master Odo Brent", DVec3::new(31.6, 0.0, 12.0)),
        ("Aldous Penn", DVec3::new(30.25, 0.0, 13.3)),
        ("Lark Marsh", DVec3::new(32.95, 0.0, 13.3)),
        ("Mother Agnet", DVec3::new(32.75, 0.0, 11.85)),
        ("Garr Holm", DVec3::new(31.6, 0.0, 15.05)),
        ("Orm Saddler", DVec3::new(30.75, 0.0, 15.55)),
        ("Harl Brand", DVec3::new(32.5, 0.0, 15.5)),
        ("Fenwick Marsh", DVec3::new(29.05, 0.0, 14.75)),
        ("Cobb Marsh", DVec3::new(33.55, 0.0, 14.75)),
        ("Corin Wainer", DVec3::new(31.15, 0.0, 16.45)),
        ("Ostrow", DVec3::new(32.35, 0.0, 16.4)),
        ("Brannoc Tull", DVec3::new(34.55, 0.0, 13.2)),
    ],
    face: DVec3::new(31.6, 0.0, 12.7),
    turned: &[
        ("Master Odo Brent", DVec3::new(31.4, 0.0, 15.5)),
        ("Mother Agnet", DVec3::new(31.0, 0.0, 15.0)),
        ("Aldous Penn", DVec3::new(31.9, 0.0, 12.4)),
        ("Lark Marsh", DVec3::new(31.3, 0.0, 12.4)),
    ],
    table: 1,
    sticks: true,
    fair: false,
    me: MC_ME_COURT,
    me_face: DVec3::new(31.6, 0.6, 12.7),
};

/// The stock and the foil laid together on the cloth before the auditor.
const MC_AT_LAID: McSpot = McSpot {
    table: 2,
    sticks: false,
    ..MC_AT_COURT
};

/// The roll disallowed: the vill's pennies on the cloth, the reeve turned from the trestle.
const MC_AT_PENNY: McSpot = McSpot {
    turned: &[
        ("Master Odo Brent", DVec3::new(31.4, 0.0, 15.5)),
        ("Mother Agnet", DVec3::new(31.0, 0.0, 15.0)),
        ("Aldous Penn", DVec3::new(27.4, 0.0, 14.6)),
        ("Lark Marsh", DVec3::new(31.3, 0.0, 12.4)),
    ],
    table: 3,
    ..MC_AT_LAID
};

/// Eleven: the three named before the trestle (Ostrow, Corin Wainer, Garr Holm), the old
/// reeve stood aside, the homage behind.
const MC_ME_CHOOSE: DVec3 = DVec3::new(29.4, 0.6, 15.85);

const MC_AT_CHOOSE: McSpot = McSpot {
    folk: &[
        ("Master Odo Brent", DVec3::new(31.6, 0.0, 12.0)),
        ("Mother Agnet", DVec3::new(32.75, 0.0, 11.85)),
        ("Aldous Penn", DVec3::new(29.35, 0.0, 13.05)),
        ("Lark Marsh", DVec3::new(33.35, 0.0, 13.15)),
        ("Ostrow", DVec3::new(30.75, 0.0, 13.95)),
        ("Corin Wainer", DVec3::new(31.6, 0.0, 14.0)),
        ("Garr Holm", DVec3::new(32.45, 0.0, 13.95)),
        ("Orm Saddler", DVec3::new(30.75, 0.0, 15.7)),
        ("Harl Brand", DVec3::new(32.5, 0.0, 15.65)),
        ("Fenwick Marsh", DVec3::new(29.15, 0.0, 15.15)),
        ("Cobb Marsh", DVec3::new(33.75, 0.0, 15.05)),
        ("Brannoc Tull", DVec3::new(34.55, 0.0, 13.2)),
    ],
    face: DVec3::new(31.6, 0.0, 12.7),
    turned: &[
        ("Master Odo Brent", DVec3::new(31.6, 0.0, 15.5)),
        ("Mother Agnet", DVec3::new(31.2, 0.0, 15.0)),
    ],
    table: 4,
    sticks: false,
    fair: false,
    me: MC_ME_CHOOSE,
    me_face: DVec3::new(31.6, 0.6, 13.0),
};

/// Ostrow's name struck: Ostrow turned away out of the ring, Corin Wainer at the trestle for
/// the oath.
const MC_AT_STRUCK: McSpot = McSpot {
    folk: &[
        ("Master Odo Brent", DVec3::new(31.6, 0.0, 12.0)),
        ("Mother Agnet", DVec3::new(32.75, 0.0, 11.85)),
        ("Aldous Penn", DVec3::new(29.35, 0.0, 13.05)),
        ("Lark Marsh", DVec3::new(33.35, 0.0, 13.15)),
        ("Ostrow", DVec3::new(28.7, 0.0, 15.0)),
        ("Corin Wainer", DVec3::new(31.6, 0.0, 13.45)),
        ("Garr Holm", DVec3::new(32.6, 0.0, 14.35)),
        ("Orm Saddler", DVec3::new(30.75, 0.0, 15.7)),
        ("Harl Brand", DVec3::new(32.5, 0.0, 15.65)),
        ("Fenwick Marsh", DVec3::new(29.75, 0.0, 14.75)),
        ("Cobb Marsh", DVec3::new(33.75, 0.0, 15.05)),
        ("Brannoc Tull", DVec3::new(34.55, 0.0, 13.2)),
    ],
    turned: &[
        ("Master Odo Brent", DVec3::new(31.6, 0.0, 15.5)),
        ("Mother Agnet", DVec3::new(31.2, 0.0, 15.0)),
        ("Ostrow", DVec3::new(25.0, 0.0, 15.4)),
        ("Fenwick Marsh", DVec3::new(28.55, 0.0, 16.4)),
    ],
    ..MC_AT_CHOOSE
};

/// Two in the afternoon: the servants in their row on the green with the tokens of their
/// trades, the hirers before them, the auditor crying the statute's wages, the constable by.
const MC_ME_FAIR: DVec3 = DVec3::new(15.4, 0.6, 15.3);

const MC_AT_FAIR: McSpot = McSpot {
    folk: &[
        ("Joss Arn", DVec3::new(9.9, 0.0, MC_LINE_Z)),
        ("Ewan Dray", DVec3::new(11.3, 0.0, MC_LINE_Z)),
        ("Bee Lowe", DVec3::new(12.7, 0.0, MC_LINE_Z)),
        ("Wat Saddler", DVec3::new(14.1, 0.0, MC_LINE_Z)),
        ("Ash Lowe", DVec3::new(16.1, 0.0, MC_LINE_Z - 0.2)),
        ("Merrit Penn", DVec3::new(9.5, 0.0, 12.75)),
        ("Ostrow", DVec3::new(11.0, 0.0, 12.55)),
        ("Corin Wainer", DVec3::new(11.95, 0.0, 13.25)),
        ("Wenna Kell", DVec3::new(13.15, 0.0, 12.85)),
        ("Orm Saddler", DVec3::new(14.6, 0.0, 12.95)),
        ("Master Odo Brent", DVec3::new(12.4, 0.0, 15.4)),
        ("Aldous Penn", DVec3::new(13.45, 0.0, 15.75)),
        ("Brannoc Tull", DVec3::new(9.2, 0.0, 14.9)),
        ("Garr Holm", DVec3::new(16.9, 0.0, 14.1)),
    ],
    face: DVec3::new(12.8, 0.0, 16.0),
    turned: &[
        ("Merrit Penn", DVec3::new(9.9, 0.0, MC_LINE_Z)),
        ("Ostrow", DVec3::new(11.3, 0.0, MC_LINE_Z)),
        ("Corin Wainer", DVec3::new(11.0, 0.0, 12.55)),
        ("Wenna Kell", DVec3::new(12.7, 0.0, MC_LINE_Z)),
        ("Orm Saddler", DVec3::new(14.1, 0.0, MC_LINE_Z)),
        ("Master Odo Brent", DVec3::new(12.6, 0.0, 11.0)),
        ("Aldous Penn", DVec3::new(12.6, 0.0, 11.0)),
        ("Brannoc Tull", DVec3::new(11.0, 0.0, 12.5)),
        ("Garr Holm", DVec3::new(12.6, 0.0, 12.0)),
    ],
    table: 4,
    sticks: false,
    fair: true,
    me: MC_ME_FAIR,
    me_face: DVec3::new(11.8, 0.6, 12.0),
};

/// The player near the bargain, off the camera's line (Merrit Penn stands back by Joss Arn
/// in the bargain's spots, clear of the view from the west end).
const MC_ME_LURE: DVec3 = DVec3::new(14.3, 0.6, 14.4);

/// Ostrow's bargain: Ostrow up close to Ewan Dray, Corin Wainer come between.
const MC_AT_LURE: McSpot = McSpot {
    folk: &[
        ("Joss Arn", DVec3::new(9.9, 0.0, MC_LINE_Z)),
        ("Ewan Dray", DVec3::new(11.3, 0.0, MC_LINE_Z)),
        ("Bee Lowe", DVec3::new(12.7, 0.0, MC_LINE_Z)),
        ("Wat Saddler", DVec3::new(14.1, 0.0, MC_LINE_Z)),
        ("Ash Lowe", DVec3::new(16.1, 0.0, MC_LINE_Z - 0.2)),
        ("Merrit Penn", DVec3::new(8.6, 0.0, 11.9)),
        ("Ostrow", DVec3::new(11.15, 0.0, 12.05)),
        ("Corin Wainer", DVec3::new(12.05, 0.0, 12.35)),
        ("Wenna Kell", DVec3::new(13.35, 0.0, 13.0)),
        ("Orm Saddler", DVec3::new(14.6, 0.0, 12.95)),
        ("Master Odo Brent", DVec3::new(12.4, 0.0, 15.4)),
        ("Aldous Penn", DVec3::new(13.45, 0.0, 15.75)),
        ("Brannoc Tull", DVec3::new(9.2, 0.0, 14.9)),
        ("Garr Holm", DVec3::new(16.9, 0.0, 14.1)),
    ],
    turned: &[
        ("Merrit Penn", DVec3::new(9.9, 0.0, MC_LINE_Z)),
        ("Ostrow", DVec3::new(11.3, 0.0, MC_LINE_Z)),
        ("Ewan Dray", DVec3::new(11.15, 0.0, 12.05)),
        ("Corin Wainer", DVec3::new(11.15, 0.0, 12.05)),
        ("Wenna Kell", DVec3::new(11.6, 0.0, 12.2)),
        ("Orm Saddler", DVec3::new(14.1, 0.0, MC_LINE_Z)),
        ("Master Odo Brent", DVec3::new(11.6, 0.0, 12.2)),
        ("Aldous Penn", DVec3::new(11.6, 0.0, 12.2)),
        ("Brannoc Tull", DVec3::new(11.0, 0.0, 12.5)),
        ("Garr Holm", DVec3::new(12.0, 0.0, 12.2)),
    ],
    me: MC_ME_LURE,
    me_face: DVec3::new(11.4, 0.6, 12.0),
    ..MC_AT_FAIR
};

/// The bargain struck: Ewan Dray and Ostrow hand to hand, Corin Wainer turned off.
const MC_AT_SOLD: McSpot = McSpot {
    folk: &[
        ("Joss Arn", DVec3::new(9.9, 0.0, MC_LINE_Z)),
        ("Ewan Dray", DVec3::new(11.3, 0.0, 11.6)),
        ("Bee Lowe", DVec3::new(12.7, 0.0, MC_LINE_Z)),
        ("Wat Saddler", DVec3::new(14.1, 0.0, MC_LINE_Z)),
        ("Ash Lowe", DVec3::new(16.1, 0.0, MC_LINE_Z - 0.2)),
        ("Merrit Penn", DVec3::new(8.6, 0.0, 11.9)),
        ("Ostrow", DVec3::new(11.25, 0.0, 12.55)),
        ("Corin Wainer", DVec3::new(12.75, 0.0, 13.55)),
        ("Wenna Kell", DVec3::new(13.35, 0.0, 13.0)),
        ("Orm Saddler", DVec3::new(14.6, 0.0, 12.95)),
        ("Master Odo Brent", DVec3::new(12.4, 0.0, 15.4)),
        ("Aldous Penn", DVec3::new(13.45, 0.0, 15.75)),
        ("Brannoc Tull", DVec3::new(9.2, 0.0, 14.9)),
        ("Garr Holm", DVec3::new(16.9, 0.0, 14.1)),
    ],
    turned: &[
        ("Merrit Penn", DVec3::new(9.9, 0.0, MC_LINE_Z)),
        ("Ostrow", DVec3::new(11.3, 0.0, 11.6)),
        ("Ewan Dray", DVec3::new(11.25, 0.0, 12.55)),
        ("Corin Wainer", DVec3::new(15.4, 0.0, 15.3)),
        ("Wenna Kell", DVec3::new(11.3, 0.0, 12.0)),
        ("Orm Saddler", DVec3::new(14.1, 0.0, MC_LINE_Z)),
        ("Master Odo Brent", DVec3::new(11.3, 0.0, 12.0)),
        ("Aldous Penn", DVec3::new(11.3, 0.0, 12.0)),
        ("Brannoc Tull", DVec3::new(11.0, 0.0, 12.5)),
        ("Garr Holm", DVec3::new(12.0, 0.0, 12.2)),
    ],
    me: MC_ME_LURE,
    me_face: DVec3::new(11.4, 0.6, 12.0),
    ..MC_AT_FAIR
};

/// Ash Lowe at the row's end with the mop, the player come to them.
const MC_ME_ASH: DVec3 = DVec3::new(15.75, 0.6, 12.75);

const MC_AT_ASH: McSpot = McSpot {
    folk: &[
        ("Joss Arn", DVec3::new(9.9, 0.0, MC_LINE_Z)),
        ("Ewan Dray", DVec3::new(11.3, 0.0, 11.75)),
        ("Bee Lowe", DVec3::new(12.7, 0.0, MC_LINE_Z)),
        ("Wat Saddler", DVec3::new(14.1, 0.0, MC_LINE_Z)),
        ("Ash Lowe", DVec3::new(16.1, 0.0, MC_LINE_Z - 0.2)),
        ("Merrit Penn", DVec3::new(9.5, 0.0, 12.75)),
        ("Ostrow", DVec3::new(11.2, 0.0, 12.4)),
        ("Corin Wainer", DVec3::new(12.75, 0.0, 13.55)),
        ("Wenna Kell", DVec3::new(13.35, 0.0, 13.0)),
        ("Orm Saddler", DVec3::new(14.6, 0.0, 12.95)),
        ("Master Odo Brent", DVec3::new(11.6, 0.0, 15.9)),
        ("Aldous Penn", DVec3::new(10.7, 0.0, 15.6)),
        ("Brannoc Tull", DVec3::new(9.2, 0.0, 14.9)),
        ("Garr Holm", DVec3::new(18.6, 0.0, 12.0)),
    ],
    turned: &[
        ("Merrit Penn", DVec3::new(9.9, 0.0, MC_LINE_Z)),
        ("Ostrow", DVec3::new(11.3, 0.0, 11.75)),
        ("Ewan Dray", DVec3::new(11.2, 0.0, 12.4)),
        ("Corin Wainer", DVec3::new(9.0, 0.0, 15.0)),
        ("Wenna Kell", DVec3::new(12.7, 0.0, MC_LINE_Z)),
        ("Orm Saddler", DVec3::new(14.1, 0.0, MC_LINE_Z)),
        ("Ash Lowe", DVec3::new(15.75, 0.0, 12.75)),
        ("Master Odo Brent", DVec3::new(11.3, 0.0, 12.0)),
        ("Aldous Penn", DVec3::new(11.3, 0.0, 12.0)),
        ("Brannoc Tull", DVec3::new(11.0, 0.0, 12.5)),
        ("Garr Holm", DVec3::new(16.1, 0.0, 11.0)),
    ],
    me: MC_ME_ASH,
    me_face: DVec3::new(16.1, 0.6, 11.0),
    ..MC_AT_FAIR
};

/// Corin Wainer come to Ash Lowe: a carter for the year.
const MC_AT_TAKEN: McSpot = McSpot {
    folk: &[
        ("Joss Arn", DVec3::new(9.9, 0.0, MC_LINE_Z)),
        ("Ewan Dray", DVec3::new(11.3, 0.0, 11.75)),
        ("Bee Lowe", DVec3::new(12.7, 0.0, MC_LINE_Z)),
        ("Wat Saddler", DVec3::new(14.1, 0.0, MC_LINE_Z)),
        ("Ash Lowe", DVec3::new(16.1, 0.0, MC_LINE_Z - 0.2)),
        ("Merrit Penn", DVec3::new(9.5, 0.0, 12.75)),
        ("Ostrow", DVec3::new(11.2, 0.0, 12.4)),
        ("Corin Wainer", DVec3::new(17.1, 0.0, 11.15)),
        ("Wenna Kell", DVec3::new(13.35, 0.0, 13.0)),
        ("Orm Saddler", DVec3::new(14.6, 0.0, 12.95)),
        ("Master Odo Brent", DVec3::new(11.6, 0.0, 15.9)),
        ("Aldous Penn", DVec3::new(10.7, 0.0, 15.6)),
        ("Brannoc Tull", DVec3::new(9.2, 0.0, 14.9)),
        ("Garr Holm", DVec3::new(18.6, 0.0, 12.0)),
    ],
    turned: &[
        ("Merrit Penn", DVec3::new(9.9, 0.0, MC_LINE_Z)),
        ("Ostrow", DVec3::new(11.3, 0.0, 11.75)),
        ("Ewan Dray", DVec3::new(11.2, 0.0, 12.4)),
        ("Corin Wainer", DVec3::new(16.1, 0.0, 11.0)),
        ("Ash Lowe", DVec3::new(17.1, 0.0, 11.15)),
        ("Wenna Kell", DVec3::new(12.7, 0.0, MC_LINE_Z)),
        ("Orm Saddler", DVec3::new(14.1, 0.0, MC_LINE_Z)),
        ("Master Odo Brent", DVec3::new(11.3, 0.0, 12.0)),
        ("Aldous Penn", DVec3::new(11.3, 0.0, 12.0)),
        ("Brannoc Tull", DVec3::new(11.0, 0.0, 12.5)),
        ("Garr Holm", DVec3::new(16.6, 0.0, 11.1)),
    ],
    me: MC_ME_ASH,
    me_face: DVec3::new(16.6, 0.6, 11.1),
    ..MC_AT_FAIR
};

/// Five: the hired in ribbons by their new masters, the foreman crying the year's end.
const MC_AT_RIBBONS: McSpot = McSpot {
    folk: &[
        ("Joss Arn", DVec3::new(9.9, 0.0, 11.4)),
        ("Merrit Penn", DVec3::new(10.45, 0.0, 12.0)),
        ("Ewan Dray", DVec3::new(11.45, 0.0, 11.6)),
        ("Ostrow", DVec3::new(11.0, 0.0, 12.35)),
        ("Bee Lowe", DVec3::new(12.85, 0.0, 11.4)),
        ("Wenna Kell", DVec3::new(13.45, 0.0, 12.0)),
        ("Wat Saddler", DVec3::new(14.3, 0.0, 11.5)),
        ("Orm Saddler", DVec3::new(14.85, 0.0, 12.2)),
        ("Ash Lowe", DVec3::new(16.0, 0.0, 11.5)),
        ("Corin Wainer", DVec3::new(16.65, 0.0, 12.15)),
        ("Garr Holm", DVec3::new(13.2, 0.0, 14.6)),
        ("Master Odo Brent", DVec3::new(11.6, 0.0, 15.6)),
        ("Aldous Penn", DVec3::new(10.6, 0.0, 15.3)),
        ("Brannoc Tull", DVec3::new(9.0, 0.0, 14.5)),
    ],
    face: DVec3::new(13.2, 0.0, 14.6),
    turned: &[("Garr Holm", DVec3::new(13.0, 0.0, 11.0))],
    table: 4,
    sticks: false,
    fair: true,
    me: DVec3::new(18.9, 0.6, 13.0),
    me_face: DVec3::new(13.2, 0.6, 12.4),
};

/// Michaelmas's stations in order: where each puts everyone and the hour the shots jump to.
const MC_STATIONS: [(&McSpot, f64); 4] = [
    (&MC_AT_COURT, 9.02),
    (&MC_AT_CHOOSE, 11.02),
    (&MC_AT_FAIR, 14.02),
    (&MC_AT_RIBBONS, 17.02),
];

fn mc_api(world: &mut World, args: Value) -> Value {
    call_api(world, "story.michaelmas", args).unwrap_or(Value::Null)
}

fn mc_quiet(world: &mut World, quiet: bool) {
    mc_api(world, json!({"act": "quiet", "quiet": quiet}));
}

/// Michaelmas's words not yet said held back (or let go): one bark at a time, each caught in
/// the air before the next.
fn mc_hold_words(world: &mut World, hold: bool) {
    mc_api(world, json!({"act": "hold", "hold": hold}));
}

/// `who` held where put, facing `face`: a standing errand there. With their errands only
/// taken off (`offices_keep`), NPC AI is free to stop two neighbours for a chat, and the one
/// stepping into the chat's circle leaves their hat and tokens hanging in the air (the
/// auditor at the account, first pass); anyone on an errand is busy.
fn mc_hold(world: &mut World, who: &str, at: DVec3, face: DVec3) {
    let Some(e) = named_entity(world, who) else {
        return;
    };
    let d = DVec3::new(face.x - at.x, 0.0, face.z - at.z).normalize_or_zero();
    let _ = call_api(
        world,
        "npc.errand",
        json!({"who": e.to_bits(), "task": "go_to", "name": "mc_shot",
               "at": [at.x, at.y, at.z], "facing": [d.x, 0.0, d.z]}),
    );
}

fn mc_file(world: &mut World) -> &'static str {
    if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        MC_YARN
    }
}

/// The boon bread on the reeve's stock and on the hayward's foil (none before this round).
fn mc_loaves(world: &mut World) -> (u64, u64) {
    if case_before(world) {
        return (0, 0);
    }
    let s = mc_api(world, json!({}));
    (
        s["charged"].as_u64().unwrap_or(0),
        s["foil"].as_u64().unwrap_or(0),
    )
}

/// Everyone put at `spot` (SHOT-ONLY), everyone else parked and errands off, the trestle set
/// out as the day stands, the stalls up on the green, hats, tokens and ribbons on. Before this
/// round nobody's there but the player, and nothing's set out.
fn mc_put(world: &mut World, spot: &McSpot) -> bool {
    fence_put_player(world, spot.me, spot.me_face);
    if case_before(world) {
        necro_park(world, &[]);
        mc_court(world, 0, (0, 0));
        mc_stalls(world, false);
        mc_carry(world, &[]);
        return true;
    }
    let loaves = mc_loaves(world);
    mc_court(world, spot.table, loaves);
    mc_stalls(world, spot.fair);
    let keep: Vec<&str> = spot.folk.iter().map(|(n, _)| *n).collect();
    necro_park(world, &keep);
    for (who, at) in spot.folk {
        let face = spot
            .turned
            .iter()
            .find(|(n, _)| n == who)
            .map_or(spot.face, |(_, f)| *f);
        stranger_put(world, who, *at, face);
        mc_hold(world, who, *at, face);
    }
    let hired: Vec<String> = mc_api(world, json!({}))["hired"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut carry: Vec<(&str, String)> = Vec::new();
    for (who, _) in spot.folk {
        let mut what = MC_TOKENS
            .iter()
            .find(|(n, _)| n == who)
            .map(|(_, t)| t.to_string())
            .unwrap_or_default();
        // Hats for the hirers at the fair; ribbons on the hired.
        if spot.fair && what.is_empty() && *who != "Master Odo Brent" {
            what = "hat".into();
        }
        if spot.fair && hired.iter().any(|h| h == who) {
            // Fastened: the token of the trade comes out of the hat and the ribbons go in.
            what = "hat ribbons".into();
        }
        if spot.sticks && *who == "Aldous Penn" {
            what.push_str(" stock");
        }
        if spot.sticks && *who == "Lark Marsh" {
            what.push_str(" foil");
        }
        if !spot.fair {
            // The court keeps its hats off; the tokens are for the hiring.
            what = what
                .split_whitespace()
                .filter(|w| matches!(*w, "cap" | "staff" | "stock" | "foil"))
                .collect::<Vec<_>>()
                .join(" ");
        }
        if !what.is_empty() {
            carry.push((who, what));
        }
    }
    mc_carry(world, &carry);
    true
}

/// A handshake between `a` and `b` (SHOT-ONLY): an arm from each, the hands clasped between
/// them (a bargain struck, a year fastened). Drawn after `mc_put`, which clears it.
fn mc_shake(world: &mut World, a: &str, b: &str) -> bool {
    let (Some((pa, _)), Some((pb, _))) = (mc_body(world, a), mc_body(world, b)) else {
        return true;
    };
    let mid = (pa + pb) * 0.5 + DVec3::Y * 0.9;
    let sleeve = StandardMaterial::hex(0x4e4234).with_roughness(0.9);
    for (k, p) in [(0, pa), (1, pb)] {
        let d = DVec3::new(mid.x - p.x, 0.0, mid.z - p.z).normalize_or_zero();
        let shoulder = p + d * 0.22 + DVec3::Y * 1.0;
        sa_rod(
            world,
            &format!("Mc hand shake arm {k}"),
            shoulder,
            mid - d * 0.05,
            0.042,
            sleeve,
        );
    }
    necro_part(
        world,
        "Mc hand shake hands",
        mid,
        Quat::IDENTITY,
        Vec3::new(1.0, 0.8, 1.0),
        Shape::Sphere {
            radius: 0.065,
            segments: 0,
        },
        StandardMaterial::hex(0xb08868).with_roughness(0.7),
    );
    true
}

/// The sky at `hour` of a Michaelmas day (an English latitude, as in R71).
fn mc_sky(world: &mut World, day_of_year: f64, hour: f64) {
    hv_sky(world, day_of_year, hour);
}

/// A jump (once per moment) to `hour` of `day`: the story stopped and hushed, Michaelmas held
/// till everyone's put, the sky at the hour.
fn mc_jump(world: &mut World, day: u64, hour: f64) {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    mc_quiet(world, true);
    mc_api(world, json!({"act": "hush"}));
    mc_hold_words(world, false);
    purge_pass_until(world, day as f64 * 24.0 + hour);
    mc_sky(world, MC_DAY_OF_YEAR + day as f64 - MC_DAY as f64, hour);
    stranger_settle(world);
}

/// Two days before (once): the reeve under the oak, the player before them.
fn mc_asking(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        necro_park(world, &["Aldous Penn"]);
        stranger_put(world, "Aldous Penn", MC_REEVE_ASKS, MC_AT_ASKS);
        offices_keep(world, &["Aldous Penn"]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    fence_put_player(world, MC_AT_ASKS, MC_REEVE_ASKS + DVec3::Y * 0.6);
    let file = mc_file(world);
    fence_talk(world, "Aldous Penn", file);
    world.resource_mut::<OfficesShot>().with = "Aldous Penn".into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Station `i`'s hour (once): the jump, everyone put there, and Michaelmas let go on to reach
/// it.
fn mc_station(world: &mut World, i: usize) -> bool {
    static AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (spot, hour) = MC_STATIONS[i];
    if AT.load(std::sync::atomic::Ordering::SeqCst) <= i {
        AT.store(i + 1, std::sync::atomic::Ordering::SeqCst);
        mc_jump(world, MC_DAY, hour);
        mc_put(world, spot);
    }
    if !stranger_settled(world) {
        return false;
    }
    mc_put(world, spot);
    mc_quiet(world, false);
    case_show(world, None)
}

/// Everyone at `spot` once a station's reached and its barks begun: Michaelmas held unless a
/// talk is still to come.
fn mc_at(world: &mut World, spot: &McSpot, panel: Option<&'static str>) -> bool {
    let pending = mc_api(world, json!({}))["pending"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if pending.is_empty() {
        mc_quiet(world, true);
    }
    mc_put(world, spot);
    case_show(world, panel)
}

/// Whether a station's talk is open at its options (everyone put at `spot`).
fn mc_talk_open(world: &mut World, spot: &McSpot) -> bool {
    if !law_options(world) {
        return false;
    }
    // The station's barks done with: the talk's shot shows the talk.
    offices_hush(world);
    mc_quiet(world, true);
    mc_put(world, spot);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Under the oak from the south-west: the reeve where the court will sit.
fn mc_ask_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.3, 2.2, 17.7), DVec3::new(31.4, 1.0, 13.5))
}

/// The court from the meadow: the homage's backs, the trestle and the auditor under the oak.
fn mc_court_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.4, 3.3, 17.6), DVec3::new(31.7, 0.8, 12.9))
}

/// Between the player and Fenwick Marsh to the auditor behind the trestle.
fn mc_talk_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.0, 2.7, 16.9), DVec3::new(31.7, 0.95, 12.7))
}

/// Down onto the cloth: the stock and the foil laid together, notch to notch.
fn mc_tally_view(_: &mut World) -> (DVec3, DVec3) {
    (
        DVec3::new(31.64, 1.16, 13.38),
        DVec3::new(31.86, 0.68, 12.76),
    )
}

/// The three named before the trestle, from behind the homage.
fn mc_choose_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.4, 2.8, 18.7), DVec3::new(31.6, 0.85, 13.5))
}

/// The hiring from the green's south-east: the servants' row and their tokens, the hirers.
fn mc_fair_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(19.4, 3.0, 18.3), DVec3::new(12.6, 0.9, 11.7))
}

/// Ostrow, Ewan Dray and Corin Wainer at the bargain, from the green's west end at eye height:
/// the row of servants going off behind them.
fn mc_lure_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(8.8, 1.9, 13.5), DVec3::new(11.4, 0.8, 11.7))
}

/// Ash Lowe with the mop at the row's end, the player come to them, from the green's south.
fn mc_ash_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(17.26, 1.7, 14.43), DVec3::new(16.3, 0.8, 11.8))
}

/// The hired in ribbons with their masters, the evening coming on.
fn mc_ribbons_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(18.9, 2.8, 17.9), DVec3::new(12.8, 1.0, 11.8))
}

/// Close on Ash Lowe and Corin Wainer at the row's end: the ribbons in the new carter's hat.
fn mc_ribbon_close_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(16.1, 1.75, 14.3), DVec3::new(16.25, 0.9, 11.8))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script michaelmas` (`michaelmas_before`):
/// round 74, Michaelmas, under R72's oak and on R71's green (SHOT-ONLY). Two days before, the
/// reeve tells the player every house owes suit of court. At nine the auditor reads the
/// reeve's roll under the oak and the player has the hayward's foil laid to the reeve's stock:
/// four loaves of boon bread notched that were never baked; the reeve can't pay and the vill
/// answers, a penny a house. At eleven the homage names three; the player names Ostrow's
/// hidden sheaves and Corin Wainer is taken. At two the servants stand on the green with the
/// tokens of their trades; Ostrow buys Corin's carter at twice the statute, and Ash Lowe, sent
/// off the stubble at harvest, stands with a mop head until the player sends them to Corin. At
/// five the hired wear ribbons. Before this round nothing is set out and nobody comes.
pub fn mc_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            fair_props(world, editor);
            stranger_folk(world, editor);
            sick_corner(world, editor);
            lodge_props(world, editor);
            wounds_folk(world, editor);
            arms_folk(world, editor);
            offices_folk(world, editor);
            con_folk(world, editor);
            sa_folk(world, editor);
            bd_folk(world, editor);
            hv_folk(world, editor);
            mc_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
            curfew_house(world);
            rev_bakery_props(world);
            sa_props_base(world);
            bd_props_base(world);
            hv_props_base(world);
            // Michaelmas: the long field's corn carted, its strips bare for the plough.
            arms_despawn(world, "Hv land strip");
        }
    };
    let go = move |world: &mut World, ed: &mut Editor| {
        // The editor's markers off: the court and the hiring are twenty people.
        ed.icons = false;
        let hour = 10.0;
        let day = MC_DAY - 2;
        mc_sky(world, MC_DAY_OF_YEAR - 2.0, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: MC_DAY_OF_YEAR - MC_DAY as f64,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
        world.insert_resource(ArmsStandIn(
            json!({"chits": 30, "with": {}, "confiscated": [], "stacks": []}),
        ));
        lodge_light_forge(world);
        let _ = call_api(world, "story.quests", json!({}));
        let c = FAIR_CROSS;
        let p = FAIR_PILLORY;
        for args in [
            json!({"act": "quiet"}),
            json!({"act": "at", "cross": [c.x, c.y, c.z], "pillory": [p.x, p.y, p.z]}),
        ] {
            let _ = call_api(world, "story.fair", args);
        }
        // Received a year ago into Imke Dunmore's household (SHOT-ONLY: R59's reception as
        // done).
        engine_script::stranger::restore(
            world,
            engine_script::stranger::Strangers {
                decided: true,
                stranger: true,
                origin: "lapsed_porter".into(),
                host: "Imke Dunmore".into(),
                how: "third_night".into(),
                since_h: 2.0 * 24.0 + 16.0,
                host_h: 4.0 * 24.0 + 19.0,
                received: true,
                received_h: 5.0 * 24.0 + 12.2,
                ..Default::default()
            },
        );
        // The harvest reaped (SHOT-ONLY: R73's boon as done another way): the player ate the
        // short bread and sent the reapers back to work on the reeve's word, looked away
        // from Ostrow's boughed sheaves, and saw the hayward send Ash Lowe off the stubble.
        let stations: Vec<String> = ["horn", "meal", "tithe", "neck", "home", "glean"]
            .into_iter()
            .map(String::from)
            .collect();
        engine_script::harvest::restore(
            world,
            engine_script::harvest::Harvest {
                asked: true,
                began: true,
                next: stations.len(),
                sent: stations.len(),
                reached: stations.clone(),
                kept: stations,
                cut: 1.0,
                mine: 0.12,
                meal: "back".into(),
                tithe: "hid".into(),
                neck: "eldest".into(),
                ended: true,
                reaped: true,
                glean: "turned_out".into(),
                ..Default::default()
            },
        );
        for q in [
            "story.stranger",
            "story.bones",
            "story.sick",
            "story.wounds",
            "story.necromancer",
            "story.revenant",
            "story.curfew",
            "story.offices",
            "story.arms",
            "story.shrine_ale",
            "story.constable",
            "story.bounds",
            "story.harvest",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        for q in ["story.revenant", "story.necromancer"] {
            let _ = call_api(world, q, json!({"act": "begin", "day": day as i64 + 60}));
        }
        if let Some(mut r) = world.get_resource_mut::<engine_script::revenant::Revenant>() {
            r.confessed_h = (day as f64 - 9.0) * 24.0 + 23.4;
            r.righted_h = -1.0;
        }
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        let court = MC_TABLE + DVec3::Z * 1.2;
        mc_api(
            world,
            json!({"act": "at", "stations": {
                "account": at(court), "choose": at(court),
                "fair": at(MC_FAIR), "ribbons": at(MC_FAIR)}}),
        );
        fence_put_player(world, MC_AT_ASKS, MC_REEVE_ASKS + DVec3::Y * 0.6);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(OfficesShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        mc_before_moments()
    } else {
        mc_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(28.3, 2.2, 17.7), DVec3::new(31.4, 1.0, 13.5)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..7200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The Michaelmas shots' moments (round 74).
fn mc_moments() -> Vec<LiveMoment> {
    vec![
        // Two days before: the reeve under the oak.
        mc_moment!("", |w| law_clock(w) > 3.0 && mc_asking(w), mc_ask_view),
        mc_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "About Michaelmas", None))
                    || case_since(w) > 25.0
            },
            mc_ask_view
        ),
        mc_moment!("r74_00_about_michaelmas", |w| case_options(w), mc_ask_view),
        mc_moment!(
            "",
            |w| case_choose(w, "I'll be there.", None) || case_since(w) > 25.0,
            mc_ask_view
        ),
        mc_moment!(
            "",
            |w| stranger_said(w, "Good. Stand where the homage", 16.0) && case_since(w) > 1.5,
            mc_ask_view
        ),
        // Michaelmas, nine: the court under the oak.
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && mc_station(w, 0),
            mc_court_view
        ),
        mc_moment!(
            "",
            |w| (sa_barked(w, "Oyez!") && mc_at(w, &MC_AT_COURT, None)) || case_since(w) > 40.0,
            mc_court_view
        ),
        mc_moment!("r74_01_oyez", |w| case_since(w) > 1.0, mc_court_view),
        mc_moment!(
            "",
            |w| {
                (mc_talk_open(w, &MC_AT_COURT) && mc_at(w, &MC_AT_COURT, None))
                    || case_since(w) > 60.0
            },
            mc_talk_view
        ),
        mc_moment!(
            "r74_02_does_any_house_speak",
            |w| case_options(w),
            mc_talk_view
        ),
        mc_moment!(
            "",
            |w| {
                // The barks after the talk held back, to be caught one at a time.
                mc_hold_words(w, true);
                (case_choose(w, "Lay the foil to the stock.", None) && mc_at(w, &MC_AT_LAID, None))
                    || case_since(w) > 25.0
            },
            mc_tally_view
        ),
        mc_moment!(
            "r74_03_four_notches_that_arent_on_the_foil",
            |w| stranger_said(w, "Look here.", 16.0) && mc_at(w, &MC_AT_LAID, None),
            mc_tally_view
        ),
        // The words let go, and held again once the reeve's is in the air (a slow render
        // would see it said and gone before the shot).
        mc_moment!(
            "",
            |w| {
                mc_hold_words(w, false);
                (sa_barked(w, "I can't pay before Martinmas") && {
                    mc_hold_words(w, true);
                    mc_at(w, &MC_AT_LAID, None)
                }) || case_since(w) > 25.0
            },
            mc_court_view
        ),
        mc_moment!(
            "r74_04_i_cant_pay_before_martinmas",
            |w| case_since(w) > 0.6,
            mc_court_view
        ),
        mc_moment!(
            "",
            |w| {
                mc_hold_words(w, false);
                (sa_barked(w, "The vill chose them") && mc_at(w, &MC_AT_PENNY, Some("michaelmas")))
                    || case_since(w) > 25.0
            },
            mc_talk_view
        ),
        mc_moment!(
            "r74_05_a_penny_from_every_house",
            |w| case_since(w) > 0.6,
            mc_talk_view
        ),
        // Eleven: the choosing.
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && mc_station(w, 1),
            mc_choose_view
        ),
        mc_moment!(
            "",
            |w| {
                // The talk held back till the foreman's word is shot (it opens as soon as the
                // last bark is out).
                (sa_barked(w, "After that roll, the homage names") && {
                    mc_quiet(w, true);
                    mc_at(w, &MC_AT_CHOOSE, None)
                }) || case_since(w) > 40.0
            },
            mc_choose_view
        ),
        mc_moment!(
            "r74_06_the_homage_names_three",
            |w| case_since(w) > 1.0,
            mc_choose_view
        ),
        mc_moment!(
            "",
            |w| {
                mc_quiet(w, false);
                (mc_talk_open(w, &MC_AT_CHOOSE) && mc_at(w, &MC_AT_CHOOSE, None))
                    || case_since(w) > 60.0
            },
            mc_choose_view
        ),
        mc_moment!(
            "r74_07_the_better_is_the_one_with_land",
            |w| case_options(w),
            mc_choose_view
        ),
        mc_moment!(
            "",
            |w| {
                (case_choose(w, "Ostrow hid the shrine's sheaves", None)
                    && mc_at(w, &MC_AT_STRUCK, Some("michaelmas")))
                    || case_since(w) > 25.0
            },
            mc_choose_view
        ),
        mc_moment!(
            "r74_08_strike_that_name",
            |w| stranger_said(w, "A reeve who steals", 16.0) && mc_at(w, &MC_AT_STRUCK, None),
            mc_choose_view
        ),
        // Two: the hiring on the green.
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && mc_station(w, 2),
            mc_fair_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "Hear the statute!") && mc_at(w, &MC_AT_FAIR, None))
                    || case_since(w) > 40.0
            },
            mc_fair_view
        ),
        mc_moment!(
            "r74_09_hear_the_statute",
            |w| case_since(w) > 1.0,
            mc_fair_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "shillings the year and a seat by my fire")
                    && mc_at(w, &MC_AT_LURE, None))
                    || case_since(w) > 40.0
            },
            mc_lure_view
        ),
        mc_moment!(
            "r74_10_a_seat_by_my_fire",
            |w| case_since(w) > 1.0,
            mc_lure_view
        ),
        mc_moment!(
            "",
            |w| {
                (mc_talk_open(w, &MC_AT_LURE) && mc_at(w, &MC_AT_LURE, None))
                    || case_since(w) > 60.0
            },
            mc_lure_view
        ),
        mc_moment!(
            "r74_11_twice_the_statute",
            |w| case_options(w),
            mc_lure_view
        ),
        mc_moment!(
            "",
            |w| {
                mc_hold_words(w, true);
                (case_choose(w, "It's Ewan Dray's year to sell.", None)
                    && mc_at(w, &MC_AT_SOLD, None)
                    && mc_shake(w, "Ostrow", "Ewan Dray"))
                    || case_since(w) > 25.0
            },
            mc_lure_view
        ),
        mc_moment!(
            "",
            |w| {
                // Ostrow's hand caught in the air, and Ash Lowe's talk held back till it's shot
                // (it opens as soon as the bark is out).
                mc_hold_words(w, false);
                (sa_barked(w, "Here's my hand on it") && {
                    mc_quiet(w, true);
                    mc_at(w, &MC_AT_SOLD, None) && mc_shake(w, "Ostrow", "Ewan Dray")
                }) || case_since(w) > 25.0
            },
            mc_lure_view
        ),
        mc_moment!(
            "r74_12_heres_my_hand_on_it",
            |w| case_since(w) > 0.6,
            mc_lure_view
        ),
        mc_moment!(
            "",
            |w| {
                mc_quiet(w, false);
                (mc_talk_open(w, &MC_AT_ASH) && mc_at(w, &MC_AT_ASH, None)) || case_since(w) > 60.0
            },
            mc_ash_view
        ),
        mc_moment!(
            "r74_13_a_mop_head_since_noon",
            |w| case_options(w),
            mc_ash_view
        ),
        mc_moment!(
            "",
            |w| {
                mc_hold_words(w, true);
                (case_choose(w, "Corin Wainer just lost their carter.", None)
                    && mc_at(w, &MC_AT_TAKEN, None)
                    && mc_shake(w, "Corin Wainer", "Ash Lowe"))
                    || case_since(w) > 25.0
            },
            mc_ash_view
        ),
        mc_moment!(
            "",
            |w| {
                mc_hold_words(w, false);
                (sa_barked(w, "Can you hold a team?") && {
                    mc_hold_words(w, true);
                    mc_at(w, &MC_AT_TAKEN, None) && mc_shake(w, "Corin Wainer", "Ash Lowe")
                }) || case_since(w) > 25.0
            },
            mc_ash_view
        ),
        mc_moment!(
            "r74_14_can_you_hold_a_team",
            |w| case_since(w) > 0.6,
            mc_ash_view
        ),
        // Five: the ribbons.
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && mc_station(w, 3),
            mc_ribbons_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "Ribbons in my hat!") && mc_at(w, &MC_AT_RIBBONS, None))
                    || case_since(w) > 40.0
            },
            mc_ribbon_close_view
        ),
        mc_moment!(
            "r74_15_ribbons_in_my_hat",
            |w| case_since(w) > 1.0,
            mc_ribbon_close_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "That's Michaelmas.") && mc_at(w, &MC_AT_RIBBONS, Some("michaelmas")))
                    || case_since(w) > 40.0
            },
            mc_ribbons_view
        ),
        mc_moment!(
            "r74_16_thats_michaelmas",
            |w| case_since(w) > 1.0,
            mc_ribbons_view
        ),
    ]
}

/// The same places and hours before this round.
fn mc_before_moments() -> Vec<LiveMoment> {
    vec![
        mc_moment!("", |w| law_clock(w) > 3.0 && mc_asking(w), mc_ask_view),
        mc_moment!(
            "r74b_00_nothing_about_michaelmas",
            |w| standing_greeted(w) && case_since(w) > 3.0,
            mc_ask_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 1.0 && mc_station(w, 0),
            mc_court_view
        ),
        mc_moment!(
            "r74b_01_the_oak_at_nine",
            |w| case_since(w) > 10.0,
            mc_court_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 1.0 && mc_station(w, 1),
            mc_choose_view
        ),
        mc_moment!("r74b_02_eleven", |w| case_since(w) > 10.0, mc_choose_view),
        mc_moment!(
            "",
            |w| case_since(w) > 1.0 && mc_station(w, 2),
            mc_fair_view
        ),
        mc_moment!(
            "r74b_03_the_green_at_two",
            |w| case_since(w) > 10.0,
            mc_fair_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 1.0 && mc_station(w, 3),
            mc_ribbons_view
        ),
        mc_moment!(
            "r74b_04_five_oclock",
            |w| case_since(w) > 10.0,
            mc_ribbons_view
        ),
    ]
}

// -------------------------------------------------------------- round 75: Martinmas

/// The pannage (1 October) and Martinmas (11 November), story days; the year's first day.
const MT_PANNAGE: u64 = 194;
const MT_DAY: u64 = 235;
const MT_YEAR0: f64 = 80.0;

/// The chase gate (SHOT-ONLY) in a post-and-rail fence along the wood's west edge, north-east
/// of R72's oak: the gap between two gateposts, the five-bar gate swung back into the wood.
const MT_GATE: DVec3 = DVec3::new(63.5, 0.0, 2.5);
const MT_FENCE_X: f64 = 63.5;
const MT_GAP: (f64, f64) = (1.0, 4.0);
/// The pinfold (SHOT-ONLY): a square stone pound west of the gate, its gate on the south side.
const MT_PINFOLD: DVec3 = DVec3::new(56.0, 0.0, -4.5);
const MT_PIN_HALF: f64 = 2.2;
/// The killing on R71's green (SHOT-ONLY): the beef hung from a gallows of two posts, the
/// pig on straw by the scalding tub, the puddings on a trestle, the pot on its tripod.
const MT_GALLOWS: (f64, f64, f64) = (10.2, 12.0, 11.0);
const MT_KILLED: DVec3 = DVec3::new(14.3, 0.0, 11.8);
const MT_TUB: DVec3 = DVec3::new(15.9, 0.0, 11.2);
const MT_PUDDINGS: DVec3 = DVec3::new(13.2, 0.0, 14.5);
const MT_POT: DVec3 = DVec3::new(9.4, 0.0, 13.9);

/// Anyone Martinmas needs whom the yard has no body for (stand-in bodies).
const MT_FOLK: [(&str, &str, u32); 3] = [
    ("Gerda Lowe", "field_hand", 0x6a5a48),
    ("Kit Fenn", "field_hand", 0x5a6a3e),
    ("Wenna Kell", "innkeeper", 0x7a4a3a),
];

fn mt_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in MT_FOLK.iter().enumerate() {
        if named_entity(world, name).is_some() {
            continue;
        }
        let feet = DVec3::new(170.0 + 2.0 * i as f64, 0.0, 96.0);
        let e = editor::spawn_with(
            world,
            editor,
            (*name).into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(*hex),
            ),
            ChildOf(e),
        ));
    }
}

/// The gate, the wood beyond it and the pinfold (SHOT-ONLY), there from the pannage on.
fn mt_props_base(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Mt gate post 0").is_some() {
        return;
    }
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    let wood = StandardMaterial::hex(0x5e4a34).with_roughness(0.92);
    let grey = StandardMaterial::hex(0x6e6658).with_roughness(0.95);
    let one = Vec3::ONE;
    // The wood's floor beyond the fence, leaf-strewn under the oaks and beeches.
    bd_ground(
        world,
        "Mt land wood floor",
        (MT_FENCE_X + 0.1, 82.0),
        (-11.0, 17.0),
        0.034,
        preset(MaterialPreset::ForestSoil),
    );
    let leaves = [0x6a3e1a, 0x7a4c20, 0x5a3416, 0x84562a];
    for k in 0..34 {
        let a = k as f64 * 2.399;
        let r = 1.2 + (k % 7) as f64 * 1.6;
        let at = DVec3::new(
            MT_FENCE_X + 2.4 + r * a.cos().abs(),
            0.038,
            2.5 + r * a.sin() * 1.3,
        );
        necro_part(
            world,
            &format!("Mt land leaves {k}"),
            at,
            Quat::IDENTITY,
            Vec3::new(1.0, 1.0, 0.7 + (k % 3) as f32 * 0.2),
            Shape::Cylinder {
                radius: 0.35 + (k % 4) as f32 * 0.12,
                height: 0.006,
                segments: 0,
            },
            StandardMaterial::hex(leaves[k % leaves.len()]).with_roughness(0.95),
        );
    }
    // Mast trees: oaks and beeches standing close beyond the gate.
    for (i, (x, z, h)) in [
        (66.6, -7.0, 9.5),
        (68.8, -3.6, 10.5),
        (66.4, 8.2, 9.0),
        (68.6, 11.0, 11.0),
        (70.4, 0.6, 12.0),
        (71.6, 7.0, 10.0),
        (73.6, -5.2, 11.5),
        (74.4, 3.0, 12.5),
        (70.2, 14.6, 10.0),
        (76.6, 9.6, 11.0),
        (77.2, -1.2, 12.0),
        (78.6, 13.2, 10.5),
        (80.2, 4.4, 11.5),
    ]
    .into_iter()
    .enumerate()
    {
        bd_tree(
            world,
            &format!("Mt land mast tree {}", i + 1),
            DVec3::new(x, 0.0, z),
            h,
            false,
        );
    }
    // The fence: posts down the wood's edge, two rails between, a gap for the gate.
    let posts = [
        -9.0, -6.6, -4.2, -1.8, MT_GAP.0, MT_GAP.1, 6.4, 8.8, 11.2, 13.6,
    ];
    for (i, z) in posts.into_iter().enumerate() {
        let gate = z == MT_GAP.0 || z == MT_GAP.1;
        let (w, h) = if gate { (0.2, 1.4) } else { (0.12, 1.15) };
        necro_part(
            world,
            &format!("Mt gate post {i}"),
            DVec3::new(MT_FENCE_X, h * 0.5, z),
            Quat::IDENTITY,
            one,
            mc_cube(w, h, w),
            wood,
        );
    }
    for (i, pair) in posts.windows(2).enumerate() {
        let (z0, z1) = (pair[0], pair[1]);
        if z0 == MT_GAP.0 {
            continue;
        }
        for (j, y) in [0.45, 0.9].into_iter().enumerate() {
            necro_part(
                world,
                &format!("Mt gate rail {i} {j}"),
                DVec3::new(MT_FENCE_X, y, (z0 + z1) * 0.5),
                Quat::IDENTITY,
                one,
                mc_cube(0.06, 0.09, z1 - z0),
                wood,
            );
        }
    }
    // The five-bar gate swung back into the wood, hung from the north post.
    let (gx0, gx1, gz) = (MT_FENCE_X + 0.15, MT_FENCE_X + 2.95, MT_GAP.0 + 0.12);
    for (k, y) in [0.22, 0.44, 0.66, 0.88, 1.1].into_iter().enumerate() {
        necro_part(
            world,
            &format!("Mt gate bar {k}"),
            DVec3::new((gx0 + gx1) * 0.5, y, gz),
            Quat::IDENTITY,
            one,
            mc_cube(gx1 - gx0, 0.07, 0.045),
            wood,
        );
    }
    for (k, x) in [gx0, gx1].into_iter().enumerate() {
        necro_part(
            world,
            &format!("Mt gate stile {k}"),
            DVec3::new(x, 0.66, gz),
            Quat::IDENTITY,
            one,
            mc_cube(0.09, 1.0, 0.06),
            wood,
        );
    }
    sa_rod(
        world,
        "Mt gate brace",
        DVec3::new(gx0 + 0.05, 0.24, gz),
        DVec3::new(gx1 - 0.05, 1.08, gz),
        0.03,
        wood,
    );
    // The pinfold: dry-stone walls a little over a metre high, coped, a mud floor, a gate.
    let p = MT_PINFOLD;
    let (hw, wall_h, thick) = (MT_PIN_HALF, 1.15, 0.45);
    let stone = preset(MaterialPreset::Rock);
    bd_ground(
        world,
        "Mt pinfold floor",
        (p.x - hw, p.x + hw),
        (p.z - hw, p.z + hw),
        0.036,
        preset(MaterialPreset::ForestSoil),
    );
    let gap = 0.7;
    let walls: [(&str, DVec3, (f64, f64)); 5] = [
        (
            "north",
            p + DVec3::new(0.0, 0.0, -hw),
            (2.0 * hw + thick, thick),
        ),
        ("east", p + DVec3::new(hw, 0.0, 0.0), (thick, 2.0 * hw)),
        ("west", p + DVec3::new(-hw, 0.0, 0.0), (thick, 2.0 * hw)),
        (
            "south west",
            p + DVec3::new(-(hw + gap) * 0.5, 0.0, hw),
            (hw - gap + thick, thick),
        ),
        (
            "south east",
            p + DVec3::new((hw + gap) * 0.5, 0.0, hw),
            (hw - gap + thick, thick),
        ),
    ];
    for (name, at, (lx, lz)) in walls {
        necro_part(
            world,
            &format!("Mt pinfold wall {name}"),
            at + DVec3::Y * (wall_h * 0.5),
            Quat::IDENTITY,
            one,
            mc_cube(lx, wall_h, lz),
            stone,
        );
        necro_part(
            world,
            &format!("Mt pinfold coping {name}"),
            at + DVec3::Y * (wall_h + 0.05),
            Quat::IDENTITY,
            one,
            mc_cube(lx + 0.08, 0.1, lz + 0.08),
            grey,
        );
    }
    // Its gate, shut: a hurdle of three bars between the south wall's ends.
    for (k, y) in [0.3, 0.6, 0.9].into_iter().enumerate() {
        necro_part(
            world,
            &format!("Mt pinfold gate bar {k}"),
            DVec3::new(p.x, y, p.z + hw),
            Quat::IDENTITY,
            one,
            mc_cube(2.0 * gap - 0.1, 0.07, 0.05),
            wood,
        );
    }
}

/// The killing on the green (SHOT-ONLY), on Martinmas afternoon only: the mart cow's two
/// sides hung from the gallows, straw and the scalding tub by the pig, the puddings coiled on
/// a trestle, the pot on its tripod over the fire.
fn mt_killing(world: &mut World, on: bool) {
    static KEY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(255);
    if KEY.swap(on as u8, std::sync::atomic::Ordering::SeqCst) == on as u8 {
        return;
    }
    use engine::render::MaterialPreset;
    arms_despawn(world, "Mt kill");
    if !on {
        return;
    }
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let pole = StandardMaterial::hex(0x5a4632).with_roughness(0.9);
    let one = Vec3::ONE;
    let (x0, x1, z) = MT_GALLOWS;
    for (k, x) in [x0, x1].into_iter().enumerate() {
        sa_rod(
            world,
            &format!("Mt kill gallows post {k}"),
            DVec3::new(x, 0.0, z),
            DVec3::new(x, 2.55, z),
            0.07,
            pole,
        );
    }
    sa_rod(
        world,
        "Mt kill gallows bar",
        DVec3::new(x0 - 0.15, 2.45, z),
        DVec3::new(x1 + 0.15, 2.45, z),
        0.055,
        pole,
    );
    // The beef: two sides, dark red, the fat white along the back, a rope to each hook.
    let beef = StandardMaterial::hex(0x6e2620).with_roughness(0.6);
    let fat = StandardMaterial::hex(0xd8c8a8).with_roughness(0.7);
    let rope = StandardMaterial::hex(0x8a7a5a).with_roughness(0.9);
    for (k, x) in [x0 + 0.6, x1 - 0.6].into_iter().enumerate() {
        let top = 2.0;
        sa_rod(
            world,
            &format!("Mt kill beef rope {k}"),
            DVec3::new(x, 2.45, z),
            DVec3::new(x, top + 0.05, z),
            0.012,
            rope,
        );
        necro_part(
            world,
            &format!("Mt kill beef side {k}"),
            DVec3::new(x, top - 0.62, z),
            Quat::from_rotation_y(0.25 - k as f32 * 0.5),
            one,
            mc_cube(0.46, 1.24, 0.17),
            beef,
        );
        necro_part(
            world,
            &format!("Mt kill beef fat {k}"),
            DVec3::new(x + if k == 0 { -0.21 } else { 0.21 }, top - 0.62, z),
            Quat::from_rotation_y(0.25 - k as f32 * 0.5),
            one,
            mc_cube(0.06, 1.2, 0.18),
            fat,
        );
    }
    // Straw under the pig, the tub it was scalded in.
    necro_part(
        world,
        "Mt kill straw",
        MT_KILLED + DVec3::Y * 0.04,
        Quat::from_rotation_y(0.2),
        one,
        mc_cube(1.9, 0.07, 1.2),
        StandardMaterial::hex(0xa88c4c).with_roughness(0.95),
    );
    necro_part(
        world,
        "Mt kill tub",
        MT_TUB + DVec3::Y * 0.32,
        Quat::IDENTITY,
        one,
        Shape::Cylinder {
            radius: 0.46,
            height: 0.64,
            segments: 0,
        },
        wood,
    );
    necro_part(
        world,
        "Mt kill tub water",
        MT_TUB + DVec3::Y * 0.6,
        Quat::IDENTITY,
        one,
        Shape::Cylinder {
            radius: 0.42,
            height: 0.02,
            segments: 0,
        },
        StandardMaterial::hex(0x4a4036).with_roughness(0.2),
    );
    for (k, y) in [0.12, 0.52].into_iter().enumerate() {
        necro_part(
            world,
            &format!("Mt kill tub hoop {k}"),
            MT_TUB + DVec3::Y * y,
            Quat::IDENTITY,
            one,
            Shape::Torus {
                radius: 0.465,
                tube: 0.014,
                segments: 0,
            },
            StandardMaterial::hex(0x3a3634).with_metallic(0.6),
        );
    }
    // The puddings' trestle: a board on two trestles, the puddings coiled on it, a bowl.
    let t = MT_PUDDINGS;
    necro_part(
        world,
        "Mt kill trestle board",
        t + DVec3::Y * 0.74,
        Quat::IDENTITY,
        one,
        mc_cube(1.6, 0.05, 0.62),
        wood,
    );
    for (i, s) in [-1.0f64, 1.0].into_iter().enumerate() {
        for (j, lean) in [-1.0f64, 1.0].into_iter().enumerate() {
            sa_rod(
                world,
                &format!("Mt kill trestle leg {i}{j}"),
                t + DVec3::new(s * 0.6, 0.0, lean * 0.26),
                t + DVec3::new(s * 0.6, 0.71, lean * 0.06),
                0.03,
                wood,
            );
        }
    }
    let pudding = StandardMaterial::hex(0x2a1612).with_roughness(0.55);
    for k in 0..6 {
        let at = t + DVec3::new(-0.6 + k as f64 * 0.22, 0.79, -0.1 + (k % 2) as f64 * 0.2);
        necro_part(
            world,
            &format!("Mt kill pudding {k}"),
            at,
            Quat::IDENTITY,
            one,
            Shape::Torus {
                radius: 0.075,
                tube: 0.024,
                segments: 0,
            },
            pudding,
        );
    }
    necro_part(
        world,
        "Mt kill bowl",
        t + DVec3::new(0.55, 0.82, 0.1),
        Quat::IDENTITY,
        one,
        Shape::Cylinder {
            radius: 0.15,
            height: 0.08,
            segments: 0,
        },
        StandardMaterial::hex(0x8a6a44).with_roughness(0.8),
    );
    // The pot on its tripod over the embers.
    for k in 0..3 {
        let a = k as f64 * std::f64::consts::TAU / 3.0;
        sa_rod(
            world,
            &format!("Mt kill tripod {k}"),
            MT_POT + DVec3::new(0.55 * a.cos(), 0.0, 0.55 * a.sin()),
            MT_POT + DVec3::Y * 1.3,
            0.025,
            pole,
        );
    }
    sa_rod(
        world,
        "Mt kill pot chain",
        MT_POT + DVec3::Y * 1.3,
        MT_POT + DVec3::Y * 0.72,
        0.008,
        StandardMaterial::hex(0x2a2a2a).with_metallic(0.8),
    );
    necro_part(
        world,
        "Mt kill pot",
        MT_POT + DVec3::Y * 0.52,
        Quat::IDENTITY,
        one,
        Shape::Cylinder {
            radius: 0.26,
            height: 0.36,
            segments: 0,
        },
        StandardMaterial::hex(0x26262a)
            .with_metallic(0.7)
            .with_roughness(0.5),
    );
    for k in 0..7 {
        let a = k as f64 * 0.9;
        necro_part(
            world,
            &format!("Mt kill ember {k}"),
            MT_POT + DVec3::new(0.18 * a.cos(), 0.05, 0.18 * a.sin()),
            Quat::from_rotation_y(a as f32),
            one,
            mc_cube(0.16, 0.06, 0.07),
            StandardMaterial::hex(0x3a1a0c).with_emissive([1.0, 0.36, 0.08], 2.5),
        );
    }
}

/// The houses' swine (SHOT-ONLY): NPC AI's boars stand in for them (the pigs of the time
/// were lean, bristled and boar-like), made tame (no flight from anyone) and kept where each
/// moment puts them; off over the hill when not wanted. 0-4 Cobb Marsh's, 5-6 Gerda Lowe's,
/// 7-9 the other houses', through the gate first.
const MT_PIGS: usize = 10;

fn mt_pig(world: &mut World, k: usize) -> Option<Entity> {
    let name = format!("Mt pig {k}");
    if let Some(e) = named_entity(world, &name) {
        return Some(e);
    }
    let park = DVec3::new(200.0 + 3.0 * k as f64, 0.0, 230.0);
    call_api(
        world,
        "npc.spawn_animal",
        json!({"species": "boar", "position": [park.x, 0.0, park.z], "male": false,
               "range": 0.3, "name": name}),
    )
    .ok()?;
    named_entity(world, &name)
}

/// Pig `k` at `at`, its snout toward `face` (None: parked far off).
fn mt_pig_put(world: &mut World, k: usize, at: Option<(DVec3, DVec3)>) {
    let Some(e) = mt_pig(world, k) else {
        return;
    };
    let (at, face) =
        at.unwrap_or_else(|| (DVec3::new(200.0 + 3.0 * k as f64, 0.0, 230.0), DVec3::X));
    let d = DVec3::new(face.x - at.x, 0.0, face.z - at.z);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.translation = DVec3::new(at.x, 0.0, at.z);
        t.rotation = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
    }
    if let Some(mut a) = world.get_mut::<engine_npc::wildlife::Animal>(e) {
        a.home = Some(DVec3::new(at.x, 0.0, at.z));
        a.range = 0.3;
        a.skittishness = 0.0;
    }
}

/// The pig killed for Martinmas (SHOT-ONLY): one more of NPC AI's boars, killed where it
/// lies on the straw.
fn mt_pig_killed(world: &mut World) {
    if named_entity(world, "Mt pig killed").is_some() || case_before(world) {
        return;
    }
    let p = MT_KILLED;
    let id = call_api(
        world,
        "npc.spawn_animal",
        json!({"species": "boar", "position": [p.x, 0.0, p.z], "male": false,
               "range": 0.3, "name": "Mt pig killed"}),
    )
    .ok()
    .and_then(|v| v["id"].as_u64());
    if let Some(id) = id {
        let _ = call_api(world, "npc.kill", json!({"id": id, "cause": "pierce"}));
    }
}

/// Where Martinmas stands at a moment (SHOT-ONLY: their walks between skipped).
struct MtSpot {
    folk: &'static [(&'static str, DVec3)],
    face: DVec3,
    turned: &'static [(&'static str, DVec3)],
    /// The pigs by number, where and toward what (the rest parked).
    pigs: &'static [(usize, DVec3, DVec3)],
    /// What's on the court's trestle (see [`mc_court`]): 3 the rent counted out.
    table: u8,
    /// Out of doors in November: hats on (off at the court).
    hats: bool,
    /// The tally's stock in the reeve's hand (at the gate).
    stock: bool,
    killing: bool,
    /// Pig 5 led off on a rope by the constable (distrained).
    led: bool,
    me: DVec3,
    me_face: DVec3,
}

const MT_REEVE: &str = "Corin Wainer";

/// The day before: the reeve under the oak, the player before them.
const MT_REEVE_ASKS: DVec3 = DVec3::new(31.5, 0.0, 13.4);
const MT_AT_ASKS: DVec3 = DVec3::new(29.4, 0.6, 14.8);

/// Eight, the gate: the reeve at the north post with the stock, the player at the south with
/// the foil, Kit Fenn beyond with the horn, Cobb Marsh behind five pigs coming on, Gerda Lowe's
/// two held back by the hayward, the other houses waiting; three pigs through already.
const MT_GATE_FOLK: &[(&str, DVec3)] = &[
    ("Corin Wainer", DVec3::new(62.7, 0.0, 1.15)),
    ("Kit Fenn", DVec3::new(65.7, 0.0, 2.3)),
    ("Lark Marsh", DVec3::new(61.7, 0.0, -1.7)),
    ("Cobb Marsh", DVec3::new(58.7, 0.0, 2.5)),
    ("Gerda Lowe", DVec3::new(59.8, 0.0, -3.1)),
    ("Orm Saddler", DVec3::new(57.6, 0.0, 7.6)),
    ("Wenna Kell", DVec3::new(56.4, 0.0, 6.6)),
    ("Garr Holm", DVec3::new(56.2, 0.0, 4.8)),
];
const MT_ME_GATE: DVec3 = DVec3::new(62.75, 0.6, 3.95);
const MT_PIGS_THROUGH: [(usize, DVec3, DVec3); 3] = [
    (7, DVec3::new(66.9, 0.0, 1.1), DVec3::new(68.0, 0.0, 0.0)),
    (8, DVec3::new(67.7, 0.0, 3.5), DVec3::new(69.0, 0.0, 4.5)),
    (9, DVec3::new(66.3, 0.0, 4.7), DVec3::new(66.8, 0.0, 6.5)),
];

const MT_AT_GATE: MtSpot = MtSpot {
    folk: MT_GATE_FOLK,
    face: MT_GATE,
    turned: &[
        ("Corin Wainer", DVec3::new(60.5, 0.0, 2.6)),
        ("Kit Fenn", DVec3::new(63.0, 0.0, 2.5)),
        ("Lark Marsh", DVec3::new(60.6, 0.0, -2.8)),
        ("Gerda Lowe", DVec3::new(60.8, 0.0, -2.6)),
    ],
    pigs: &[
        (0, DVec3::new(60.1, 0.0, 2.0), DVec3::new(64.0, 0.0, 2.2)),
        (1, DVec3::new(60.7, 0.0, 3.1), DVec3::new(64.0, 0.0, 2.9)),
        (2, DVec3::new(61.3, 0.0, 2.2), DVec3::new(64.0, 0.0, 2.4)),
        (3, DVec3::new(59.6, 0.0, 3.3), DVec3::new(63.5, 0.0, 3.0)),
        (4, DVec3::new(61.9, 0.0, 2.75), DVec3::new(64.5, 0.0, 2.6)),
        (5, DVec3::new(60.4, 0.0, -2.4), DVec3::new(62.0, 0.0, -1.6)),
        (6, DVec3::new(61.1, 0.0, -3.2), DVec3::new(62.6, 0.0, -2.8)),
        MT_PIGS_THROUGH[0],
        MT_PIGS_THROUGH[1],
        MT_PIGS_THROUGH[2],
    ],
    table: 0,
    hats: true,
    stock: true,
    killing: false,
    led: false,
    me: MT_ME_GATE,
    me_face: DVec3::new(60.5, 0.6, 2.6),
};

/// The count settled: Cobb's five through the gate into the wood, Cobb paying the reeve; the
/// hayward turned to the player over Gerda Lowe's unringed two.
const MT_AT_RINGS: MtSpot = MtSpot {
    folk: &[
        ("Corin Wainer", DVec3::new(62.7, 0.0, 1.15)),
        ("Kit Fenn", DVec3::new(66.4, 0.0, 0.4)),
        ("Lark Marsh", DVec3::new(61.7, 0.0, -1.7)),
        ("Cobb Marsh", DVec3::new(61.5, 0.0, 0.6)),
        ("Gerda Lowe", DVec3::new(59.8, 0.0, -3.1)),
        ("Orm Saddler", DVec3::new(57.6, 0.0, 7.6)),
        ("Wenna Kell", DVec3::new(56.4, 0.0, 6.6)),
        ("Garr Holm", DVec3::new(56.2, 0.0, 4.8)),
    ],
    turned: &[
        ("Corin Wainer", DVec3::new(61.5, 0.0, 0.6)),
        ("Cobb Marsh", DVec3::new(62.7, 0.0, 1.15)),
        ("Kit Fenn", DVec3::new(68.0, 0.0, 2.0)),
        ("Lark Marsh", DVec3::new(62.4, 0.0, -0.4)),
        ("Gerda Lowe", DVec3::new(61.7, 0.0, -1.7)),
    ],
    pigs: &[
        (0, DVec3::new(65.4, 0.0, 0.9), DVec3::new(67.0, 0.0, 0.2)),
        (1, DVec3::new(66.1, 0.0, 2.5), DVec3::new(68.0, 0.0, 2.0)),
        (2, DVec3::new(65.6, 0.0, 3.9), DVec3::new(67.4, 0.0, 4.6)),
        (3, DVec3::new(67.4, 0.0, 1.8), DVec3::new(69.0, 0.0, 1.0)),
        (4, DVec3::new(66.7, 0.0, 5.5), DVec3::new(67.6, 0.0, 7.0)),
        (5, DVec3::new(60.4, 0.0, -2.4), DVec3::new(62.0, 0.0, -1.6)),
        (6, DVec3::new(61.1, 0.0, -3.2), DVec3::new(62.6, 0.0, -2.8)),
        MT_PIGS_THROUGH[0],
        MT_PIGS_THROUGH[1],
        MT_PIGS_THROUGH[2],
    ],
    me: DVec3::new(62.4, 0.6, -0.4),
    me_face: DVec3::new(61.7, 0.6, -1.7),
    ..MT_AT_GATE
};

/// Gerda Lowe's two in the pinfold, the hayward at its gate, Gerda come after them.
const MT_AT_PINFOLD: MtSpot = MtSpot {
    folk: &[
        ("Corin Wainer", DVec3::new(62.7, 0.0, 1.15)),
        ("Kit Fenn", DVec3::new(66.4, 0.0, 0.4)),
        ("Lark Marsh", DVec3::new(56.1, 0.0, -1.55)),
        ("Cobb Marsh", DVec3::new(61.5, 0.0, 0.6)),
        ("Gerda Lowe", DVec3::new(54.5, 0.0, -1.1)),
        ("Orm Saddler", DVec3::new(57.6, 0.0, 7.6)),
        ("Wenna Kell", DVec3::new(56.4, 0.0, 6.6)),
        ("Garr Holm", DVec3::new(56.2, 0.0, 4.8)),
    ],
    turned: &[
        ("Lark Marsh", DVec3::new(54.5, 0.0, -1.1)),
        ("Gerda Lowe", DVec3::new(55.6, 0.0, -4.4)),
        ("Corin Wainer", DVec3::new(61.5, 0.0, 0.6)),
        ("Cobb Marsh", DVec3::new(62.7, 0.0, 1.15)),
    ],
    pigs: &[
        (0, DVec3::new(65.4, 0.0, 0.9), DVec3::new(67.0, 0.0, 0.2)),
        (1, DVec3::new(66.1, 0.0, 2.5), DVec3::new(68.0, 0.0, 2.0)),
        (2, DVec3::new(65.6, 0.0, 3.9), DVec3::new(67.4, 0.0, 4.6)),
        (3, DVec3::new(67.4, 0.0, 1.8), DVec3::new(69.0, 0.0, 1.0)),
        (4, DVec3::new(66.7, 0.0, 5.5), DVec3::new(67.6, 0.0, 7.0)),
        (5, DVec3::new(55.2, 0.0, -5.2), DVec3::new(54.4, 0.0, -6.0)),
        (6, DVec3::new(56.9, 0.0, -4.1), DVec3::new(57.6, 0.0, -5.4)),
        MT_PIGS_THROUGH[0],
        MT_PIGS_THROUGH[1],
        MT_PIGS_THROUGH[2],
    ],
    // The player off to the east, out of the line from the camera into the pound.
    me: DVec3::new(60.8, 0.6, -1.6),
    me_face: DVec3::new(56.0, 0.6, -4.5),
    ..MT_AT_GATE
};

/// Martinmas, nine: the reeve behind the court's trestle where the auditor sat, the rent
/// counted out on the cloth, the keeper by them, the houses before it, Gerda Lowe at the front.
const MT_RENT_FOLK: &[(&str, DVec3)] = &[
    ("Corin Wainer", DVec3::new(31.6, 0.0, 12.0)),
    ("Mother Agnet", DVec3::new(32.75, 0.0, 11.85)),
    ("Lark Marsh", DVec3::new(33.6, 0.0, 13.4)),
    ("Brannoc Tull", DVec3::new(34.8, 0.0, 13.6)),
    ("Gerda Lowe", DVec3::new(31.4, 0.0, 15.0)),
    ("Orm Saddler", DVec3::new(32.35, 0.0, 15.6)),
    ("Wenna Kell", DVec3::new(33.3, 0.0, 16.1)),
    ("Cobb Marsh", DVec3::new(34.2, 0.0, 16.7)),
    ("Garr Holm", DVec3::new(29.6, 0.0, 14.6)),
];

const MT_AT_RENT: MtSpot = MtSpot {
    folk: MT_RENT_FOLK,
    face: DVec3::new(31.6, 0.0, 12.7),
    turned: &[
        ("Corin Wainer", DVec3::new(31.4, 0.0, 15.5)),
        ("Mother Agnet", DVec3::new(31.0, 0.0, 15.0)),
        ("Lark Marsh", DVec3::new(31.6, 0.0, 15.0)),
    ],
    pigs: &[],
    table: 3,
    hats: false,
    stock: false,
    killing: false,
    led: false,
    me: DVec3::new(28.9, 0.6, 15.0),
    me_face: DVec3::new(31.6, 0.6, 12.7),
};

/// The distress taken: the constable leading Gerda Lowe's pig off on a rope, Gerda turned
/// after it.
const MT_AT_LED: MtSpot = MtSpot {
    folk: &[
        ("Corin Wainer", DVec3::new(31.6, 0.0, 12.0)),
        ("Mother Agnet", DVec3::new(32.75, 0.0, 11.85)),
        ("Lark Marsh", DVec3::new(33.6, 0.0, 13.4)),
        ("Brannoc Tull", DVec3::new(29.2, 0.0, 14.3)),
        ("Gerda Lowe", DVec3::new(31.4, 0.0, 15.0)),
        ("Orm Saddler", DVec3::new(32.35, 0.0, 15.6)),
        ("Wenna Kell", DVec3::new(33.3, 0.0, 16.1)),
        ("Cobb Marsh", DVec3::new(34.2, 0.0, 16.7)),
        ("Garr Holm", DVec3::new(28.4, 0.0, 13.4)),
    ],
    turned: &[
        ("Corin Wainer", DVec3::new(30.4, 0.0, 14.6)),
        ("Mother Agnet", DVec3::new(30.4, 0.0, 14.6)),
        ("Brannoc Tull", DVec3::new(26.0, 0.0, 13.6)),
        ("Gerda Lowe", DVec3::new(30.3, 0.0, 14.6)),
        ("Orm Saddler", DVec3::new(30.3, 0.0, 14.6)),
    ],
    pigs: &[(5, DVec3::new(30.3, 0.0, 14.6), DVec3::new(27.0, 0.0, 13.8))],
    led: true,
    me: DVec3::new(33.0, 0.6, 16.6),
    me_face: DVec3::new(30.3, 0.6, 14.6),
    ..MT_AT_RENT
};

/// One o'clock on the green: the foreman by the hung beef with the cleaver, the keeper behind
/// the puddings, the mart's houses about, Gerda Lowe at the edge; the player before the
/// trestle.
const MT_AT_KILL: MtSpot = MtSpot {
    folk: &[
        ("Mother Agnet", DVec3::new(13.2, 0.0, 13.8)),
        ("Garr Holm", DVec3::new(11.1, 0.0, 11.9)),
        ("Corin Wainer", DVec3::new(16.4, 0.0, 12.3)),
        ("Orm Saddler", DVec3::new(9.8, 0.0, 12.5)),
        ("Wenna Kell", DVec3::new(12.0, 0.0, 13.3)),
        ("Gerda Lowe", DVec3::new(15.6, 0.0, 14.7)),
    ],
    face: DVec3::new(13.2, 0.0, 14.5),
    turned: &[
        ("Mother Agnet", DVec3::new(13.6, 0.0, 16.4)),
        ("Garr Holm", DVec3::new(12.8, 0.0, 14.6)),
        ("Orm Saddler", DVec3::new(11.0, 0.0, 11.2)),
        ("Gerda Lowe", DVec3::new(13.4, 0.0, 14.2)),
    ],
    pigs: &[],
    table: 0,
    hats: true,
    stock: false,
    killing: true,
    led: false,
    // The player at the west edge, out of the foreground of the green's view.
    me: DVec3::new(8.8, 0.6, 15.4),
    me_face: DVec3::new(13.2, 0.6, 13.8),
};

/// Martinmas's stations in order: where each puts everyone, the day and the hour.
const MT_STATIONS: [(&MtSpot, u64, f64); 3] = [
    (&MT_AT_GATE, MT_PANNAGE, 8.02),
    (&MT_AT_RENT, MT_DAY, 9.02),
    (&MT_AT_KILL, MT_DAY, 13.02),
];

fn mt_api(world: &mut World, args: Value) -> Value {
    call_api(world, "story.martinmas", args).unwrap_or(Value::Null)
}

fn mt_quiet(world: &mut World, quiet: bool) {
    mt_api(world, json!({"act": "quiet", "quiet": quiet}));
}

/// Martinmas's words not yet said held back (or let go), to be caught one at a time.
fn mt_hold_words(world: &mut World, hold: bool) {
    mt_api(world, json!({"act": "hold", "hold": hold}));
}

fn mt_file(world: &mut World) -> &'static str {
    if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        "dialogue/shared/martinmas.yarn"
    }
}

/// What the folk at `spot` have about them (SHOT-ONLY): hats out of doors, the reeve's stock,
/// the constable's staff; Kit Fenn's horn and the foreman's cleaver; pig 5 led on a rope.
fn mt_carry(world: &mut World, spot: &MtSpot) {
    let mut carry: Vec<(&str, String)> = Vec::new();
    for (who, _) in spot.folk {
        let mut what = String::new();
        if spot.hats {
            what.push_str("hat");
        }
        if spot.stock && *who == MT_REEVE {
            what.push_str(" stock");
        }
        if *who == "Brannoc Tull" {
            what.push_str(" staff");
        }
        if !what.trim().is_empty() {
            carry.push((who, what.trim().to_string()));
        }
    }
    mc_carry(world, &carry);
    arms_despawn(world, "Mt hand");
    let horn = StandardMaterial::hex(0xd8c8a0).with_roughness(0.5);
    let steel = StandardMaterial::hex(0xc8ccd0)
        .with_metallic(0.85)
        .with_roughness(0.3);
    let haft = StandardMaterial::hex(0x4a3420).with_roughness(0.8);
    let rope = StandardMaterial::hex(0x8a7a5a).with_roughness(0.9);
    for (who, _) in spot.folk {
        let Some((feet, rot)) = mc_body(world, who) else {
            continue;
        };
        let w = |v: Vec3| feet + (rot * v).as_dvec3();
        match *who {
            // The swineherd's horn, raised to the mouth.
            "Kit Fenn" if spot.pigs.len() > 2 => {
                let pts = [
                    Vec3::new(0.0, 1.16, -0.3),
                    Vec3::new(0.12, 1.24, -0.48),
                    Vec3::new(0.2, 1.38, -0.6),
                    Vec3::new(0.18, 1.52, -0.66),
                ];
                for k in 0..3 {
                    sa_rod(
                        world,
                        &format!("Mt hand horn {k}"),
                        w(pts[k]),
                        w(pts[k + 1]),
                        0.018 + k as f32 * 0.012,
                        horn,
                    );
                }
            }
            "Garr Holm" if spot.killing => {
                let grip = w(Vec3::new(0.32, 0.88, -0.12));
                sa_rod(
                    world,
                    "Mt hand cleaver haft",
                    grip - DVec3::Y * 0.08,
                    grip + DVec3::Y * 0.1,
                    0.016,
                    haft,
                );
                necro_part(
                    world,
                    "Mt hand cleaver blade",
                    w(Vec3::new(0.32, 1.08, -0.18)),
                    rot,
                    Vec3::ONE,
                    mc_cube(0.02, 0.12, 0.22),
                    steel,
                );
            }
            "Brannoc Tull" if spot.led => {
                let hand = w(Vec3::new(0.3, 0.85, 0.15));
                let pig = named_entity(world, "Mt pig 5").and_then(|e| {
                    world
                        .get::<Transform>(e)
                        .map(|t| (t.translation, t.rotation))
                });
                if let Some((p, r)) = pig {
                    let neck = p + (r * Vec3::new(0.0, 0.55, -0.42)).as_dvec3();
                    let sag = (hand + neck) * 0.5 - DVec3::Y * 0.18;
                    sa_rod(world, "Mt hand rope 0", hand, sag, 0.012, rope);
                    sa_rod(world, "Mt hand rope 1", sag, neck, 0.012, rope);
                }
            }
            _ => {}
        }
    }
}

/// Everyone put at `spot` (SHOT-ONLY), everyone else parked and errands off, the pigs placed,
/// the court's trestle and the killing set out as the day stands. Before this round nobody's
/// there but the player, and nothing's set out.
fn mt_put(world: &mut World, spot: &MtSpot) -> bool {
    fence_put_player(world, spot.me, spot.me_face);
    if case_before(world) {
        necro_park(world, &[]);
        mc_court(world, 0, (0, 0));
        mc_stalls(world, false);
        mc_carry(world, &[]);
        return true;
    }
    mc_court(world, spot.table, (0, 0));
    mc_stalls(world, false);
    mt_killing(world, spot.killing);
    if spot.killing {
        mt_pig_killed(world);
    }
    let keep: Vec<&str> = spot.folk.iter().map(|(n, _)| *n).collect();
    necro_park(world, &keep);
    for (who, at) in spot.folk {
        let face = spot
            .turned
            .iter()
            .find(|(n, _)| n == who)
            .map_or(spot.face, |(_, f)| *f);
        stranger_put(world, who, *at, face);
        mc_hold(world, who, *at, face);
    }
    for k in 0..MT_PIGS {
        let at = spot
            .pigs
            .iter()
            .find(|(n, _, _)| *n == k)
            .map(|(_, at, face)| (*at, *face));
        mt_pig_put(world, k, at);
    }
    mt_carry(world, spot);
    true
}

/// A jump (once per moment) to `hour` of `day`: the story stopped and hushed, Martinmas held
/// till everyone's put, the sky at the hour and the season.
fn mt_jump(world: &mut World, day: u64, hour: f64) {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    mt_quiet(world, true);
    mt_api(world, json!({"act": "hush"}));
    mt_hold_words(world, false);
    purge_pass_until(world, day as f64 * 24.0 + hour);
    mc_sky(world, MT_YEAR0 + day as f64, hour);
    stranger_settle(world);
}

/// The day before the pannage (once): the reeve under the oak, the player before them.
fn mt_asking(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        necro_park(world, &[MT_REEVE]);
        stranger_put(world, MT_REEVE, MT_REEVE_ASKS, MT_AT_ASKS);
        offices_keep(world, &[MT_REEVE]);
        if !case_before(world) {
            for k in 0..MT_PIGS {
                mt_pig_put(world, k, None);
            }
        }
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    fence_put_player(world, MT_AT_ASKS, MT_REEVE_ASKS + DVec3::Y * 0.6);
    let file = mt_file(world);
    fence_talk(world, MT_REEVE, file);
    world.resource_mut::<OfficesShot>().with = MT_REEVE.into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Station `i`'s hour (once): the jump, everyone put there, and Martinmas let go on to reach
/// it.
fn mt_station(world: &mut World, i: usize) -> bool {
    static AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (spot, day, hour) = MT_STATIONS[i];
    if AT.load(std::sync::atomic::Ordering::SeqCst) <= i {
        AT.store(i + 1, std::sync::atomic::Ordering::SeqCst);
        mt_jump(world, day, hour);
        mt_put(world, spot);
    }
    if !stranger_settled(world) {
        return false;
    }
    mt_put(world, spot);
    mt_quiet(world, false);
    case_show(world, None)
}

/// Everyone at `spot` once a station's reached and its barks begun: Martinmas held unless a
/// talk is still to come.
fn mt_at(world: &mut World, spot: &MtSpot, panel: Option<&'static str>) -> bool {
    let pending = mt_api(world, json!({}))["pending"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if pending.is_empty() {
        mt_quiet(world, true);
    }
    mt_put(world, spot);
    case_show(world, panel)
}

/// Whether a station's talk is open at its options (everyone put at `spot`).
fn mt_talk_open(world: &mut World, spot: &MtSpot) -> bool {
    if !law_options(world) {
        return false;
    }
    offices_hush(world);
    mt_quiet(world, true);
    mt_put(world, spot);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The reeve under the oak from the south-west, at eye height.
fn mt_ask_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.6, 1.85, 17.2), DVec3::new(31.4, 1.0, 13.5))
}

/// The gate from the meadow's south-west at eye height: the pigs coming on, the reeve and the
/// player at the posts, the wood beyond.
fn mt_gate_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(59.4, 1.85, 10.6), DVec3::new(62.2, 0.7, 1.8))
}

/// Closer on Cobb Marsh's five and the reeve at the post with the stock.
fn mt_count_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(60.2, 1.75, 7.6), DVec3::new(61.4, 0.75, 2.0))
}

/// The hayward over Gerda Lowe's two unringed pigs, from where Cobb's came on.
fn mt_rings_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(58.0, 1.75, 2.4), DVec3::new(61.0, 0.7, -2.4))
}

/// Over the pinfold's south-east corner, high enough to see over the coping: the two pigs
/// inside, the hayward at the gate.
fn mt_pinfold_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(59.8, 3.3, 1.2), DVec3::new(55.9, 0.3, -4.4))
}

/// The court from the houses' side at eye height: the reeve behind the rent on the cloth.
fn mt_rent_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.6, 1.85, 18.0), DVec3::new(31.6, 0.95, 13.0))
}

/// From behind the trestle by the oak: Gerda Lowe before the reeve, the houses behind.
fn mt_debtor_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(29.6, 1.75, 9.9), DVec3::new(31.3, 1.0, 14.6))
}

/// From the south-west: the constable leading the pig off, Gerda turned after it.
fn mt_led_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.0, 1.75, 18.2), DVec3::new(30.0, 0.7, 14.4))
}

/// The killing from the green's south at eye height: the beef on the gallows, the pig on the
/// straw, the puddings, the pot.
fn mt_kill_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(12.6, 1.85, 19.8), DVec3::new(12.6, 1.05, 12.4))
}

/// The keeper across the puddings, Gerda Lowe at the trestle's end.
fn mt_share_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(16.4, 1.75, 17.6), DVec3::new(13.9, 0.95, 14.2))
}

/// Close on Gerda Lowe.
fn mt_gerda_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(17.2, 1.7, 16.9), DVec3::new(15.4, 1.0, 14.6))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script martinmas` (`martinmas_before`):
/// round 75, Martinmas, at a chase gate and a pinfold north-east of R72's oak, under the oak
/// and on R71's green (SHOT-ONLY). The day before the pannage the reeve Michaelmas chose asks
/// the player to keep the second tally at the wood gate. At eight on 1 October the houses drive
/// their pigs into the chase for the mast, a penny a pig: Cobb Marsh drives five and says
/// three, and the player's foil has five; Gerda Lowe's two have no rings in their snouts, and
/// the player holds to the custom: the pinfold. On Martinmas the pound loose has taken Gerda's
/// rent; the reeve takes their pig. At one on the green the mart cow hangs from the gallows and
/// the puddings go round, and the player sends the last share to Gerda's door. Before this
/// round nothing is set out and nobody comes.
pub fn mt_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            fair_props(world, editor);
            stranger_folk(world, editor);
            sick_corner(world, editor);
            lodge_props(world, editor);
            wounds_folk(world, editor);
            arms_folk(world, editor);
            offices_folk(world, editor);
            con_folk(world, editor);
            sa_folk(world, editor);
            bd_folk(world, editor);
            hv_folk(world, editor);
            mc_folk(world, editor);
            mt_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
            curfew_house(world);
            rev_bakery_props(world);
            sa_props_base(world);
            bd_props_base(world);
            hv_props_base(world);
            // Autumn: the long field's corn carted, its strips bare for the plough.
            arms_despawn(world, "Hv land strip");
            if !before {
                mt_props_base(world);
            }
        }
    };
    let go = move |world: &mut World, ed: &mut Editor| {
        // The editor's markers off: a dozen people and ten pigs.
        ed.icons = false;
        let hour = 10.0;
        let day = MT_PANNAGE - 1;
        mc_sky(world, MT_YEAR0 + day as f64, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: MT_YEAR0,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
        world.insert_resource(ArmsStandIn(
            json!({"chits": 30, "with": {}, "confiscated": [], "stacks": []}),
        ));
        lodge_light_forge(world);
        let _ = call_api(world, "story.quests", json!({}));
        let c = FAIR_CROSS;
        let p = FAIR_PILLORY;
        for args in [
            json!({"act": "quiet"}),
            json!({"act": "at", "cross": [c.x, c.y, c.z], "pillory": [p.x, p.y, p.z]}),
        ] {
            let _ = call_api(world, "story.fair", args);
        }
        engine_script::stranger::restore(
            world,
            engine_script::stranger::Strangers {
                decided: true,
                stranger: true,
                origin: "lapsed_porter".into(),
                host: "Imke Dunmore".into(),
                how: "third_night".into(),
                since_h: 2.0 * 24.0 + 16.0,
                host_h: 4.0 * 24.0 + 19.0,
                received: true,
                received_h: 5.0 * 24.0 + 12.2,
                ..Default::default()
            },
        );
        // Michaelmas kept (SHOT-ONLY: R74's court as shot): the old reeve's roll found four
        // loaves short and the vill paid a penny a house; Ostrow struck for the shrine's
        // sheaves and Corin Wainer taken for reeve.
        let stations: Vec<String> = ["account", "choose", "fair", "ribbons"]
            .into_iter()
            .map(String::from)
            .collect();
        engine_script::michaelmas::restore(
            world,
            engine_script::michaelmas::Michaelmas {
                asked: true,
                began: true,
                next: stations.len(),
                sent: stations.len(),
                reached: stations.clone(),
                kept: stations,
                account: "found".into(),
                owed: 4,
                vill_paid: true,
                reeve: MT_REEVE.into(),
                chose: "struck".into(),
                ended: true,
                ..Default::default()
            },
        );
        for q in [
            "story.stranger",
            "story.bones",
            "story.sick",
            "story.wounds",
            "story.necromancer",
            "story.revenant",
            "story.curfew",
            "story.offices",
            "story.arms",
            "story.shrine_ale",
            "story.constable",
            "story.bounds",
            "story.harvest",
            "story.michaelmas",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        for q in ["story.revenant", "story.necromancer"] {
            let _ = call_api(world, q, json!({"act": "begin", "day": MT_DAY as i64 + 60}));
        }
        if let Some(mut r) = world.get_resource_mut::<engine_script::revenant::Revenant>() {
            r.confessed_h = (day as f64 - 9.0) * 24.0 + 23.4;
            r.righted_h = -1.0;
        }
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        let court = MC_TABLE + DVec3::Z * 1.2;
        mt_api(
            world,
            json!({"act": "at", "stations": {
                "mt_gate": at(MT_GATE + DVec3::new(-1.0, 0.0, 0.0)), "mt_rent": at(court),
                "mt_mart": at(MT_PUDDINGS)}}),
        );
        fence_put_player(world, MT_AT_ASKS, MT_REEVE_ASKS + DVec3::Y * 0.6);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(OfficesShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        mt_before_moments()
    } else {
        mt_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(28.6, 1.85, 17.2), DVec3::new(31.4, 1.0, 13.5)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..7200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The Martinmas shots' moments (round 75).
fn mt_moments() -> Vec<LiveMoment> {
    vec![
        // The day before: the reeve under the oak.
        mc_moment!("", |w| law_clock(w) > 3.0 && mt_asking(w), mt_ask_view),
        mc_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "About the pannage", None))
                    || case_since(w) > 25.0
            },
            mt_ask_view
        ),
        mc_moment!("r75_00_about_the_pannage", |w| case_options(w), mt_ask_view),
        mc_moment!(
            "",
            |w| case_choose(w, "I'll keep it.", None) || case_since(w) > 25.0,
            mt_ask_view
        ),
        mc_moment!(
            "",
            |w| stranger_said(w, "Good. A notch on your foil", 16.0) && case_since(w) > 1.5,
            mt_ask_view
        ),
        // 1 October, eight: the chase gate.
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && mt_station(w, 0),
            mt_gate_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "Open the gate!") && mt_at(w, &MT_AT_GATE, None))
                    || case_since(w) > 40.0
            },
            mt_gate_view
        ),
        mc_moment!(
            "r75_01_open_the_gate",
            |w| case_since(w) > 1.0,
            mt_gate_view
        ),
        mc_moment!(
            "",
            |w| {
                // The talk held back till Cobb's word is shot (it opens once the barks are out).
                (sa_barked(w, "from me, reeve") && {
                    mt_quiet(w, true);
                    mt_at(w, &MT_AT_GATE, None)
                }) || case_since(w) > 40.0
            },
            mt_count_view
        ),
        mc_moment!(
            "r75_02_three_from_me",
            |w| case_since(w) > 1.0,
            mt_count_view
        ),
        mc_moment!(
            "",
            |w| {
                mt_quiet(w, false);
                (mt_talk_open(w, &MT_AT_GATE) && mt_at(w, &MT_AT_GATE, Some("martinmas")))
                    || case_since(w) > 60.0
            },
            mt_count_view
        ),
        mc_moment!(
            "r75_03_what_has_your_foil",
            |w| case_options(w),
            mt_count_view
        ),
        mc_moment!(
            "",
            |w| {
                mt_hold_words(w, true);
                (case_choose(w, "5. I counted every snout", None) && mt_at(w, &MT_AT_RINGS, None))
                    || case_since(w) > 25.0
            },
            mt_count_view
        ),
        mc_moment!(
            "",
            |w| {
                // Cobb's word caught in the air, and the rings talk held back till it's shot.
                mt_hold_words(w, false);
                (sa_barked(w, "5, then! A newcomer") && {
                    mt_quiet(w, true);
                    mt_at(w, &MT_AT_RINGS, Some("martinmas"))
                }) || case_since(w) > 25.0
            },
            mt_count_view
        ),
        mc_moment!("r75_04_five_then", |w| case_since(w) > 0.6, mt_count_view),
        mc_moment!(
            "",
            |w| {
                mt_quiet(w, false);
                (mt_talk_open(w, &MT_AT_RINGS) && mt_at(w, &MT_AT_RINGS, None))
                    || case_since(w) > 60.0
            },
            mt_rings_view
        ),
        mc_moment!(
            "r75_05_no_iron_in_their_snouts",
            |w| case_options(w),
            mt_rings_view
        ),
        mc_moment!(
            "",
            |w| {
                mt_hold_words(w, true);
                (case_choose(w, "The custom's the custom.", None) && mt_at(w, &MT_AT_PINFOLD, None))
                    || case_since(w) > 25.0
            },
            mt_pinfold_view
        ),
        mc_moment!(
            "",
            |w| {
                mt_hold_words(w, false);
                (sa_barked(w, "Into the pinfold with them") && {
                    mt_hold_words(w, true);
                    mt_at(w, &MT_AT_PINFOLD, Some("martinmas"))
                }) || case_since(w) > 25.0
            },
            mt_pinfold_view
        ),
        mc_moment!(
            "r75_06_into_the_pinfold",
            |w| case_since(w) > 0.6,
            mt_pinfold_view
        ),
        // Martinmas, nine: the rent under the oak.
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && mt_station(w, 1),
            mt_rent_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "Martinmas, and the rent's due.") && mt_at(w, &MT_AT_RENT, None))
                    || case_since(w) > 40.0
            },
            mt_rent_view
        ),
        mc_moment!(
            "r75_07_the_rents_due",
            |w| case_since(w) > 1.0,
            mt_rent_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "I haven't got it, reeve.") && {
                    mt_hold_words(w, true);
                    mt_at(w, &MT_AT_RENT, None)
                }) || case_since(w) > 40.0
            },
            mt_debtor_view
        ),
        mc_moment!(
            "r75_08_i_havent_got_it",
            |w| case_since(w) > 0.6,
            mt_debtor_view
        ),
        mc_moment!(
            "",
            |w| {
                mt_hold_words(w, false);
                (mt_talk_open(w, &MT_AT_RENT) && mt_at(w, &MT_AT_RENT, None))
                    || case_since(w) > 60.0
            },
            mt_debtor_view
        ),
        mc_moment!(
            "r75_09_the_pig_will_do",
            |w| case_options(w),
            mt_debtor_view
        ),
        mc_moment!(
            "",
            |w| {
                (case_choose(w, "It's your office.", None) && mt_at(w, &MT_AT_LED, None))
                    || case_since(w) > 25.0
            },
            mt_led_view
        ),
        mc_moment!(
            "",
            |w| stranger_said(w, "It is.", 16.0) && mt_at(w, &MT_AT_LED, Some("martinmas")),
            mt_led_view
        ),
        mc_moment!(
            "r75_10_to_the_pinfold_till_its_paid",
            |w| case_since(w) > 1.0,
            mt_led_view
        ),
        // One o'clock: the killing on the green.
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && mt_station(w, 2),
            mt_kill_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "The mart cow's down.") && mt_at(w, &MT_AT_KILL, None))
                    || case_since(w) > 40.0
            },
            mt_kill_view
        ),
        mc_moment!(
            "r75_11_the_mart_cows_down",
            |w| case_since(w) > 1.0,
            mt_kill_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "Puddings to every door") && {
                    mt_quiet(w, true);
                    mt_at(w, &MT_AT_KILL, None)
                }) || case_since(w) > 40.0
            },
            mt_share_view
        ),
        mc_moment!(
            "r75_12_puddings_to_every_door",
            |w| case_since(w) > 1.0,
            mt_share_view
        ),
        mc_moment!(
            "",
            |w| {
                mt_quiet(w, false);
                (mt_talk_open(w, &MT_AT_KILL) && mt_at(w, &MT_AT_KILL, None))
                    || case_since(w) > 60.0
            },
            mt_share_view
        ),
        mc_moment!("r75_13_one_share_left", |w| case_options(w), mt_share_view),
        mc_moment!(
            "",
            |w| {
                mt_hold_words(w, true);
                (case_choose(w, "To Gerda Lowe's door.", None) && mt_at(w, &MT_AT_KILL, None))
                    || case_since(w) > 25.0
            },
            mt_share_view
        ),
        mc_moment!(
            "",
            |w| {
                mt_hold_words(w, false);
                (sa_barked(w, "Martin cut his cloak") && {
                    mt_hold_words(w, true);
                    mt_at(w, &MT_AT_KILL, None)
                }) || case_since(w) > 25.0
            },
            mt_share_view
        ),
        mc_moment!(
            "r75_14_martin_cut_his_cloak",
            |w| case_since(w) > 0.6,
            mt_share_view
        ),
        mc_moment!(
            "",
            |w| {
                mt_hold_words(w, false);
                (sa_barked(w, "A pudding and a cut of beef") && {
                    mt_hold_words(w, true);
                    mt_at(w, &MT_AT_KILL, None)
                }) || case_since(w) > 25.0
            },
            mt_gerda_view
        ),
        mc_moment!(
            "r75_15_meat_in_my_pot_till_advent",
            |w| case_since(w) > 0.6,
            mt_gerda_view
        ),
        mc_moment!(
            "",
            |w| {
                mt_hold_words(w, false);
                (sa_barked(w, "That's Martinmas.") && {
                    mt_hold_words(w, true);
                    mt_at(w, &MT_AT_KILL, Some("martinmas"))
                }) || case_since(w) > 25.0
            },
            mt_kill_view
        ),
        mc_moment!(
            "r75_16_thats_martinmas",
            |w| case_since(w) > 1.0,
            mt_kill_view
        ),
    ]
}

/// The same places and hours before this round.
fn mt_before_moments() -> Vec<LiveMoment> {
    vec![
        mc_moment!("", |w| law_clock(w) > 3.0 && mt_asking(w), mt_ask_view),
        mc_moment!(
            "r75b_00_nothing_about_the_pannage",
            |w| standing_greeted(w) && case_since(w) > 3.0,
            mt_ask_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 1.0 && mt_station(w, 0),
            mt_gate_view
        ),
        mc_moment!(
            "r75b_01_the_wood_edge_at_eight",
            |w| case_since(w) > 10.0,
            mt_gate_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 1.0 && mt_station(w, 1),
            mt_rent_view
        ),
        mc_moment!(
            "r75b_02_the_oak_on_martinmas",
            |w| case_since(w) > 10.0,
            mt_rent_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 1.0 && mt_station(w, 2),
            mt_kill_view
        ),
        mc_moment!(
            "r75b_03_the_green_at_one",
            |w| case_since(w) > 10.0,
            mt_kill_view
        ),
    ]
}

// -------------------------------------------------------------- round 76: Christmas

/// Christmas Eve, Christmas Day and the day the plough goes out (7 January), story days.
const CH_EVE: u64 = 278;
const CH_DAY: u64 = 279;
const CH_PLOUGH: u64 = 292;

/// The sky at `hour` of story day `day` (its day of the year wrapped into the next year).
fn ch_sky(world: &mut World, day: u64, hour: f64) {
    mc_sky(world, (MT_YEAR0 + day as f64 - 1.0) % 365.0 + 1.0, hour);
}

/// The dead oak limb (SHOT-ONLY) lying on the meadow by R75's chase fence, its butt by the
/// rails where it came down in the autumn gales; the straight young ash standing by the gate.
const CH_LIMB_BUTT: DVec3 = DVec3::new(62.6, 0.0, 8.7);
const CH_LIMB_TIP: DVec3 = DVec3::new(57.2, 0.0, 10.6);
const CH_ASH: DVec3 = DVec3::new(61.2, 0.0, 14.2);
/// The lord's hall (SHOT-ONLY), north of the court oak on the open meadow: a timber hall 12 m
/// by 6.4, its long sides east to west, the door in the east gable, the hearth in the middle,
/// the high table across the west end and a board down each long side.
const CH_HALL: DVec3 = DVec3::new(44.0, 0.0, -12.0);
const CH_HALL_X: (f64, f64) = (38.0, 50.0);
const CH_HALL_Z: (f64, f64) = (-15.2, -8.8);
const CH_EAVE: f64 = 2.6;
const CH_RIDGE: f64 = 5.6;
const CH_HIGH_X: f64 = 39.3;
const CH_BOARDS: [f64; 2] = [-9.95, -14.05];
const CH_BOARD_X: (f64, f64) = (40.6, 48.2);
const CH_CANDLES: [DVec3; 2] = [DVec3::new(39.3, 0.0, -12.55), DVec3::new(39.3, 0.0, -11.45)];
/// The plough drawn forth on R71's green by the cross, its beam pointing west.
const CH_PLOUGH_AT: DVec3 = DVec3::new(15.2, 0.0, 12.6);

/// Anyone Christmas needs whom the yard has no body for (stand-in bodies).
const CH_FOLK: [(&str, &str, u32); 2] = [
    ("Edric Holm", "field_hand", 0x4a5a6a),
    ("Pell Wainer", "field_hand", 0x6a4a3a),
];

fn ch_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in CH_FOLK.iter().enumerate() {
        if named_entity(world, name).is_some() {
            continue;
        }
        let feet = DVec3::new(176.0 + 2.0 * i as f64, 0.0, 96.0);
        let e = editor::spawn_with(
            world,
            editor,
            (*name).into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(*hex),
            ),
            ChildOf(e),
        ));
    }
}

/// Winter (SHOT-ONLY): every shot tree with a trunk loses its leafy crown, and bare limbs and
/// twigs stand where the crown was.
fn ch_winter(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Ch winter").is_some() {
        return;
    }
    world.spawn((Name::new("Ch winter"), Transform::default()));
    let all: Vec<(Entity, String, DVec3)> = world
        .query::<(Entity, &Name, &Transform)>()
        .iter(world)
        .map(|(e, n, t)| (e, n.as_str().to_string(), t.translation))
        .collect();
    let trunks: std::collections::BTreeMap<String, DVec3> = all
        .iter()
        .filter_map(|(_, n, at)| n.strip_suffix(" trunk").map(|b| (b.to_string(), *at)))
        .collect();
    let bark = StandardMaterial::preset(MaterialPreset::Bark).with_triplanar_world();
    for (e, name, at) in &all {
        let Some((base, idx)) = name.rsplit_once(" crown ") else {
            continue;
        };
        let Ok(i) = idx.parse::<u32>() else {
            continue;
        };
        let Some(trunk) = trunks.get(base) else {
            continue;
        };
        if let Ok(ent) = world.get_entity_mut(*e) {
            ent.despawn();
        }
        let top = DVec3::new(trunk.x, trunk.y * 2.0, trunk.z);
        let crown = 0.3 * trunk.y * 2.0 / 0.55;
        let d = *at - top;
        let len = d.length().max(0.4);
        let dir = d / len;
        let tip = top + dir * (len + crown * 0.5);
        let r = (0.035 + crown * 0.018) as f32;
        sa_rod(
            world,
            &format!("Ch bare {base} limb {i}"),
            top - DVec3::Y * (crown * 0.2),
            tip,
            r,
            bark,
        );
        for k in 0..4 {
            let a = k as f64 * 1.7 + i as f64 * 0.9;
            let from = top + dir * (len * 0.55 + crown * 0.12 * k as f64);
            let off = DVec3::new(
                a.cos() * crown * 0.42,
                crown * (0.22 + 0.08 * k as f64),
                a.sin() * crown * 0.42,
            );
            sa_rod(
                world,
                &format!("Ch bare {base} twig {i} {k}"),
                from,
                from + off + dir * crown * 0.15,
                (r * 0.38).max(0.012),
                bark,
            );
        }
    }
}

/// A hen (SHOT-ONLY): a brown, white or black body, a head with a red comb and a yellow beak,
/// a tail cocked up; `face` the way its beak points.
fn ch_hen(world: &mut World, name: &str, at: DVec3, face: DVec3, colour: u32) {
    let d = DVec3::new(face.x - at.x, 0.0, face.z - at.z);
    let rot = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
    let w = |v: Vec3| at + (rot * v).as_dvec3();
    let plumage = StandardMaterial::hex(colour).with_roughness(0.95);
    necro_part(
        world,
        &format!("{name} body"),
        w(Vec3::new(0.0, 0.12, 0.0)),
        rot,
        Vec3::new(0.78, 0.8, 1.0),
        Shape::Sphere {
            radius: 0.12,
            segments: 0,
        },
        plumage,
    );
    necro_part(
        world,
        &format!("{name} head"),
        w(Vec3::new(0.0, 0.24, -0.1)),
        rot,
        Vec3::ONE,
        Shape::Sphere {
            radius: 0.048,
            segments: 0,
        },
        plumage,
    );
    necro_part(
        world,
        &format!("{name} comb"),
        w(Vec3::new(0.0, 0.29, -0.1)),
        rot,
        Vec3::ONE,
        mc_cube(0.014, 0.03, 0.05),
        StandardMaterial::hex(0xa8201a).with_roughness(0.6),
    );
    necro_part(
        world,
        &format!("{name} beak"),
        w(Vec3::new(0.0, 0.235, -0.155)),
        rot * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
        Vec3::ONE,
        Shape::Cone {
            radius: 0.014,
            height: 0.04,
            segments: 0,
        },
        StandardMaterial::hex(0xc89a2a).with_roughness(0.6),
    );
    necro_part(
        world,
        &format!("{name} tail"),
        w(Vec3::new(0.0, 0.2, 0.12)),
        rot * Quat::from_rotation_x(0.6),
        Vec3::ONE,
        mc_cube(0.06, 0.12, 0.03),
        plumage,
    );
}

/// A faggot of brushwood (SHOT-ONLY): a bundle of dead sticks bound twice, from `a` to `b`.
fn ch_faggot(world: &mut World, name: &str, a: DVec3, b: DVec3) {
    let stick = StandardMaterial::hex(0x5a4630).with_roughness(0.95);
    let band = StandardMaterial::hex(0x7a6a44).with_roughness(0.9);
    let d = b - a;
    let side = d.cross(DVec3::Y).normalize_or_zero();
    let up = side.cross(d).normalize_or_zero();
    for k in 0..9 {
        let ang = k as f64 * 0.7;
        let off = side * (0.07 * ang.cos()) + up * (0.07 * ang.sin());
        let wob = (k % 3) as f64 * 0.04;
        sa_rod(
            world,
            &format!("{name} stick {k}"),
            a + off - d * wob,
            b + off * 1.3 + d * wob,
            0.012,
            stick,
        );
    }
    for (j, t) in [0.3, 0.7].into_iter().enumerate() {
        let c = a + d * t;
        let rot = Quat::from_rotation_arc(Vec3::Y, d.normalize_or_zero().as_vec3());
        necro_part(
            world,
            &format!("{name} band {j}"),
            c,
            rot,
            Vec3::ONE,
            Shape::Torus {
                radius: 0.09,
                tube: 0.012,
                segments: 0,
            },
            band,
        );
    }
}

/// The chase in winter (SHOT-ONLY), there from Christmas Eve on: R75's fence, gate and trees,
/// bare; the dead oak limb on the meadow, its broken branches, the ash standing by the gate.
fn ch_props_base(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Ch limb 0").is_some() {
        return;
    }
    mt_props_base(world);
    let bark = StandardMaterial::preset(MaterialPreset::Bark).with_triplanar_world();
    let grey = StandardMaterial::hex(0x6a6a62).with_roughness(0.85);
    // The limb in three lengths, thick at the butt.
    let (a, b) = (CH_LIMB_BUTT, CH_LIMB_TIP);
    for k in 0..3 {
        let t0 = k as f64 / 3.0;
        let t1 = (k + 1) as f64 / 3.0;
        let r0 = 0.42 - 0.07 * k as f64;
        sa_rod(
            world,
            &format!("Ch limb {k}"),
            a + (b - a) * t0 + DVec3::Y * r0,
            a + (b - a) * t1 + DVec3::Y * (r0 - 0.06),
            r0 as f32,
            bark,
        );
    }
    // The broken end at the butt, pale where it split.
    necro_part(
        world,
        "Ch limb split",
        a + DVec3::Y * 0.42 + (a - b).normalize() * 0.02,
        Quat::from_rotation_arc(Vec3::Y, (a - b).normalize().as_vec3()),
        Vec3::ONE,
        Shape::Cylinder {
            radius: 0.4,
            height: 0.03,
            segments: 0,
        },
        StandardMaterial::hex(0xb8a070).with_roughness(0.9),
    );
    // Its branches, dead and grey, crooked up off it.
    for (k, (t, dx, dy, dz)) in [
        (0.35, 0.6, 1.4, 1.2),
        (0.55, -0.4, 1.6, -1.3),
        (0.72, 0.3, 1.2, 1.5),
        (0.86, -0.8, 1.0, -0.6),
    ]
    .into_iter()
    .enumerate()
    {
        let from = a + (b - a) * t + DVec3::Y * 0.36;
        let to = from + DVec3::new(dx, dy, dz);
        sa_rod(world, &format!("Ch limb branch {k}"), from, to, 0.07, bark);
        sa_rod(
            world,
            &format!("Ch limb twig {k}"),
            to - DVec3::new(dx, dy, dz) * 0.3,
            to + DVec3::new(dz * 0.4, 0.5, -dx * 0.4),
            0.03,
            grey,
        );
    }
    // The ash: straight, grey, bare.
    sa_rod(
        world,
        "Ch ash trunk",
        CH_ASH,
        CH_ASH + DVec3::Y * 7.4,
        0.16,
        grey,
    );
    for k in 0..7 {
        let a = k as f64 * 2.4;
        let y = 3.4 + k as f64 * 0.55;
        let from = CH_ASH + DVec3::Y * y;
        let to = from + DVec3::new(a.cos() * 1.5, 1.6, a.sin() * 1.5);
        sa_rod(world, &format!("Ch ash limb {k}"), from, to, 0.05, grey);
    }
}

/// Takes away every shot tree (trunk, crown, and the winter's bare limbs and twigs) whose trunk
/// stands within `margin` of the `xs` by `zs` rectangle: the meadow's woods grew where the hall
/// stands.
fn ch_clear_trees(world: &mut World, xs: (f64, f64), zs: (f64, f64), margin: f64) {
    let all: Vec<(Entity, String, DVec3)> = world
        .query::<(Entity, &Name, &Transform)>()
        .iter(world)
        .map(|(e, n, t)| (e, n.as_str().to_string(), t.translation))
        .collect();
    let inside = |at: DVec3| {
        at.x > xs.0 - margin && at.x < xs.1 + margin && at.z > zs.0 - margin && at.z < zs.1 + margin
    };
    let gone: Vec<String> = all
        .iter()
        .filter_map(|(_, n, at)| n.strip_suffix(" trunk").filter(|_| inside(*at)))
        .map(|b| b.to_string())
        .collect();
    for (e, name, _) in &all {
        let hit = gone.iter().any(|b| {
            name.strip_prefix(b.as_str())
                .is_some_and(|r| r.starts_with(' '))
                || name
                    .strip_prefix("Ch bare ")
                    .and_then(|r| r.strip_prefix(b.as_str()))
                    .is_some_and(|r| r.starts_with(' '))
        });
        if hit && let Ok(ent) = world.get_entity_mut(*e) {
            ent.despawn();
        }
    }
}

/// The lord's hall (SHOT-ONLY): plinth, posts and daub walls with open windows, a thatched
/// roof, rushes on the floor, the hearth with the Yule log, the high table with its cloth and
/// two candles, a board down each side set with cloths, trenchers, mugs and the lord's meat,
/// holly on the posts.
fn ch_hall(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Ch hall roof 0").is_some() {
        return;
    }
    ch_clear_trees(world, CH_HALL_X, CH_HALL_Z, 1.5);
    let oak = StandardMaterial::hex(0x3a2c20).with_roughness(0.85);
    let daub = StandardMaterial::hex(0x9a8c6c).with_roughness(0.95);
    let stone = StandardMaterial::preset(MaterialPreset::Rock).with_triplanar_world();
    let thatch = StandardMaterial::hex(0x5a4a2e).with_roughness(0.98);
    let boards = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let linen = StandardMaterial::hex(0xd8d0bc).with_roughness(0.9);
    let one = Vec3::ONE;
    let (x0, x1) = CH_HALL_X;
    let (z0, z1) = CH_HALL_Z;
    let (cx, cz) = ((x0 + x1) * 0.5, (z0 + z1) * 0.5);
    // Rushes strewn on the floor.
    bd_ground(
        world,
        "Ch hall rushes",
        (x0 + 0.1, x1 - 0.1),
        (z0 + 0.1, z1 - 0.1),
        0.045,
        StandardMaterial::hex(0x6a5c38).with_roughness(0.98),
    );
    // Long walls: posts every 2.4 m, daub between, a window in the second and fourth bays.
    let posts = [38.0, 40.4, 42.8, 45.2, 47.6, 50.0];
    for (side, z) in [z0, z1].into_iter().enumerate() {
        necro_part(
            world,
            &format!("Ch hall plinth {side}"),
            DVec3::new(cx, 0.18, z),
            Quat::IDENTITY,
            one,
            mc_cube(x1 - x0 + 0.3, 0.36, 0.32),
            stone,
        );
        for (i, x) in posts.into_iter().enumerate() {
            necro_part(
                world,
                &format!("Ch hall post {side} {i}"),
                DVec3::new(x, CH_EAVE * 0.5, z),
                Quat::IDENTITY,
                one,
                mc_cube(0.24, CH_EAVE, 0.24),
                oak,
            );
        }
        for (i, pair) in posts.windows(2).enumerate() {
            let (a, b) = (pair[0] + 0.12, pair[1] - 0.12);
            let mid = (a + b) * 0.5;
            let w = b - a;
            let window = i == 1 || i == 3;
            let parts: &[(f64, f64)] = if window {
                &[(0.36, 1.25), (2.05, CH_EAVE)]
            } else {
                &[(0.36, CH_EAVE)]
            };
            for (j, (y0, y1)) in parts.iter().enumerate() {
                necro_part(
                    world,
                    &format!("Ch hall wall {side} {i} {j}"),
                    DVec3::new(mid, (y0 + y1) * 0.5, z),
                    Quat::IDENTITY,
                    one,
                    mc_cube(w, y1 - y0, 0.16),
                    daub,
                );
            }
            if window {
                for k in 0..2 {
                    sa_rod(
                        world,
                        &format!("Ch hall mullion {side} {i} {k}"),
                        DVec3::new(a + w * (k as f64 + 1.0) / 3.0, 1.25, z),
                        DVec3::new(a + w * (k as f64 + 1.0) / 3.0, 2.05, z),
                        0.03,
                        oak,
                    );
                }
            }
        }
        // The wall plate along the top.
        necro_part(
            world,
            &format!("Ch hall plate {side}"),
            DVec3::new(cx, CH_EAVE + 0.1, z),
            Quat::IDENTITY,
            one,
            mc_cube(x1 - x0 + 0.3, 0.2, 0.28),
            oak,
        );
    }
    // The west gable, solid to the ridge behind the high table.
    necro_part(
        world,
        "Ch hall gable west",
        DVec3::new(x0, CH_RIDGE * 0.5, cz),
        Quat::IDENTITY,
        one,
        mc_cube(0.18, CH_RIDGE, z1 - z0),
        daub,
    );
    // The east gable: the door in the middle, a lintel over it, the gable above.
    let door = 1.2;
    for (k, (a, b)) in [(z0, cz - door), (cz + door, z1)].into_iter().enumerate() {
        necro_part(
            world,
            &format!("Ch hall gable east {k}"),
            DVec3::new(x1, CH_EAVE * 0.5, (a + b) * 0.5),
            Quat::IDENTITY,
            one,
            mc_cube(0.18, CH_EAVE, b - a),
            daub,
        );
    }
    necro_part(
        world,
        "Ch hall gable east top",
        DVec3::new(x1, (CH_EAVE + CH_RIDGE) * 0.5 + 0.6, cz),
        Quat::IDENTITY,
        one,
        mc_cube(0.18, CH_RIDGE - CH_EAVE - 1.2 + 1.6, z1 - z0),
        daub,
    );
    necro_part(
        world,
        "Ch hall lintel",
        DVec3::new(x1, 2.15, cz),
        Quat::IDENTITY,
        one,
        mc_cube(0.24, 0.18, 2.0 * door + 0.3),
        oak,
    );
    // The roof: two thatched slopes from the eaves to the ridge, overhanging every side.
    for (k, s) in [-1.0f64, 1.0].into_iter().enumerate() {
        let eave = DVec3::new(cx, CH_EAVE - 0.25, cz + s * ((z1 - z0) * 0.5 + 0.55));
        let ridge = DVec3::new(cx, CH_RIDGE + 0.12, cz);
        let d = ridge - eave;
        let len = (d.y * d.y + d.z * d.z).sqrt();
        let phi = f64::atan2(-d.y, d.z);
        necro_part(
            world,
            &format!("Ch hall roof {k}"),
            (eave + ridge) * 0.5,
            Quat::from_rotation_x(phi as f32),
            one,
            mc_cube(x1 - x0 + 1.0, 0.3, len + 0.1),
            thatch,
        );
    }
    sa_rod(
        world,
        "Ch hall ridge beam",
        DVec3::new(x0, CH_RIDGE - 0.15, cz),
        DVec3::new(x1, CH_RIDGE - 0.15, cz),
        0.12,
        oak,
    );
    for (i, x) in posts.into_iter().enumerate().skip(1).take(4) {
        sa_rod(
            world,
            &format!("Ch hall tie beam {i}"),
            DVec3::new(x, CH_EAVE + 0.1, z0),
            DVec3::new(x, CH_EAVE + 0.1, z1),
            0.1,
            oak,
        );
        sa_rod(
            world,
            &format!("Ch hall king post {i}"),
            DVec3::new(x, CH_EAVE + 0.1, cz),
            DVec3::new(x, CH_RIDGE - 0.15, cz),
            0.08,
            oak,
        );
    }
    // Holly and ivy on the posts.
    for (side, z) in [z0 + 0.16, z1 - 0.16].into_iter().enumerate() {
        for (i, x) in posts.into_iter().enumerate().skip(1).take(4) {
            for k in 0..5 {
                let a = k as f64 * 1.26;
                necro_part(
                    world,
                    &format!("Ch hall holly {side} {i} {k}"),
                    DVec3::new(x + 0.12 * a.cos(), 2.05 + 0.1 * a.sin(), z),
                    Quat::from_rotation_z(a as f32),
                    Vec3::new(1.0, 0.45, 0.35),
                    Shape::Sphere {
                        radius: 0.09,
                        segments: 0,
                    },
                    StandardMaterial::hex(0x1a3418).with_roughness(0.5),
                );
            }
            for k in 0..3 {
                necro_part(
                    world,
                    &format!("Ch hall berry {side} {i} {k}"),
                    DVec3::new(x - 0.04 + 0.04 * k as f64, 2.0 - 0.03 * (k % 2) as f64, z),
                    Quat::IDENTITY,
                    one,
                    Shape::Sphere {
                        radius: 0.022,
                        segments: 0,
                    },
                    StandardMaterial::hex(0xa01810).with_roughness(0.4),
                );
            }
        }
    }
    // The hearth: a ring of stones, the Yule log across it, faggots, embers and flames.
    let h = CH_HALL;
    for k in 0..10 {
        let a = k as f64 * std::f64::consts::TAU / 10.0;
        necro_part(
            world,
            &format!("Ch hall hearth stone {k}"),
            h + DVec3::new(1.05 * a.cos(), 0.1, 0.8 * a.sin()),
            Quat::from_rotation_y(a as f32),
            one,
            mc_cube(0.34, 0.2, 0.22),
            stone,
        );
    }
    let bark = StandardMaterial::preset(MaterialPreset::Bark).with_triplanar_world();
    sa_rod(
        world,
        "Ch hall yule log",
        h + DVec3::new(-1.0, 0.3, 0.05),
        h + DVec3::new(1.0, 0.3, -0.05),
        0.28,
        bark,
    );
    for k in 0..12 {
        let a = k as f64 * 0.53;
        necro_part(
            world,
            &format!("Ch hall ember {k}"),
            h + DVec3::new(0.7 * a.cos(), 0.06, 0.45 * a.sin()),
            Quat::from_rotation_y(a as f32),
            one,
            mc_cube(0.2, 0.08, 0.09),
            StandardMaterial::hex(0x3a1a0c).with_emissive([1.0, 0.36, 0.08], 3.0),
        );
    }
    // Kindling leant against the log on both sides, and the fire itself (SHOT-ONLY: laid by
    // the shot; contained, it never takes the hall).
    let mut lines = vec![engine_fire::FlameLine {
        from: [-1.0, 0.25, 0.05],
        to: [1.0, 0.25, -0.05],
        radius: 0.24,
        up: [0.0, 1.0, 0.0],
        wedge: 0.0,
    }];
    for k in 0..8u32 {
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let x = -0.72 + 0.46 * (k / 2) as f64 + 0.08 * side;
        let z = 0.05 - 0.05 * x;
        let foot = DVec3::new(x + 0.06 * side, 0.06, z + side * 0.58);
        let head = DVec3::new(x - 0.04 * side, 0.46, z + side * 0.12);
        sa_rod(
            world,
            &format!("Ch hall kindling {k}"),
            h + foot,
            h + head,
            0.035,
            bark,
        );
        lines.push(engine_fire::FlameLine {
            from: (foot - DVec3::Y * 0.05).as_vec3().to_array(),
            to: (head - DVec3::Y * 0.05).as_vec3().to_array(),
            radius: 0.03,
            up: [0.0, 1.0, 0.0],
            wedge: 0.0,
        });
    }
    // The fire module's kept hearth fire, burning well when the hall is first seen, its smoke
    // going out at a louvre over the ridge. Its flames stand on the Yule log and the kindling
    // in place of the hearth's own laid logs.
    let fire = world
        .spawn((
            engine_fire::hearth(1.6, Vec3::new(0.0, (CH_RIDGE + 0.6) as f32, 0.0)),
            Transform::from_translation(h + DVec3::Y * 0.05),
        ))
        .id();
    world
        .entity_mut(fire)
        .insert((
            Name::new("Ch hall yule fire"),
            engine_fire::FlameShape {
                radius: 0.7,
                height: 0.75,
                offset: [0.0; 3],
            },
            engine_fire::FlameLines(lines),
        ))
        .remove::<engine_fire::Firewood>();
    world.spawn((
        Name::new("Ch hall fire light"),
        Transform::from_translation(h + DVec3::Y * 0.9),
        engine::render::PointLight {
            color: [1.0, 0.6, 0.3],
            intensity_lm: 2400.0,
            range: 16.0,
            radius: 0.4,
        },
    ));
    for k in 0..5 {
        let a = 2.6 + k as f64 * 0.34;
        let at = h + DVec3::new(1.4 * a.cos(), 0.0, 1.25 * a.sin());
        ch_faggot(
            world,
            &format!("Ch hall faggot {k}"),
            at + DVec3::new(0.0, 0.12 + 0.12 * (k / 3) as f64, -0.5),
            at + DVec3::new(0.0, 0.12 + 0.12 * (k / 3) as f64, 0.5),
        );
    }
    // The high table across the west end, and the side boards.
    let tables: [(DVec3, f64, f64); 3] = [
        (DVec3::new(CH_HIGH_X, 0.0, cz), 0.8, 4.2),
        (
            DVec3::new((CH_BOARD_X.0 + CH_BOARD_X.1) * 0.5, 0.0, CH_BOARDS[0]),
            CH_BOARD_X.1 - CH_BOARD_X.0,
            0.7,
        ),
        (
            DVec3::new((CH_BOARD_X.0 + CH_BOARD_X.1) * 0.5, 0.0, CH_BOARDS[1]),
            CH_BOARD_X.1 - CH_BOARD_X.0,
            0.7,
        ),
    ];
    for (n, (t, lx, lz)) in tables.into_iter().enumerate() {
        necro_part(
            world,
            &format!("Ch hall board {n}"),
            t + DVec3::Y * 0.72,
            Quat::IDENTITY,
            one,
            mc_cube(lx, 0.05, lz),
            boards,
        );
        let legs: Vec<DVec3> = if lx > lz {
            [-0.42, 0.0, 0.42]
                .iter()
                .map(|f| DVec3::new(f * lx, 0.0, 0.0))
                .collect()
        } else {
            [-0.42, 0.42]
                .iter()
                .map(|f| DVec3::new(0.0, 0.0, f * lz))
                .collect()
        };
        for (i, off) in legs.into_iter().enumerate() {
            for (j, s) in [-1.0f64, 1.0].into_iter().enumerate() {
                let across = if lx > lz {
                    DVec3::new(0.0, 0.0, s * lz * 0.38)
                } else {
                    DVec3::new(s * lx * 0.38, 0.0, 0.0)
                };
                sa_rod(
                    world,
                    &format!("Ch hall trestle {n} {i} {j}"),
                    t + off + across,
                    t + off + across * 0.3 + DVec3::Y * 0.7,
                    0.03,
                    boards,
                );
            }
        }
    }
    // The high table's cloth, hanging over the front.
    necro_part(
        world,
        "Ch hall cloth high",
        DVec3::new(CH_HIGH_X, 0.75, cz),
        Quat::IDENTITY,
        one,
        mc_cube(0.86, 0.012, 4.1),
        linen,
    );
    necro_part(
        world,
        "Ch hall cloth high hang",
        DVec3::new(CH_HIGH_X + 0.43, 0.62, cz),
        Quat::IDENTITY,
        one,
        mc_cube(0.012, 0.26, 4.1),
        linen,
    );
    // The lord's meat on the high table: the beef and bacon, the hens' stew, a cheese.
    let meat = StandardMaterial::hex(0x5a2e1c).with_roughness(0.7);
    let bacon = StandardMaterial::hex(0x9a5a48).with_roughness(0.7);
    let pewter = StandardMaterial::hex(0x8a8a88)
        .with_metallic(0.6)
        .with_roughness(0.45);
    for (k, z) in [-13.4, -10.6].into_iter().enumerate() {
        necro_part(
            world,
            &format!("Ch hall platter {k}"),
            DVec3::new(CH_HIGH_X, 0.77, z),
            Quat::IDENTITY,
            one,
            Shape::Cylinder {
                radius: 0.22,
                height: 0.02,
                segments: 0,
            },
            pewter,
        );
        necro_part(
            world,
            &format!("Ch hall beef {k}"),
            DVec3::new(CH_HIGH_X, 0.84, z - 0.05),
            Quat::from_rotation_y(0.4),
            one,
            mc_cube(0.24, 0.12, 0.16),
            meat,
        );
        necro_part(
            world,
            &format!("Ch hall bacon {k}"),
            DVec3::new(CH_HIGH_X + 0.06, 0.8, z + 0.11),
            Quat::from_rotation_y(-0.3),
            one,
            mc_cube(0.2, 0.04, 0.08),
            bacon,
        );
    }
    necro_part(
        world,
        "Ch hall stew pot",
        DVec3::new(CH_HIGH_X, 0.88, -11.1),
        Quat::IDENTITY,
        one,
        Shape::Cylinder {
            radius: 0.17,
            height: 0.24,
            segments: 0,
        },
        StandardMaterial::hex(0x26262a)
            .with_metallic(0.6)
            .with_roughness(0.5),
    );
    necro_part(
        world,
        "Ch hall cheese",
        DVec3::new(CH_HIGH_X - 0.1, 0.82, -12.95),
        Quat::IDENTITY,
        one,
        Shape::Cylinder {
            radius: 0.13,
            height: 0.1,
            segments: 0,
        },
        StandardMaterial::hex(0xc8a040).with_roughness(0.7),
    );
    // The candlesticks; their candles and flames as the moment stands (see [`ch_candles`]).
    for (k, c) in CH_CANDLES.into_iter().enumerate() {
        necro_part(
            world,
            &format!("Ch hall candlestick {k} foot"),
            c + DVec3::Y * 0.765,
            Quat::IDENTITY,
            one,
            Shape::Cylinder {
                radius: 0.07,
                height: 0.03,
                segments: 0,
            },
            pewter,
        );
        sa_rod(
            world,
            &format!("Ch hall candlestick {k} stem"),
            c + DVec3::Y * 0.77,
            c + DVec3::Y * 0.95,
            0.016,
            pewter,
        );
    }
}

/// The side boards as the dinner stands (SHOT-ONLY): a cloth, a trencher and a mug before
/// every diner but the poor house (no cloth, a mug; `cloth` the player's cloth given them),
/// bread and broth down the boards.
fn ch_board_places(world: &mut World, places: &[(DVec3, bool)]) {
    arms_despawn(world, "Ch place");
    let linen = StandardMaterial::hex(0xd8d0bc).with_roughness(0.9);
    let bread = StandardMaterial::hex(0x9a7040).with_roughness(0.9);
    let mug = StandardMaterial::hex(0x5a4028).with_roughness(0.8);
    let broth = StandardMaterial::hex(0x6a5a30).with_roughness(0.4);
    for (k, (at, cloth)) in places.iter().enumerate() {
        let board = if at.z > CH_HALL.z {
            CH_BOARDS[0]
        } else {
            CH_BOARDS[1]
        };
        let toward = if at.z > CH_HALL.z { -1.0 } else { 1.0 };
        let p = DVec3::new(at.x, 0.0, board - toward * 0.12);
        if *cloth {
            necro_part(
                world,
                &format!("Ch place {k} cloth"),
                p + DVec3::Y * 0.752,
                Quat::IDENTITY,
                Vec3::ONE,
                mc_cube(0.62, 0.01, 0.46),
                linen,
            );
            necro_part(
                world,
                &format!("Ch place {k} trencher"),
                p + DVec3::new(0.0, 0.775, 0.0),
                Quat::IDENTITY,
                Vec3::ONE,
                Shape::Cylinder {
                    radius: 0.12,
                    height: 0.035,
                    segments: 0,
                },
                bread,
            );
            necro_part(
                world,
                &format!("Ch place {k} meat"),
                p + DVec3::new(0.02, 0.81, 0.01),
                Quat::from_rotation_y(k as f32),
                Vec3::ONE,
                mc_cube(0.09, 0.04, 0.06),
                StandardMaterial::hex(0x5a2e1c).with_roughness(0.7),
            );
        }
        necro_part(
            world,
            &format!("Ch place {k} mug"),
            p + DVec3::new(0.24, 0.81, 0.06),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::Cylinder {
                radius: 0.045,
                height: 0.12,
                segments: 0,
            },
            mug,
        );
        necro_part(
            world,
            &format!("Ch place {k} bowl"),
            p + DVec3::new(-0.24, 0.79, 0.04),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::Cylinder {
                radius: 0.08,
                height: 0.06,
                segments: 0,
            },
            broth,
        );
    }
}

/// The lord's candles as the moment stands (SHOT-ONLY): `n` 1 the first lit (the second
/// whole), 2 the first burnt down and the second lit.
fn ch_candles(world: &mut World, n: u8) {
    static KEY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(255);
    if KEY.swap(n, std::sync::atomic::Ordering::SeqCst) == n {
        return;
    }
    arms_despawn(world, "Ch candle");
    if n == 0 {
        return;
    }
    let wax = StandardMaterial::hex(0xd8ccaa).with_roughness(0.6);
    for (k, c) in CH_CANDLES.into_iter().enumerate() {
        let burning = (k == 0 && n == 1) || (k == 1 && n >= 2);
        let h = if k == 0 && n >= 2 { 0.03 } else { 0.3 };
        necro_part(
            world,
            &format!("Ch candle {k} wax"),
            c + DVec3::Y * (0.95 + h * 0.5),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::Cylinder {
                radius: 0.032,
                height: h as f32,
                segments: 0,
            },
            wax,
        );
        if !burning {
            continue;
        }
        let tip = c + DVec3::Y * (0.95 + h + 0.04);
        necro_part(
            world,
            &format!("Ch candle {k} flame"),
            tip,
            Quat::IDENTITY,
            Vec3::new(1.0, 1.8, 1.0),
            Shape::Sphere {
                radius: 0.018,
                segments: 0,
            },
            StandardMaterial::hex(0xffd080).with_emissive([1.0, 0.75, 0.4], 30.0),
        );
        world.spawn((
            Name::new(format!("Ch candle {k} light")),
            Transform::from_translation(tip + DVec3::Y * 0.05),
            engine::render::PointLight {
                color: [1.0, 0.72, 0.42],
                intensity_lm: 260.0,
                range: 5.0,
                radius: 0.03,
            },
        ));
    }
}

/// The plough drawn forth (SHOT-ONLY): beam, handles, share and mouldboard, two small wheels
/// under the beam's head, ribbons and a sprig of holly on the handles.
fn ch_plough(world: &mut World, on: bool) {
    static KEY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(255);
    if KEY.swap(on as u8, std::sync::atomic::Ordering::SeqCst) == on as u8 {
        return;
    }
    arms_despawn(world, "Ch plough");
    if !on {
        return;
    }
    let ash = StandardMaterial::hex(0x6a543a).with_roughness(0.85);
    let iron = StandardMaterial::hex(0x3a3a3c)
        .with_metallic(0.75)
        .with_roughness(0.45);
    let p = CH_PLOUGH_AT;
    // West is the way it's drawn: the beam's head at -x.
    sa_rod(
        world,
        "Ch plough beam",
        p + DVec3::new(0.9, 0.42, 0.0),
        p + DVec3::new(-1.5, 0.62, 0.0),
        0.06,
        ash,
    );
    for (k, s) in [-1.0f64, 1.0].into_iter().enumerate() {
        sa_rod(
            world,
            &format!("Ch plough handle {k}"),
            p + DVec3::new(0.6, 0.3, 0.0),
            p + DVec3::new(1.7, 1.0, s * 0.32),
            0.035,
            ash,
        );
        necro_part(
            world,
            &format!("Ch plough wheel {k}"),
            p + DVec3::new(-1.35, 0.3, s * 0.22),
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            Vec3::ONE,
            Shape::Cylinder {
                radius: 0.3,
                height: 0.05,
                segments: 0,
            },
            ash,
        );
        // Ribbons from the handle's end.
        let colours = [0xa82a22, 0x2a4a9a, 0xc8a83a];
        for (j, c) in colours.into_iter().enumerate() {
            necro_part(
                world,
                &format!("Ch plough ribbon {k} {j}"),
                p + DVec3::new(1.62, 0.8, s * (0.3 + 0.03 * j as f64)),
                Quat::from_rotation_z(0.15 * j as f32),
                Vec3::ONE,
                mc_cube(0.025, 0.4, 0.008),
                StandardMaterial::hex(c).with_roughness(0.7),
            );
        }
    }
    sa_rod(
        world,
        "Ch plough wheel axle",
        p + DVec3::new(-1.35, 0.3, -0.25),
        p + DVec3::new(-1.35, 0.3, 0.25),
        0.03,
        iron,
    );
    sa_rod(
        world,
        "Ch plough coulter",
        p + DVec3::new(-0.3, 0.55, 0.0),
        p + DVec3::new(-0.5, 0.02, 0.0),
        0.025,
        iron,
    );
    necro_part(
        world,
        "Ch plough share",
        p + DVec3::new(0.15, 0.05, 0.03),
        Quat::from_rotation_y(0.12),
        Vec3::ONE,
        mc_cube(0.62, 0.06, 0.16),
        iron,
    );
    necro_part(
        world,
        "Ch plough mouldboard",
        p + DVec3::new(0.45, 0.2, 0.14),
        Quat::from_rotation_y(0.35) * Quat::from_rotation_x(0.5),
        Vec3::ONE,
        mc_cube(0.6, 0.28, 0.03),
        ash,
    );
    for k in 0..4 {
        let a = k as f64 * 1.5;
        necro_part(
            world,
            &format!("Ch plough holly {k}"),
            p + DVec3::new(1.4 + 0.05 * a.cos(), 0.86, 0.06 * a.sin()),
            Quat::from_rotation_z(a as f32),
            Vec3::new(1.0, 0.45, 0.35),
            Shape::Sphere {
                radius: 0.07,
                segments: 0,
            },
            StandardMaterial::hex(0x1a3418).with_roughness(0.5),
        );
    }
}

/// Where Christmas stands at a moment (SHOT-ONLY: their walks between skipped).
struct ChSpot {
    folk: &'static [(&'static str, DVec3)],
    face: DVec3,
    turned: &'static [(&'static str, DVec3)],
    /// What's on the court's trestle (see [`mc_court`]): 1 the cloth, the coffer and the roll.
    table: u8,
    /// Out of doors in winter: hats on (off in the hall).
    hats: bool,
    /// Who holds what (see [`ch_carry`]).
    carry: &'static [(&'static str, &'static str)],
    /// The hens in the wicker coop by the trestle.
    coop: u8,
    /// The lord's candles (see [`ch_candles`]); the poor house's cloth given (the board).
    candles: u8,
    cloth: bool,
    plough: bool,
    me: DVec3,
    me_face: DVec3,
}

const CH_REEVE: &str = "Corin Wainer";
const CH_KEEPER: &str = "Mother Agnet";

/// The day before: the keeper under the court oak, the player before them.
const CH_KEEPER_ASKS: DVec3 = DVec3::new(31.5, 0.0, 13.4);
const CH_AT_ASKS: DVec3 = DVec3::new(29.4, 0.6, 14.8);

/// Christmas Eve, nine: the foreman across the dead limb, the reeve at its butt, two ropes
/// from its head to four hands leaning west, Gerda Lowe by the dead branches; the player off
/// the limb's south-west end, out of the view.
const CH_AT_YULE: ChSpot = ChSpot {
    folk: &[
        ("Garr Holm", DVec3::new(60.2, 0.0, 11.7)),
        ("Corin Wainer", DVec3::new(62.2, 0.0, 7.1)),
        ("Cobb Marsh", DVec3::new(55.9, 0.0, 10.1)),
        ("Orm Saddler", DVec3::new(54.9, 0.0, 9.8)),
        ("Edric Holm", DVec3::new(55.8, 0.0, 11.3)),
        ("Kit Fenn", DVec3::new(54.8, 0.0, 11.6)),
        ("Gerda Lowe", DVec3::new(58.6, 0.0, 12.9)),
    ],
    face: DVec3::new(52.0, 0.0, 10.6),
    turned: &[
        ("Garr Holm", DVec3::new(58.6, 0.0, 7.6)),
        ("Corin Wainer", DVec3::new(59.0, 0.0, 9.0)),
        ("Gerda Lowe", DVec3::new(59.6, 0.0, 11.0)),
    ],
    table: 0,
    hats: true,
    carry: &[
        ("Cobb Marsh", "rope0"),
        ("Orm Saddler", "rope0"),
        ("Edric Holm", "rope1"),
        ("Kit Fenn", "rope1"),
        ("Garr Holm", "hook"),
    ],
    coop: 0,
    candles: 0,
    cloth: false,
    plough: false,
    me: DVec3::new(53.0, 0.6, 6.6),
    me_face: DVec3::new(57.0, 0.6, 10.0),
};

/// After the talk: Gerda Lowe with a faggot of the limb's dead wood on their back.
const CH_AT_FAGGOT: ChSpot = ChSpot {
    carry: &[
        ("Cobb Marsh", "rope0"),
        ("Orm Saddler", "rope0"),
        ("Edric Holm", "rope1"),
        ("Kit Fenn", "rope1"),
        ("Garr Holm", "hook"),
        ("Gerda Lowe", "faggot"),
    ],
    turned: &[
        ("Garr Holm", DVec3::new(58.6, 0.0, 12.9)),
        ("Corin Wainer", DVec3::new(59.0, 0.0, 9.0)),
        ("Gerda Lowe", DVec3::new(57.0, 0.0, 9.9)),
    ],
    ..CH_AT_YULE
};

/// Christmas Eve, three: the reeve behind the trestle under the oak with the roll, the
/// hayward at the coop, the houses before them with their hens, Orm Saddler with a penny.
const CH_HENS_FOLK: &[(&str, DVec3)] = &[
    ("Corin Wainer", DVec3::new(31.6, 0.0, 12.0)),
    ("Lark Marsh", DVec3::new(33.5, 0.0, 12.9)),
    ("Gerda Lowe", DVec3::new(31.4, 0.0, 15.0)),
    ("Orm Saddler", DVec3::new(32.35, 0.0, 15.6)),
    ("Wenna Kell", DVec3::new(33.3, 0.0, 16.1)),
    ("Cobb Marsh", DVec3::new(34.2, 0.0, 15.2)),
    ("Garr Holm", DVec3::new(29.6, 0.0, 14.6)),
];

const CH_AT_HENS: ChSpot = ChSpot {
    folk: CH_HENS_FOLK,
    face: DVec3::new(31.6, 0.0, 12.7),
    turned: &[
        ("Corin Wainer", DVec3::new(31.4, 0.0, 15.5)),
        ("Lark Marsh", DVec3::new(32.0, 0.0, 15.0)),
    ],
    table: 1,
    hats: true,
    carry: &[
        ("Gerda Lowe", "hen"),
        ("Wenna Kell", "hen"),
        ("Cobb Marsh", "hen"),
        ("Garr Holm", "hen"),
        ("Orm Saddler", "penny"),
        ("Lark Marsh", "foil"),
    ],
    coop: 1,
    candles: 0,
    cloth: false,
    plough: false,
    me: DVec3::new(27.6, 0.6, 15.4),
    me_face: DVec3::new(31.6, 0.6, 12.7),
};

/// The hens in the coop, the rent called: everyone turned to Gerda Lowe.
const CH_AT_DUE: ChSpot = ChSpot {
    turned: &[
        ("Corin Wainer", DVec3::new(31.4, 0.0, 15.0)),
        ("Lark Marsh", DVec3::new(31.4, 0.0, 15.0)),
        ("Orm Saddler", DVec3::new(31.4, 0.0, 15.0)),
        ("Wenna Kell", DVec3::new(31.4, 0.0, 15.0)),
        ("Garr Holm", DVec3::new(31.4, 0.0, 15.0)),
        ("Gerda Lowe", DVec3::new(31.6, 0.0, 12.0)),
    ],
    carry: &[("Gerda Lowe", "hen"), ("Lark Marsh", "foil")],
    coop: 5,
    ..CH_AT_HENS
};

/// Christmas Day, noon, in the hall: the keeper at the high table, the houses at the boards
/// down either side (the poor house at the south board's door end), the player beside them.
const CH_DINNER_FOLK: &[(&str, DVec3)] = &[
    ("Mother Agnet", DVec3::new(38.75, 0.0, -12.0)),
    ("Corin Wainer", DVec3::new(41.2, 0.0, -9.35)),
    ("Cobb Marsh", DVec3::new(43.0, 0.0, -9.35)),
    ("Orm Saddler", DVec3::new(45.0, 0.0, -9.35)),
    ("Lark Marsh", DVec3::new(46.8, 0.0, -9.35)),
    ("Wenna Kell", DVec3::new(41.4, 0.0, -14.65)),
    ("Garr Holm", DVec3::new(43.2, 0.0, -14.65)),
    ("Gerda Lowe", DVec3::new(47.5, 0.0, -14.65)),
];

const CH_AT_DINNER: ChSpot = ChSpot {
    folk: CH_DINNER_FOLK,
    face: CH_HALL,
    turned: &[
        ("Mother Agnet", DVec3::new(44.0, 0.0, -12.0)),
        ("Corin Wainer", DVec3::new(41.2, 0.0, -12.0)),
        ("Cobb Marsh", DVec3::new(43.0, 0.0, -12.0)),
        ("Orm Saddler", DVec3::new(45.0, 0.0, -12.0)),
        ("Lark Marsh", DVec3::new(46.8, 0.0, -12.0)),
        ("Wenna Kell", DVec3::new(41.4, 0.0, -12.0)),
        ("Garr Holm", DVec3::new(44.0, 0.0, -12.0)),
        ("Gerda Lowe", DVec3::new(47.5, 0.0, -12.0)),
    ],
    table: 0,
    hats: false,
    carry: &[],
    coop: 0,
    candles: 1,
    cloth: false,
    plough: false,
    me: DVec3::new(45.9, 0.6, -14.65),
    me_face: DVec3::new(45.9, 0.6, -12.0),
};

/// The poor house turned to the player at the board.
const CH_AT_CLOTH: ChSpot = ChSpot {
    turned: &[
        ("Mother Agnet", DVec3::new(44.0, 0.0, -12.0)),
        ("Corin Wainer", DVec3::new(41.2, 0.0, -12.0)),
        ("Cobb Marsh", DVec3::new(43.0, 0.0, -12.0)),
        ("Orm Saddler", DVec3::new(45.0, 0.0, -12.0)),
        ("Lark Marsh", DVec3::new(46.8, 0.0, -12.0)),
        ("Wenna Kell", DVec3::new(41.4, 0.0, -12.0)),
        ("Garr Holm", DVec3::new(44.0, 0.0, -12.0)),
        ("Gerda Lowe", DVec3::new(45.9, 0.0, -14.65)),
    ],
    me_face: DVec3::new(47.5, 0.6, -14.65),
    ..CH_AT_DINNER
};

/// The cloth given: the player's cloth spread before Gerda Lowe and the meat left on it.
const CH_AT_GIVEN: ChSpot = ChSpot {
    cloth: true,
    ..CH_AT_CLOTH
};

/// The first candle burnt down and the keeper lighting the second.
const CH_AT_SECOND: ChSpot = ChSpot {
    candles: 2,
    cloth: true,
    turned: &[
        ("Mother Agnet", DVec3::new(39.3, 0.0, -11.45)),
        ("Corin Wainer", DVec3::new(39.3, 0.0, -12.0)),
        ("Cobb Marsh", DVec3::new(39.3, 0.0, -12.0)),
        ("Wenna Kell", DVec3::new(39.3, 0.0, -12.0)),
        ("Garr Holm", DVec3::new(44.0, 0.0, -12.0)),
        ("Gerda Lowe", DVec3::new(47.5, 0.0, -12.0)),
    ],
    ..CH_AT_DINNER
};

/// 7 January, eight, on the green by the cross: the plough with its ribbons, two of the team
/// on the traces, the hayward behind, the keeper with the ale jug, the reeve and Gerda Lowe;
/// Kit Fenn with the bowl of plough pennies.
const CH_AT_PLOUGH: ChSpot = ChSpot {
    folk: &[
        ("Edric Holm", DVec3::new(12.7, 0.0, 12.2)),
        ("Pell Wainer", DVec3::new(12.7, 0.0, 13.1)),
        ("Kit Fenn", DVec3::new(15.6, 0.0, 14.4)),
        ("Lark Marsh", DVec3::new(17.4, 0.0, 12.6)),
        ("Mother Agnet", DVec3::new(15.3, 0.0, 15.2)),
        ("Corin Wainer", DVec3::new(16.8, 0.0, 14.6)),
        ("Gerda Lowe", DVec3::new(14.4, 0.0, 15.9)),
    ],
    face: DVec3::new(15.6, 0.0, 17.6),
    turned: &[
        ("Edric Holm", DVec3::new(9.0, 0.0, 12.2)),
        ("Pell Wainer", DVec3::new(9.0, 0.0, 13.1)),
        ("Lark Marsh", DVec3::new(15.2, 0.0, 12.6)),
    ],
    table: 0,
    hats: true,
    carry: &[
        ("Edric Holm", "trace"),
        ("Pell Wainer", "trace"),
        ("Kit Fenn", "bowl"),
        ("Mother Agnet", "jug"),
    ],
    coop: 0,
    candles: 0,
    cloth: false,
    plough: true,
    me: DVec3::new(18.6, 0.6, 15.4),
    me_face: DVec3::new(15.0, 0.6, 13.6),
};

/// The plough pennies counted: Kit Fenn and Gerda Lowe face to face, the keeper stepped back
/// with the jug so the team and the plough show between them.
const CH_AT_PAID: ChSpot = ChSpot {
    folk: &[
        ("Edric Holm", DVec3::new(12.7, 0.0, 12.2)),
        ("Pell Wainer", DVec3::new(12.7, 0.0, 13.1)),
        ("Kit Fenn", DVec3::new(15.6, 0.0, 14.4)),
        ("Lark Marsh", DVec3::new(17.4, 0.0, 12.6)),
        ("Mother Agnet", DVec3::new(13.0, 0.0, 15.8)),
        ("Corin Wainer", DVec3::new(16.8, 0.0, 14.6)),
        ("Gerda Lowe", DVec3::new(14.4, 0.0, 15.9)),
    ],
    turned: &[
        ("Edric Holm", DVec3::new(9.0, 0.0, 12.2)),
        ("Pell Wainer", DVec3::new(9.0, 0.0, 13.1)),
        ("Lark Marsh", DVec3::new(15.2, 0.0, 12.6)),
        ("Kit Fenn", DVec3::new(14.4, 0.0, 15.9)),
        ("Gerda Lowe", DVec3::new(15.6, 0.0, 14.4)),
        ("Corin Wainer", DVec3::new(14.2, 0.0, 15.1)),
    ],
    ..CH_AT_PLOUGH
};

/// Christmas's stations in order: where each puts everyone, the day and the hour.
const CH_STATIONS: [(&ChSpot, u64, f64); 4] = [
    (&CH_AT_YULE, CH_EVE, 9.02),
    (&CH_AT_HENS, CH_EVE, 15.02),
    (&CH_AT_DINNER, CH_DAY, 12.02),
    (&CH_AT_PLOUGH, CH_PLOUGH, 8.02),
];

fn ch_api(world: &mut World, args: Value) -> Value {
    call_api(world, "story.christmas", args).unwrap_or(Value::Null)
}

fn ch_quiet(world: &mut World, quiet: bool) {
    ch_api(world, json!({"act": "quiet", "quiet": quiet}));
}

/// Christmas's words not yet said held back (or let go), to be caught one at a time.
fn ch_hold_words(world: &mut World, hold: bool) {
    ch_api(world, json!({"act": "hold", "hold": hold}));
}

fn ch_file(world: &mut World) -> &'static str {
    if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        "dialogue/shared/christmas.yarn"
    }
}

/// What the folk at `spot` hold (SHOT-ONLY): hats out of doors; `rope0`/`rope1` a rope from
/// the limb's head; `hook` a billhook; `faggot` a faggot on the back; `hen` a hen held to the
/// chest; `penny` a penny held out; `foil` the hayward's tally; `trace` a trace to the plough's
/// beam; `bowl` the plough pennies; `jug` the ale jug.
fn ch_carry(world: &mut World, spot: &ChSpot) {
    let mut hats: Vec<(&str, String)> = Vec::new();
    for (who, _) in spot.folk {
        let mut what = String::new();
        if spot.hats {
            what.push_str("hat");
        }
        if spot.carry.iter().any(|(w, c)| w == who && *c == "foil") {
            what.push_str(" foil");
        }
        if !what.trim().is_empty() {
            hats.push((who, what.trim().to_string()));
        }
    }
    mc_carry(world, &hats);
    arms_despawn(world, "Ch hand");
    let rope = StandardMaterial::hex(0x8a7a5a).with_roughness(0.9);
    let haft = StandardMaterial::hex(0x4a3420).with_roughness(0.8);
    let steel = StandardMaterial::hex(0x9a9ea2)
        .with_metallic(0.8)
        .with_roughness(0.4);
    let copper = StandardMaterial::hex(0xa8683a)
        .with_metallic(0.7)
        .with_roughness(0.4);
    let hens = [0x7a4a24, 0xd8d0c0, 0x2a2622, 0x9a5a2a];
    let head = CH_LIMB_TIP + DVec3::Y * 0.3;
    for (n, (who, what)) in spot.carry.iter().enumerate() {
        let Some((feet, rot)) = mc_body(world, who) else {
            continue;
        };
        let w = |v: Vec3| feet + (rot * v).as_dvec3();
        let name = format!("Ch hand {who} {what}");
        match *what {
            "rope0" | "rope1" => {
                // Both hands on the rope, leaning away from the limb.
                let hand = w(Vec3::new(0.0, 0.85, 0.28));
                let off = if *what == "rope0" { -0.18 } else { 0.18 };
                let tie = head + DVec3::new(0.0, 0.0, off);
                sa_rod(world, &format!("{name} a"), tie, hand, 0.014, rope);
                sa_rod(
                    world,
                    &format!("{name} b"),
                    hand,
                    w(Vec3::new(0.0, 0.8, -0.5)),
                    0.014,
                    rope,
                );
            }
            "hook" => {
                let grip = w(Vec3::new(0.32, 0.86, -0.12));
                sa_rod(
                    world,
                    &format!("{name} haft"),
                    grip - DVec3::Y * 0.1,
                    grip + DVec3::Y * 0.22,
                    0.016,
                    haft,
                );
                necro_part(
                    world,
                    &format!("{name} blade"),
                    w(Vec3::new(0.32, 1.14, -0.2)),
                    rot * Quat::from_rotation_x(0.5),
                    Vec3::ONE,
                    mc_cube(0.02, 0.06, 0.2),
                    steel,
                );
            }
            "faggot" => {
                ch_faggot(
                    world,
                    &name,
                    w(Vec3::new(-0.46, 0.95, 0.36)),
                    w(Vec3::new(0.46, 1.15, 0.36)),
                );
            }
            "hen" => {
                ch_hen(
                    world,
                    &name,
                    w(Vec3::new(0.0, 0.66, -0.4)),
                    w(Vec3::new(0.6, 0.66, -0.5)),
                    hens[n % hens.len()],
                );
            }
            "penny" => {
                necro_part(
                    world,
                    &name,
                    w(Vec3::new(0.12, 0.95, -0.46)),
                    rot * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                    Vec3::ONE,
                    Shape::Cylinder {
                        radius: 0.03,
                        height: 0.006,
                        segments: 0,
                    },
                    copper,
                );
            }
            "trace" => {
                let hand = w(Vec3::new(0.0, 0.85, 0.3));
                let beam = CH_PLOUGH_AT + DVec3::new(-1.5, 0.62, 0.0);
                sa_rod(world, &name, hand, beam, 0.014, rope);
            }
            "bowl" => {
                let at = w(Vec3::new(0.0, 0.85, -0.38));
                necro_part(
                    world,
                    &format!("{name} wood"),
                    at,
                    rot,
                    Vec3::ONE,
                    Shape::Cylinder {
                        radius: 0.13,
                        height: 0.07,
                        segments: 0,
                    },
                    StandardMaterial::hex(0x7a5a38).with_roughness(0.8),
                );
                for k in 0..7 {
                    let a = k as f64 * 0.9;
                    necro_part(
                        world,
                        &format!("{name} penny {k}"),
                        at + DVec3::new(0.06 * a.cos(), 0.04 + 0.004 * k as f64, 0.06 * a.sin()),
                        Quat::from_rotation_z(0.2 * a.sin() as f32),
                        Vec3::ONE,
                        Shape::Cylinder {
                            radius: 0.025,
                            height: 0.005,
                            segments: 0,
                        },
                        copper,
                    );
                }
            }
            "jug" => {
                let at = w(Vec3::new(0.3, 0.86, -0.22));
                necro_part(
                    world,
                    &format!("{name} body"),
                    at,
                    rot,
                    Vec3::new(1.0, 1.3, 1.0),
                    Shape::Sphere {
                        radius: 0.1,
                        segments: 0,
                    },
                    StandardMaterial::hex(0x8a5a34).with_roughness(0.6),
                );
                necro_part(
                    world,
                    &format!("{name} neck"),
                    at + DVec3::Y * 0.14,
                    rot,
                    Vec3::ONE,
                    Shape::Cylinder {
                        radius: 0.045,
                        height: 0.08,
                        segments: 0,
                    },
                    StandardMaterial::hex(0x8a5a34).with_roughness(0.6),
                );
            }
            _ => {}
        }
    }
}

/// The hens in the wicker coop by the trestle (SHOT-ONLY), `n` of them.
fn ch_coop(world: &mut World, n: u8) {
    static KEY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(255);
    if KEY.swap(n, std::sync::atomic::Ordering::SeqCst) == n {
        return;
    }
    arms_despawn(world, "Ch coop");
    if n == 0 {
        return;
    }
    let wicker = StandardMaterial::hex(0x8a6a3a).with_roughness(0.95);
    let c = DVec3::new(33.2, 0.0, 12.0);
    for k in 0..9 {
        let x = -0.6 + k as f64 * 0.15;
        for (j, z) in [-0.32, 0.32].into_iter().enumerate() {
            sa_rod(
                world,
                &format!("Ch coop wand {k} {j}"),
                c + DVec3::new(x, 0.0, z),
                c + DVec3::new(x, 0.42, z),
                0.012,
                wicker,
            );
        }
    }
    for (j, y) in [0.06, 0.24, 0.42].into_iter().enumerate() {
        for (i, z) in [-0.32, 0.32].into_iter().enumerate() {
            sa_rod(
                world,
                &format!("Ch coop band {j} {i}"),
                c + DVec3::new(-0.62, y, z),
                c + DVec3::new(0.62, y, z),
                0.015,
                wicker,
            );
        }
        for (i, x) in [-0.62, 0.62].into_iter().enumerate() {
            sa_rod(
                world,
                &format!("Ch coop end {j} {i}"),
                c + DVec3::new(x, y, -0.32),
                c + DVec3::new(x, y, 0.32),
                0.015,
                wicker,
            );
        }
    }
    let hens = [0x7a4a24, 0xd8d0c0, 0x2a2622, 0x9a5a2a, 0x6a3a1a];
    for k in 0..n as usize {
        let at = c + DVec3::new(-0.42 + 0.21 * k as f64, 0.02, 0.08 * (k % 2) as f64 - 0.04);
        ch_hen(
            world,
            &format!("Ch coop hen {k}"),
            at,
            at + DVec3::new(0.3, 0.0, 0.5 - (k % 3) as f64 * 0.4),
            hens[k % hens.len()],
        );
    }
}

/// Everyone put at `spot` (SHOT-ONLY), everyone else parked, the props as the day stands.
/// Before this round nobody's there but the player, and nothing's set out.
fn ch_put(world: &mut World, spot: &ChSpot) -> bool {
    fence_put_player(world, spot.me, spot.me_face);
    if case_before(world) {
        necro_park(world, &[]);
        mc_court(world, 0, (0, 0));
        mc_stalls(world, false);
        mc_carry(world, &[]);
        return true;
    }
    mc_court(world, spot.table, (0, 0));
    mc_stalls(world, false);
    ch_coop(world, spot.coop);
    ch_candles(world, spot.candles);
    ch_plough(world, spot.plough);
    if spot.candles > 0 {
        let places: Vec<(DVec3, bool)> = spot
            .folk
            .iter()
            .filter(|(w, _)| *w != CH_KEEPER)
            .map(|(w, at)| (*at, *w != "Gerda Lowe" || spot.cloth))
            .chain(std::iter::once((spot.me, true)))
            .collect();
        ch_board_places(world, &places);
    } else {
        arms_despawn(world, "Ch place");
    }
    let keep: Vec<&str> = spot.folk.iter().map(|(n, _)| *n).collect();
    necro_park(world, &keep);
    for (who, at) in spot.folk {
        let face = spot
            .turned
            .iter()
            .find(|(n, _)| n == who)
            .map_or(spot.face, |(_, f)| *f);
        stranger_put(world, who, *at, face);
        mc_hold(world, who, *at, face);
    }
    ch_carry(world, spot);
    true
}

/// A jump (once per moment) to `hour` of `day`: the story stopped and hushed, Christmas held
/// till everyone's put, the sky at the hour and the season.
fn ch_jump(world: &mut World, day: u64, hour: f64) {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    ch_quiet(world, true);
    ch_api(world, json!({"act": "hush"}));
    ch_hold_words(world, false);
    purge_pass_until(world, day as f64 * 24.0 + hour);
    ch_sky(world, day, hour);
    stranger_settle(world);
}

/// The day before Christmas Eve (once): the keeper under the oak, the player before them.
fn ch_asking(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        necro_park(world, &[CH_KEEPER]);
        stranger_put(world, CH_KEEPER, CH_KEEPER_ASKS, CH_AT_ASKS);
        offices_keep(world, &[CH_KEEPER]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    fence_put_player(world, CH_AT_ASKS, CH_KEEPER_ASKS + DVec3::Y * 0.6);
    let file = ch_file(world);
    fence_talk(world, CH_KEEPER, file);
    world.resource_mut::<OfficesShot>().with = CH_KEEPER.into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Station `i`'s hour (once): the jump, everyone put there, and Christmas let go on to reach
/// it.
fn ch_station(world: &mut World, i: usize) -> bool {
    static AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (spot, day, hour) = CH_STATIONS[i];
    if AT.load(std::sync::atomic::Ordering::SeqCst) <= i {
        AT.store(i + 1, std::sync::atomic::Ordering::SeqCst);
        ch_jump(world, day, hour);
        ch_put(world, spot);
    }
    if !stranger_settled(world) {
        return false;
    }
    ch_put(world, spot);
    ch_quiet(world, false);
    case_show(world, None)
}

/// Everyone at `spot` once a station's reached and its barks begun: Christmas held unless a
/// talk is still to come.
fn ch_at(world: &mut World, spot: &ChSpot, panel: Option<&'static str>) -> bool {
    let pending = ch_api(world, json!({}))["pending"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if pending.is_empty() {
        ch_quiet(world, true);
    }
    ch_put(world, spot);
    case_show(world, panel)
}

/// Whether a station's talk is open at its options (everyone put at `spot`).
fn ch_talk_open(world: &mut World, spot: &ChSpot) -> bool {
    if !law_options(world) {
        return false;
    }
    offices_hush(world);
    ch_quiet(world, true);
    ch_put(world, spot);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The first candle burnt down (once): the clock on to an hour after the dinner began, so the
/// keeper lights the second.
fn ch_second_candle(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        ch_api(world, json!({"act": "hush"}));
        purge_pass_until(world, CH_DAY as f64 * 24.0 + 13.1);
        ch_sky(world, CH_DAY, 13.1);
        ch_put(world, &CH_AT_SECOND);
        ch_quiet(world, false);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    ch_put(world, &CH_AT_SECOND);
    case_show(world, None)
}

/// The keeper under the oak from the south-west, at eye height.
fn ch_ask_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.6, 1.85, 17.2), DVec3::new(31.4, 1.0, 13.5))
}

/// The limb from the meadow's south-west at eye height: the hands on the ropes, the foreman
/// across it, the bare chase beyond the rails.
fn ch_yule_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(53.4, 1.85, 3.6), DVec3::new(58.6, 0.8, 10.2))
}

/// Across the limb at the foreman, Gerda Lowe by the dead branches behind.
fn ch_foreman_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(57.6, 1.75, 7.2), DVec3::new(59.8, 1.0, 11.8))
}

/// Gerda Lowe with the faggot on their back.
fn ch_faggot_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(55.6, 1.7, 13.2), DVec3::new(58.4, 1.0, 12.2))
}

/// The court from the houses' side at eye height: the reeve behind the roll, the coop, the
/// hens in the houses' arms.
fn ch_hens_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.6, 1.85, 18.0), DVec3::new(31.9, 0.9, 13.2))
}

/// From behind the trestle by the oak: Gerda Lowe before the reeve, the houses behind.
fn ch_debtor_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(29.6, 1.75, 9.9), DVec3::new(31.3, 1.0, 14.6))
}

/// The hall from inside its door: the boards down either side, the hearth with the Yule log,
/// the high table under the gable.
fn ch_hall_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(49.3, 1.9, -12.0), DVec3::new(40.0, 0.85, -12.0))
}

/// Close on the hearth and the foreman across it.
fn ch_fire_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(46.4, 1.55, -10.9), DVec3::new(43.6, 0.6, -13.0))
}

/// The keeper at the high table and the two candles.
fn ch_candle_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(41.4, 1.9, -13.0), DVec3::new(39.0, 0.95, -12.0))
}

/// Gerda Lowe and the player at the south board's door end, from across the hall.
fn ch_cloth_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(48.9, 1.7, -10.4), DVec3::new(46.6, 0.85, -14.4))
}

/// The green from the south-west at eye height: the team on the traces and the plough with its
/// ribbons in front, the houses beyond it, the keeper with the jug.
fn ch_plough_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(9.6, 1.8, 16.6), DVec3::new(15.6, 0.7, 13.6))
}

/// Closer on Kit Fenn's bowl and Gerda Lowe.
fn ch_paid_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(16.2, 1.7, 17.4), DVec3::new(14.0, 1.0, 14.9))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script christmas` (`christmas_before`):
/// round 76, Christmas, by R75's chase fence, under the court oak, in a hall on the meadow
/// north of it and on R71's green (SHOT-ONLY), the trees bare for winter. The day before
/// Christmas Eve the keeper bids the player to the lord's dinner and to carry the Yule log. At
/// nine on Christmas Eve the houses rope the dead oak limb, and the player wins Gerda Lowe a
/// faggot off its dead wood, by hook or by crook. At three the hens come to the court oak, a
/// fowl or a penny from each house, and the rent Martinmas gave Gerda grace for comes due: the
/// player wins the Twelve Days. At noon on Christmas Day the hall fire burns, the first candle
/// is lit, and Gerda, with no cloth, takes the player's home with all that is left on it; the
/// second candle is lit at one. When the plough is drawn forth on 7 January, the plough
/// pennies pay the rent. Before this round nothing is set out and nobody comes.
pub fn ch_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            fair_props(world, editor);
            stranger_folk(world, editor);
            sick_corner(world, editor);
            lodge_props(world, editor);
            wounds_folk(world, editor);
            arms_folk(world, editor);
            offices_folk(world, editor);
            con_folk(world, editor);
            sa_folk(world, editor);
            bd_folk(world, editor);
            hv_folk(world, editor);
            mc_folk(world, editor);
            mt_folk(world, editor);
            ch_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
            curfew_house(world);
            rev_bakery_props(world);
            sa_props_base(world);
            bd_props_base(world);
            hv_props_base(world);
            // Winter: the long field's strips bare, R75's chase standing, every tree bare.
            arms_despawn(world, "Hv land strip");
            mt_props_base(world);
            if !before {
                ch_props_base(world);
                ch_hall(world);
            }
            ch_winter(world);
        }
    };
    let go = move |world: &mut World, ed: &mut Editor| {
        // The editor's markers off: a dozen people.
        ed.icons = false;
        let hour = 10.0;
        let day = CH_EVE - 1;
        ch_sky(world, day, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: MT_YEAR0,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
        world.insert_resource(ArmsStandIn(
            json!({"chits": 30, "with": {}, "confiscated": [], "stacks": []}),
        ));
        lodge_light_forge(world);
        let _ = call_api(world, "story.quests", json!({}));
        let c = FAIR_CROSS;
        let p = FAIR_PILLORY;
        for args in [
            json!({"act": "quiet"}),
            json!({"act": "at", "cross": [c.x, c.y, c.z], "pillory": [p.x, p.y, p.z]}),
        ] {
            let _ = call_api(world, "story.fair", args);
        }
        engine_script::stranger::restore(
            world,
            engine_script::stranger::Strangers {
                decided: true,
                stranger: true,
                origin: "lapsed_porter".into(),
                host: "Imke Dunmore".into(),
                how: "third_night".into(),
                since_h: 2.0 * 24.0 + 16.0,
                host_h: 4.0 * 24.0 + 19.0,
                received: true,
                received_h: 5.0 * 24.0 + 12.2,
                ..Default::default()
            },
        );
        // Michaelmas kept (SHOT-ONLY: R74's court as shot): Corin Wainer taken for reeve.
        let stations: Vec<String> = ["account", "choose", "fair", "ribbons"]
            .into_iter()
            .map(String::from)
            .collect();
        engine_script::michaelmas::restore(
            world,
            engine_script::michaelmas::Michaelmas {
                asked: true,
                began: true,
                next: stations.len(),
                sent: stations.len(),
                reached: stations.clone(),
                kept: stations,
                account: "found".into(),
                owed: 4,
                vill_paid: true,
                reeve: CH_REEVE.into(),
                chose: "struck".into(),
                ended: true,
                ..Default::default()
            },
        );
        // Martinmas kept (SHOT-ONLY): a true tally, Gerda Lowe's pigs to the pinfold, and on
        // rent day the player won Gerda till Christmas (the other way from R75's shots, where
        // the pig went).
        let stations: Vec<String> = ["mt_gate", "mt_rent", "mt_mart"]
            .into_iter()
            .map(String::from)
            .collect();
        engine_script::martinmas::restore(
            world,
            engine_script::martinmas::Martinmas {
                asked: true,
                began: true,
                next: stations.len(),
                sent: stations.len(),
                home: stations.len(),
                reached: stations.clone(),
                kept: stations,
                stock: 15,
                foil: 15,
                count: "true".into(),
                rings: "pinfold".into(),
                debtor: "Gerda Lowe".into(),
                owed: 4,
                rent: "grace".into(),
                share: "poor".into(),
                ended: true,
                ..Default::default()
            },
        );
        for q in [
            "story.stranger",
            "story.bones",
            "story.sick",
            "story.wounds",
            "story.necromancer",
            "story.revenant",
            "story.curfew",
            "story.offices",
            "story.arms",
            "story.shrine_ale",
            "story.constable",
            "story.bounds",
            "story.harvest",
            "story.michaelmas",
            "story.martinmas",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        for q in ["story.revenant", "story.necromancer"] {
            let _ = call_api(
                world,
                q,
                json!({"act": "begin", "day": CH_PLOUGH as i64 + 60}),
            );
        }
        if let Some(mut r) = world.get_resource_mut::<engine_script::revenant::Revenant>() {
            r.confessed_h = (day as f64 - 9.0) * 24.0 + 23.4;
            r.righted_h = -1.0;
        }
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        let court = MC_TABLE + DVec3::Z * 1.2;
        ch_api(
            world,
            json!({"act": "at", "stations": {
                "ch_yule": at((CH_LIMB_BUTT + CH_LIMB_TIP) * 0.5), "ch_hens": at(court),
                "ch_dinner": at(CH_HALL), "ch_plough": at(CH_PLOUGH_AT)}}),
        );
        fence_put_player(world, CH_AT_ASKS, CH_KEEPER_ASKS + DVec3::Y * 0.6);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(OfficesShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        ch_before_moments()
    } else {
        ch_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(28.6, 1.85, 17.2), DVec3::new(31.4, 1.0, 13.5)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..7200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The Christmas shots' moments (round 76).
fn ch_moments() -> Vec<LiveMoment> {
    vec![
        // The day before Christmas Eve: the keeper under the oak.
        mc_moment!("", |w| law_clock(w) > 3.0 && ch_asking(w), ch_ask_view),
        mc_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "About Christmas", None))
                    || case_since(w) > 25.0
            },
            ch_ask_view
        ),
        mc_moment!("r76_00_about_christmas", |w| case_options(w), ch_ask_view),
        mc_moment!(
            "",
            |w| {
                case_choose(w, "I'll carry the log, and I'll come to the dinner.", None)
                    || case_since(w) > 25.0
            },
            ch_ask_view
        ),
        mc_moment!(
            "",
            |w| stranger_said(w, "Bring a faggot for the fire", 16.0) && case_since(w) > 1.5,
            ch_ask_view
        ),
        // Christmas Eve, nine: the dead oak limb by the chase.
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && ch_station(w, 0),
            ch_yule_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "There she lies, the old oak limb") && ch_at(w, &CH_AT_YULE, None))
                    || case_since(w) > 40.0
            },
            ch_yule_view
        ),
        mc_moment!("r76_01_ropes_on_her", |w| case_since(w) > 1.0, ch_yule_view),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "Dead wood, or what a hook") && {
                    ch_quiet(w, true);
                    ch_at(w, &CH_AT_YULE, None)
                }) || case_since(w) > 40.0
            },
            ch_foreman_view
        ),
        mc_moment!(
            "r76_02_by_hook_or_by_crook",
            |w| case_since(w) > 1.0,
            ch_foreman_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_quiet(w, false);
                (ch_talk_open(w, &CH_AT_YULE) && ch_at(w, &CH_AT_YULE, Some("christmas")))
                    || case_since(w) > 60.0
            },
            ch_foreman_view
        ),
        mc_moment!("r76_03_one_more_back", |w| case_options(w), ch_foreman_view),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, true);
                (case_choose(w, "And Gerda Lowe carries no faggot?", Some(true))
                    && ch_at(w, &CH_AT_FAGGOT, None))
                    || case_since(w) > 25.0
            },
            ch_faggot_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (sa_barked(w, "A faggot of my own") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_FAGGOT, Some("christmas"))
                }) || case_since(w) > 25.0
            },
            ch_faggot_view
        ),
        mc_moment!(
            "r76_04_a_faggot_of_my_own",
            |w| case_since(w) > 0.6,
            ch_faggot_view
        ),
        // Christmas Eve, three: the hens under the oak.
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && ch_station(w, 1),
            ch_hens_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "The Christmas rent, and a fowl") && ch_at(w, &CH_AT_HENS, None))
                    || case_since(w) > 40.0
            },
            ch_hens_view
        ),
        mc_moment!(
            "r76_05_a_fowl_from_every_house",
            |w| case_since(w) > 1.0,
            ch_hens_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "The fox had my hens") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_HENS, None)
                }) || case_since(w) > 40.0
            },
            ch_hens_view
        ),
        mc_moment!(
            "r76_06_the_fox_had_my_hens",
            |w| case_since(w) > 0.6,
            ch_hens_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (sa_barked(w, "And there's the rent written on the roll") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_DUE, Some("christmas"))
                }) || case_since(w) > 40.0
            },
            ch_hens_view
        ),
        mc_moment!(
            "r76_07_its_christmas",
            |w| case_since(w) > 0.6,
            ch_hens_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (sa_barked(w, "I haven't got it. Not yet.") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_DUE, None)
                }) || case_since(w) > 40.0
            },
            ch_debtor_view
        ),
        mc_moment!(
            "r76_08_not_at_christmas",
            |w| case_since(w) > 0.6,
            ch_debtor_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (ch_talk_open(w, &CH_AT_DUE) && ch_at(w, &CH_AT_DUE, None)) || case_since(w) > 60.0
            },
            ch_debtor_view
        ),
        mc_moment!(
            "r76_09_grace_was_till_christmas",
            |w| case_options(w),
            ch_debtor_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, true);
                (case_choose(w, "No works are owed in the Twelve Days.", Some(true))
                    && ch_at(w, &CH_AT_DUE, None))
                    || case_since(w) > 25.0
            },
            ch_debtor_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (sa_barked(w, "Written on the roll:") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_DUE, Some("christmas"))
                }) || case_since(w) > 25.0
            },
            ch_hens_view
        ),
        mc_moment!(
            "r76_10_till_the_plough_goes_out",
            |w| case_since(w) > 0.6,
            ch_hens_view
        ),
        // Christmas Day, noon: the lord's dinner in the hall.
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                case_since(w) > 2.0 && ch_station(w, 2)
            },
            ch_hall_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "Faggots on the fire") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_DINNER, None)
                }) || case_since(w) > 40.0
            },
            ch_hall_view
        ),
        mc_moment!(
            "r76_11_faggots_on_the_fire",
            |w| case_since(w) > 0.6,
            ch_hall_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (sa_barked(w, "Look at the old oak burn.") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_DINNER, None)
                }) || case_since(w) > 40.0
            },
            ch_fire_view
        ),
        mc_moment!(
            "r76_12_look_at_the_old_oak_burn",
            |w| case_since(w) > 0.6,
            ch_fire_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (sa_barked(w, "The first candle's lit.") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_DINNER, Some("christmas"))
                }) || case_since(w) > 40.0
            },
            ch_candle_view
        ),
        mc_moment!(
            "r76_13_the_first_candles_lit",
            |w| case_since(w) > 0.6,
            ch_candle_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (ch_talk_open(w, &CH_AT_CLOTH) && ch_at(w, &CH_AT_CLOTH, None))
                    || case_since(w) > 60.0
            },
            ch_cloth_view
        ),
        mc_moment!("r76_14_ive_no_cloth", |w| case_options(w), ch_cloth_view),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, true);
                (case_choose(w, "Take my cloth.", None) && ch_at(w, &CH_AT_GIVEN, None))
                    || case_since(w) > 25.0
            },
            ch_cloth_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (sa_barked(w, "All that is left on their own cloth") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_GIVEN, Some("christmas"))
                }) || case_since(w) > 25.0
            },
            ch_cloth_view
        ),
        mc_moment!(
            "r76_15_all_that_is_left_on_their_own_cloth",
            |w| case_since(w) > 0.6,
            ch_cloth_view
        ),
        // One o'clock: the second candle.
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                case_since(w) > 2.0 && ch_second_candle(w)
            },
            ch_candle_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "The first candle's down.") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_SECOND, Some("christmas"))
                }) || case_since(w) > 40.0
            },
            ch_candle_view
        ),
        mc_moment!(
            "r76_16_i_light_the_second",
            |w| case_since(w) > 0.6,
            ch_candle_view
        ),
        // 7 January, eight: the plough drawn forth on the green.
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                case_since(w) > 2.0 && ch_station(w, 3)
            },
            ch_plough_view
        ),
        mc_moment!(
            "",
            |w| {
                (sa_barked(w, "Forth the plough!") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_PLOUGH, None)
                }) || case_since(w) > 40.0
            },
            ch_plough_view
        ),
        mc_moment!(
            "r76_17_forth_the_plough",
            |w| case_since(w) > 0.6,
            ch_plough_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (sa_barked(w, "The plough pennies are counted.") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_PAID, None)
                }) || case_since(w) > 40.0
            },
            ch_paid_view
        ),
        mc_moment!(
            "r76_18_the_plough_pennies",
            |w| case_since(w) > 0.6,
            ch_paid_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (sa_barked(w, "Paid off the plough.") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_PAID, None)
                }) || case_since(w) > 40.0
            },
            ch_paid_view
        ),
        mc_moment!(
            "r76_19_paid_off_the_plough",
            |w| case_since(w) > 0.6,
            ch_paid_view
        ),
        mc_moment!(
            "",
            |w| {
                ch_hold_words(w, false);
                (sa_barked(w, "The Twelve Days are done.") && {
                    ch_hold_words(w, true);
                    ch_at(w, &CH_AT_PLOUGH, Some("christmas"))
                }) || case_since(w) > 40.0
            },
            ch_plough_view
        ),
        mc_moment!(
            "r76_20_the_twelve_days_are_done",
            |w| case_since(w) > 1.0,
            ch_plough_view
        ),
    ]
}

/// The same places and hours before this round.
fn ch_before_moments() -> Vec<LiveMoment> {
    vec![
        mc_moment!("", |w| law_clock(w) > 3.0 && ch_asking(w), ch_ask_view),
        mc_moment!(
            "r76b_00_nothing_about_christmas",
            |w| standing_greeted(w) && case_since(w) > 3.0,
            ch_ask_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && ch_station(w, 0),
            ch_yule_view
        ),
        mc_moment!(
            "r76b_01_the_chase_on_christmas_eve",
            |w| case_since(w) > 10.0,
            ch_yule_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && ch_station(w, 1),
            ch_hens_view
        ),
        mc_moment!(
            "r76b_02_the_oak_at_three",
            |w| case_since(w) > 10.0,
            ch_hens_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && ch_station(w, 2),
            ch_hall_view
        ),
        mc_moment!(
            "r76b_03_christmas_noon",
            |w| case_since(w) > 10.0,
            ch_hall_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && ch_station(w, 3),
            ch_plough_view
        ),
        mc_moment!(
            "r76b_04_the_green_on_the_seventh",
            |w| case_since(w) > 10.0,
            ch_plough_view
        ),
    ]
}

// ------------------------------------------------------------------------------------------
// Round 77: Candlemas (candlemas.rs). Two days before, the hayward asks the player's help to
// put the meadow in defence. At eight on Candlemas every house brings a candle to the shrine
// to be blessed, the plough light among them; at ten the meadow south of the stream is cried
// into defence, and Ostrow's horse and Gerda Lowe's ewe in lamb are still on it; at one the
// gap in the meadow's hedge, Cobb Marsh's stretch; at eight at night the lord's lambing fold,
// a ewe dead and her twin left, another's lamb born dead; and at first light the reeve counts
// the ewes against the roll.

const CM_DAY: u64 = 318;
const CM_REEVE: &str = "Corin Wainer";
const CM_HAYWARD: &str = "Lark Marsh";
const CM_KEEPER: &str = "Mother Agnet";
const CM_SHEPHERD: &str = "Joss Arn";
const CM_POOR: &str = "Gerda Lowe";

/// The sky at `hour` of story day `day` (its day of the year wrapped into the next year).
fn cm_sky(world: &mut World, day: u64, hour: f64) {
    ch_sky(world, day, hour);
}

/// The common meadow (SHOT-ONLY) south of R72's stream, between the alders on its bank and
/// the woods: hedged on the west, south and east, the stream its north side. The gap in the
/// west hedge where Cobb Marsh's hurdles rotted, Cobb's ploughed acre beyond it; the gate in
/// the east hedge toward the lord's fold.
const CM_MEAD: DVec3 = DVec3::new(32.0, 0.0, 66.5);
const CM_MEAD_X: (f64, f64) = (20.0, 44.0);
const CM_MEAD_Z: (f64, f64) = (59.0, 74.0);
const CM_GAP_Z: (f64, f64) = (65.2, 67.8);
const CM_GATE_Z: (f64, f64) = (65.6, 67.4);
const CM_ACRE_X: (f64, f64) = (10.6, 19.2);
/// The lord's lambing fold (SHOT-ONLY) east of the meadow: a pen of wattle hurdles 6 m by 5,
/// a thatched lean-to of hurdles along its east side, the hurdle gate on the west and the
/// lantern on a stake inside it.
const CM_FOLD: DVec3 = DVec3::new(52.0, 0.0, 65.0);
const CM_FOLD_X: (f64, f64) = (49.0, 55.0);
const CM_FOLD_Z: (f64, f64) = (62.5, 67.5);
const CM_FOLD_GATE_Z: (f64, f64) = (64.3, 66.1);
const CM_LANTERN: DVec3 = DVec3::new(49.7, 0.0, 63.6);

/// A wattle hurdle (SHOT-ONLY) from `a` to `b` on the ground: two stakes driven at the ends,
/// upright sails between, and hazel rods woven through them, `h` high.
fn cm_hurdle(world: &mut World, name: &str, a: DVec3, b: DVec3, h: f64) {
    let haft = StandardMaterial::hex(0x5a4630).with_roughness(0.9);
    let rod = StandardMaterial::hex(0x7a6444).with_roughness(0.9);
    let d = b - a;
    let len = d.length().max(0.2);
    let side = DVec3::new(-d.z, 0.0, d.x) / len;
    for (k, t) in [0.0, 1.0].into_iter().enumerate() {
        let at = a + d * t;
        sa_rod(
            world,
            &format!("{name} stake {k}"),
            at - DVec3::Y * 0.05,
            at + DVec3::Y * (h + 0.12),
            0.03,
            haft,
        );
    }
    let sails = ((len / 0.3).round() as usize).max(2);
    for k in 1..sails {
        let at = a + d * (k as f64 / sails as f64);
        sa_rod(
            world,
            &format!("{name} sail {k}"),
            at + DVec3::Y * 0.04,
            at + DVec3::Y * (h - 0.02),
            0.012,
            rod,
        );
    }
    let weavers = ((h / 0.13).round() as usize).max(3);
    for k in 0..weavers {
        let y = 0.1 + (h - 0.16) * k as f64 / (weavers - 1) as f64;
        let off = side * if k % 2 == 0 { 0.015 } else { -0.015 };
        sa_rod(
            world,
            &format!("{name} rod {k}"),
            a + DVec3::Y * y + off,
            b + DVec3::Y * y + off,
            0.016,
            rod,
        );
    }
}

/// A run of hedge (SHOT-ONLY) from `a` to `b`, winter-bare: dark thorn and hazel brush in
/// heaps between old stakes, a few bare stems standing out of it.
fn cm_hedge(world: &mut World, name: &str, a: DVec3, b: DVec3) {
    let brush = [
        StandardMaterial::hex(0x2a2e1c).with_roughness(1.0),
        StandardMaterial::hex(0x3a3422).with_roughness(1.0),
        StandardMaterial::hex(0x262a1e).with_roughness(1.0),
    ];
    let bark =
        StandardMaterial::preset(engine::render::MaterialPreset::Bark).with_triplanar_world();
    let d = b - a;
    let len = d.length().max(0.2);
    let yaw = f64::atan2(-d.z, d.x) as f32;
    let n = ((len / 0.7).ceil() as usize).max(1);
    for k in 0..n {
        let t = (k as f64 + 0.5) / n as f64;
        let j = ((k * 37 + name.len() * 11) % 17) as f64 / 17.0;
        let at = a + d * t;
        necro_part(
            world,
            &format!("{name} brush {k}"),
            at + DVec3::Y * (0.55 + 0.12 * j),
            Quat::from_rotation_y(yaw + j as f32),
            Vec3::new(1.0, 1.25 + 0.3 * j as f32, 0.75),
            Shape::Sphere {
                radius: (0.5 + 0.12 * j) as f32,
                segments: 0,
            },
            brush[k % brush.len()],
        );
        if k % 2 == 0 {
            let lean = DVec3::new((j - 0.5) * 0.5, 1.0, (0.5 - j) * 0.4);
            sa_rod(
                world,
                &format!("{name} stem {k}"),
                at + DVec3::Y * 0.6,
                at + DVec3::Y * 0.6 + lean * (0.9 + 0.5 * j),
                0.012,
                bark,
            );
        }
    }
}

/// The meadow, its hedges and the fold (SHOT-ONLY), and Cobb Marsh's acre beyond the gap.
fn cm_props_base(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Cm mead hedge west 0 brush 0").is_some() {
        return;
    }
    let (x0, x1) = CM_MEAD_X;
    let (z0, z1) = CM_MEAD_Z;
    // Clear the meadow tiles' trees off the meadow and the fold, and the alders' crowns off
    // the cameras' lines (the alders on the bank stay).
    ch_clear_trees(world, (x0 - 10.0, CM_FOLD_X.1), (z0 + 0.5, z1), 1.0);
    let w = |z: f64| DVec3::new(x0, 0.0, z);
    let e = |z: f64| DVec3::new(x1, 0.0, z);
    cm_hedge(world, "Cm mead hedge west 0", w(z0), w(CM_GAP_Z.0));
    cm_hedge(world, "Cm mead hedge west 1", w(CM_GAP_Z.1), w(z1));
    cm_hedge(
        world,
        "Cm mead hedge south",
        DVec3::new(x0, 0.0, z1),
        DVec3::new(x1, 0.0, z1),
    );
    cm_hedge(world, "Cm mead hedge east 0", e(z0), e(CM_GATE_Z.0));
    cm_hedge(world, "Cm mead hedge east 1", e(CM_GATE_Z.1), e(z1));
    // The meadow's gate toward the fold: a hurdle swung open against the hedge.
    cm_hurdle(
        world,
        "Cm mead gate",
        e(CM_GATE_Z.1) + DVec3::new(0.2, 0.0, 0.0),
        e(CM_GATE_Z.1) + DVec3::new(1.9, 0.0, 0.35),
        1.0,
    );
    // The gap's stumps: the rotted hurdle's stakes, one leaning, the broken rods in the grass.
    let rot = StandardMaterial::hex(0x4a3c2a).with_roughness(1.0);
    for (k, (z, lean)) in [(CM_GAP_Z.0 + 0.3, 0.0), (CM_GAP_Z.1 - 0.4, 0.5)]
        .into_iter()
        .enumerate()
    {
        sa_rod(
            world,
            &format!("Cm gap stump {k}"),
            w(z),
            w(z) + DVec3::new(lean * 0.4, 0.75, 0.0),
            0.03,
            rot,
        );
    }
    for k in 0..4 {
        let z = CM_GAP_Z.0 + 0.5 + 0.5 * k as f64;
        sa_rod(
            world,
            &format!("Cm gap rod {k}"),
            w(z) + DVec3::new(0.6 + 0.2 * k as f64, 0.03, -0.2),
            w(z) + DVec3::new(-0.4 + 0.1 * k as f64, 0.03, 0.4),
            0.015,
            rot,
        );
    }
    // Cobb Marsh's acre west of the hedge: ploughed in ridges running east and west.
    let soil = StandardMaterial::preset(MaterialPreset::ForestSoil).with_triplanar_world();
    bd_ground(
        world,
        "Cm acre",
        CM_ACRE_X,
        (z0 + 0.6, z1 - 0.6),
        0.035,
        soil,
    );
    for k in 0..8 {
        let z = z0 + 1.4 + 1.7 * k as f64;
        necro_part(
            world,
            &format!("Cm acre ridge {k}"),
            DVec3::new((CM_ACRE_X.0 + CM_ACRE_X.1) * 0.5, 0.06, z),
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            Vec3::new(0.35, 1.0, 1.0),
            Shape::Capsule {
                radius: 0.42,
                height: (CM_ACRE_X.1 - CM_ACRE_X.0 - 0.9) as f32,
                segments: 0,
            },
            soil,
        );
    }
    // The fold: hurdles round the pen, the gate on the west.
    let (fx0, fx1) = CM_FOLD_X;
    let (fz0, fz1) = CM_FOLD_Z;
    let mut runs: Vec<(DVec3, DVec3)> = Vec::new();
    let mut run = |a: DVec3, b: DVec3| {
        let n = ((a.distance(b) / 1.8).round() as usize).max(1);
        for k in 0..n {
            let t0 = k as f64 / n as f64;
            let t1 = (k + 1) as f64 / n as f64;
            runs.push((a.lerp(b, t0), a.lerp(b, t1)));
        }
    };
    let p = |x: f64, z: f64| DVec3::new(x, 0.0, z);
    run(p(fx0, fz0), p(fx1, fz0));
    run(p(fx1, fz0), p(fx1, fz1));
    run(p(fx1, fz1), p(fx0, fz1));
    run(p(fx0, fz1), p(fx0, CM_FOLD_GATE_Z.1));
    run(p(fx0, CM_FOLD_GATE_Z.0), p(fx0, fz0));
    for (k, (a, b)) in runs.into_iter().enumerate() {
        cm_hurdle(world, &format!("Cm fold hurdle {k}"), a, b, 1.0);
    }
    cm_hurdle(
        world,
        "Cm fold gate",
        p(fx0, CM_FOLD_GATE_Z.0),
        p(fx0, CM_FOLD_GATE_Z.1),
        1.0,
    );
    // The lean-to along the east side: hurdles stood up as a back wall, posts at the front,
    // thatch sloping down to the back.
    let thatch = StandardMaterial::hex(0x6e5c3a).with_roughness(1.0);
    let post = StandardMaterial::hex(0x4a3a28).with_roughness(0.9);
    for (k, z) in [fz0 + 0.3, CM_FOLD.z, fz1 - 0.3].into_iter().enumerate() {
        sa_rod(
            world,
            &format!("Cm fold lean-to post {k}"),
            p(fx1 - 1.5, z),
            p(fx1 - 1.5, z) + DVec3::Y * 1.86,
            0.05,
            post,
        );
    }
    necro_part(
        world,
        "Cm fold lean-to thatch",
        DVec3::new(fx1 - 0.72, 1.55, CM_FOLD.z),
        Quat::from_rotation_z(-0.42),
        Vec3::ONE,
        mc_cube(1.85, 0.16, fz1 - fz0 - 0.2),
        thatch,
    );
    // Straw on the floor under the lean-to.
    necro_part(
        world,
        "Cm fold straw",
        DVec3::new(fx1 - 0.8, 0.045, CM_FOLD.z),
        Quat::IDENTITY,
        Vec3::ONE,
        mc_cube(1.5, 0.05, fz1 - fz0 - 0.6),
        StandardMaterial::hex(0x9a8450).with_roughness(1.0),
    );
    // The lantern's stake inside the gate.
    sa_rod(
        world,
        "Cm fold lantern stake",
        CM_LANTERN,
        CM_LANTERN + DVec3::Y * 1.25,
        0.03,
        post,
    );
}

/// The lantern (SHOT-ONLY): on its stake in the fold, or in a hand at `at`; `lit` at night.
fn cm_lantern(world: &mut World, at: Option<DVec3>, lit: bool) {
    arms_despawn(world, "Cm lantern");
    let at = at.unwrap_or(CM_LANTERN + DVec3::new(0.0, 1.18, 0.0));
    let horn = StandardMaterial::hex(0xd8b878)
        .with_emissive([1.0, 0.72, 0.36], if lit { 14.0 } else { 0.0 });
    let iron = StandardMaterial::hex(0x2a2826)
        .with_metallic(0.6)
        .with_roughness(0.6);
    necro_part(
        world,
        "Cm lantern body",
        at,
        Quat::IDENTITY,
        Vec3::ONE,
        mc_cube(0.14, 0.2, 0.14),
        horn,
    );
    necro_part(
        world,
        "Cm lantern cap",
        at + DVec3::Y * 0.13,
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cone {
            radius: 0.1,
            height: 0.08,
            segments: 0,
        },
        iron,
    );
    sa_rod(
        world,
        "Cm lantern ring",
        at + DVec3::Y * 0.17,
        at + DVec3::Y * 0.24,
        0.008,
        iron,
    );
    if lit {
        world.spawn((
            Name::new("Cm lantern light"),
            Transform::from_translation(at + DVec3::Y * 0.02),
            engine::render::PointLight {
                color: [1.0, 0.7, 0.38],
                intensity_lm: 900.0,
                range: 12.0,
                radius: 0.08,
            },
        ));
    }
}

/// The plough light and the houses' candles (SHOT-ONLY): the plough light on the shrine's
/// ledge; each house's candle in hand, lit (blessed) or not yet.
fn cm_candles(world: &mut World, folk: &[(&str, DVec3)], lit: bool, plough: bool) {
    arms_despawn(world, "Cm candle");
    let wax = StandardMaterial::hex(0xe8dcb8).with_roughness(0.6);
    let flame = StandardMaterial::hex(0xffc860).with_emissive([1.0, 0.75, 0.35], 16.0);
    let put = |world: &mut World, name: &str, base: DVec3, h: f64, r: f64| {
        necro_part(
            world,
            &format!("{name} wax"),
            base + DVec3::Y * (h * 0.5),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::Cylinder {
                radius: r as f32,
                height: h as f32,
                segments: 0,
            },
            wax,
        );
        if lit {
            necro_part(
                world,
                &format!("{name} flame"),
                base + DVec3::Y * (h + 0.035),
                Quat::IDENTITY,
                Vec3::new(1.0, 1.6, 1.0),
                Shape::Sphere {
                    radius: (r * 0.9) as f32,
                    segments: 0,
                },
                flame,
            );
        }
    };
    if plough {
        put(
            world,
            "Cm candle plough",
            SA_SHRINE + DVec3::new(0.0, 0.46, -0.42),
            0.34,
            0.04,
        );
        if lit {
            world.spawn((
                Name::new("Cm candle plough light"),
                Transform::from_translation(SA_SHRINE + DVec3::new(0.0, 0.95, -0.55)),
                engine::render::PointLight {
                    color: [1.0, 0.72, 0.4],
                    intensity_lm: 160.0,
                    range: 4.0,
                    radius: 0.05,
                },
            ));
        }
    }
    for (who, _) in folk {
        if *who == CM_KEEPER {
            continue;
        }
        let Some((feet, rot)) = mc_body(world, who) else {
            continue;
        };
        let hand = feet + (rot * Vec3::new(0.08, 0.84, -0.36)).as_dvec3();
        put(world, &format!("Cm candle {who}"), hand, 0.3, 0.03);
    }
}

/// Candlemas's beasts (SHOT-ONLY): NPC AI's sheep and horse, made tame and kept where each
/// moment puts them, parked far off when not wanted. `Cm ewe 0`-`8` the lord's ewes (0 the
/// one whose lamb was born dead), `Cm lamb 0`-`2` their lambs, `Cm lamb 3` the twin,
/// `Cm gerda ewe` Gerda Lowe's ewe in lamb, `Cm horse` Ostrow's.
const CM_EWES: usize = 9;
const CM_LAMBS: usize = 4;

fn cm_park(k: usize) -> DVec3 {
    DVec3::new(200.0 + 3.0 * k as f64, 0.0, 250.0)
}

fn cm_beast(world: &mut World, name: &str, species: &str, young: bool, k: usize) -> Option<Entity> {
    if let Some(e) = named_entity(world, name) {
        return Some(e);
    }
    let park = cm_park(k);
    call_api(
        world,
        "npc.spawn_animal",
        json!({"species": species, "position": [park.x, 0.0, park.z], "male": false,
               "young": young, "range": 0.3, "name": name}),
    )
    .ok()?;
    named_entity(world, name)
}

/// Every beast in its place for a moment (the rest parked): `put` by name, where and toward
/// what.
fn cm_beasts(world: &mut World, put: &[(&str, DVec3, DVec3)]) {
    let mut held = Vec::new();
    let mut all: Vec<(String, &str, bool)> = Vec::new();
    for k in 0..CM_EWES {
        all.push((format!("Cm ewe {k}"), "sheep", false));
    }
    for k in 0..CM_LAMBS {
        all.push((format!("Cm lamb {k}"), "sheep", true));
    }
    all.push(("Cm gerda ewe".into(), "sheep", false));
    all.push(("Cm horse".into(), "horse", false));
    for (k, (name, species, young)) in all.iter().enumerate() {
        let want = put.iter().find(|(n, _, _)| n == name);
        if want.is_none() && named_entity(world, name).is_none() {
            continue;
        }
        let Some(e) = cm_beast(world, name, species, *young, k) else {
            continue;
        };
        let (at, face) = want.map_or((cm_park(k), cm_park(k) + DVec3::X), |(_, a, f)| (*a, *f));
        let d = DVec3::new(face.x - at.x, 0.0, face.z - at.z);
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation = DVec3::new(at.x, 0.0, at.z);
            t.rotation = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
        }
        if let Some(mut a) = world.get_mut::<engine_npc::wildlife::Animal>(e) {
            a.home = Some(DVec3::new(at.x, 0.0, at.z));
            a.range = 0.3;
            a.skittishness = 0.0;
        }
        if want.is_some() {
            held.push((e, at, face));
        }
    }
    world.insert_resource(CmBeastsHeld(held));
}

/// The beasts a moment wants in frame, where and facing which way. NPC AI walks a beast about
/// its home and turns it as it grazes; held here every frame, grazing on the spot.
#[derive(Resource, Default)]
struct CmBeastsHeld(Vec<(Entity, DVec3, DVec3)>);

fn cm_hold_beasts(world: &mut World) {
    let Some(held) = world.get_resource::<CmBeastsHeld>().map(|h| h.0.clone()) else {
        return;
    };
    for (e, at, face) in held {
        let d = DVec3::new(face.x - at.x, 0.0, face.z - at.z);
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation = DVec3::new(at.x, 0.0, at.z);
            t.rotation = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
        }
        if let Some(mut m) = world.get_mut::<engine_npc::wildlife::AnimalMind>(e)
            && m.state != engine_npc::wildlife::AnimalState::Dead
        {
            m.state = engine_npc::wildlife::AnimalState::Graze;
        }
    }
}

/// The ewe that died lambing and the lamb born dead (SHOT-ONLY): two more of NPC AI's sheep,
/// killed where they lie in the fold (or parked once the fell's off and they're buried).
fn cm_dead(world: &mut World, show: bool) {
    let spots = [
        ("Cm ewe dead", false, DVec3::new(52.0, 0.0, 66.55), 1.9),
        ("Cm lamb dead", true, DVec3::new(53.0, 0.0, 64.35), 0.7),
    ];
    for (k, (name, young, at, yaw)) in spots.into_iter().enumerate() {
        if named_entity(world, name).is_none() {
            if !show || case_before(world) {
                continue;
            }
            let id = call_api(
                world,
                "npc.spawn_animal",
                json!({"species": "sheep", "position": [at.x, 0.0, at.z], "male": false,
                       "young": young, "range": 0.3, "name": name}),
            )
            .ok()
            .and_then(|v| v["id"].as_u64());
            if let Some(id) = id {
                // No wound: NPC AI has no "illness"; cold kills without one.
                let _ = call_api(world, "npc.kill", json!({"id": id, "cause": "cold"}));
            }
        }
        if let Some(e) = named_entity(world, name)
            && let Some(mut t) = world.get_mut::<Transform>(e)
        {
            t.translation = if show { at } else { cm_park(40 + k) };
            t.rotation = Quat::from_rotation_y(yaw);
        }
    }
}

/// The dead ewe's fell (SHOT-ONLY) hung over the fold's hurdle by the gate, for the count.
fn cm_fell(world: &mut World, show: bool) {
    arms_despawn(world, "Cm fell");
    if !show {
        return;
    }
    // A fleece draped wool out over the top rail: a shag of small wool locks, each a little
    // off its neighbours in place, size and shade, along the rail and down each side to a
    // ragged edge, the legs' skin hanging at the corners. Big even lumps read as eggs.
    let shades = [0x6e6350u32, 0x7a6e58, 0x635843, 0x857862];
    let leg = StandardMaterial::hex(0x5e4f3c).with_roughness(1.0);
    let x = CM_FOLD_X.0;
    let z = 63.35;
    // A small fixed hash for the jitter: the same fell every render.
    let jit = |k: u32| {
        let h = k.wrapping_mul(2_654_435_761).rotate_left(13) ^ 0x9e37_79b9;
        (h.wrapping_mul(2_246_822_519) >> 8) as f64 / (1u32 << 24) as f64
    };
    let mut n = 0u32;
    let mut lock = |world: &mut World, at: DVec3, r: f32, flat: f32| {
        n += 1;
        let wool =
            StandardMaterial::hex(shades[(jit(n * 7) * 4.0) as usize % 4]).with_roughness(1.0);
        necro_part(
            world,
            &format!("Cm fell lock {n}"),
            at,
            Quat::from_rotation_z(((jit(n * 11) - 0.5) * 0.8) as f32),
            Vec3::new(flat, 0.8 + jit(n * 13) as f32 * 0.4, 1.0),
            Shape::Sphere {
                radius: r,
                segments: 0,
            },
            wool,
        );
    };
    for c in 0..9 {
        let dz = -0.34 + c as f64 * 0.085;
        let at = DVec3::new(x + (jit(900 + c) - 0.5) * 0.04, 1.02, z + dz);
        lock(world, at, 0.075, 1.0);
        for side in [-1.0f64, 1.0] {
            // A ragged edge: each column of locks hangs a little further or shorter.
            let rows = 5 + (jit(950 + c + (side > 0.0) as u32 * 40) * 2.5) as u32;
            for r in 0..rows {
                let k = c * 100 + r * 10 + (side > 0.0) as u32;
                let y = 0.95 - r as f64 * 0.075 + (jit(k) - 0.5) * 0.03;
                let splay = (1.0 - y) * 0.3;
                let at = DVec3::new(
                    x + side * (0.06 + splay + jit(k + 3) * 0.02),
                    y,
                    z + dz + (jit(k + 5) - 0.5) * 0.05,
                );
                lock(world, at, 0.055 + jit(k + 7) as f32 * 0.03, 0.55);
            }
        }
    }
    for (k, side) in [-1.0f64, 1.0].into_iter().enumerate() {
        for (m, dz) in [-0.36f64, 0.36].into_iter().enumerate() {
            necro_part(
                world,
                &format!("Cm fell leg {k}{m}"),
                DVec3::new(x + side * 0.2, 0.47, z + dz),
                Quat::from_rotation_x((dz * 0.4) as f32),
                Vec3::ONE,
                mc_cube(0.035, 0.18, 0.05),
                leg,
            );
        }
    }
}

/// The gap stopped (SHOT-ONLY): three new hurdles across it, lashed to stakes.
fn cm_gap_stopped(world: &mut World, stopped: bool) {
    arms_despawn(world, "Cm gap hurdle");
    if !stopped {
        return;
    }
    let x = CM_MEAD_X.0;
    let (z0, z1) = CM_GAP_Z;
    let n = 2;
    for k in 0..n {
        let a = z0 + (z1 - z0) * k as f64 / n as f64;
        let b = z0 + (z1 - z0) * (k + 1) as f64 / n as f64;
        cm_hurdle(
            world,
            &format!("Cm gap hurdle {k}"),
            DVec3::new(x, 0.0, a - 0.1),
            DVec3::new(x, 0.0, b + 0.1),
            1.05,
        );
    }
}

/// Where Candlemas stands at a moment (SHOT-ONLY: the walks between skipped).
struct CmSpot {
    folk: &'static [(&'static str, DVec3)],
    face: DVec3,
    turned: &'static [(&'static str, DVec3)],
    /// Out of doors in February: hats on.
    hats: bool,
    /// Who holds what (see [`cm_carry`]).
    carry: &'static [(&'static str, &'static str)],
    /// The beasts by name, where and toward what (the rest parked).
    beasts: &'static [(&'static str, DVec3, DVec3)],
    /// The candles: 0 none, 1 in hand and lit, the plough light on the shrine.
    candles: u8,
    /// The gap stopped with new hurdles.
    stopped: bool,
    /// The lantern: 0 on its stake unlit, 1 on its stake lit, 2 lit in the player's hand.
    lantern: u8,
    /// The dead ewe and the dead lamb in the fold; the dead ewe's fell on the hurdle.
    dead: bool,
    fell: bool,
    me: DVec3,
    me_face: DVec3,
}

/// Two days before: the hayward under the court oak, the player before them.
const CM_HAYWARD_ASKS: DVec3 = DVec3::new(31.5, 0.0, 13.4);
const CM_AT_ASKS: DVec3 = DVec3::new(29.4, 0.6, 14.8);

/// Eight on Candlemas: the houses either side of the shrine's front on the green, each with
/// a candle, the keeper at the altar's corner, the plough light on the ledge between them; the
/// player behind the view.
const CM_CANDLE_FOLK: &[(&str, DVec3)] = &[
    ("Mother Agnet", DVec3::new(9.45, 0.0, 16.95)),
    ("Cobb Marsh", DVec3::new(5.7, 0.0, 17.1)),
    ("Orm Saddler", DVec3::new(5.45, 0.0, 16.0)),
    ("Wenna Kell", DVec3::new(6.25, 0.0, 14.95)),
    ("Gerda Lowe", DVec3::new(7.35, 0.0, 14.3)),
    ("Garr Holm", DVec3::new(10.7, 0.0, 14.55)),
    ("Corin Wainer", DVec3::new(11.5, 0.0, 15.9)),
    ("Lark Marsh", DVec3::new(10.45, 0.0, 17.0)),
];

const CM_AT_CANDLES: CmSpot = CmSpot {
    folk: CM_CANDLE_FOLK,
    face: DVec3::new(8.4, 0.0, 17.2),
    turned: &[("Mother Agnet", DVec3::new(8.5, 0.0, 14.0))],
    hats: true,
    carry: &[],
    beasts: &[],
    candles: 1,
    stopped: false,
    lantern: 0,
    dead: false,
    fell: false,
    me: DVec3::new(8.6, 0.6, 9.4),
    me_face: DVec3::new(8.4, 0.6, 17.2),
};

/// The hayward turned to the houses for the half-your-hay saying.
const CM_AT_HALF_HAY: CmSpot = CmSpot {
    turned: &[
        ("Mother Agnet", DVec3::new(8.5, 0.0, 14.0)),
        ("Lark Marsh", DVec3::new(7.4, 0.0, 14.6)),
    ],
    ..CM_AT_CANDLES
};

/// Ten, the meadow: the hayward with a stick, the reeve by them, Ostrow beside the horse still
/// grazing, Gerda Lowe beside their ewe in lamb; the player off the view's right.
const CM_MEAD_FOLK: &[(&str, DVec3)] = &[
    ("Lark Marsh", DVec3::new(30.9, 0.0, 64.9)),
    ("Corin Wainer", DVec3::new(30.2, 0.0, 63.6)),
    ("Ostrow", DVec3::new(33.4, 0.0, 66.9)),
    ("Gerda Lowe", DVec3::new(29.4, 0.0, 67.4)),
];
const CM_HORSE_AT: (DVec3, DVec3) = (DVec3::new(34.2, 0.0, 69.6), DVec3::new(35.7, 0.0, 71.2));
const CM_HORSE_OFF: (DVec3, DVec3) = (DVec3::new(33.4, 0.0, 72.2), DVec3::new(36.6, 0.0, 72.2));
const CM_GERDA_EWE_AT: (DVec3, DVec3) = (DVec3::new(30.1, 0.0, 68.3), DVec3::new(32.2, 0.0, 70.0));

const CM_AT_MEAD: CmSpot = CmSpot {
    folk: CM_MEAD_FOLK,
    face: DVec3::new(31.5, 0.0, 66.0),
    turned: &[
        ("Lark Marsh", DVec3::new(33.4, 0.0, 66.9)),
        ("Corin Wainer", DVec3::new(33.4, 0.0, 66.9)),
        ("Ostrow", DVec3::new(30.9, 0.0, 64.9)),
        ("Gerda Lowe", DVec3::new(30.1, 0.0, 68.3)),
    ],
    hats: true,
    carry: &[("Lark Marsh", "stick")],
    beasts: &[
        ("Cm horse", CM_HORSE_AT.0, CM_HORSE_AT.1),
        ("Cm gerda ewe", CM_GERDA_EWE_AT.0, CM_GERDA_EWE_AT.1),
    ],
    candles: 0,
    stopped: false,
    lantern: 0,
    dead: false,
    fell: false,
    me: DVec3::new(38.6, 0.6, 60.2),
    me_face: DVec3::new(33.4, 0.6, 66.9),
};

/// The horse driven off toward the gate, Ostrow turned after it; the hayward and the reeve
/// turned to Gerda Lowe and the ewe.
const CM_AT_DRIVEN: CmSpot = CmSpot {
    turned: &[
        ("Lark Marsh", DVec3::new(29.4, 0.0, 67.4)),
        ("Corin Wainer", DVec3::new(29.4, 0.0, 67.4)),
        ("Ostrow", DVec3::new(36.4, 0.0, 61.6)),
        ("Gerda Lowe", DVec3::new(30.9, 0.0, 64.9)),
    ],
    beasts: &[
        ("Cm horse", CM_HORSE_OFF.0, CM_HORSE_OFF.1),
        ("Cm gerda ewe", CM_GERDA_EWE_AT.0, CM_GERDA_EWE_AT.1),
    ],
    ..CM_AT_MEAD
};

/// Gerda Lowe with the truss of hay in their arms, the ewe at it.
const CM_AT_TRUSS: CmSpot = CmSpot {
    carry: &[("Lark Marsh", "stick"), ("Gerda Lowe", "truss")],
    turned: &[
        ("Lark Marsh", DVec3::new(29.4, 0.0, 67.4)),
        ("Corin Wainer", DVec3::new(29.4, 0.0, 67.4)),
        ("Ostrow", CM_HORSE_OFF.0),
        ("Gerda Lowe", DVec3::new(32.0, 0.0, 66.0)),
    ],
    beasts: &[
        ("Cm horse", CM_HORSE_OFF.0, CM_HORSE_OFF.1),
        (
            "Cm gerda ewe",
            DVec3::new(29.95, 0.0, 67.85),
            DVec3::new(29.4, 0.0, 67.4),
        ),
    ],
    ..CM_AT_MEAD
};

/// One, the gap: the hayward and Cobb Marsh either side of it in the meadow, the player
/// behind them; the rotted stakes, Cobb's ploughed acre beyond.
const CM_GAP_FOLK: &[(&str, DVec3)] = &[
    ("Lark Marsh", DVec3::new(21.55, 0.0, 64.45)),
    ("Cobb Marsh", DVec3::new(21.45, 0.0, 68.55)),
];

const CM_AT_GAP: CmSpot = CmSpot {
    folk: CM_GAP_FOLK,
    face: DVec3::new(20.0, 0.0, 66.5),
    turned: &[],
    hats: true,
    carry: &[("Lark Marsh", "stick")],
    beasts: &[],
    candles: 0,
    stopped: false,
    lantern: 0,
    dead: false,
    fell: false,
    me: DVec3::new(23.2, 0.6, 67.6),
    me_face: DVec3::new(20.0, 0.6, 66.5),
};

/// The gap stopped: new hurdles across it, Cobb Marsh turned to the player.
const CM_AT_STOPPED: CmSpot = CmSpot {
    turned: &[("Cobb Marsh", DVec3::new(23.2, 0.0, 67.6))],
    stopped: true,
    me: DVec3::new(21.25, 0.6, 66.6),
    me_face: DVec3::new(20.0, 0.6, 66.6),
    ..CM_AT_GAP
};

/// Eight at night, the fold: the shepherd by the ewe whose lamb was born dead, the dead ewe
/// and her twin under the lean-to's edge, the flock under the thatch, the lantern on its
/// stake; the player inside the gate.
const CM_FOLD_FOLK: &[(&str, DVec3)] = &[("Joss Arn", DVec3::new(51.35, 0.0, 65.3))];
const CM_FLOCK: [(&str, DVec3, DVec3); 11] = [
    (
        "Cm ewe 0",
        DVec3::new(52.55, 0.0, 64.15),
        DVec3::new(53.6, 0.0, 64.6),
    ),
    (
        "Cm ewe 1",
        DVec3::new(54.1, 0.0, 63.3),
        DVec3::new(53.0, 0.0, 63.0),
    ),
    (
        "Cm ewe 2",
        DVec3::new(54.3, 0.0, 64.6),
        DVec3::new(53.2, 0.0, 65.0),
    ),
    (
        "Cm ewe 3",
        DVec3::new(54.0, 0.0, 66.0),
        DVec3::new(52.8, 0.0, 65.8),
    ),
    (
        "Cm ewe 4",
        DVec3::new(54.4, 0.0, 67.0),
        DVec3::new(53.2, 0.0, 67.0),
    ),
    (
        "Cm ewe 5",
        DVec3::new(53.3, 0.0, 62.95),
        DVec3::new(52.0, 0.0, 63.5),
    ),
    (
        "Cm ewe 6",
        DVec3::new(50.6, 0.0, 63.9),
        DVec3::new(51.4, 0.0, 63.4),
    ),
    (
        "Cm ewe 7",
        DVec3::new(53.4, 0.0, 66.9),
        DVec3::new(52.6, 0.0, 66.0),
    ),
    (
        "Cm ewe 8",
        DVec3::new(50.9, 0.0, 62.95),
        DVec3::new(51.8, 0.0, 63.4),
    ),
    (
        "Cm lamb 0",
        DVec3::new(53.55, 0.0, 63.75),
        DVec3::new(54.1, 0.0, 63.3),
    ),
    (
        "Cm lamb 1",
        DVec3::new(53.6, 0.0, 66.45),
        DVec3::new(54.0, 0.0, 66.0),
    ),
];
const CM_TWIN_ALONE: (&str, DVec3, DVec3) = (
    "Cm lamb 3",
    DVec3::new(51.4, 0.0, 67.1),
    DVec3::new(52.0, 0.0, 66.55),
);
const CM_TWIN_ON: (&str, DVec3, DVec3) = (
    "Cm lamb 3",
    DVec3::new(52.95, 0.0, 63.95),
    DVec3::new(52.55, 0.0, 64.15),
);

const CM_FOLD_ALONE: [(&str, DVec3, DVec3); 12] = [
    CM_FLOCK[0],
    CM_FLOCK[1],
    CM_FLOCK[2],
    CM_FLOCK[3],
    CM_FLOCK[4],
    CM_FLOCK[5],
    CM_FLOCK[6],
    CM_FLOCK[7],
    CM_FLOCK[8],
    CM_FLOCK[9],
    CM_FLOCK[10],
    CM_TWIN_ALONE,
];
const CM_FOLD_ON: [(&str, DVec3, DVec3); 12] = [
    CM_FLOCK[0],
    CM_FLOCK[1],
    CM_FLOCK[2],
    CM_FLOCK[3],
    CM_FLOCK[4],
    CM_FLOCK[5],
    CM_FLOCK[6],
    CM_FLOCK[7],
    CM_FLOCK[8],
    CM_FLOCK[9],
    CM_FLOCK[10],
    CM_TWIN_ON,
];

const CM_AT_FOLD: CmSpot = CmSpot {
    folk: CM_FOLD_FOLK,
    face: DVec3::new(52.0, 0.0, 66.55),
    turned: &[],
    hats: true,
    carry: &[("Joss Arn", "crook")],
    beasts: &CM_FOLD_ALONE,
    candles: 0,
    stopped: false,
    lantern: 1,
    dead: true,
    fell: false,
    me: DVec3::new(49.6, 0.6, 65.9),
    me_face: DVec3::new(51.8, 0.6, 65.6),
};

/// The twin set on: the player holding the lantern over it, the shepherd by the ewe.
const CM_AT_LANTERN: CmSpot = CmSpot {
    turned: &[("Joss Arn", DVec3::new(52.55, 0.0, 64.15))],
    beasts: &CM_FOLD_ON,
    lantern: 2,
    me: DVec3::new(53.55, 0.6, 65.25),
    me_face: DVec3::new(52.7, 0.6, 64.1),
    ..CM_AT_FOLD
};

/// First light, the count: the reeve at the fold's gate with the tally, the shepherd inside
/// by the fell on the hurdle, the hayward; the flock and its lambs, the twin on its ewe.
const CM_COUNT_FOLK: &[(&str, DVec3)] = &[
    ("Corin Wainer", DVec3::new(48.05, 0.0, 64.6)),
    ("Joss Arn", DVec3::new(49.9, 0.0, 65.3)),
    ("Lark Marsh", DVec3::new(47.75, 0.0, 66.55)),
];

const CM_AT_COUNT: CmSpot = CmSpot {
    folk: CM_COUNT_FOLK,
    face: DVec3::new(51.5, 0.0, 65.0),
    turned: &[
        ("Joss Arn", DVec3::new(48.05, 0.0, 64.6)),
        ("Lark Marsh", DVec3::new(49.9, 0.0, 65.3)),
    ],
    hats: true,
    carry: &[("Corin Wainer", "stock"), ("Joss Arn", "crook")],
    beasts: &CM_FOLD_ON,
    candles: 0,
    stopped: false,
    lantern: 0,
    dead: false,
    fell: true,
    me: DVec3::new(46.6, 0.6, 65.55),
    me_face: DVec3::new(48.05, 0.6, 64.6),
};

/// Candlemas's stations: the spot, the day and the hour of the jump.
const CM_STATIONS: [(&CmSpot, u64, f64); 5] = [
    (&CM_AT_CANDLES, CM_DAY, 8.02),
    (&CM_AT_MEAD, CM_DAY, 10.02),
    (&CM_AT_GAP, CM_DAY, 13.02),
    (&CM_AT_FOLD, CM_DAY, 20.02),
    (&CM_AT_COUNT, CM_DAY + 1, 7.02),
];

fn cm_api(world: &mut World, args: Value) -> Value {
    call_api(world, "story.candlemas", args).unwrap_or(Value::Null)
}

fn cm_quiet(world: &mut World, quiet: bool) {
    cm_api(world, json!({"act": "quiet", "quiet": quiet}));
}

/// Candlemas's words not yet said held back (or let go), to be caught one at a time.
fn cm_hold_words(world: &mut World, hold: bool) {
    cm_api(world, json!({"act": "hold", "hold": hold}));
}

fn cm_file(world: &mut World) -> &'static str {
    if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        "dialogue/shared/candlemas.yarn"
    }
}

/// What the folk at `spot` hold (SHOT-ONLY): hats out of doors; `crook` the shepherd's and
/// `stock` the reeve's tally (see [`mc_carry`]); `stick` the hayward's long stick; `truss` a
/// truss of hay in the arms.
fn cm_carry(world: &mut World, spot: &CmSpot) {
    let mut hats: Vec<(&str, String)> = Vec::new();
    for (who, _) in spot.folk {
        let mut what = String::new();
        if spot.hats {
            what.push_str("hat");
        }
        for (w, c) in spot.carry {
            if w == who && matches!(*c, "crook" | "stock") {
                what.push(' ');
                what.push_str(c);
            }
        }
        if !what.trim().is_empty() {
            hats.push((who, what.trim().to_string()));
        }
    }
    mc_carry(world, &hats);
    arms_despawn(world, "Cm hand");
    let haft = StandardMaterial::hex(0x5a4630).with_roughness(0.85);
    let hay = StandardMaterial::hex(0xa89058).with_roughness(1.0);
    let band = StandardMaterial::hex(0x6a5634).with_roughness(1.0);
    for (who, what) in spot.carry {
        let Some((feet, rot)) = mc_body(world, who) else {
            continue;
        };
        let w = |v: Vec3| feet + (rot * v).as_dvec3();
        let name = format!("Cm hand {who} {what}");
        match *what {
            "stick" => {
                sa_rod(
                    world,
                    &name,
                    w(Vec3::new(0.36, 0.02, -0.32)),
                    w(Vec3::new(0.34, 1.5, -0.2)),
                    0.016,
                    haft,
                );
            }
            "truss" => {
                necro_part(
                    world,
                    &name,
                    w(Vec3::new(0.0, 0.78, -0.42)),
                    rot,
                    Vec3::ONE,
                    mc_cube(0.62, 0.34, 0.34),
                    hay,
                );
                for (k, x) in [-0.18f32, 0.18].into_iter().enumerate() {
                    necro_part(
                        world,
                        &format!("{name} band {k}"),
                        w(Vec3::new(x, 0.78, -0.42)),
                        rot,
                        Vec3::ONE,
                        mc_cube(0.04, 0.36, 0.36),
                        band,
                    );
                }
            }
            _ => {}
        }
    }
}

/// Everyone and everything where `spot` has them; before this round nobody and nothing.
fn cm_put(world: &mut World, spot: &CmSpot) -> bool {
    fence_put_player(world, spot.me, spot.me_face);
    if case_before(world) {
        necro_park(world, &[]);
        mc_court(world, 0, (0, 0));
        mc_stalls(world, false);
        mc_carry(world, &[]);
        return true;
    }
    mc_court(world, 0, (0, 0));
    mc_stalls(world, false);
    let keep: Vec<&str> = spot.folk.iter().map(|(n, _)| *n).collect();
    necro_park(world, &keep);
    for (who, at) in spot.folk {
        let face = spot
            .turned
            .iter()
            .find(|(n, _)| n == who)
            .map_or(spot.face, |(_, f)| *f);
        stranger_put(world, who, *at, face);
        mc_hold(world, who, *at, face);
    }
    cm_carry(world, spot);
    cm_beasts(world, spot.beasts);
    cm_dead(world, spot.dead);
    cm_fell(world, spot.fell);
    cm_gap_stopped(world, spot.stopped);
    if spot.candles > 0 {
        cm_candles(world, spot.folk, true, true);
    } else {
        arms_despawn(world, "Cm candle");
    }
    let hand = (spot.lantern == 2).then(|| {
        let d = (spot.me_face - spot.me).normalize_or_zero();
        spot.me + d * 0.45 + DVec3::new(0.0, 0.2, 0.0)
    });
    cm_lantern(world, hand, spot.lantern > 0);
    true
}

/// A jump (once per moment) to `hour` of `day`: the story stopped and hushed, Candlemas held
/// till everyone's put, the sky at the hour and the season.
fn cm_jump(world: &mut World, day: u64, hour: f64) {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    cm_quiet(world, true);
    cm_api(world, json!({"act": "hush"}));
    cm_hold_words(world, false);
    purge_pass_until(world, day as f64 * 24.0 + hour);
    cm_sky(world, day, hour);
    stranger_settle(world);
}

/// Two days before (once): the hayward under the oak, the player before them.
fn cm_asking(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        necro_park(world, &[CM_HAYWARD]);
        stranger_put(world, CM_HAYWARD, CM_HAYWARD_ASKS, CM_AT_ASKS);
        offices_keep(world, &[CM_HAYWARD]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    fence_put_player(world, CM_AT_ASKS, CM_HAYWARD_ASKS + DVec3::Y * 0.6);
    let file = cm_file(world);
    fence_talk(world, CM_HAYWARD, file);
    world.resource_mut::<OfficesShot>().with = CM_HAYWARD.into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Station `i`'s hour (once): the jump, everyone put there, and Candlemas let go on to reach
/// it.
fn cm_station(world: &mut World, i: usize) -> bool {
    static AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (spot, day, hour) = CM_STATIONS[i];
    if AT.load(std::sync::atomic::Ordering::SeqCst) <= i {
        AT.store(i + 1, std::sync::atomic::Ordering::SeqCst);
        cm_jump(world, day, hour);
        cm_put(world, spot);
    }
    if !stranger_settled(world) {
        return false;
    }
    cm_put(world, spot);
    cm_quiet(world, false);
    case_show(world, None)
}

/// Everyone at `spot` once a station's reached and its barks begun: Candlemas held unless a
/// talk is still to come.
fn cm_at(world: &mut World, spot: &CmSpot, panel: Option<&'static str>) -> bool {
    let pending = cm_api(world, json!({}))["pending"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if pending.is_empty() {
        cm_quiet(world, true);
    }
    cm_put(world, spot);
    case_show(world, panel)
}

/// Whether a station's talk is open at its options (everyone put at `spot`).
fn cm_talk_open(world: &mut World, spot: &CmSpot) -> bool {
    if !law_options(world) {
        return false;
    }
    offices_hush(world);
    cm_quiet(world, true);
    cm_put(world, spot);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The hayward under the oak from the south-west, at eye height.
fn cm_ask_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.6, 1.85, 17.2), DVec3::new(31.4, 1.0, 13.5))
}

/// The shrine's front from the north: the houses either side with their candles, the keeper
/// at the altar, the plough light on the ledge.
fn cm_candles_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(8.6, 1.85, 11.0), DVec3::new(8.5, 0.8, 16.6))
}

/// From behind the shrine's east side: the hayward turned to the houses with their candles,
/// the keeper by the altar.
fn cm_half_hay_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(12.8, 1.75, 19.0), DVec3::new(8.6, 0.9, 15.6))
}

/// Close on the shrine from among the houses: the plough light on its ledge, the keeper and
/// the hayward beside it.
fn cm_plough_light_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(7.6, 1.45, 15.2), DVec3::new(8.7, 0.85, 17.3))
}

/// The meadow from its north-east corner by the stream: the hayward and the reeve, Ostrow and
/// the horse, Gerda Lowe and the ewe, the south hedge and the woods beyond.
fn cm_mead_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(38.8, 1.8, 62.6), DVec3::new(32.6, 0.95, 67.2))
}

/// Close on Gerda Lowe and the ewe from the meadow's middle.
fn cm_ewe_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(32.0, 1.75, 66.0), DVec3::new(29.4, 0.8, 68.2))
}

/// The gap from inside the meadow, looking west over Cobb Marsh's acre.
fn cm_gap_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(26.0, 1.8, 64.2), DVec3::new(20.0, 0.85, 66.6))
}

/// The fold by lantern light from outside its west hurdles.
fn cm_fold_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(47.2, 2.1, 61.4), DVec3::new(52.0, 0.5, 65.2))
}

/// The dead ewe and her twin from inside the gate's side, the shepherd beyond.
fn cm_dead_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(47.6, 1.8, 67.8), DVec3::new(51.8, 0.4, 66.3))
}

/// The fell on the hurdle from outside the fold at first light, the reeve and the shepherd
/// beyond it.
fn cm_fell_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(46.8, 1.5, 61.2), DVec3::new(49.6, 0.85, 64.4))
}

/// Close over the hurdles on the ewe, the twin and the lantern.
fn cm_twin_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(50.4, 1.75, 61.9), DVec3::new(52.6, 0.45, 64.4))
}

/// The count at the fold's gate at first light, from the north-west.
fn cm_count_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(45.4, 1.85, 61.6), DVec3::new(49.6, 0.9, 65.0))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script candlemas` (`candlemas_before`):
/// round 77, Candlemas, under the court oak, at the shrine on R71's green, on a meadow south of
/// R72's stream and in the lord's lambing fold beside it (SHOT-ONLY), the trees bare. Two days
/// before, the hayward asks the player's help to put the meadow in defence. At eight every
/// house brings a candle to the shrine, the plough light from Round 76's plough pennies among
/// them. At ten the meadow is cried into defence: the player drives Ostrow's horse off and buys
/// Gerda Lowe a truss of hay for their ewe in lamb. At one the player stops the gap in Cobb
/// Marsh's stretch of the hedge with new hurdles. At eight at night in the fold a ewe has died
/// and left a twin, another's lamb was born dead; the player holds the lantern while the
/// shepherd ties the dead lamb's skin on the twin, and the ewe lets it suck. At first light the
/// reeve counts one ewe short; the player was there, and the shepherd keeps their lamb of the
/// year. Before this round nothing is set out and nobody comes.
pub fn cm_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            arms_folk(world, editor);
            offices_folk(world, editor);
            con_folk(world, editor);
            sa_folk(world, editor);
            bd_folk(world, editor);
            hv_folk(world, editor);
            mc_folk(world, editor);
            mt_folk(world, editor);
            ch_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
            curfew_house(world);
            rev_bakery_props(world);
            sa_props_base(world);
            bd_props_base(world);
            hv_props_base(world);
            // Winter: the long field's strips bare, R75's chase standing, every tree bare.
            arms_despawn(world, "Hv land strip");
            mt_props_base(world);
            if !before {
                cm_props_base(world);
            }
            ch_winter(world);
        }
    };
    let go = move |world: &mut World, ed: &mut Editor| {
        // The editor's markers off: a dozen people.
        ed.icons = false;
        let hour = 10.0;
        let day = CM_DAY - 2;
        cm_sky(world, day, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: MT_YEAR0,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
        world.insert_resource(ArmsStandIn(
            json!({"chits": 30, "with": {}, "confiscated": [], "stacks": []}),
        ));
        lodge_light_forge(world);
        let _ = call_api(world, "story.quests", json!({}));
        let c = FAIR_CROSS;
        let p = FAIR_PILLORY;
        for args in [
            json!({"act": "quiet"}),
            json!({"act": "at", "cross": [c.x, c.y, c.z], "pillory": [p.x, p.y, p.z]}),
        ] {
            let _ = call_api(world, "story.fair", args);
        }
        engine_script::stranger::restore(
            world,
            engine_script::stranger::Strangers {
                decided: true,
                stranger: true,
                origin: "lapsed_porter".into(),
                host: "Imke Dunmore".into(),
                how: "third_night".into(),
                since_h: 2.0 * 24.0 + 16.0,
                host_h: 4.0 * 24.0 + 19.0,
                received: true,
                received_h: 5.0 * 24.0 + 12.2,
                ..Default::default()
            },
        );
        // Michaelmas kept (SHOT-ONLY): Corin Wainer taken for reeve, Joss Arn hired as the
        // shepherd at the fair.
        let stations: Vec<String> = ["account", "choose", "fair", "ribbons"]
            .into_iter()
            .map(String::from)
            .collect();
        engine_script::michaelmas::restore(
            world,
            engine_script::michaelmas::Michaelmas {
                asked: true,
                began: true,
                next: stations.len(),
                sent: stations.len(),
                reached: stations.clone(),
                kept: stations,
                account: "found".into(),
                owed: 4,
                vill_paid: true,
                reeve: CM_REEVE.into(),
                chose: "struck".into(),
                hired: vec![CM_SHEPHERD.into()],
                ended: true,
                ..Default::default()
            },
        );
        // Martinmas kept (SHOT-ONLY), as in Round 76's shots: Gerda Lowe given grace till
        // Christmas.
        let stations: Vec<String> = ["mt_gate", "mt_rent", "mt_mart"]
            .into_iter()
            .map(String::from)
            .collect();
        engine_script::martinmas::restore(
            world,
            engine_script::martinmas::Martinmas {
                asked: true,
                began: true,
                next: stations.len(),
                sent: stations.len(),
                home: stations.len(),
                reached: stations.clone(),
                kept: stations,
                stock: 15,
                foil: 15,
                count: "true".into(),
                rings: "pinfold".into(),
                debtor: CM_POOR.into(),
                owed: 4,
                rent: "grace".into(),
                share: "poor".into(),
                ended: true,
                ..Default::default()
            },
        );
        // Christmas kept (SHOT-ONLY), as in Round 76's shots: the plough pennies paid Gerda
        // Lowe's rent, so the pot stayed and the plough light burns at Candlemas.
        let stations: Vec<String> = ["ch_yule", "ch_hens", "ch_dinner", "ch_plough"]
            .into_iter()
            .map(String::from)
            .collect();
        engine_script::christmas::restore(
            world,
            engine_script::christmas::Christmas {
                asked: true,
                began: true,
                next: stations.len(),
                sent: stations.len(),
                home: stations.len(),
                reached: stations.clone(),
                kept: stations,
                yule: "gerda".into(),
                faggot: true,
                hens: 5,
                pennies: 1,
                debtor: CM_POOR.into(),
                owed: 4,
                due: "ploughed".into(),
                cloth: "cloth".into(),
                second: true,
                out: true,
                ploughed: true,
                ended: true,
                ..Default::default()
            },
        );
        for q in [
            "story.stranger",
            "story.bones",
            "story.sick",
            "story.wounds",
            "story.necromancer",
            "story.revenant",
            "story.curfew",
            "story.offices",
            "story.arms",
            "story.shrine_ale",
            "story.constable",
            "story.bounds",
            "story.harvest",
            "story.michaelmas",
            "story.martinmas",
            "story.christmas",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        for q in ["story.revenant", "story.necromancer"] {
            let _ = call_api(world, q, json!({"act": "begin", "day": CM_DAY as i64 + 60}));
        }
        if let Some(mut r) = world.get_resource_mut::<engine_script::revenant::Revenant>() {
            r.confessed_h = (day as f64 - 9.0) * 24.0 + 23.4;
            r.righted_h = -1.0;
        }
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        cm_api(
            world,
            json!({"act": "at", "stations": {
                "cm_candles": at(DVec3::new(8.6, 0.0, 15.6)), "cm_mead": at(CM_MEAD),
                "cm_gap": at(DVec3::new(CM_MEAD_X.0, 0.0, 66.5)), "cm_fold": at(CM_FOLD),
                "cm_count": at(CM_FOLD)}}),
        );
        fence_put_player(world, CM_AT_ASKS, CM_HAYWARD_ASKS + DVec3::Y * 0.6);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(OfficesShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        cm_before_moments()
    } else {
        cm_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(28.6, 1.85, 17.2), DVec3::new(31.4, 1.0, 13.5)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..7200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            cm_hold_beasts(w);
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// A bark caught in the air at `spot` (Candlemas's words held once it's caught).
fn cm_caught(world: &mut World, needle: &str, spot: &CmSpot, panel: Option<&'static str>) -> bool {
    sa_barked(world, needle) && {
        cm_hold_words(world, true);
        cm_at(world, spot, panel)
    }
}

/// The Candlemas shots' moments (round 77).
fn cm_moments() -> Vec<LiveMoment> {
    vec![
        // Two days before: the hayward under the oak.
        mc_moment!("", |w| law_clock(w) > 3.0 && cm_asking(w), cm_ask_view),
        mc_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "About Candlemas", None))
                    || case_since(w) > 25.0
            },
            cm_ask_view
        ),
        mc_moment!(
            "r77_00_about_candlemas",
            |w| case_options(w) || case_since(w) > 60.0,
            cm_ask_view
        ),
        mc_moment!(
            "",
            |w| {
                case_choose(w, "I'll come and help put it in defence.", None)
                    || case_since(w) > 25.0
            },
            cm_ask_view
        ),
        mc_moment!(
            "",
            |w| stranger_said(w, "Bring a stick", 16.0) && case_since(w) > 1.5,
            cm_ask_view
        ),
        // Candlemas, eight: the candles at the shrine.
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && cm_station(w, 0),
            cm_candles_view
        ),
        mc_moment!(
            "",
            |w| cm_caught(
                w,
                "Every house a candle to the shrine",
                &CM_AT_CANDLES,
                None
            ) || case_since(w) > 40.0,
            cm_candles_view
        ),
        mc_moment!(
            "r77_01_every_house_a_candle",
            |w| case_since(w) > 0.6,
            cm_candles_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(w, "And the plough light", &CM_AT_CANDLES, None) || case_since(w) > 40.0
            },
            cm_candles_view
        ),
        mc_moment!(
            "r77_02_the_plough_light",
            |w| case_since(w) > 0.6,
            cm_plough_light_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(
                    w,
                    "half your wood and half your hay",
                    &CM_AT_HALF_HAY,
                    Some("candlemas"),
                ) || case_since(w) > 40.0
            },
            cm_candles_view
        ),
        mc_moment!(
            "r77_03_half_your_hay",
            |w| case_since(w) > 0.6,
            cm_half_hay_view
        ),
        // Ten: the meadow put in defence.
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                case_since(w) > 2.0 && cm_station(w, 1)
            },
            cm_mead_view
        ),
        mc_moment!(
            "",
            |w| cm_caught(w, "the meadow goes into defence", &CM_AT_MEAD, None)
                || case_since(w) > 40.0,
            cm_mead_view
        ),
        mc_moment!("r77_04_into_defence", |w| case_since(w) > 0.6, cm_mead_view),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(w, "My horse grazed it all winter", &CM_AT_MEAD, None)
                    || case_since(w) > 40.0
            },
            cm_mead_view
        ),
        mc_moment!(
            "r77_05_my_horse_grazed_it",
            |w| case_since(w) > 0.6,
            cm_mead_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                (cm_talk_open(w, &CM_AT_MEAD) && cm_at(w, &CM_AT_MEAD, Some("candlemas")))
                    || case_since(w) > 60.0
            },
            cm_mead_view
        ),
        mc_moment!(
            "r77_06_thats_a_big_horse",
            |w| case_options(w) || case_since(w) > 60.0,
            cm_mead_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, true);
                (case_choose(w, "I'll drive it off myself.", Some(true))
                    && cm_at(w, &CM_AT_DRIVEN, None))
                    || case_since(w) > 25.0
            },
            cm_mead_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(w, "You'll be wanting a favour", &CM_AT_DRIVEN, None)
                    || case_since(w) > 25.0
            },
            cm_mead_view
        ),
        mc_moment!(
            "r77_07_a_favour_of_me",
            |w| case_since(w) > 0.6,
            cm_mead_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(w, "Mine stays too.", &CM_AT_DRIVEN, None) || case_since(w) > 25.0
            },
            cm_ewe_view
        ),
        mc_moment!(
            "r77_08_mine_stays_too",
            |w| case_since(w) > 0.6,
            cm_ewe_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_quiet(w, false);
                (cm_talk_open(w, &CM_AT_DRIVEN) && cm_at(w, &CM_AT_DRIVEN, None))
                    || case_since(w) > 60.0
            },
            cm_ewe_view
        ),
        mc_moment!(
            "r77_09_no_hay_at_home",
            |w| case_options(w) || case_since(w) > 60.0,
            cm_ewe_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, true);
                (case_choose(w, "I'll buy you a truss of hay.", None)
                    && cm_at(w, &CM_AT_TRUSS, None))
                    || case_since(w) > 25.0
            },
            cm_ewe_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(
                    w,
                    "Your truss gets the two of them",
                    &CM_AT_TRUSS,
                    Some("candlemas"),
                ) || case_since(w) > 25.0
            },
            cm_ewe_view
        ),
        mc_moment!("r77_10_your_truss", |w| case_since(w) > 0.6, cm_ewe_view),
        // One: the gap in the meadow's hedge.
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                case_since(w) > 2.0 && cm_station(w, 2)
            },
            cm_gap_view
        ),
        mc_moment!(
            "",
            |w| cm_caught(w, "There's the gap where the hurdles", &CM_AT_GAP, None)
                || case_since(w) > 40.0,
            cm_gap_view
        ),
        mc_moment!("r77_11_the_gap", |w| case_since(w) > 0.6, cm_gap_view),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(w, "The hurdles rotted.", &CM_AT_GAP, None) || case_since(w) > 40.0
            },
            cm_gap_view
        ),
        mc_moment!(
            "r77_12_the_hurdles_rotted",
            |w| case_since(w) > 0.6,
            cm_gap_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                (cm_talk_open(w, &CM_AT_GAP) && cm_at(w, &CM_AT_GAP, None)) || case_since(w) > 60.0
            },
            cm_gap_view
        ),
        mc_moment!(
            "r77_13_give_me_the_hurdles",
            |w| case_options(w) || case_since(w) > 60.0,
            cm_gap_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, true);
                (case_choose(w, "Give me the hurdles.", None) && cm_at(w, &CM_AT_STOPPED, None))
                    || case_since(w) > 25.0
            },
            cm_gap_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(
                    w,
                    "Stopped, and not by me.",
                    &CM_AT_STOPPED,
                    Some("candlemas"),
                ) || case_since(w) > 25.0
            },
            cm_gap_view
        ),
        mc_moment!(
            "r77_14_stopped_and_not_by_me",
            |w| case_since(w) > 0.6,
            cm_gap_view
        ),
        // Eight at night: the lambing fold.
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                case_since(w) > 2.0 && cm_station(w, 3)
            },
            cm_fold_view
        ),
        mc_moment!(
            "",
            |w| cm_caught(w, "Two ewes down tonight", &CM_AT_FOLD, None) || case_since(w) > 40.0,
            cm_fold_view
        ),
        mc_moment!(
            "r77_15_two_ewes_down",
            |w| case_since(w) > 0.6,
            cm_fold_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(w, "She's gone, and left a twin.", &CM_AT_FOLD, None)
                    || case_since(w) > 40.0
            },
            cm_dead_view
        ),
        mc_moment!("r77_16_left_a_twin", |w| case_since(w) > 0.6, cm_dead_view),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                (cm_talk_open(w, &CM_AT_FOLD) && cm_at(w, &CM_AT_FOLD, None))
                    || case_since(w) > 60.0
            },
            cm_fold_view
        ),
        mc_moment!(
            "r77_17_ill_hold_the_lantern",
            |w| case_options(w) || case_since(w) > 60.0,
            cm_fold_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, true);
                (case_choose(w, "I'll hold the lantern.", None) && cm_at(w, &CM_AT_LANTERN, None))
                    || case_since(w) > 25.0
            },
            cm_twin_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(w, "She's let it suck.", &CM_AT_LANTERN, Some("candlemas"))
                    || case_since(w) > 25.0
            },
            cm_twin_view
        ),
        mc_moment!(
            "r77_18_shes_let_it_suck",
            |w| case_since(w) > 0.6,
            cm_twin_view
        ),
        // First light: the count.
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                case_since(w) > 2.0 && cm_station(w, 4)
            },
            cm_count_view
        ),
        mc_moment!(
            "",
            |w| cm_caught(w, "ewes on the roll at Michaelmas", &CM_AT_COUNT, None)
                || case_since(w) > 40.0,
            cm_count_view
        ),
        mc_moment!("r77_19_one_short", |w| case_since(w) > 0.6, cm_count_view),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(w, "She died lambing in the night.", &CM_AT_COUNT, None)
                    || case_since(w) > 40.0
            },
            cm_count_view
        ),
        mc_moment!("r77_20_her_fell", |w| case_since(w) > 0.6, cm_fell_view),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                (cm_talk_open(w, &CM_AT_COUNT) && cm_at(w, &CM_AT_COUNT, None))
                    || case_since(w) > 60.0
            },
            cm_count_view
        ),
        mc_moment!(
            "r77_21_i_saw_her_die",
            |w| case_options(w) || case_since(w) > 60.0,
            cm_count_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, true);
                (case_choose(w, "I was in the fold.", None) && cm_at(w, &CM_AT_COUNT, None))
                    || case_since(w) > 25.0
            },
            cm_count_view
        ),
        mc_moment!(
            "",
            |w| {
                cm_hold_words(w, false);
                cm_caught(
                    w,
                    "the shepherd has their lamb of the year",
                    &CM_AT_COUNT,
                    Some("candlemas"),
                ) || case_since(w) > 25.0
            },
            cm_count_view
        ),
        mc_moment!(
            "r77_22_the_lamb_of_the_year",
            |w| case_since(w) > 1.0,
            cm_count_view
        ),
    ]
}

/// The same places and hours before this round.
fn cm_before_moments() -> Vec<LiveMoment> {
    vec![
        mc_moment!("", |w| law_clock(w) > 3.0 && cm_asking(w), cm_ask_view),
        mc_moment!(
            "r77b_00_nothing_about_candlemas",
            |w| standing_greeted(w) && case_since(w) > 3.0,
            cm_ask_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && cm_station(w, 0),
            cm_candles_view
        ),
        mc_moment!(
            "r77b_01_the_shrine_at_eight",
            |w| case_since(w) > 10.0,
            cm_candles_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && cm_station(w, 1),
            cm_mead_view
        ),
        mc_moment!(
            "r77b_02_the_meadow_at_ten",
            |w| case_since(w) > 10.0,
            cm_mead_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && cm_station(w, 3),
            cm_fold_view
        ),
        mc_moment!(
            "r77b_03_eight_at_night",
            |w| case_since(w) > 10.0,
            cm_fold_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && cm_station(w, 4),
            cm_count_view
        ),
        mc_moment!(
            "r77b_04_first_light",
            |w| case_since(w) > 10.0,
            cm_count_view
        ),
    ]
}

// ------------------------------------------------------------------------- round 78: Lady Day

/// Lady Day (story day 369) and Easter (385) in the shots' year.
const LD_DAY: u64 = 369;
const LD_EASTER: u64 = 385;
const LD_HAYWARD: &str = "Lark Marsh";

fn ld_sky(world: &mut World, day: u64, hour: f64) {
    ch_sky(world, day, hour);
}

/// The spring field: R72's three strips of the long field, ploughed for the etch corn. The
/// harrow goes up the middle strip from the south end; the hedge on the field's west side.
const LD_STRIP_Z: (f64, f64) = (30.6, 47.0);
const LD_HEDGE_X: f64 = 31.2;
/// Where the harrow has got to up the middle strip when it's drawn (z of its front bar).
const LD_HARROW_AT: f64 = 39.4;

/// Ploughed furrows (SHOT-ONLY) along a strip: dark soil under rows of overlapping lumps of
/// turned earth, each ridge broken into clods of its own length, height and shade so that no
/// seams line up (slabs with grass between them read as planks); `bare` puts sown seed on top.
fn ld_furrows(world: &mut World, name: &str, x: (f64, f64), z: (f64, f64), bare: bool) {
    // Turned earth is dark and greyish; hex colours render brighter than written.
    let earth = [
        StandardMaterial::hex(0x2f2620).with_roughness(1.0),
        StandardMaterial::hex(0x352a20).with_roughness(1.0),
        StandardMaterial::hex(0x2b231c).with_roughness(1.0),
        StandardMaterial::hex(0x3a2f25).with_roughness(1.0),
    ];
    let soil = StandardMaterial::hex(0x221a14).with_roughness(1.0);
    let grain = StandardMaterial::hex(0xb8a46a).with_roughness(0.9);
    // A fixed hash, so every render lays the same clods.
    let jit = |k: usize| ((k.wrapping_mul(2_654_435_761) >> 7) % 1000) as f64 / 1000.0;
    necro_part(
        world,
        &format!("{name} soil"),
        DVec3::new((x.0 + x.1) * 0.5, 0.045, (z.0 + z.1) * 0.5),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cuboid {
            size: [(x.1 - x.0) as f32, 0.02, (z.1 - z.0) as f32],
        },
        soil,
    );
    let ridges = (((x.1 - x.0) / 0.48).floor() as usize).max(2);
    let w = (x.1 - x.0) / ridges as f64;
    let mut n = 0;
    for r in 0..ridges {
        let mut at = z.0 + jit(r * 977 + name.len()) * 0.6;
        let mut q = 0;
        while at < z.1 - 0.2 {
            let k = r * 131 + q * 17 + name.len() * 7;
            let len = 0.55 + jit(k) * 0.4;
            let h = 0.035 + jit(k + 1) * 0.028;
            let half_w = w * (0.5 + jit(k + 2) * 0.1);
            let c = (at + len * 0.5).min(z.1 - len * 0.4);
            necro_part(
                world,
                &format!("{name} clod {n}"),
                DVec3::new(
                    x.0 + w * (r as f64 + 0.5) + (jit(k + 3) - 0.5) * 0.05,
                    0.05,
                    c,
                ),
                Quat::from_rotation_y(((jit(k + 4) - 0.5) * 0.12) as f32),
                Vec3::new(half_w as f32, h as f32, (len * 0.62) as f32),
                Shape::Sphere {
                    radius: 1.0,
                    segments: 0,
                },
                earth[(k / 3) % earth.len()],
            );
            // A loose clod on the ridge now and then breaks the row's line.
            if jit(k + 6) < 0.4 {
                let j = k * 7 + 3;
                let r0 = 0.06 + jit(j) * 0.05;
                necro_part(
                    world,
                    &format!("{name} lump {n}"),
                    DVec3::new(
                        x.0 + w * (r as f64 + 0.25 + 0.5 * jit(j + 1)),
                        0.05 + h * 0.7,
                        c + (jit(j + 2) - 0.5) * len * 0.7,
                    ),
                    Quat::from_rotation_y((jit(j + 3) * 6.0) as f32),
                    Vec3::new(1.0, 0.6, 0.8),
                    Shape::Sphere {
                        radius: r0 as f32,
                        segments: 0,
                    },
                    earth[(k + 1) % earth.len()],
                );
            }
            if bare && jit(k + 5) < 0.55 {
                let j = k * 13 + 29;
                necro_part(
                    world,
                    &format!("{name} seed {n}"),
                    DVec3::new(
                        x.0 + w * (r as f64 + 0.3 + 0.4 * jit(j)),
                        0.05 + h * 0.92,
                        c + (jit(j + 1) - 0.5) * len * 0.6,
                    ),
                    Quat::from_rotation_y((jit(j + 2) * 6.0) as f32),
                    Vec3::new(0.55, 0.5, 1.0),
                    Shape::Sphere {
                        radius: 0.03,
                        segments: 0,
                    },
                    grain,
                );
            }
            at += len * 0.75;
            q += 1;
            n += 1;
        }
    }
}

/// Harrowed earth (SHOT-ONLY) where the harrow has been: the furrows broken down to a fine
/// tilth, low crumbs of earth strewn every way over the flattened ground (one flat board reads
/// as a board, long streaks as planks).
fn ld_raked(world: &mut World, name: &str, x: (f64, f64), z: (f64, f64)) {
    let fine = StandardMaterial::hex(0x2a2119).with_roughness(1.0);
    // Close to the ground's own shade: strong streaks read as the grain of planks.
    let tilth = [
        StandardMaterial::hex(0x30261d).with_roughness(1.0),
        StandardMaterial::hex(0x352a20).with_roughness(1.0),
        StandardMaterial::hex(0x2d241b).with_roughness(1.0),
    ];
    let jit = |k: usize| ((k.wrapping_mul(2_654_435_761) >> 7) % 1000) as f64 / 1000.0;
    necro_part(
        world,
        name,
        DVec3::new((x.0 + x.1) * 0.5, 0.05, (z.0 + z.1) * 0.5),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cuboid {
            size: [(x.1 - x.0) as f32, 0.03, (z.1 - z.0) as f32],
        },
        fine,
    );
    let lines = (((x.1 - x.0) / 0.4).floor() as usize).max(2);
    let w = (x.1 - x.0) / lines as f64;
    let mut n = 0;
    for r in 0..lines {
        let mut at = z.0 + jit(r * 389 + name.len()) * 1.2;
        let mut q = 0;
        while at < z.1 - 0.3 {
            let k = r * 97 + q * 13 + name.len() * 5;
            let len = 0.5 + jit(k) * 0.5;
            let c = (at + len * 0.5).min(z.1 - len * 0.45);
            necro_part(
                world,
                &format!("{name} tilth {n}"),
                DVec3::new(
                    x.0 + w * (r as f64 + 0.5) + (jit(k + 1) - 0.5) * 0.2,
                    0.062,
                    c,
                ),
                Quat::from_rotation_y(((jit(k + 2) - 0.5) * 0.6) as f32),
                Vec3::new(
                    (w * (0.22 + jit(k + 3) * 0.12)) as f32,
                    (0.016 + jit(k + 4) * 0.012) as f32,
                    (len * 0.55) as f32,
                ),
                Shape::Sphere {
                    radius: 1.0,
                    segments: 0,
                },
                tilth[k % tilth.len()],
            );
            at += len * (0.9 + jit(k + 5) * 0.5);
            q += 1;
            n += 1;
        }
    }
}

/// The spring field as the hour has it (SHOT-ONLY): `stage` 0 ploughed and waiting, 1 sown with
/// the seed lying on top, 2 the middle strip harrowed behind the horse as far as
/// [`LD_HARROW_AT`], 3 harrowed all over; `thin` leaves the poor house's strip unsown.
fn ld_field(world: &mut World, stage: u8, thin: bool) {
    static KEY: std::sync::Mutex<(u8, bool)> = std::sync::Mutex::new((255, false));
    {
        let Ok(mut k) = KEY.lock() else {
            return;
        };
        if *k == (stage, thin) {
            return;
        }
        *k = (stage, thin);
    }
    arms_despawn(world, "Ld field");
    for (k, (x0, x1)) in BD_STRIPS.into_iter().enumerate() {
        let name = format!("Ld field strip {}", k + 1);
        let sown = stage >= 1 && !(k == 2 && thin);
        match (stage, k) {
            (0 | 1, _) => ld_furrows(world, &name, (x0, x1), LD_STRIP_Z, sown),
            (2, 1) => {
                ld_furrows(world, &name, (x0, x1), (LD_STRIP_Z.0, LD_HARROW_AT), sown);
                ld_raked(
                    world,
                    &format!("{name} raked"),
                    (x0, x1),
                    (LD_HARROW_AT + 1.5, LD_STRIP_Z.1),
                );
            }
            (2, _) => ld_furrows(world, &name, (x0, x1), LD_STRIP_Z, sown),
            _ if sown => ld_raked(world, &format!("{name} raked"), (x0, x1), LD_STRIP_Z),
            _ => ld_furrows(world, &name, (x0, x1), LD_STRIP_Z, false),
        }
    }
}

/// The field's west hedge (SHOT-ONLY), the crow-keeper's bed under it.
fn ld_props_base(world: &mut World) {
    if named_entity(world, "Ld hedge west 0 brush 0").is_some() {
        return;
    }
    arms_despawn(world, "Bd land barley");
    // Round 72's hawthorn on the balk stands in May blossom; this is March.
    arms_despawn(world, "Bd land thorn");
    cm_hedge(
        world,
        "Ld hedge west 0",
        DVec3::new(LD_HEDGE_X, 0.0, 31.0),
        DVec3::new(LD_HEDGE_X, 0.0, 46.6),
    );
}

/// The boon harrow (SHOT-ONLY): a square frame of four bars each way, iron tines under the
/// crossings, `front` the middle of its front bar, drawn toward `toward`; traces to the horse's
/// collar at `collar` when it's hitched.
fn ld_harrow(world: &mut World, front: Option<DVec3>, toward: DVec3, collar: Option<DVec3>) {
    arms_despawn(world, "Ld harrow");
    let Some(front) = front else {
        return;
    };
    let wood = StandardMaterial::hex(0x5e4a32).with_roughness(0.9);
    let iron = StandardMaterial::hex(0x3a3634)
        .with_metallic(0.6)
        .with_roughness(0.6);
    let rope = StandardMaterial::hex(0x8a7a5a).with_roughness(0.9);
    let f = DVec3::new(toward.x - front.x, 0.0, toward.z - front.z).normalize_or_zero();
    let side = DVec3::new(-f.z, 0.0, f.x);
    let size = 1.3;
    let y = 0.11;
    for k in 0..4 {
        let t = -size * 0.5 + size * k as f64 / 3.0;
        // Bars along the draw, then across it.
        let a = front + side * t - f * 0.0 + DVec3::Y * y;
        sa_rod(
            world,
            &format!("Ld harrow long {k}"),
            a,
            a - f * size,
            0.04,
            wood,
        );
        let b = front - f * (size * k as f64 / 3.0) + DVec3::Y * (y + 0.05);
        sa_rod(
            world,
            &format!("Ld harrow cross {k}"),
            b - side * (size * 0.55),
            b + side * (size * 0.55),
            0.035,
            wood,
        );
        for m in 0..4 {
            let s = -size * 0.5 + size * m as f64 / 3.0;
            let at = front + side * s - f * (size * k as f64 / 3.0);
            sa_rod(
                world,
                &format!("Ld harrow tine {k}{m}"),
                at + DVec3::Y * (y - 0.02),
                at + DVec3::Y * 0.0,
                0.012,
                iron,
            );
        }
    }
    if let Some(collar) = collar {
        for (k, s) in [-0.5f64, 0.5].into_iter().enumerate() {
            let a = front + side * (s * size) + DVec3::Y * y;
            let b = collar + side * (s * 0.4);
            sa_rod(world, &format!("Ld harrow trace {k}"), a, b, 0.012, rope);
        }
    }
}

/// The Easter eggs (SHOT-ONLY) in a shallow basket of `n` at `at`.
fn ld_basket(world: &mut World, name: &str, at: DVec3, rot: Quat, n: usize) {
    let wicker = StandardMaterial::hex(0x8a6a3e).with_roughness(1.0);
    let shell = [
        StandardMaterial::hex(0xd8ccb0).with_roughness(0.5),
        StandardMaterial::hex(0xc8a880).with_roughness(0.5),
        StandardMaterial::hex(0xe2dccc).with_roughness(0.5),
    ];
    necro_part(
        world,
        name,
        at,
        rot,
        Vec3::new(1.0, 1.0, 0.75),
        Shape::Cylinder {
            radius: 0.17,
            height: 0.08,
            segments: 0,
        },
        wicker,
    );
    for k in 0..n {
        let ring = if k < 7 { 0.0 } else { 1.0 };
        let i = if k < 7 { k } else { k - 7 };
        let per = if k < 7 { 7.0 } else { 13.0 };
        let r = if k == 0 { 0.0 } else { 0.06 + ring * 0.06 };
        let a = (i as f64 / per) * std::f64::consts::TAU + ring * 0.3;
        let off =
            (rot * Vec3::new((a.cos() * r) as f32, 0.0, (a.sin() * r * 0.75) as f32)).as_dvec3();
        necro_part(
            world,
            &format!("{name} egg {k}"),
            at + off + DVec3::Y * (0.06 + 0.012 * (k % 3) as f64),
            rot * Quat::from_rotation_z(0.9 + 0.3 * (k % 4) as f32),
            Vec3::new(0.78, 1.0, 0.78),
            Shape::Sphere {
                radius: 0.032,
                segments: 0,
            },
            shell[k % shell.len()],
        );
    }
}

const LD_ROOKS: usize = 14;

fn ld_park(k: usize) -> DVec3 {
    DVec3::new(230.0 + 3.0 * k as f64, 0.0, 250.0)
}

/// One of NPC AI's beasts for the round: the hired horse, or a rook (a bird in black, a rook's
/// size, as the habitat's farmland rooks are).
fn ld_beast(world: &mut World, name: &str, species: &str, k: usize) -> Option<Entity> {
    if let Some(e) = named_entity(world, name) {
        return Some(e);
    }
    let park = ld_park(k);
    call_api(
        world,
        "npc.spawn_animal",
        json!({"species": species, "position": [park.x, 0.0, park.z], "male": false,
               "range": 0.3, "name": name}),
    )
    .ok()?;
    let e = named_entity(world, name)?;
    if species == "bird" {
        world.entity_mut(e).insert(engine_npc::visuals::StandIn {
            color: Some(0x1d1d22),
            ..Default::default()
        });
        if let Some(mut a) = world.get_mut::<engine_npc::wildlife::Animal>(e) {
            a.breed = Some("rook".into());
            a.scale = 1.7;
        }
    }
    Some(e)
}

/// Every beast in its place for a moment (the rest parked): `put` by name, where and toward
/// what; `walk` beasts are held walking (the horse in the traces), the rest grazing.
fn ld_beasts(world: &mut World, put: &[(&str, DVec3, DVec3)], walk: bool) {
    let mut held = Vec::new();
    let mut all: Vec<(String, &str)> = vec![("Ld horse".into(), "horse")];
    for k in 0..LD_ROOKS {
        all.push((format!("Ld rook {k}"), "bird"));
    }
    for (k, (name, species)) in all.iter().enumerate() {
        let want = put.iter().find(|(n, _, _)| n == name);
        if want.is_none() && named_entity(world, name).is_none() {
            continue;
        }
        let Some(e) = ld_beast(world, name, species, k) else {
            continue;
        };
        let (at, face) = want.map_or((ld_park(k), ld_park(k) + DVec3::X), |(_, a, f)| (*a, *f));
        let d = DVec3::new(face.x - at.x, 0.0, face.z - at.z);
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation = DVec3::new(at.x, 0.0, at.z);
            t.rotation = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
        }
        if let Some(mut a) = world.get_mut::<engine_npc::wildlife::Animal>(e) {
            a.home = Some(DVec3::new(at.x, 0.0, at.z));
            a.range = 0.3;
            a.skittishness = 0.0;
        }
        if want.is_some() {
            held.push((e, at, face, walk && *species == "horse"));
        }
    }
    world.insert_resource(LdBeastsHeld(held));
}

/// The beasts a moment wants in frame, where, facing which way, and walking or not; held
/// every frame (NPC AI would walk them about their homes and turn them).
#[derive(Resource, Default)]
struct LdBeastsHeld(Vec<(Entity, DVec3, DVec3, bool)>);

fn ld_hold_beasts(world: &mut World) {
    let Some(held) = world.get_resource::<LdBeastsHeld>().map(|h| h.0.clone()) else {
        return;
    };
    for (e, at, face, walk) in held {
        let d = DVec3::new(face.x - at.x, 0.0, face.z - at.z);
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation = DVec3::new(at.x, 0.0, at.z);
            t.rotation = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
        }
        if let Some(mut m) = world.get_mut::<engine_npc::wildlife::AnimalMind>(e)
            && m.state != engine_npc::wildlife::AnimalState::Dead
        {
            // Pinned in place, a walking beast plays its standing graze; Alert holds the head
            // up, as a horse stands in the traces.
            m.state = if walk {
                engine_npc::wildlife::AnimalState::Alert
            } else {
                engine_npc::wildlife::AnimalState::Graze
            };
        }
    }
}

/// The rooks down on the sown strips: on the outer strips' seed, a few on the middle one
/// ahead of the harrow, each facing its own way.
fn ld_rooks_down() -> Vec<(&'static str, DVec3, DVec3)> {
    const NAMES: [&str; LD_ROOKS] = [
        "Ld rook 0",
        "Ld rook 1",
        "Ld rook 2",
        "Ld rook 3",
        "Ld rook 4",
        "Ld rook 5",
        "Ld rook 6",
        "Ld rook 7",
        "Ld rook 8",
        "Ld rook 9",
        "Ld rook 10",
        "Ld rook 11",
        "Ld rook 12",
        "Ld rook 13",
    ];
    (0..LD_ROOKS)
        .map(|k| {
            let j = (k * 37 % 23) as f64 / 23.0;
            let i = (k * 53 % 29) as f64 / 29.0;
            let at = DVec3::new(32.9 + 4.3 * j, 0.0, 34.0 + 7.5 * i);
            let a = k as f64 * 2.3;
            (NAMES[k], at, at + DVec3::new(a.cos(), 0.0, a.sin()))
        })
        .collect()
}

struct LdSpot {
    folk: &'static [(&'static str, DVec3)],
    face: DVec3,
    turned: &'static [(&'static str, DVec3)],
    /// Who holds what (see [`ld_carry`]).
    carry: &'static [(&'static str, &'static str)],
    /// The field: see [`ld_field`].
    field: u8,
    /// The harrow: 0 none, 1 standing at the headland, 2 hitched and drawn up the middle strip.
    harrow: u8,
    /// The horse in the traces, and the rooks down on the seed.
    horse: bool,
    rooks: bool,
    /// The court's trestle under the oak, with the eggs on it.
    eggs: bool,
    me: DVec3,
    me_face: DVec3,
}

/// Two days before: the hayward at the spring field's headland, the player before them, the
/// ploughed strips behind.
const LD_HAYWARD_ASKS: DVec3 = DVec3::new(40.4, 0.0, 29.6);
const LD_AT_ASKS: DVec3 = DVec3::new(38.6, 0.6, 29.9);

/// Eight on Lady Day: the hayward walking up the middle strip toward the headland with the
/// seedlip, sowing; Gerda Lowe at the head of their strip with empty hands.
const LD_SOW_FOLK: &[(&str, DVec3)] = &[
    ("Lark Marsh", DVec3::new(41.4, 0.0, 34.2)),
    ("Gerda Lowe", DVec3::new(46.2, 0.0, 31.2)),
];

const LD_AT_SOW: LdSpot = LdSpot {
    folk: LD_SOW_FOLK,
    face: DVec3::new(41.4, 0.0, 29.0),
    turned: &[("Gerda Lowe", DVec3::new(41.4, 0.0, 34.2))],
    carry: &[("Lark Marsh", "seedlip"), ("Lark Marsh", "cast")],
    field: 1,
    harrow: 1,
    horse: false,
    rooks: false,
    eggs: false,
    me: DVec3::new(38.8, 0.6, 28.4),
    me_face: DVec3::new(43.0, 0.6, 34.0),
};

/// Gerda's strip sown: the hayward turned to them, the seedlip on.
const LD_AT_SEEDED: LdSpot = LdSpot {
    turned: &[
        ("Gerda Lowe", DVec3::new(41.4, 0.0, 34.2)),
        ("Lark Marsh", DVec3::new(46.2, 0.0, 31.2)),
    ],
    carry: &[("Lark Marsh", "seedlip")],
    ..LD_AT_SOW
};

/// Nine: the harrow on the headland and no horse in it; Ostrow at the headland's end, the
/// hayward by the harrow.
const LD_HARROW_FOLK: &[(&str, DVec3)] = &[
    ("Lark Marsh", DVec3::new(41.9, 0.0, 30.2)),
    ("Ostrow", DVec3::new(38.4, 0.0, 30.6)),
];

const LD_AT_HARROW: LdSpot = LdSpot {
    folk: LD_HARROW_FOLK,
    face: DVec3::new(40.0, 0.0, 30.4),
    turned: &[
        ("Lark Marsh", DVec3::new(38.4, 0.0, 30.6)),
        ("Ostrow", DVec3::new(41.9, 0.0, 30.2)),
    ],
    carry: &[("Lark Marsh", "seedlip")],
    field: 1,
    harrow: 1,
    horse: false,
    rooks: false,
    eggs: false,
    me: DVec3::new(36.4, 0.6, 27.6),
    me_face: DVec3::new(40.4, 0.6, 30.4),
};

/// Pim Hale's horse in the traces, led up the middle strip toward the headland, the harrow
/// behind it and the strip raked behind that; the hayward walking behind the harrow.
const LD_DRAWN_FOLK: &[(&str, DVec3)] = &[
    ("Pim Hale", DVec3::new(42.3, 0.0, 35.6)),
    ("Lark Marsh", DVec3::new(42.6, 0.0, 41.8)),
];
const LD_HORSE_AT: (DVec3, DVec3) = (DVec3::new(41.45, 0.0, 37.0), DVec3::new(41.45, 0.0, 33.0));

const LD_AT_DRAWN: LdSpot = LdSpot {
    folk: LD_DRAWN_FOLK,
    face: DVec3::new(41.45, 0.0, 30.0),
    turned: &[("Lark Marsh", DVec3::new(41.45, 0.0, 37.0))],
    carry: &[("Pim Hale", "halter")],
    field: 2,
    harrow: 2,
    horse: true,
    rooks: false,
    eggs: false,
    me: DVec3::new(45.6, 0.6, 32.4),
    me_face: DVec3::new(41.4, 0.6, 37.0),
};

/// Eleven: the rooks down on the west strip's seed; the crow-keeper asleep against the west
/// hedge with the sling; the hayward at the strip's head pointing.
const LD_ROOKS_FOLK: &[(&str, DVec3)] = &[
    ("Lark Marsh", DVec3::new(34.8, 0.0, 33.8)),
    ("Kit Fenn", DVec3::new(31.95, 0.0, 38.4)),
];

const LD_AT_ROOKS: LdSpot = LdSpot {
    folk: LD_ROOKS_FOLK,
    face: DVec3::new(33.6, 0.0, 37.0),
    turned: &[("Kit Fenn", DVec3::new(36.0, 0.0, 38.4))],
    carry: &[("Kit Fenn", "sling")],
    field: 3,
    harrow: 0,
    horse: false,
    rooks: true,
    eggs: false,
    me: DVec3::new(38.4, 0.6, 29.8),
    me_face: DVec3::new(33.4, 0.6, 38.0),
};

/// The rooks gone off the strip, the crow-keeper up, the sling still in the player's hand.
const LD_AT_SLUNG: LdSpot = LdSpot {
    turned: &[
        ("Kit Fenn", DVec3::new(34.8, 0.0, 33.8)),
        ("Lark Marsh", DVec3::new(31.95, 0.0, 38.4)),
    ],
    carry: &[],
    rooks: false,
    ..LD_AT_ROOKS
};

/// Easter, ten: the reeve behind the trestle under the oak with the roll, the houses before
/// them with their baskets of eggs, Orm Saddler with a penny, Garr Holm with a few.
const LD_EGGS_FOLK: &[(&str, DVec3)] = &[
    ("Corin Wainer", DVec3::new(31.6, 0.0, 12.0)),
    ("Lark Marsh", DVec3::new(33.5, 0.0, 12.9)),
    ("Gerda Lowe", DVec3::new(31.4, 0.0, 15.0)),
    ("Orm Saddler", DVec3::new(32.35, 0.0, 15.6)),
    ("Wenna Kell", DVec3::new(33.3, 0.0, 16.1)),
    ("Cobb Marsh", DVec3::new(34.2, 0.0, 15.2)),
    ("Garr Holm", DVec3::new(29.9, 0.0, 14.4)),
];

const LD_AT_EGGS: LdSpot = LdSpot {
    folk: LD_EGGS_FOLK,
    face: DVec3::new(31.6, 0.0, 12.7),
    turned: &[
        ("Corin Wainer", DVec3::new(31.4, 0.0, 15.5)),
        ("Lark Marsh", DVec3::new(32.0, 0.0, 15.0)),
    ],
    carry: &[
        ("Gerda Lowe", "eggs"),
        ("Wenna Kell", "eggs"),
        ("Cobb Marsh", "eggs"),
        ("Garr Holm", "few"),
        ("Orm Saddler", "penny"),
    ],
    field: 3,
    harrow: 0,
    horse: false,
    rooks: false,
    eggs: true,
    me: DVec3::new(27.6, 0.6, 15.4),
    me_face: DVec3::new(31.6, 0.6, 12.7),
};

/// Garr Holm's eggs made good, the reeve turned to them.
const LD_AT_EGGS_GOOD: LdSpot = LdSpot {
    turned: &[
        ("Corin Wainer", DVec3::new(29.9, 0.0, 14.4)),
        ("Lark Marsh", DVec3::new(32.0, 0.0, 15.0)),
        ("Garr Holm", DVec3::new(31.6, 0.0, 12.0)),
    ],
    carry: &[
        ("Gerda Lowe", "eggs"),
        ("Wenna Kell", "eggs"),
        ("Cobb Marsh", "eggs"),
        ("Garr Holm", "eggs"),
        ("Orm Saddler", "penny"),
    ],
    ..LD_AT_EGGS
};

const LD_STATIONS: [(&LdSpot, u64, f64); 4] = [
    (&LD_AT_SOW, LD_DAY, 8.02),
    (&LD_AT_HARROW, LD_DAY, 9.02),
    (&LD_AT_ROOKS, LD_DAY, 11.02),
    (&LD_AT_EGGS, LD_EASTER, 10.02),
];

fn ld_api(world: &mut World, args: Value) -> Value {
    call_api(world, "story.lady_day", args).unwrap_or(Value::Null)
}

fn ld_quiet(world: &mut World, quiet: bool) {
    ld_api(world, json!({"act": "quiet", "quiet": quiet}));
}

/// Lady Day's words not yet said held back (or let go), to be caught one at a time.
fn ld_hold_words(world: &mut World, hold: bool) {
    ld_api(world, json!({"act": "hold", "hold": hold}));
}

fn ld_file(world: &mut World) -> &'static str {
    if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        "dialogue/shared/lady_day.yarn"
    }
}

/// What the folk at `spot` hold (SHOT-ONLY): hats out of doors; `seedlip` the sower's basket
/// on its strap at the waist and `cast` a throw of seed in the air before it; `halter` the
/// horse's lead; `sling` the crow-keeper's; `eggs` a basket of a score and `few` of five;
/// `penny` the rental penny.
fn ld_carry(world: &mut World, spot: &LdSpot) {
    let hats: Vec<(&str, String)> = spot
        .folk
        .iter()
        .map(|(w, _)| (*w, "hat".to_string()))
        .collect();
    mc_carry(world, &hats);
    arms_despawn(world, "Ld hand");
    let wicker = StandardMaterial::hex(0x8a6a3e).with_roughness(1.0);
    let strap = StandardMaterial::hex(0x5a4630).with_roughness(0.9);
    let grain = StandardMaterial::hex(0xc8b478).with_roughness(0.9);
    let rope = StandardMaterial::hex(0x8a7a5a).with_roughness(0.9);
    let copper = StandardMaterial::hex(0xa8683a)
        .with_metallic(0.7)
        .with_roughness(0.4);
    for (who, what) in spot.carry {
        let Some((feet, rot)) = mc_body(world, who) else {
            continue;
        };
        let w = |v: Vec3| feet + (rot * v).as_dvec3();
        let name = format!("Ld hand {who} {what}");
        match *what {
            "seedlip" => {
                necro_part(
                    world,
                    &name,
                    w(Vec3::new(0.0, 0.86, -0.36)),
                    rot,
                    Vec3::new(1.0, 1.0, 0.7),
                    Shape::Cylinder {
                        radius: 0.24,
                        height: 0.2,
                        segments: 0,
                    },
                    wicker,
                );
                necro_part(
                    world,
                    &format!("{name} corn"),
                    w(Vec3::new(0.0, 0.95, -0.36)),
                    rot,
                    Vec3::new(1.0, 1.0, 0.7),
                    Shape::Cylinder {
                        radius: 0.21,
                        height: 0.02,
                        segments: 0,
                    },
                    grain,
                );
                sa_rod(
                    world,
                    &format!("{name} strap"),
                    w(Vec3::new(-0.2, 0.94, -0.3)),
                    w(Vec3::new(0.16, 1.4, 0.02)),
                    0.02,
                    strap,
                );
            }
            "cast" => {
                // An arc of seed thrown from the right hand, out and down.
                for k in 0..18 {
                    let t = k as f32 / 17.0;
                    let x = 0.3 + 0.9 * t;
                    let y = 1.05 + 0.25 * (t * 3.1).sin() - 0.6 * t * t;
                    let z = -0.5 - 0.6 * t + 0.08 * ((k * 7 % 5) as f32 - 2.0);
                    necro_part(
                        world,
                        &format!("{name} {k}"),
                        w(Vec3::new(x, y, z)),
                        rot,
                        Vec3::new(0.6, 0.6, 1.0),
                        Shape::Sphere {
                            radius: 0.018,
                            segments: 0,
                        },
                        grain,
                    );
                }
            }
            "halter" => {
                sa_rod(
                    world,
                    &name,
                    w(Vec3::new(0.3, 0.95, -0.2)),
                    LD_HORSE_AT.0 + DVec3::new(0.0, 1.35, -0.85),
                    0.012,
                    rope,
                );
            }
            "sling" => {
                sa_rod(
                    world,
                    &name,
                    w(Vec3::new(0.3, 0.8, -0.1)),
                    w(Vec3::new(0.34, 0.35, -0.16)),
                    0.006,
                    rope,
                );
                necro_part(
                    world,
                    &format!("{name} pouch"),
                    w(Vec3::new(0.34, 0.33, -0.16)),
                    rot,
                    Vec3::new(1.0, 0.6, 1.0),
                    Shape::Sphere {
                        radius: 0.035,
                        segments: 0,
                    },
                    strap,
                );
            }
            "eggs" | "few" => {
                let n = if *what == "eggs" { 20 } else { 5 };
                ld_basket(world, &name, w(Vec3::new(0.0, 0.8, -0.4)), rot, n);
            }
            "penny" => {
                necro_part(
                    world,
                    &name,
                    w(Vec3::new(0.12, 0.95, -0.46)),
                    rot * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                    Vec3::ONE,
                    Shape::Cylinder {
                        radius: 0.03,
                        height: 0.006,
                        segments: 0,
                    },
                    copper,
                );
            }
            _ => {}
        }
    }
}

/// The eggs already brought, in baskets on the court's trestle.
fn ld_trestle_eggs(world: &mut World, show: bool) {
    arms_despawn(world, "Ld trestle");
    if !show {
        return;
    }
    let t = MC_TABLE;
    for (k, dx) in [-0.7f64, -0.25, 0.25].into_iter().enumerate() {
        ld_basket(
            world,
            &format!("Ld trestle basket {k}"),
            DVec3::new(t.x + dx, 0.8, t.z + 0.1),
            Quat::IDENTITY,
            20,
        );
    }
}

/// Everyone and everything where `spot` has them; before this round nobody and nothing.
fn ld_put(world: &mut World, spot: &LdSpot) -> bool {
    fence_put_player(world, spot.me, spot.me_face);
    if case_before(world) {
        necro_park(world, &[]);
        mc_court(world, 0, (0, 0));
        mc_stalls(world, false);
        mc_carry(world, &[]);
        return true;
    }
    mc_court(world, if spot.eggs { 1 } else { 0 }, (0, 0));
    mc_stalls(world, false);
    let keep: Vec<&str> = spot.folk.iter().map(|(n, _)| *n).collect();
    necro_park(world, &keep);
    for (who, at) in spot.folk {
        let face = spot
            .turned
            .iter()
            .find(|(n, _)| n == who)
            .map_or(spot.face, |(_, f)| *f);
        stranger_put(world, who, *at, face);
        mc_hold(world, who, *at, face);
    }
    ld_carry(world, spot);
    ld_field(world, spot.field, false);
    ld_trestle_eggs(world, spot.eggs);
    let mut beasts = Vec::new();
    if spot.horse {
        beasts.push(("Ld horse", LD_HORSE_AT.0, LD_HORSE_AT.1));
    }
    if spot.rooks {
        beasts.extend(ld_rooks_down());
    }
    ld_beasts(world, &beasts, spot.horse);
    match spot.harrow {
        1 => ld_harrow(
            world,
            Some(DVec3::new(40.6, 0.0, 29.4)),
            DVec3::new(43.0, 0.0, 29.4),
            None,
        ),
        2 => ld_harrow(
            world,
            Some(DVec3::new(41.45, 0.0, LD_HARROW_AT)),
            DVec3::new(41.45, 0.0, 30.0),
            Some(LD_HORSE_AT.0 + DVec3::new(0.0, 1.05, 0.55)),
        ),
        _ => ld_harrow(world, None, DVec3::ZERO, None),
    }
    true
}

/// A jump (once per moment) to `hour` of `day`: the story stopped and hushed, Lady Day held
/// till everyone's put, the sky at the hour and the season.
fn ld_jump(world: &mut World, day: u64, hour: f64) {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    ld_quiet(world, true);
    ld_api(world, json!({"act": "hush"}));
    ld_hold_words(world, false);
    purge_pass_until(world, day as f64 * 24.0 + hour);
    ld_sky(world, day, hour);
    stranger_settle(world);
}

/// Two days before (once): the hayward at the headland, the player before them.
fn ld_asking(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        necro_park(world, &[LD_HAYWARD]);
        stranger_put(world, LD_HAYWARD, LD_HAYWARD_ASKS, LD_AT_ASKS);
        offices_keep(world, &[LD_HAYWARD]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    fence_put_player(world, LD_AT_ASKS, LD_HAYWARD_ASKS + DVec3::Y * 0.6);
    let file = ld_file(world);
    fence_talk(world, LD_HAYWARD, file);
    world.resource_mut::<OfficesShot>().with = LD_HAYWARD.into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Station `i`'s hour (once): the jump, everyone put there, and Lady Day let go on to reach
/// it.
fn ld_station(world: &mut World, i: usize) -> bool {
    static AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (spot, day, hour) = LD_STATIONS[i];
    if AT.load(std::sync::atomic::Ordering::SeqCst) <= i {
        AT.store(i + 1, std::sync::atomic::Ordering::SeqCst);
        ld_jump(world, day, hour);
        ld_put(world, spot);
    }
    if !stranger_settled(world) {
        return false;
    }
    ld_put(world, spot);
    ld_quiet(world, false);
    case_show(world, None)
}

/// Everyone at `spot` once a station's reached and its barks begun: Lady Day held unless a
/// talk is still to come.
fn ld_at(world: &mut World, spot: &LdSpot, panel: Option<&'static str>) -> bool {
    let pending = ld_api(world, json!({}))["pending"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if pending.is_empty() {
        ld_quiet(world, true);
    }
    ld_put(world, spot);
    case_show(world, panel)
}

/// Whether a station's talk is open at its options (everyone put at `spot`).
fn ld_talk_open(world: &mut World, spot: &LdSpot) -> bool {
    if !law_options(world) {
        return false;
    }
    offices_hush(world);
    ld_quiet(world, true);
    ld_put(world, spot);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// A bark caught in the air at `spot` (Lady Day's words held once it's caught).
fn ld_caught(world: &mut World, needle: &str, spot: &LdSpot, panel: Option<&'static str>) -> bool {
    sa_barked(world, needle) && {
        ld_hold_words(world, true);
        ld_at(world, spot, panel)
    }
}

/// The hayward at the headland from the north-west, the strips behind them.
fn ld_ask_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(37.9, 1.8, 27.4), DVec3::new(40.2, 1.0, 30.4))
}

/// Down the middle strip from the headland's west end: the hayward sowing toward the view,
/// Gerda Lowe at the head of the east strip.
fn ld_sow_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(39.4, 1.75, 29.0), DVec3::new(43.6, 0.85, 33.6))
}

/// From the east headland across Gerda Lowe's bare strip: Gerda near, the hayward sowing
/// beyond.
fn ld_strip_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(48.2, 1.7, 28.2), DVec3::new(44.0, 0.9, 32.8))
}

/// Gerda Lowe close, from the headland west of them.
fn ld_gerda_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(44.0, 1.65, 28.4), DVec3::new(46.0, 1.0, 31.4))
}

/// Low up the west strip from its north end: the rooks on the seed, the crow-keeper by the
/// hedge, the hayward at the strip's head.
fn ld_up_strip_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(36.4, 1.35, 43.0), DVec3::new(34.0, 0.45, 35.6))
}

/// The strip empty of rooks: the crow-keeper by the hedge, the hayward beyond.
fn ld_slung_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(36.2, 1.65, 40.4), DVec3::new(33.2, 0.9, 36.2))
}

/// The headland: Ostrow, the hayward and the empty harrow.
fn ld_harrow_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(37.0, 1.8, 27.6), DVec3::new(40.6, 0.8, 31.0))
}

/// Ostrow close, from the headland, Round 72's boundary stone behind them.
fn ld_ostrow_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(37.2, 1.65, 27.9), DVec3::new(38.5, 1.0, 30.6))
}

/// Back across the furrows to the headland: Ostrow, the empty harrow and the hayward.
fn ld_headland_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(43.6, 1.7, 33.4), DVec3::new(40.0, 0.8, 29.8))
}

/// The horse in the traces coming up the middle strip, from the east strip: the harrow behind
/// it, the hayward behind the harrow.
fn ld_drawn_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(44.8, 1.6, 33.4), DVec3::new(41.2, 0.7, 38.4))
}

/// Over the west strip from its head: the rooks on the seed, the crow-keeper by the hedge.
fn ld_rooks_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(37.8, 1.7, 30.4), DVec3::new(33.4, 0.5, 38.0))
}

/// Close on the crow-keeper by the hedge, a rook or two between.
fn ld_crower_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(34.8, 1.65, 35.0), DVec3::new(31.95, 0.8, 38.4))
}

/// The court under the oak at Easter, as at the Christmas hens.
fn ld_eggs_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.6, 1.85, 18.0), DVec3::new(31.9, 0.9, 13.2))
}

/// Close on Garr Holm's few eggs and the baskets on the trestle.
fn ld_few_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.4, 1.6, 15.6), DVec3::new(30.8, 0.85, 13.3))
}

/// From beside the oak over the hayward's shoulder (clear of the trunk): the houses come up
/// with their eggs.
fn ld_queue_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(35.6, 1.7, 11.4), DVec3::new(32.4, 0.9, 15.0))
}

/// The reeve at the trestle and Garr Holm, the houses waiting between them.
fn ld_reeve_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.0, 1.65, 11.6), DVec3::new(31.0, 0.9, 13.6))
}

/// Garr Holm close, the reeve and the trestle behind.
fn ld_garr_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(30.6, 1.6, 17.2), DVec3::new(30.1, 1.0, 14.0))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script lady_day` (`lady_day_before`):
/// round 78, Lady Day and Easter, on R72's long field (its three strips ploughed for the spring
/// corn, SHOT-ONLY) and at the court under the oak. Two days before, the hayward asks the
/// player's help with the sowing. At eight the hayward sows broadcast from the seedlip, and
/// Gerda Lowe ate their seed corn in Lent; at nine Ostrow won't lend the horse for the boon
/// harrow after Candlemas, and Pim Hale's horse is hired; at eleven NPC AI's rooks are down on
/// the seed and the crow-keeper asleep under the hedge; at Easter a score of eggs a house under
/// the oak, and the fox had Garr Holm's hens. Before: the same places and hours with nothing.
pub fn ld_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            arms_folk(world, editor);
            offices_folk(world, editor);
            con_folk(world, editor);
            sa_folk(world, editor);
            bd_folk(world, editor);
            hv_folk(world, editor);
            mc_folk(world, editor);
            mt_folk(world, editor);
            ch_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
            curfew_house(world);
            rev_bakery_props(world);
            sa_props_base(world);
            bd_props_base(world);
            hv_props_base(world);
            // The long field's strips bare for the plough, R75's chase standing, the trees
            // not yet in leaf.
            arms_despawn(world, "Hv land strip");
            mt_props_base(world);
            if !before {
                ld_props_base(world);
            }
            ch_winter(world);
        }
    };
    let go = move |world: &mut World, ed: &mut Editor| {
        // The editor's markers off: a dozen people.
        ed.icons = false;
        let hour = 10.0;
        let day = LD_DAY - 2;
        ld_sky(world, day, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: MT_YEAR0,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
        world.insert_resource(ArmsStandIn(
            json!({"chits": 30, "with": {}, "confiscated": [], "stacks": []}),
        ));
        lodge_light_forge(world);
        let _ = call_api(world, "story.quests", json!({}));
        let c = FAIR_CROSS;
        let p = FAIR_PILLORY;
        for args in [
            json!({"act": "quiet"}),
            json!({"act": "at", "cross": [c.x, c.y, c.z], "pillory": [p.x, p.y, p.z]}),
        ] {
            let _ = call_api(world, "story.fair", args);
        }
        engine_script::stranger::restore(
            world,
            engine_script::stranger::Strangers {
                decided: true,
                stranger: true,
                origin: "lapsed_porter".into(),
                host: "Imke Dunmore".into(),
                how: "third_night".into(),
                since_h: 2.0 * 24.0 + 16.0,
                host_h: 4.0 * 24.0 + 19.0,
                received: true,
                received_h: 5.0 * 24.0 + 12.2,
                ..Default::default()
            },
        );
        // Michaelmas kept (SHOT-ONLY), as in Round 77's shots: Corin Wainer the reeve.
        let stations: Vec<String> = ["account", "choose", "fair", "ribbons"]
            .into_iter()
            .map(String::from)
            .collect();
        engine_script::michaelmas::restore(
            world,
            engine_script::michaelmas::Michaelmas {
                asked: true,
                began: true,
                next: stations.len(),
                sent: stations.len(),
                reached: stations.clone(),
                kept: stations,
                account: "found".into(),
                owed: 4,
                vill_paid: true,
                reeve: CM_REEVE.into(),
                chose: "struck".into(),
                hired: vec![CM_SHEPHERD.into()],
                ended: true,
                ..Default::default()
            },
        );
        // Candlemas kept (SHOT-ONLY), as Round 77's shots played it: the player drove
        // Ostrow's horse off the meadow (the grudge), bought Gerda's ewe a truss, stopped the
        // gap and held the lantern in the fold.
        let stations: Vec<String> = ["cm_candles", "cm_mead", "cm_gap", "cm_fold", "cm_count"]
            .into_iter()
            .map(String::from)
            .collect();
        engine_script::candlemas::restore(
            world,
            engine_script::candlemas::Candlemas {
                asked: true,
                began: true,
                next: stations.len(),
                sent: stations.len(),
                home: stations.len(),
                reached: stations.clone(),
                kept: stations,
                plough_light: true,
                horse: "driven".into(),
                ewe: "truss".into(),
                gap: "stopped".into(),
                fold: "lantern".into(),
                count: "vouched".into(),
                ended: true,
                ..Default::default()
            },
        );
        for q in [
            "story.stranger",
            "story.bones",
            "story.sick",
            "story.wounds",
            "story.necromancer",
            "story.revenant",
            "story.curfew",
            "story.offices",
            "story.arms",
            "story.shrine_ale",
            "story.constable",
            "story.bounds",
            "story.harvest",
            "story.michaelmas",
            "story.martinmas",
            "story.christmas",
            "story.candlemas",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        for q in ["story.revenant", "story.necromancer"] {
            let _ = call_api(world, q, json!({"act": "begin", "day": LD_DAY as i64 + 60}));
        }
        if let Some(mut r) = world.get_resource_mut::<engine_script::revenant::Revenant>() {
            r.confessed_h = (day as f64 - 9.0) * 24.0 + 23.4;
            r.righted_h = -1.0;
        }
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        let field = DVec3::new(41.4, 0.0, 34.0);
        ld_api(
            world,
            json!({"act": "at", "stations": {
                "ld_sow": at(field), "ld_harrow": at(field),
                "ld_crows": at(DVec3::new(34.6, 0.0, 36.0)),
                "ld_eggs": at(DVec3::new(31.6, 0.0, 13.6))}}),
        );
        fence_put_player(world, LD_AT_ASKS, LD_HAYWARD_ASKS + DVec3::Y * 0.6);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(OfficesShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        ld_before_moments()
    } else {
        ld_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(37.4, 1.85, 26.6), DVec3::new(40.6, 1.0, 30.2)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..7200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            ld_hold_beasts(w);
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// A bark caught at `spot` once the words held back are let go.
macro_rules! ld_bark {
    ($name:expr, $needle:expr, $spot:expr, $panel:expr, $view:expr) => {
        [
            mc_moment!(
                "",
                |w| {
                    ld_hold_words(w, false);
                    ld_caught(w, $needle, $spot, $panel) || case_since(w) > 40.0
                },
                $view
            ),
            mc_moment!($name, |w| case_since(w) > 0.6, $view),
        ]
    };
}

/// The Lady Day shots' moments (round 78).
fn ld_moments() -> Vec<LiveMoment> {
    let mut m = vec![
        // Two days before: the hayward at the headland.
        mc_moment!("", |w| law_clock(w) > 3.0 && ld_asking(w), ld_ask_view),
        mc_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "About Lady Day", None))
                    || case_since(w) > 25.0
            },
            ld_ask_view
        ),
        mc_moment!(
            "r78_00_about_lady_day",
            |w| case_options(w) || case_since(w) > 60.0,
            ld_ask_view
        ),
        mc_moment!(
            "",
            |w| {
                case_choose(w, "I'll come and help with the sowing.", None) || case_since(w) > 25.0
            },
            ld_ask_view
        ),
        mc_moment!(
            "",
            |w| stranger_said(w, "Wear something", 16.0) && case_since(w) > 1.5,
            ld_ask_view
        ),
        // Lady Day, eight: the sowing.
        mc_moment!("", |w| case_since(w) > 2.0 && ld_station(w, 0), ld_sow_view),
        mc_moment!(
            "",
            |w| ld_caught(w, "Four bushels to the acre", &LD_AT_SOW, None) || case_since(w) > 40.0,
            ld_sow_view
        ),
        mc_moment!("r78_01_four_bushels", |w| case_since(w) > 0.6, ld_sow_view),
    ];
    m.extend(ld_bark!(
        "r78_02_we_ate_the_seed_corn",
        "We ate the seed corn in Lent",
        &LD_AT_SOW,
        None,
        ld_sow_view
    ));
    m.extend([
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, false);
                (ld_talk_open(w, &LD_AT_SOW) && ld_at(w, &LD_AT_SOW, Some("lady_day")))
                    || case_since(w) > 60.0
            },
            ld_sow_view
        ),
        mc_moment!(
            "r78_03_no_seed_for_their_strip",
            |w| case_options(w) || case_since(w) > 60.0,
            ld_strip_view
        ),
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, true);
                (case_choose(w, "I'll buy them a bushel.", None) && ld_at(w, &LD_AT_SEEDED, None))
                    || case_since(w) > 25.0
            },
            ld_strip_view
        ),
    ]);
    m.extend(ld_bark!(
        "r78_04_i_wont_forget_it",
        "I won't forget it.",
        &LD_AT_SEEDED,
        None,
        ld_gerda_view
    ));
    // Nine: the boon harrow and no horse.
    m.extend([
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, false);
                case_since(w) > 2.0 && ld_station(w, 1)
            },
            ld_harrow_view
        ),
        mc_moment!(
            "",
            |w| ld_caught(w, "The harrow behind the sower", &LD_AT_HARROW, None)
                || case_since(w) > 40.0,
            ld_harrow_view
        ),
        mc_moment!(
            "r78_05_the_boon_harrow",
            |w| case_since(w) > 0.6,
            ld_harrow_view
        ),
    ]);
    m.extend(ld_bark!(
        "r78_06_harrow_with_your_teeth",
        "You drove my horse off the meadow",
        &LD_AT_HARROW,
        None,
        ld_ostrow_view
    ));
    m.extend([
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, false);
                (ld_talk_open(w, &LD_AT_HARROW) && ld_at(w, &LD_AT_HARROW, Some("lady_day")))
                    || case_since(w) > 60.0
            },
            ld_headland_view
        ),
        mc_moment!(
            "r78_07_no_horse",
            |w| case_options(w) || case_since(w) > 60.0,
            ld_headland_view
        ),
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, true);
                (case_choose(w, "I'll hire Pim Hale's horse", None) && ld_at(w, &LD_AT_DRAWN, None))
                    || case_since(w) > 25.0
            },
            ld_drawn_view
        ),
    ]);
    m.extend(ld_bark!(
        "r78_08_a_hired_horse",
        "A hired horse on the boon harrow.",
        &LD_AT_DRAWN,
        None,
        ld_drawn_view
    ));
    m.push(mc_moment!(
        "r78_09_the_harrow_behind",
        |w| case_since(w) > 1.0,
        ld_harrow_side_view
    ));
    // Eleven: the rooks.
    m.extend([
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, false);
                case_since(w) > 2.0 && ld_station(w, 2)
            },
            ld_rooks_view
        ),
        mc_moment!(
            "",
            |w| ld_caught(w, "Rooks on the oats.", &LD_AT_ROOKS, None) || case_since(w) > 40.0,
            ld_rooks_view
        ),
        mc_moment!(
            "r78_10_rooks_on_the_oats",
            |w| case_since(w) > 0.6,
            ld_rooks_view
        ),
    ]);
    m.extend(ld_bark!(
        "r78_11_i_only_shut_my_eyes",
        "I only shut my eyes.",
        &LD_AT_ROOKS,
        None,
        ld_crower_view
    ));
    m.extend([
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, false);
                (ld_talk_open(w, &LD_AT_ROOKS) && ld_at(w, &LD_AT_ROOKS, Some("lady_day")))
                    || case_since(w) > 60.0
            },
            ld_rooks_view
        ),
        mc_moment!(
            "r78_12_forty_of_them",
            |w| case_options(w) || case_since(w) > 60.0,
            ld_up_strip_view
        ),
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, true);
                (case_choose(w, "Give me the sling.", Some(true)) && ld_at(w, &LD_AT_SLUNG, None))
                    || case_since(w) > 25.0
            },
            ld_rooks_view
        ),
    ]);
    m.extend(ld_bark!(
        "r78_13_a_good_stone",
        "That was a good stone.",
        &LD_AT_SLUNG,
        None,
        ld_slung_view
    ));
    // Easter, ten: the eggs under the oak.
    m.extend([
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, false);
                case_since(w) > 2.0 && ld_station(w, 3)
            },
            ld_eggs_view
        ),
        mc_moment!(
            "",
            |w| ld_caught(w, "a score of eggs a house", &LD_AT_EGGS, None) || case_since(w) > 40.0,
            ld_eggs_view
        ),
        mc_moment!("r78_14_easter", |w| case_since(w) > 0.6, ld_eggs_view),
    ]);
    m.extend(ld_bark!(
        "r78_15_the_rental_penny",
        "No hens at the saddler's",
        &LD_AT_EGGS,
        None,
        ld_queue_view
    ));
    m.extend(ld_bark!(
        "r78_16_the_fox_had_my_hens",
        "The fox had my hens in Lent.",
        &LD_AT_EGGS,
        None,
        ld_few_view
    ));
    m.extend([
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, false);
                (ld_talk_open(w, &LD_AT_EGGS) && ld_at(w, &LD_AT_EGGS, Some("lady_day")))
                    || case_since(w) > 60.0
            },
            ld_eggs_view
        ),
        mc_moment!(
            "r78_17_no_foxes_on_the_roll",
            |w| case_options(w) || case_since(w) > 60.0,
            ld_reeve_view
        ),
        mc_moment!(
            "",
            |w| {
                ld_hold_words(w, true);
                (case_choose(w, "I'll make up the score.", None)
                    && ld_at(w, &LD_AT_EGGS_GOOD, None))
                    || case_since(w) > 25.0
            },
            ld_eggs_view
        ),
    ]);
    m.extend(ld_bark!(
        "r78_18_my_eggs_paid_for",
        "That's my eggs paid for",
        &LD_AT_EGGS_GOOD,
        Some("lady_day"),
        ld_garr_view
    ));
    m
}

/// The harrow from the strip's side: the tines in the earth, the raked strip behind it.
fn ld_harrow_side_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(36.1, 1.45, 38.7), DVec3::new(41.4, 0.55, 38.7))
}

/// The same places and hours before this round.
fn ld_before_moments() -> Vec<LiveMoment> {
    vec![
        mc_moment!("", |w| law_clock(w) > 3.0 && ld_asking(w), ld_ask_view),
        mc_moment!(
            "r78b_00_nothing_about_lady_day",
            |w| standing_greeted(w) && case_since(w) > 3.0,
            ld_ask_view
        ),
        mc_moment!("", |w| case_since(w) > 2.0 && ld_station(w, 0), ld_sow_view),
        mc_moment!(
            "r78b_01_the_field_at_eight",
            |w| case_since(w) > 10.0,
            ld_sow_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && ld_station(w, 1),
            ld_harrow_view
        ),
        mc_moment!(
            "r78b_02_the_headland_at_nine",
            |w| case_since(w) > 10.0,
            ld_harrow_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && ld_station(w, 2),
            ld_rooks_view
        ),
        mc_moment!(
            "r78b_03_the_west_strip_at_eleven",
            |w| case_since(w) > 10.0,
            ld_rooks_view
        ),
        mc_moment!(
            "",
            |w| case_since(w) > 2.0 && ld_station(w, 3),
            ld_eggs_view
        ),
        mc_moment!(
            "r78b_04_easter_under_the_oak",
            |w| case_since(w) > 10.0,
            ld_eggs_view
        ),
    ]
}
