//! Ready-made rocket designs.
//!
//! | Design | What |
//! |---|---|
//! | [`heavy_reference`] | A three-stage heavy launcher with the Saturn V's published masses, engines and staging (AS-506), so a flight can be checked against Apollo 11's measured ascent |
//! | [`light_launcher`] | A two-stage kerosene launcher for small satellites: 9 engines below, one vacuum engine above, a payload fairing |
//! | [`sounding_rocket`] | A finned single-stage solid rocket: steered by its fins alone, it shows the air's weathervaning |
//!
//! Positions are craft-local with y = 0 at the bottom of the engines (stand the body on its
//! pad there). The looks are the vehicle creator's; these give the physics its numbers.

use engine_core::math::Vec3;

use super::design::{
    DecouplerSpec, EngineSpec, FinSpec, HeatShieldSpec, ParachuteSpec, PartKind, PartSpec,
    Propellant, RcsSpec, ReactionWheelSpec, RocketDesign, StageEvent, TankSpec,
};

/// Every preset by name, with a line on what it is.
pub const PRESETS: &[(&str, &str)] = &[
    (
        "heavy_reference",
        "Three-stage heavy launcher with Saturn V (AS-506) masses and engines: 2 940 t, 34 MN.",
    ),
    (
        "light_launcher",
        "Two-stage kerosene launcher: 9 × 160 kN, vacuum upper stage, 1 t to low orbit.",
    ),
    (
        "sounding_rocket",
        "Finned solid sounding rocket: 1.2 t, about 100 km straight up.",
    ),
];

/// A preset by name.
pub fn preset(name: &str) -> Option<RocketDesign> {
    match name {
        "heavy_reference" => Some(heavy_reference()),
        "light_launcher" => Some(light_launcher()),
        "sounding_rocket" => Some(sounding_rocket()),
        _ => None,
    }
}

struct Builder {
    parts: Vec<PartSpec>,
}

impl Builder {
    fn add(&mut self, p: PartSpec) -> u32 {
        let i = self.parts.len() as u32;
        self.parts.push(PartSpec { part: i, ..p });
        i
    }
}

fn part(
    name: &str,
    kind: PartKind,
    parent: Option<u32>,
    y: f32,
    len: f32,
    r: f32,
    dry: f32,
) -> PartSpec {
    PartSpec {
        catalog: name.to_lowercase().replace(' ', "_"),
        name: name.into(),
        kind,
        parent,
        position: Vec3::new(0.0, y, 0.0),
        radius_m: r,
        length_m: len,
        dry_mass_kg: dry,
        ..Default::default()
    }
}

/// The F-1 class first-stage engine: 6.77 MN at sea level, Isp 263 s / 304 s.
fn f1(gimbal: f32) -> EngineSpec {
    EngineSpec {
        thrust_vac_n: 7_770_000.0,
        thrust_sl_n: 6_770_000.0,
        isp_vac_s: 304.0,
        isp_sl_s: 263.0,
        gimbal_deg: gimbal,
        // The F-1 could not throttle; the stage's center engine was shut down early instead to
        // hold the acceleration near 4 g. A 70 % floor stands in for that.
        throttle_min: 0.7,
        propellant: Propellant::Kerolox,
        ignitions: 1,
        spool_s: 3.0,
        axis: Vec3::Y,
        nozzle_radius_m: 1.85,
        nozzles: Vec::new(),
    }
}

/// The J-2 class hydrogen engine: 1.033 MN, Isp 421 s in vacuum, two ignitions.
fn j2(gimbal: f32, ignitions: u32) -> EngineSpec {
    EngineSpec {
        thrust_vac_n: 1_033_000.0,
        thrust_sl_n: 486_000.0,
        isp_vac_s: 421.0,
        isp_sl_s: 200.0,
        gimbal_deg: gimbal,
        throttle_min: 1.0,
        propellant: Propellant::Hydrolox,
        ignitions,
        spool_s: 3.0,
        axis: Vec3::Y,
        nozzle_radius_m: 1.0,
        nozzles: Vec::new(),
    }
}

