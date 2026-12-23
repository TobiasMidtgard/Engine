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