/// A three-stage heavy launcher with the Saturn V's numbers (Apollo 11, AS-506): five F-1
/// class engines under 2 140 t of kerosene and oxygen, five J-2 class engines under 444 t of
/// hydrogen and oxygen, one restartable J-2 under 107 t, and a 49 t payload (crew capsule,
/// service module, lander) under an escape tower. 2 940 t at liftoff, 111 m tall.
///
/// Staging presses: 1 lights the first stage; 2 lets the clamps go; 3 drops the first stage
/// and lights the second; 4 drops the escape tower; 5 drops the second stage and lights the
/// third.
pub fn heavy_reference() -> RocketDesign {
    let mut b = Builder { parts: Vec::new() };
    let cm = b.add(PartSpec {
        top_radius_m: 0.35,
        // Apollo's centre of mass sat 1.04 m up from the shield's face and off the axis, which
        // trimmed it about 20° off the wind at a lift-to-drag of 0.30 (SP-4029). Newtonian
        // flow over this shape gives that lift-to-drag 0.115 m off the axis (Apollo's was
        // about 0.14 m: the theory over-states the lift a little). The part is 3.5 m long,
        // its centre 1.75 m up.
        mass_offset_m: Vec3::new(0.115, 1.04 - 1.75, 0.0),
        heat_shield: Some(HeatShieldSpec {
            nose_radius_m: 4.7,
            ..Default::default()
        }),
        // Three mains, reefed as they open, at 3 km under the drogues (below), as Apollo's.
        parachute: Some(ParachuteSpec {
            area_m2: 3.0 * 455.0,
            deploy_altitude_m: 3_000.0,
            max_q_pa: 10_000.0,
            ..Default::default()
        }),
        rcs: Some(RcsSpec::default()),
        // Propellant for the attitude thrusters of the capsule and the service module
        // (Apollo carried about 0.6 t in the service module's four quads and the capsule's
        // own two rings), counted in the capsule's 5.0 t (Apollo 8's weighed 4 979 kg at
        // entry).
        tank: Some(TankSpec::full(Propellant::Monoprop, 600.0)),
        stage: 9,
        ..part(
            "Crew capsule",
            PartKind::Command,
            None,
            108.8,
            3.5,
            1.96,
            4_400.0,
        )
    });
    // Two drogues out of the capsule's nose at 7.3 km, steadying and slowing it for the
    // mains (Apollo's: 16.5 ft conical ribbon canopies, opened at about 175 m/s).
    b.add(PartSpec {
        parachute: Some(ParachuteSpec {
            area_m2: 2.0 * 19.8,
            cd: 0.6,
            deploy_altitude_m: 7_300.0,
            max_q_pa: 20_000.0,
            ..Default::default()
        }),
        stage: 9,
        ..part(
            "Drogue parachutes",
            PartKind::Structure,
            Some(cm),
            110.4,
            0.3,
            0.35,
            40.0,
        )
    });
    b.add(PartSpec {
        decoupler: Some(DecouplerSpec {
            impulse_ns: 20_000.0,
            cut_parent: true,
        }),
        stage: 3,
        top_radius_m: 0.3,
        ..part(
            "Escape tower",
            PartKind::Structure,
            Some(cm),
            115.6,
            10.0,
            0.6,
            4_170.0,
        )
    });
    // The capsule leaves its service module a quarter of an hour before the air (Apollo
    // separated them at about EI - 15 min).
    let cm_sep = b.add(PartSpec {
        decoupler: Some(DecouplerSpec {
            impulse_ns: 4_000.0,
            cut_parent: true,
        }),
        stage: 8,
        ..part(
            "Service module separator",
            PartKind::Decoupler,
            Some(cm),
            107.02,
            0.04,
            1.96,
            20.0,
        )
    });
    let sm = b.add(PartSpec {
        tank: Some(TankSpec::full(Propellant::Hypergolic, 18_400.0)),
        engine: Some(EngineSpec {
            thrust_vac_n: 91_000.0,
            thrust_sl_n: 40_000.0,
            isp_vac_s: 314.0,
            isp_sl_s: 140.0,
            gimbal_deg: 4.0,
            throttle_min: 1.0,
            propellant: Propellant::Hypergolic,
            ignitions: 50,
            spool_s: 0.5,
            axis: Vec3::Y,
            nozzle_radius_m: 1.0,
            nozzles: Vec::new(),
        }),
        wheel: Some(ReactionWheelSpec { torque_nm: 0.0 }),
        rcs: Some(RcsSpec::default()),
        stage: 7,
        ..part(
            "Service module",
            PartKind::Tank,
            Some(cm_sep),
            103.3,
            7.4,
            1.96,
            6_620.0,
        )
    });
    let sep = b.add(PartSpec {
        decoupler: Some(DecouplerSpec::default()),
        stage: 6,
        ..part(
            "Capsule separator",
            PartKind::Decoupler,
            Some(sm),
            99.5,
            0.2,
            1.96,
            50.0,
        )
    });
    let sla = b.add(PartSpec {
        top_radius_m: 1.96,
        ..part(
            "Lander adapter",
            PartKind::Structure,
            Some(sep),
            95.2,
            8.5,
            3.3,
            1_840.0 + 15_100.0,
        )
    });
    // The auxiliary propulsion system's propellant rides here (about 0.6 t in its two
    // modules), counted in the third stage's dry mass.
    let iu = b.add(PartSpec {
        tank: Some(TankSpec::full(Propellant::Monoprop, 570.0)),
        ..part(
            "Instrument ring",
            PartKind::Probe,
            Some(sla),
            90.5,
            0.9,
            3.3,
            2_040.0,
        )
    });
    let s4 = b.add(PartSpec {
        tank: Some(TankSpec::full(Propellant::Hydrolox, 106_900.0)),
        // The auxiliary propulsion system: two modules on the aft skirt, each with three
        // 667 N attitude thrusters (pitch, yaw and roll), to turn the stack for the
        // translunar injection and hold it there while the J-2 is quiet.
        rcs: Some(RcsSpec {
            thrust_n: 667.0,
            nozzles: 6,
            isp_s: 230.0,
            propellant: Propellant::Monoprop,
        }),
        ..part(
            "Third stage tank",
            PartKind::Tank,
            Some(iu),
            81.1,
            17.9,
            3.3,
            9_130.0,
        )
    });
    b.add(PartSpec {
        engine: Some(j2(7.0, 2)),
        stage: 4,
        ..part(
            "Third stage engine",
            PartKind::Engine,
            Some(s4),
            70.5,
            3.4,
            1.0,
            1_600.0,
        )
    });
    let is2 = b.add(PartSpec {
        decoupler: Some(DecouplerSpec {
            impulse_ns: 60_000.0,
            cut_parent: true,
        }),
        top_radius_m: 3.3,
        stage: 4,
        ..part(
            "Second interstage",
            PartKind::Decoupler,
            Some(s4),
            69.4,
            5.6,
            5.05,
            3_700.0,
        )
    });
    let s2 = b.add(PartSpec {
        tank: Some(TankSpec::full(Propellant::Hydrolox, 444_000.0)),
        ..part(
            "Second stage tank",
            PartKind::Tank,
            Some(is2),
            56.95,
            19.3,
            5.05,
            31_000.0,
        )
    });
    for k in 0..5 {
        let (x, z, gimbal) = engine_ring(k, 2.7);
        b.add(PartSpec {
            position: Vec3::new(x, 45.6, z),
            engine: Some(j2(gimbal, 1)),
            stage: 2,
            ..part(
                "Second stage engine",
                PartKind::Engine,
                Some(s2),
                0.0,
                3.4,
                1.0,
                1_600.0,
            )
        });
    }
    let is1 = b.add(PartSpec {
        decoupler: Some(DecouplerSpec {
            impulse_ns: 150_000.0,
            cut_parent: true,
        }),
        stage: 2,
        ..part(
            "First interstage",
            PartKind::Decoupler,
            Some(s2),
            44.5,
            5.6,
            5.05,
            5_200.0,
        )
    });
    let s1 = b.add(PartSpec {
        tank: Some(TankSpec::full(Propellant::Kerolox, 2_140_000.0)),
        fins: Some(FinSpec {
            area_m2: 7.4,
            count: 4,
            span_m: 2.9,
            steerable: false,
            max_deflection_deg: 0.0,
            deploys: false,
        }),
        ..part(
            "First stage tank",
            PartKind::Tank,
            Some(is1),
            23.7,
            35.8,
            5.05,
            95_000.0,
        )
    });
    for k in 0..5 {
        let (x, z, gimbal) = engine_ring(k, 3.6);
        b.add(PartSpec {
            position: Vec3::new(x, 2.9, z),
            engine: Some(f1(gimbal.min(6.0))),
            stage: 0,
            ..part(
                "First stage engine",
                PartKind::Engine,
                Some(s1),
                0.0,
                5.8,
                1.85,
                8_400.0,
            )
        });
    }
    b.add(PartSpec {
        position: Vec3::new(7.5, 6.0, 0.0),
        stage: 1,
        ..part(
            "Hold-down arms",
            PartKind::LaunchClamp,
            Some(s1),
            0.0,
            4.0,
            0.5,
            1.0,
        )
    });
    RocketDesign {
        name: "Heavy reference".into(),
        parts: b.parts,
        stages: Vec::new(),
    }
    .with_stage_names(&[
        "First stage ignition",
        "Liftoff",
        "First stage separation, second stage ignition",
        "Escape tower jettison",
        "Second stage separation, third stage ignition",
        "Capsule separation",
        "Service engine",
        "Service module separation",
        "Parachutes",
    ])
}

/// Engine `k` of five: one in the middle (fixed), four around it that swivel.
fn engine_ring(k: u32, radius: f32) -> (f32, f32, f32) {
    if k == 0 {
        (0.0, 0.0, 0.0)
    } else {
        let a = (k as f32 - 1.0) * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
        (radius * a.cos(), radius * a.sin(), 6.0)
    }
}

/// A two-stage kerosene launcher for small satellites: nine 160 kN engines below, one 110 kN
/// vacuum engine above, a satellite under a fairing. 120 t at liftoff, 1 t to low orbit.
pub fn light_launcher() -> RocketDesign {
    let mut b = Builder { parts: Vec::new() };
    let sat = b.add(PartSpec {
        wheel: Some(ReactionWheelSpec { torque_nm: 400.0 }),
        rcs: Some(RcsSpec {
            thrust_n: 22.0,
            nozzles: 12,
            isp_s: 220.0,
            propellant: Propellant::Monoprop,
        }),
        tank: Some(TankSpec::full(Propellant::Monoprop, 60.0)),
        ..part("Satellite", PartKind::Probe, None, 33.0, 1.8, 0.9, 1_000.0)
    });
    for side in [-1.0f32, 1.0] {
        b.add(PartSpec {
            position: Vec3::new(side * 0.6, 34.2, 0.0),
            top_radius_m: 0.15,
            stage: 2,
            ..part(
                "Fairing half",
                PartKind::Fairing,
                Some(sat),
                0.0,
                5.0,
                1.2,
                220.0,
            )
        });
    }
    let sep = b.add(PartSpec {
        decoupler: Some(DecouplerSpec::default()),
        stage: 4,
        ..part(
            "Payload separator",
            PartKind::Decoupler,
            Some(sat),
            31.9,
            0.3,
            0.9,
            30.0,
        )
    });
    let t2 = b.add(PartSpec {
        tank: Some(TankSpec::full(Propellant::Kerolox, 14_000.0)),
        ..part(
            "Upper stage tank",
            PartKind::Tank,
            Some(sep),
            28.0,
            7.5,
            1.2,
            1_100.0,
        )
    });
    b.add(PartSpec {
        engine: Some(EngineSpec {
            thrust_vac_n: 110_000.0,
            thrust_sl_n: 40_000.0,
            isp_vac_s: 343.0,
            isp_sl_s: 120.0,
            gimbal_deg: 5.0,
            throttle_min: 0.6,
            propellant: Propellant::Kerolox,
            ignitions: 3,
            spool_s: 1.0,
            axis: Vec3::Y,
            nozzle_radius_m: 0.6,
            nozzles: Vec::new(),
        }),
        stage: 3,
        ..part(
            "Vacuum engine",
            PartKind::Engine,
            Some(t2),
            23.0,
            2.5,
            0.6,
            180.0,
        )
    });
    let is = b.add(PartSpec {
        decoupler: Some(DecouplerSpec {
            impulse_ns: 8_000.0,
            cut_parent: true,
        }),
        stage: 3,
        ..part(
            "Interstage",
            PartKind::Decoupler,
            Some(t2),
            22.6,
            3.3,
            1.2,
            400.0,
        )
    });
    let t1 = b.add(PartSpec {
        tank: Some(TankSpec::full(Propellant::Kerolox, 96_000.0)),
        fins: Some(FinSpec {
            area_m2: 1.2,
            count: 4,
            span_m: 0.9,
            steerable: true,
            max_deflection_deg: 20.0,
            deploys: false,
        }),
        ..part(
            "First stage tank",
            PartKind::Tank,
            Some(is),
            11.6,
            18.7,
            1.2,
            5_400.0,
        )
    });
    for k in 0..9 {
        let (x, z) = if k == 0 {
            (0.0, 0.0)
        } else {
            let a = (k - 1) as f32 / 8.0 * std::f32::consts::TAU;
            (0.8 * a.cos(), 0.8 * a.sin())
        };
        b.add(PartSpec {
            position: Vec3::new(x, 1.1, z),
            engine: Some(EngineSpec {
                thrust_vac_n: 175_000.0,
                thrust_sl_n: 160_000.0,
                isp_vac_s: 312.0,
                isp_sl_s: 285.0,
                gimbal_deg: 6.0,
                throttle_min: 0.55,
                propellant: Propellant::Kerolox,
                ignitions: 1,
                spool_s: 1.2,
                axis: Vec3::Y,
                nozzle_radius_m: 0.22,
                nozzles: Vec::new(),
            }),
            stage: 0,
            ..part(
                "Booster engine",
                PartKind::Engine,
                Some(t1),
                0.0,
                2.2,
                0.25,
                120.0,
            )
        });
    }
    b.add(PartSpec {
        position: Vec3::new(2.5, 2.0, 0.0),
        stage: 1,
        ..part(
            "Hold-down arms",
            PartKind::LaunchClamp,
            Some(t1),
            0.0,
            2.0,
            0.3,
            1.0,
        )
    });
    RocketDesign {
        name: "Light launcher".into(),
        parts: b.parts,
        stages: Vec::new(),
    }
    .with_stage_names(&[
        "Ignition",
        "Liftoff",
        "Fairing jettison",
        "Stage separation, upper stage ignition",
        "Payload release",
    ])
}

/// A finned single-stage solid sounding rocket (1.2 t): no gimbal, no wheels; its fins keep
/// it pointed into the airflow, as real sounding rockets fly.
pub fn sounding_rocket() -> RocketDesign {
    let mut b = Builder { parts: Vec::new() };
    let nose = b.add(PartSpec {
        top_radius_m: 0.0,
        parachute: Some(ParachuteSpec {
            area_m2: 60.0,
            deploy_altitude_m: 4_000.0,
            ..Default::default()
        }),
        stage: 1,
        ..part("Nose cone", PartKind::NoseCone, None, 9.4, 1.6, 0.23, 60.0)
    });
    let motor = b.add(PartSpec {
        tank: Some(TankSpec::full(Propellant::Solid, 900.0)),
        engine: Some(EngineSpec {
            thrust_vac_n: 52_000.0,
            thrust_sl_n: 48_000.0,
            isp_vac_s: 255.0,
            isp_sl_s: 235.0,
            gimbal_deg: 0.0,
            throttle_min: 1.0,
            propellant: Propellant::Solid,
            ignitions: 1,
            spool_s: 0.3,
            axis: Vec3::Y,
            nozzle_radius_m: 0.18,
            nozzles: Vec::new(),
        }),
        fins: Some(FinSpec {
            area_m2: 0.22,
            count: 4,
            span_m: 0.4,
            steerable: false,
            max_deflection_deg: 0.0,
            deploys: false,
        }),
        stage: 0,
        ..part(
            "Solid motor",
            PartKind::Booster,
            Some(nose),
            4.3,
            8.6,
            0.23,
            180.0,
        )
    });
    let _ = motor;
    RocketDesign {
        name: "Sounding rocket".into(),
        parts: b.parts,
        stages: Vec::new(),
    }
    .with_stage_names(&["Ignition", "Arm parachute"])
}

impl RocketDesign {
    /// Name the staging presses of a design whose `stages` come from part numbers.
    pub fn with_stage_names(mut self, names: &[&str]) -> Self {
        let mut seq = self.sequence();
        for (e, n) in seq.iter_mut().zip(names) {
            e.name = (*n).into();
        }
        self.stages = seq
            .into_iter()
            .map(|e| StageEvent {
                name: e.name,
                activate: e.activate,
            })
            .collect();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::super::design::{G0, SEA_LEVEL_PA, stage_stats};
    use super::*;

    /// The reference launcher weighs what AS-506 did and lifts off at its thrust-to-weight.
    #[test]
    fn heavy_reference_matches_the_saturn_v_numbers() {
        let d = heavy_reference();
        assert!(d.check().is_empty(), "{:?}", d.check());
        let m = d.launch_mass_kg();
        assert!((m - 2_938_000.0).abs() < 30_000.0, "liftoff mass {m}");
        let s = stage_stats(&d, G0, SEA_LEVEL_PA);
        assert_eq!(s.len(), 9);
        // Lit on the pad: 5 × 6.77 MN.
        assert!((s[0].thrust_n - 33.85e6).abs() < 1e5, "{}", s[0].thrust_n);
        assert!(s[0].burn_time_s == 0.0, "clamps go at once in the plan");
        assert!((s[1].twr_start - 1.17).abs() < 0.03, "{}", s[1].twr_start);
        // The first stage burns for about 2.7 minutes at full thrust (AS-506: 161 s with its
        // center engine out early).
        assert!(
            s[1].burn_time_s > 150.0 && s[1].burn_time_s < 175.0,
            "{}",
            s[1].burn_time_s
        );
        let vac = stage_stats(&d, G0, 0.0);
        let total: f32 = vac.iter().map(|s| s.delta_v_vac_mps).sum();
        // Low orbit, the Moon and home again (the service module's 2.8 km/s included).
        assert!(total > 14_000.0 && total < 17_000.0, "{total}");
        println!("{vac:#?}");
    }

    #[test]
    fn presets_are_sound() {
        for (name, _) in PRESETS {
            let d = preset(name).unwrap();
            assert!(d.check().is_empty(), "{name}: {:?}", d.check());
            let s = stage_stats(&d, G0, SEA_LEVEL_PA);
            let lift = s.iter().find(|s| s.thrust_n > 0.0).unwrap();
            assert!(lift.twr_start > 1.1, "{name} cannot lift off: {lift:?}");
        }
    }
}
