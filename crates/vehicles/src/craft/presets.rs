//! Designs to start from: two cars, a speedboat, an airship, a propeller plane, a twin-jet,
//! a heavy launcher with boosters and a guided missile. Every one is a plain [`CraftDesign`]
//! built from catalogue parts, so the creator opens and edits them like any saved design.

use engine_core::math::Vec3;

use super::catalog::PartKind;
use super::engine;
use super::loft::{Loft, Skin, Station};
use super::{
    Attach, CraftDesign, CraftKind, DECAL_ACCENT, DECAL_PRIMARY, DECAL_SECONDARY, Decal, Livery,
    Part, Symmetry, resolve,
};

/// Every preset by name.
pub fn all() -> Vec<(&'static str, CraftDesign)> {
    vec![
        ("coupe", coupe()),
        ("saloon", saloon()),
        ("van", van()),
        ("buggy", buggy()),
        ("pickup", pickup()),
        ("speedboat", speedboat()),
        ("airship", airship()),
        ("prop_plane", prop_plane()),
        ("floatplane", floatplane()),
        ("twin_jet", twin_jet()),
        ("jet_fighter", jet_fighter()),
        ("heavy_launcher", heavy_launcher()),
        ("moon_lander", moon_lander()),
        ("reusable_launcher", reusable_launcher()),
        ("crew_launcher", crew_launcher()),
        ("missile", missile()),
        ("orbital_station", orbital_station()),
        ("splashdown_capsule", splashdown_capsule()),
        ("levium_skiff", levium_skiff()),
    ]
}

fn made_of(mut p: Part, material: &str) -> Part {
    p.material = material.into();
    p
}

/// An orbital station: a lattice truss with four solar wings and radiators across it, a crew
/// module with its life support rack, control moment gyros and an inflatable on the side
/// with the visitors' docking port on its end, a spinning gravity ring
/// on a docking port above it, and a cupola on the ring's hub.
pub fn orbital_station() -> CraftDesign {
    let mut d = CraftDesign::new("Orbital station", CraftKind::Spaceship);
    d.livery = Livery {
        primary: 0xe9e7e0,
        secondary: 0x2b3a55,
        accent: 0xc8452c,
        trim: 0x8a8f96,
        ..Livery::default()
    };
    let truss = d.add(
        on(
            part(PartKind::Truss, &[("length", 48.0), ("width", 2.6)]),
            Attach::default().with_rotation(Vec3::new(0.0, 0.0, 90.0)),
        ),
        None,
    );
    for along in [0.04, 0.96] {
        d.add(
            sym(
                on(
                    part(
                        PartKind::SolarPanel,
                        &[("area", 170.0), ("aspect", 3.6), ("cells", 0.0)],
                    ),
                    Attach::surface(along, 90.0).with_rotation(Vec3::new(90.0, 0.0, 0.0)),
                ),
                Symmetry::radial(2),
            ),
            Some(truss),
        );
    }
    for along in [0.3, 0.7] {
        d.add(
            sym(
                on(
                    part(PartKind::Radiator, &[("area", 60.0), ("temp_k", 290.0)]),
                    Attach::surface(along, 90.0).with_rotation(Vec3::new(90.0, 0.0, 0.0)),
                ),
                Symmetry::radial(2),
            ),
            Some(truss),
        );
    }
    d.add(
        on(
            part(
                PartKind::Antenna,
                &[
                    ("kind", 1.0),
                    ("diameter", 3.0),
                    ("band", 2.0),
                    ("power_w", 100.0),
                ],
            ),
            Attach::surface(0.64, 0.0),
        ),
        Some(truss),
    );
    d.add(
        on(
            part(
                PartKind::Battery,
                &[("capacity_kwh", 60.0), ("chemistry", 0.0)],
            ),
            Attach::surface(0.42, 270.0),
        ),
        Some(truss),
    );
    let core = d.add(
        on(
            part(
                PartKind::Habitat,
                &[
                    ("kind", 0.0),
                    ("radius", 2.1),
                    ("length", 9.0),
                    ("crew", 4.0),
                ],
            ),
            Attach::surface(0.5, 0.0).with_child_node("bottom"),
        ),
        Some(truss),
    );
    let inflatable = d.add(
        on(
            part(
                PartKind::Habitat,
                &[
                    ("kind", 1.0),
                    ("radius", 3.2),
                    ("length", 6.0),
                    ("crew", 2.0),
                ],
            ),
            Attach::surface(0.55, 90.0).with_child_node("bottom"),
        ),
        Some(core),
    );
    // The visitors' port, on the inflatable's end: the station holds it facing back along its
    // orbit, and crew ships come in to it from behind.
    d.add(
        on(
            part(PartKind::DockingPort, &[("radius", 0.8)]),
            Attach::node("top"),
        ),
        Some(inflatable),
    );
    // Control moment gyros to hold the station's attitude without propellant.
    d.add(
        on(
            part(
                PartKind::ReactionWheel,
                &[("radius", 0.9), ("torque_knm", 40.0)],
            ),
            Attach::surface(0.7, 270.0),
        ),
        Some(core),
    );
    d.add(
        on(
            part(
                PartKind::LifeSupport,
                &[("kind", 1.0), ("crew", 18.0), ("days", 180.0)],
            ),
            Attach::surface(0.35, 270.0),
        ),
        Some(core),
    );
    let dock = d.add(
        on(
            part(PartKind::DockingPort, &[("radius", 0.8)]),
            Attach::node("top"),
        ),
        Some(core),
    );
    let ring = d.add(
        on(
            part(
                PartKind::Habitat,
                &[
                    ("kind", 3.0),
                    ("radius", 8.0),
                    ("length", 7.0),
                    ("crew", 12.0),
                    ("spin_rpm", 4.0),
                ],
            ),
            Attach::node("top"),
        ),
        Some(dock),
    );
    d.add(
        on(
            part(
                PartKind::Habitat,
                &[
                    ("kind", 2.0),
                    ("radius", 1.4),
                    ("length", 1.6),
                    ("crew", 0.0),
                ],
            ),
            Attach::node("top"),
        ),
        Some(ring),
    );
    d
}

/// A crew capsule back from orbit, afloat on its uprighting bags: a PICA heat shield, its
/// parachutes packed, uprighting bags round its shoulder and on its nose.
pub fn splashdown_capsule() -> CraftDesign {
    let mut d = CraftDesign::new("Splashdown capsule", CraftKind::Boat);
    d.livery = Livery {
        primary: 0xeeeeea,
        secondary: 0x202227,
        accent: 0xd86a2a,
        trim: 0x8a8f96,
        ..Livery::default()
    };
    let capsule = d.add(
        part(
            PartKind::Capsule,
            &[("radius", 1.95), ("height", 3.4), ("crew", 4.0)],
        ),
        None,
    );
    d.add(
        on(
            // One big main: about 9 m/s at splashdown (Apollo came down at 8.5 under three).
            part(PartKind::Parachute, &[("canopy_m", 45.0), ("radius", 0.5)]),
            Attach::node("top"),
        ),
        Some(capsule),
    );
    d.add(
        made_of(
            on(
                part(
                    PartKind::HeatShield,
                    &[("radius", 1.95), ("thickness_cm", 7.0)],
                ),
                Attach::node("bottom"),
            ),
            "pica",
        ),
        Some(capsule),
    );
    // Uprighting bags: four round the shoulder keep it off its side, three on the nose stop
    // it floating upside down (Apollo's "stable 2"). Stowed (switched off) they do neither.
    d.add(
        sym(
            on(
                part(PartKind::Float, &[("kind", 1.0), ("radius", 1.0)]),
                Attach::surface(0.6, 45.0),
            ),
            Symmetry::radial(4),
        ),
        Some(capsule),
    );
    d.add(
        sym(
            on(
                part(PartKind::Float, &[("kind", 1.0), ("radius", 0.8)]),
                Attach::surface(0.98, 0.0),
            ),
            Symmetry::radial(3),
        ),
        Some(capsule),
    );
    d.add(
        on(
            part(PartKind::Float, &[("kind", 2.0), ("radius", 0.22)]),
            Attach::surface(0.9, 0.0),
        ),
        Some(capsule),
    );
    capsule_marks(&mut d);
    d
}

/// A skiff that flies on levium, an exotic crystal that repels gravity: its hull of it
/// carries the gondola, engines and fins, and the pilot turns the field up and down.
pub fn levium_skiff() -> CraftDesign {
    let mut d = CraftDesign::new("Levium skiff", CraftKind::Airship);
    d.livery = Livery {
        primary: 0xdfe6ea,
        secondary: 0x1d3f6e,
        accent: 0x0f7c8a,
        trim: 0x3a3f47,
        ..Livery::default()
    };
    let hull = d.add(
        made_of(
            on(
                part(
                    PartKind::Custom,
                    &[
                        ("shape", 3.0),
                        ("function", 0.0),
                        ("length", 16.0),
                        ("radius_bottom", 2.2),
                        ("wall_mm", 20.0),
                    ],
                ),
                Attach::default().with_rotation(Vec3::new(-90.0, 0.0, 0.0)),
            ),
            "levium",
        ),
        None,
    );
    d.add(
        paint(
            on(
                part(
                    PartKind::Gondola,
                    &[("length", 6.5), ("width", 2.4), ("height", 2.0)],
                ),
                Attach::surface(0.6, 90.0).with_out(-0.2),
            ),
            1,
        ),
        Some(hull),
    );
    let prop = d.add(
        sym(
            on(
                part(
                    PartKind::Propeller,
                    &with(
                        engine::standard_params(PartKind::Propeller, "Flat-6 air-cooled"),
                        &[("reduction", 1.45), ("diameter", 2.2), ("blades", 3.0)],
                    ),
                ),
                // On the hull's flanks, level with the centre of mass: thrust there
                // doesn't pitch the skiff, which hangs from its field almost at its
                // own centre.
                Attach::surface(0.42, 0.0)
                    .with_child_node("pylon")
                    .with_out(0.6),
            ),
            Symmetry::MIRROR,
        ),
        Some(hull),
    );
    aim(&mut d, prop, Vec3::Y, Vec3::NEG_Z);
    d.add(
        paint(
            sym(
                on(
                    part(
                        PartKind::Fin,
                        &[
                            ("span", 2.2),
                            ("root_chord", 3.2),
                            ("tip_chord", 1.8),
                            ("sweep_deg", 35.0),
                            ("control", 1.0),
                            ("hinge", 0.32),
                        ],
                    ),
                    Attach::surface(0.1, 0.0).with_out(-0.1),
                ),
                Symmetry::radial(4),
            ),
            2,
        ),
        Some(hull),
    );
    d
}

/// A preset by name.
pub fn by_name(name: &str) -> Option<CraftDesign> {
    all().into_iter().find(|(n, _)| *n == name).map(|(_, d)| d)
}

/// A standard engine's params with some of them changed (or the vehicle's own added).
fn with(
    mut base: Vec<(&'static str, f32)>,
    extra: &[(&'static str, f32)],
) -> Vec<(&'static str, f32)> {
    for &(k, v) in extra {
        match base.iter_mut().find(|(b, _)| *b == k) {
            Some(slot) => slot.1 = v,
            None => base.push((k, v)),
        }
    }
    base
}

fn part(kind: PartKind, params: &[(&str, f32)]) -> Part {
    let mut p = Part::new(kind);
    for (k, v) in params {
        p.set(k, *v);
    }
    p
}

fn on(mut p: Part, attach: Attach) -> Part {
    p.attach = attach;
    p
}

fn sym(mut p: Part, s: Symmetry) -> Part {
    p.symmetry = s;
    p
}

fn stage(mut p: Part, n: u32) -> Part {
    p.stage = Some(n);
    p
}

fn paint(mut p: Part, slot: u8) -> Part {
    p.paint = slot;
    p
}

/// Turn part `id` (by multiples of 90° about its own axes) so its local `axis` points along
/// craft `want` as closely as possible (engines that must push forward).
pub fn aim(design: &mut CraftDesign, id: u32, axis: Vec3, want: Vec3) {
    let base = design
        .part(id)
        .map(|p| p.attach.rotation_deg)
        .unwrap_or(Vec3::ZERO);
    let mut best = (f32::MIN, base);
    for x in 0..4 {
        for y in 0..4 {
            for z in 0..4 {
                let deg = base + Vec3::new(x as f32, y as f32, z as f32) * 90.0;
                if let Some(p) = design.part_mut(id) {
                    p.attach.rotation_deg = deg;
                }
                let placed = resolve(design);
                if let Some(pl) = placed.iter().find(|p| p.source == id && p.copy == 0) {
                    // Prefer the smallest turn among equals.
                    let score = pl.dir_to_craft(axis).dot(want) - 1e-4 * (x + y + z) as f32;
                    if score > best.0 {
                        best = (score, deg);
                    }
                }
            }
        }
    }
    if let Some(p) = design.part_mut(id) {
        p.attach.rotation_deg = best.1;
    }
}

/// A front-engined, rear-drive sports coupé.
pub fn coupe() -> CraftDesign {
    let mut d = CraftDesign::new("Coupe", CraftKind::Car);
    d.livery = Livery {
        primary: 0xb3121d,
        secondary: 0x16181c,
        accent: 0xd8d8d8,
        trim: 0x2b2d31,
        stripes: 1,
        ..Livery::default()
    };
    let body = d.add(
        part(
            PartKind::CarBody,
            &[
                ("style", 0.0),
                ("length", 4.45),
                ("width", 1.88),
                ("height", 1.18),
                ("wheelbase", 2.62),
                ("cabin", 0.42),
                ("clearance", 0.12),
                ("wheel_radius", 0.34),
            ],
        ),
        None,
    );
    let wheel = |steer: f32, drive: f32, w: f32| {
        part(
            PartKind::Wheel,
            &[
                ("radius", 0.335),
                ("width", w),
                ("travel", 0.18),
                ("steer", steer),
                ("drive", drive),
                ("compound", 1.0),
                ("camber", -1.5),
                ("pads", 1.0),
            ],
        )
    };
    d.add(
        sym(
            on(wheel(1.0, 0.0, 0.245), Attach::node("wheel_front")),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        sym(
            on(wheel(0.0, 1.0, 0.275), Attach::node("wheel_rear")),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        on(
            part(
                PartKind::Motor,
                &with(
                    engine::standard_params(PartKind::Motor, "5.0 V8"),
                    &[("gears", 7.0)],
                ),
            ),
            Attach::node("engine"),
        ),
        Some(body),
    );
    d
}

/// A four-door, all-wheel-drive sports saloon on all-season tyres.
pub fn saloon() -> CraftDesign {
    let mut d = CraftDesign::new("Saloon", CraftKind::Car);
    d.livery = Livery {
        primary: 0x1d3552,
        secondary: 0x16181c,
        accent: 0xcfd2d6,
        trim: 0x2b2d31,
        ..Livery::default()
    };
    let body = d.add(
        part(
            PartKind::CarBody,
            &[
                ("style", 1.0),
                ("length", 4.82),
                ("width", 1.86),
                ("height", 1.43),
                ("wheelbase", 2.88),
                ("cabin", 0.5),
                ("clearance", 0.13),
                ("wheel_radius", 0.34),
            ],
        ),
        None,
    );
    let wheel = |steer: f32, w: f32| {
        part(
            PartKind::Wheel,
            &[
                ("radius", 0.335),
                ("width", w),
                ("travel", 0.2),
                ("steer", steer),
                ("drive", 1.0),
                ("compound", 4.0),
                ("ride_hz", 1.6),
                ("camber", -1.0),
            ],
        )
    };
    d.add(
        sym(
            on(wheel(1.0, 0.245), Attach::node("wheel_front")),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        sym(
            on(wheel(0.0, 0.245), Attach::node("wheel_rear")),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        on(
            part(
                PartKind::Motor,
                &with(
                    engine::standard_params(PartKind::Motor, "3.0 I6 turbo"),
                    &[("gears", 8.0)],
                ),
            ),
            Attach::node("engine"),
        ),
        Some(body),
    );
    d
}

/// A rear-drive diesel panel van on street tyres.
pub fn van() -> CraftDesign {
    let mut d = CraftDesign::new("Van", CraftKind::Car);
    d.livery = Livery {
        primary: 0xe9e9e6,
        secondary: 0x1b1d20,
        accent: TEAL,
        trim: 0x2a2c30,
        ..Livery::default()
    };
    let body = d.add(
        part(
            PartKind::CarBody,
            &[
                ("style", 3.0),
                ("length", 5.15),
                ("width", 1.95),
                ("height", 1.80),
                ("wheelbase", 3.30),
                ("cabin", 0.3),
                ("clearance", 0.17),
                ("wheel_radius", 0.35),
            ],
        ),
        None,
    );
    let wheel = |steer: f32, drive: f32| {
        part(
            PartKind::Wheel,
            &[
                ("radius", 0.345),
                ("width", 0.225),
                ("travel", 0.2),
                ("steer", steer),
                ("drive", drive),
                ("compound", 0.0),
                ("ride_hz", 1.5),
                ("camber", 0.0),
                ("camber_gain", -10.0),
            ],
        )
    };
    d.add(
        sym(
            on(wheel(1.0, 0.0), Attach::node("wheel_front")),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        sym(
            on(wheel(0.0, 1.0), Attach::node("wheel_rear")),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        on(
            part(
                PartKind::Motor,
                &with(
                    engine::standard_params(PartKind::Motor, "2.0 diesel"),
                    &[("gears", 6.0)],
                ),
            ),
            Attach::node("engine"),
        ),
        Some(body),
    );
    van_marks(&mut d);
    d
}

/// A mid-engined, rear-drive desert buggy: a tube frame on long-travel suspension and
/// gravel tyres.
pub fn buggy() -> CraftDesign {
    let mut d = CraftDesign::new("Buggy", CraftKind::Car);
    d.livery = Livery {
        primary: 0xe0751c,
        secondary: 0x1b1d20,
        accent: 0xf2c230,
        trim: 0x26282b,
        stripes: 3,
        number: 23,
    };
    let body = d.add(
        part(
            PartKind::CarBody,
            &[
                ("style", 4.0),
                ("length", 3.95),
                ("width", 2.05),
                ("height", 1.30),
                ("wheelbase", 2.65),
                ("cabin", 0.45),
                ("clearance", 0.34),
                ("wheel_radius", 0.42),
            ],
        ),
        None,
    );
    let wheel = |steer: f32, drive: f32, w: f32| {
        part(
            PartKind::Wheel,
            &[
                ("radius", 0.40),
                ("width", w),
                ("travel", 0.38),
                ("steer", steer),
                ("drive", drive),
                ("style", 1.0),
                ("compound", 4.0),
                ("ride_hz", 1.2),
                ("damping", 0.5),
                ("progression", 0.8),
                ("rebound", 2.0),
                ("camber", 0.0),
                ("camber_gain", -6.0),
            ],
        )
    };
    d.add(
        sym(
            on(wheel(1.0, 0.0, 0.27), Attach::node("wheel_front")),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        sym(
            on(wheel(0.0, 1.0, 0.31), Attach::node("wheel_rear")),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        on(
            part(
                PartKind::Motor,
                &with(
                    engine::standard_params(PartKind::Motor, "2.0 I4 turbo"),
                    &[("gears", 6.0)],
                ),
            ),
            Attach::node("engine"),
        ),
        Some(body),
    );
    d
}

/// A four-wheel-drive diesel pickup.
pub fn pickup() -> CraftDesign {
    let mut d = CraftDesign::new("Pickup", CraftKind::Car);
    d.livery = Livery {
        primary: 0x2d4a5c,
        secondary: 0x1b1d20,
        accent: 0xc9a227,
        trim: 0x3a3d42,
        ..Livery::default()
    };
    let body = d.add(
        part(
            PartKind::CarBody,
            &[
                ("style", 2.0),
                ("length", 5.45),
                ("width", 2.02),
                ("height", 1.62),
                ("wheelbase", 3.35),
                ("cabin", 0.36),
                ("clearance", 0.26),
                ("wheel_radius", 0.44),
            ],
        ),
        None,
    );
    let wheel = |steer: f32| {
        part(
            PartKind::Wheel,
            &[
                ("radius", 0.42),
                ("width", 0.3),
                ("travel", 0.3),
                ("steer", steer),
                ("drive", 1.0),
                ("style", 1.0),
                ("compound", 4.0),
                ("ride_hz", 1.4),
                ("camber", 0.0),
                ("camber_gain", -8.0),
            ],
        )
    };
    d.add(
        sym(
            on(wheel(1.0), Attach::node("wheel_front")),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        sym(on(wheel(0.0), Attach::node("wheel_rear")), Symmetry::MIRROR),
        Some(body),
    );
    d.add(
        on(
            part(
                PartKind::Motor,
                &with(
                    engine::standard_params(PartKind::Motor, "3.0 V6 diesel"),
                    &[("gears", 8.0)],
                ),
            ),
            Attach::node("engine"),
        ),
        Some(body),
    );
    d
}

/// A planing speedboat with twin screws, a rudder and a cabin.
pub fn speedboat() -> CraftDesign {
    let mut d = CraftDesign::new("Speedboat", CraftKind::Boat);
    d.livery = Livery {
        primary: 0xf2f1ec,
        secondary: 0x1d3557,
        accent: 0xb1262e,
        trim: 0x9aa0a6,
        ..Livery::default()
    };
    let hull = d.add(
        paint(
            part(
                PartKind::Hull,
                &[
                    ("style", 0.0),
                    ("length", 9.5),
                    ("beam", 2.9),
                    ("depth", 1.45),
                    ("deadrise_deg", 21.0),
                    ("flare", 0.6),
                    ("layout", 1.0),
                ],
            ),
            1,
        ),
        None,
    );
    d.add(
        paint(
            on(
                part(
                    PartKind::Gondola,
                    &[
                        ("length", 3.6),
                        ("width", 2.2),
                        ("height", 1.1),
                        ("style", 1.0),
                    ],
                ),
                Attach::node("deck")
                    .with_child_node("bottom")
                    .with_offset(Vec3::new(0.0, 0.0, -0.2)),
            ),
            0,
        ),
        Some(hull),
    );
    let screw = d.add(
        sym(
            on(
                part(
                    PartKind::Screw,
                    &with(
                        engine::standard_params(PartKind::Screw, "Petrol V8 sterndrive"),
                        &[("diameter", 0.48), ("blades", 4.0), ("drive", 1.0)],
                    ),
                ),
                // Under the bottom on its shaft, clear of the hull and well below the
                // waterline even when she is up on the plane.
                Attach::surface(0.88, 282.0).with_out(0.32),
            ),
            Symmetry::MIRROR,
        ),
        Some(hull),
    );
    aim(&mut d, screw, Vec3::Y, Vec3::NEG_Z);
    d.add(
        on(
            part(PartKind::Rudder, &[("span", 0.55), ("chord", 0.42)]),
            Attach::surface(0.975, 270.0),
        ),
        Some(hull),
    );
    speedboat_marks(&mut d);
    d
}

/// A helium airship: envelope, gondola, two propellers and a cross tail.
pub fn airship() -> CraftDesign {
    let mut d = CraftDesign::new("Airship", CraftKind::Airship);
    d.livery = Livery {
        primary: 0xe6e8e9,
        secondary: 0x16324f,
        accent: TEAL,
        trim: 0x8a9098,
        ..Livery::default()
    };
    let env = d.add(
        on(
            part(
                PartKind::Envelope,
                &[
                    ("length", 75.0),
                    ("diameter", 18.0),
                    ("gas", 0.0),
                    ("fill", 0.97),
                ],
            ),
            Attach::default().with_rotation(Vec3::new(-90.0, 0.0, 0.0)),
        ),
        None,
    );
    let gondola = d.add(
        paint(
            on(
                part(
                    PartKind::Gondola,
                    &[("length", 14.0), ("width", 3.0), ("height", 2.6)],
                ),
                Attach::surface(0.66, 90.0).with_out(-0.35),
            ),
            1,
        ),
        Some(env),
    );
    let prop = d.add(
        sym(
            on(
                part(
                    PartKind::Propeller,
                    &with(
                        engine::standard_params(PartKind::Propeller, "Flat-6 air-cooled"),
                        &[("reduction", 1.45), ("diameter", 2.9), ("blades", 3.0)],
                    ),
                ),
                Attach::surface(0.55, 0.0)
                    .with_child_node("pylon")
                    .with_out(1.6),
            ),
            Symmetry::MIRROR,
        ),
        Some(gondola),
    );
    aim(&mut d, prop, Vec3::Y, Vec3::NEG_Z);
    d.add(
        paint(
            sym(
                on(
                    part(
                        PartKind::Fin,
                        &[
                            ("span", 5.0),
                            ("root_chord", 7.0),
                            ("tip_chord", 4.0),
                            ("sweep_deg", 35.0),
                            ("control", 1.0),
                            ("hinge", 0.3),
                        ],
                    ),
                    Attach::surface(0.09, 0.0).with_out(-0.3),
                ),
                Symmetry::radial(4),
            ),
            2,
        ),
        Some(env),
    );
    airship_marks(&mut d);
    d
}

/// A four-seat, single-engine propeller plane with fixed tricycle gear.
pub fn prop_plane() -> CraftDesign {
    let mut d = CraftDesign::new("Prop plane", CraftKind::Plane);
    d.livery = Livery {
        primary: 0xf4f3ef,
        secondary: 0x1f4e8c,
        accent: 0xc8452c,
        trim: 0x2e3238,
        ..Livery::default()
    };
    // One shaped fuselage, nose forward (its +Y along the craft's −Z): engine cowl, a
    // glazed cabin and a tail cone rising to the empennage.
    let cabin = d.add(
        Part {
            shape: Some(prop_plane_fuselage()),
            ..on(
                part(PartKind::Fuselage, &[("cabin", 1.0)]),
                Attach::default().with_rotation(Vec3::new(-90.0, 0.0, 0.0)),
            )
        },
        None,
    );
    d.add(
        on(
            part(
                PartKind::Propeller,
                &with(
                    engine::standard_params(PartKind::Propeller, "Flat-6 air-cooled"),
                    &[("diameter", 1.95), ("blades", 2.0)],
                ),
            ),
            Attach::node("top"),
        ),
        Some(cabin),
    );
    let tail = cabin;
    let wing = d.add(
        sym(
            on(
                part(
                    PartKind::Wing,
                    &[
                        ("span", 5.1),
                        ("root_chord", 1.6),
                        ("tip_chord", 1.15),
                        ("sweep_deg", 2.0),
                        ("dihedral_deg", 4.0),
                        ("thickness", 0.14),
                        ("camber", 0.03),
                        ("flap", 0.25),
                        ("control", 1.0),
                    ],
                ),
                // Low wing: at the side, sunk to the cabin floor.
                Attach::surface(0.797, 0.0)
                    .with_offset(Vec3::new(-0.12, 0.0, -0.38))
                    .with_rotation(Vec3::new(90.0, 0.0, 0.0)),
            ),
            Symmetry::MIRROR,
        ),
        Some(cabin),
    );
    d.add(
        sym(
            on(
                part(
                    PartKind::Wing,
                    &[
                        ("span", 1.75),
                        ("root_chord", 1.0),
                        ("tip_chord", 0.62),
                        ("sweep_deg", 8.0),
                        ("dihedral_deg", 0.0),
                        ("thickness", 0.1),
                        ("camber", 0.0),
                        ("flap", 0.35),
                        ("control", 2.0),
                    ],
                ),
                Attach::surface(0.112, 0.0).with_rotation(Vec3::new(90.0, 0.0, 0.0)),
            ),
            Symmetry::MIRROR,
        ),
        Some(tail),
    );
    d.add(
        paint(
            on(
                part(
                    PartKind::Wing,
                    &[
                        ("span", 1.35),
                        ("root_chord", 1.25),
                        ("tip_chord", 0.6),
                        ("sweep_deg", 32.0),
                        ("dihedral_deg", 0.0),
                        ("thickness", 0.1),
                        ("camber", 0.0),
                        ("flap", 0.35),
                        ("control", 3.0),
                    ],
                ),
                Attach::surface(0.105, 270.0).with_rotation(Vec3::new(90.0, 0.0, 0.0)),
            ),
            1,
        ),
        Some(tail),
    );
    d.add(
        sym(
            on(
                part(PartKind::Gear, &[("height", 0.62), ("wheel_radius", 0.21)]),
                Attach::surface(0.12, 270.0),
            ),
            Symmetry::NONE,
        ),
        Some(wing),
    );
    d.add(
        on(
            part(
                PartKind::Gear,
                &[("height", 0.7), ("wheel_radius", 0.18), ("steer", 1.0)],
            ),
            Attach::surface(0.937, 90.0),
        ),
        Some(cabin),
    );
    prop_plane_marks(&mut d);
    d
}

/// The prop plane on floats: its wheels traded for two aluminium pontoons on struts under
/// the wing roots, each holding up about 90% more than its half of the plane (the usual rule
/// for seaplane floats), stepped so it can unstick from the water.
pub fn floatplane() -> CraftDesign {
    let mut d = prop_plane();
    d.name = "Floatplane".into();
    d.livery.primary = 0xf2efe6;
    d.livery.secondary = 0xb8322a;
    d.livery.accent = 0x1d3c63;
    let gear: Vec<u32> = d
        .parts
        .iter()
        .filter(|p| p.part == PartKind::Gear)
        .map(|p| p.id)
        .collect();
    for id in gear {
        d.remove(id);
    }
    let wing = d
        .parts
        .iter()
        .find(|p| p.part == PartKind::Wing && p.symmetry == Symmetry::MIRROR)
        .map(|p| p.id);
    let float = d.add(
        sym(
            on(
                part(
                    PartKind::Float,
                    &[("kind", 0.0), ("length", 6.2), ("radius", 0.44)],
                ),
                Attach::surface(0.1, 270.0),
            ),
            Symmetry::NONE,
        ),
        wing,
    );
    aim(&mut d, float, Vec3::NEG_Z, Vec3::NEG_Z);
    d
}

/// The prop plane's fuselage: (y, half width, half height, centre up, squareness) per
/// station, tail to nose, and the greenhouse over the cabin glazed.
fn prop_plane_fuselage() -> Loft {
    let st = [
        (-6.3, 0.07, 0.12, 0.25, 0.0),
        (-5.0, 0.18, 0.26, 0.18, 0.1),
        (-3.3, 0.36, 0.42, 0.12, 0.2),
        (-1.6, 0.58, 0.66, 0.1, 0.3),
        (-0.6, 0.62, 0.72, 0.12, 0.3),
        (0.4, 0.6, 0.62, 0.05, 0.3),
        (1.2, 0.5, 0.5, 0.0, 0.2),
        (1.62, 0.37, 0.38, -0.02, 0.0),
    ];
    let mut l = Loft {
        stations: st
            .iter()
            .map(|&(y, w, h, c, sq)| Station::ellipse(y, w, h, c, sq))
            .collect(),
        skins: Vec::new(),
    };
    // Windscreen and canopy: the top three panels either side over the cabin.
    for seg in [3, 4] {
        for edge in 0..3 {
            l.set_skin(seg, edge, Skin::Glass);
        }
    }
    l
}

/// A single-seat jet fighter on one shaped fuselage: a bubble canopy well forward, a
/// cropped delta wing blended into a wide centre body, an all-moving tailplane and an
/// afterburning engine buried in the tail.
pub fn jet_fighter() -> CraftDesign {
    let mut d = CraftDesign::new("Jet fighter", CraftKind::Plane);
    d.livery = Livery {
        primary: 0x8d969e,
        secondary: 0x4b535b,
        accent: 0xd2a326,
        trim: 0x2a2e33,
        ..Livery::default()
    };
    let body = d.add(
        Part {
            shape: Some(jet_fighter_fuselage()),
            ..on(
                part(
                    PartKind::Fuselage,
                    &[
                        ("cabin", 1.0),
                        ("skin_mm", 2.2),
                        ("material", 0.0),
                        ("intakes", 1.0),
                    ],
                ),
                Attach::default().with_rotation(Vec3::new(-90.0, 0.0, 0.0)),
            )
        },
        None,
    );
    let jet = d.add(
        on(
            part(
                PartKind::Jet,
                &engine::standard_params(PartKind::Jet, "Fighter, afterburning"),
            ),
            Attach::node("bottom"),
        ),
        Some(body),
    );
    aim(&mut d, jet, Vec3::Y, Vec3::NEG_Z);
    let wing = d.add(
        sym(
            on(
                part(
                    PartKind::Wing,
                    &[
                        ("span", 4.6),
                        ("root_chord", 4.5),
                        ("tip_chord", 1.1),
                        ("sweep_deg", 42.0),
                        ("dihedral_deg", -1.0),
                        ("washout_deg", 1.5),
                        ("thickness", 0.05),
                        ("camber", 0.01),
                        ("flap", 0.22),
                        ("control", 1.0),
                        ("stores", 2.0),
                    ],
                ),
                // Mid wing, blended into the body's flank.
                Attach::surface(JET_WING_ALONG, 0.0)
                    .with_out(-0.15)
                    .with_rotation(Vec3::new(90.0, 0.0, 0.0)),
            ),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        sym(
            on(
                part(
                    PartKind::Wing,
                    &[
                        ("span", 2.3),
                        ("root_chord", 2.3),
                        ("tip_chord", 0.8),
                        ("sweep_deg", 40.0),
                        ("dihedral_deg", -3.0),
                        ("thickness", 0.05),
                        ("camber", 0.0),
                        ("flap", 0.45),
                        ("control", 2.0),
                    ],
                ),
                Attach::surface(0.07, 0.0)
                    .with_out(-0.08)
                    .with_rotation(Vec3::new(90.0, 0.0, 0.0)),
            ),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    d.add(
        paint(
            on(
                part(
                    PartKind::Wing,
                    &[
                        ("span", 2.7),
                        ("root_chord", 3.4),
                        ("tip_chord", 1.0),
                        ("sweep_deg", 46.0),
                        ("dihedral_deg", 0.0),
                        ("thickness", 0.05),
                        ("camber", 0.0),
                        ("flap", 0.3),
                        ("control", 3.0),
                    ],
                ),
                Attach::surface(0.17, 270.0)
                    .with_out(-0.05)
                    .with_rotation(Vec3::new(90.0, 0.0, 0.0)),
            ),
            1,
        ),
        Some(body),
    );
    d.add(
        sym(
            on(
                part(PartKind::Gear, &[("height", 1.25), ("wheel_radius", 0.33)]),
                Attach::surface(0.22, 270.0),
            ),
            Symmetry::NONE,
        ),
        Some(wing),
    );
    d.add(
        on(
            part(
                PartKind::Gear,
                &[("height", 1.35), ("wheel_radius", 0.24), ("steer", 1.0)],
            ),
            Attach::surface(0.74, 90.0),
        ),
        Some(body),
    );
    jet_fighter_marks(&mut d);
    d
}

/// Where the fighter's wing roots sit along its fuselage.
const JET_WING_ALONG: f32 = 0.28;

/// The fighter's fuselage: nozzle to nose, (y, half width, half height, centre up,
/// squareness); the cockpit stations stand tall for the bubble canopy.
fn jet_fighter_fuselage() -> Loft {
    let st = [
        (-7.4, 0.52, 0.52, 0.0, 0.0),
        (-5.6, 0.78, 0.62, 0.04, 0.45),
        (-2.8, 1.0, 0.68, 0.06, 0.6),
        (0.2, 0.98, 0.72, 0.12, 0.6),
        (2.3, 0.72, 0.98, 0.36, 0.35),
        (3.9, 0.56, 0.8, 0.28, 0.25),
        (5.5, 0.38, 0.42, 0.06, 0.1),
        (7.3, 0.08, 0.08, 0.0, 0.0),
    ];
    let mut l = Loft {
        stations: st
            .iter()
            .map(|&(y, w, h, c, sq)| Station::ellipse(y, w, h, c, sq))
            .collect(),
        skins: Vec::new(),
    };
    // The bubble: the top panels over the cockpit, windscreen to the canopy's tail.
    for (seg, edges) in [(3, 0..2), (4, 0..3)] {
        for edge in edges {
            l.set_skin(seg, edge, Skin::Glass);
        }
    }
    l
}

/// A swept-wing twin-jet with engines under the wings.
pub fn twin_jet() -> CraftDesign {
    let mut d = CraftDesign::new("Twin jet", CraftKind::Plane);
    d.livery = Livery {
        primary: 0xf1f1ee,
        secondary: 0x0f3057,
        accent: 0xd7a21e,
        trim: 0x8e949b,
        ..Livery::default()
    };
    let body = d.add(
        on(
            part(
                PartKind::Tube,
                &[
                    ("length", 16.0),
                    ("radius_top", 1.55),
                    ("radius_bottom", 1.55),
                    ("windows", 2.0),
                ],
            ),
            Attach::default().with_rotation(Vec3::new(-90.0, 0.0, 0.0)),
        ),
        None,
    );
    d.add(
        on(
            part(
                PartKind::Cockpit,
                &[
                    ("radius", 1.55),
                    ("length", 5.2),
                    ("taper", 0.08),
                    ("canopy", 0.0),
                ],
            ),
            Attach::node("top"),
        ),
        Some(body),
    );
    let tail = d.add(
        on(
            part(
                PartKind::Tube,
                &[
                    ("length", 8.5),
                    ("radius_top", 1.55),
                    ("radius_bottom", 0.35),
                    ("windows", 2.0),
                ],
            ),
            Attach::node("bottom").with_offset(Vec3::new(0.0, 0.0, 0.0)),
        ),
        Some(body),
    );
    let wing = d.add(
        sym(
            on(
                part(
                    PartKind::Wing,
                    &[
                        ("span", 14.5),
                        ("root_chord", 6.2),
                        ("tip_chord", 1.6),
                        ("sweep_deg", 27.0),
                        ("dihedral_deg", 5.5),
                        ("thickness", 0.13),
                        ("camber", 0.025),
                        ("flap", 0.24),
                        ("control", 1.0),
                        ("winglet", 0.16),
                        ("fairing", 1.0),
                    ],
                ),
                Attach::surface(0.54, 0.0)
                    .with_offset(Vec3::new(-0.3, 0.0, -0.85))
                    .with_rotation(Vec3::new(90.0, 0.0, 0.0)),
            ),
            Symmetry::MIRROR,
        ),
        Some(body),
    );
    let jet = d.add(
        on(
            part(
                PartKind::Jet,
                &engine::standard_params(PartKind::Jet, "Airliner turbofan"),
            ),
            Attach::surface(0.3, 270.0)
                .with_out(0.35)
                .with_offset(Vec3::new(0.0, 0.0, 0.0)),
        ),
        Some(wing),
    );
    aim(&mut d, jet, Vec3::Y, Vec3::NEG_Z);
    d.add(
        sym(
            on(
                part(
                    PartKind::Wing,
                    &[
                        ("span", 5.6),
                        ("root_chord", 3.4),
                        ("tip_chord", 1.3),
                        ("sweep_deg", 32.0),
                        ("dihedral_deg", 6.0),
                        ("thickness", 0.1),
                        ("camber", 0.0),
                        ("flap", 0.3),
                        ("control", 2.0),
                    ],
                ),
                Attach::surface(0.1, 0.0).with_rotation(Vec3::new(90.0, 0.0, 0.0)),
            ),
            Symmetry::MIRROR,
        ),
        Some(tail),
    );
    d.add(
        paint(
            on(
                part(
                    PartKind::Wing,
                    &[
                        ("span", 6.2),
                        ("root_chord", 5.2),
                        ("tip_chord", 1.9),
                        ("sweep_deg", 38.0),
                        ("dihedral_deg", 0.0),
                        ("thickness", 0.1),
                        ("camber", 0.0),
                        ("flap", 0.3),
                        ("control", 3.0),
                    ],
                ),
                Attach::surface(0.15, 270.0).with_rotation(Vec3::new(90.0, 0.0, 0.0)),
            ),
            1,
        ),
        Some(tail),
    );
    d.add(
        on(
            part(
                PartKind::Gear,
                &[("height", 2.0), ("wheel_radius", 0.5), ("wheels", 1.0)],
            ),
            Attach::surface(0.16, 270.0).with_offset(Vec3::new(0.0, 0.0, 2.6)),
        ),
        Some(wing),
    );
    d.add(
        on(
            part(
                PartKind::Gear,
                &[
                    ("height", 2.0),
                    ("wheel_radius", 0.38),
                    ("steer", 1.0),
                    ("wheels", 1.0),
                ],
            ),
            Attach::surface(0.9, 90.0),
        ),
        Some(body),
    );
    twin_jet_marks(&mut d);
    d
}

/// A two-stage launcher with a crew capsule and two solid boosters.
pub fn heavy_launcher() -> CraftDesign {
    let mut d = CraftDesign::new("Heavy launcher", CraftKind::Rocket);
    d.livery = Livery {
        primary: 0xeeeeea,
        secondary: 0x202227,
        accent: 0xb0302a,
        trim: 0x8a8f96,
        ..Livery::default()
    };
    let capsule = d.add(
        part(
            PartKind::Capsule,
            &[("radius", 1.95), ("height", 3.4), ("crew", 4.0)],
        ),
        None,
    );
    d.add(
        stage(
            on(
                // One big main: about 9 m/s at splashdown (Apollo came down at 8.5 under three).
                part(PartKind::Parachute, &[("canopy_m", 45.0), ("radius", 0.5)]),
                Attach::node("top"),
            ),
            5,
        ),
        Some(capsule),
    );
    let sep = d.add(
        paint(
            stage(
                on(
                    part(PartKind::Decoupler, &[("radius", 1.95), ("height", 0.35)]),
                    Attach::node("bottom"),
                ),
                4,
            ),
            3,
        ),
        Some(capsule),
    );
    let adapter = d.add(
        paint(
            on(
                part(
                    PartKind::Tube,
                    &[
                        ("length", 2.2),
                        ("radius_top", 1.95),
                        ("radius_bottom", 2.6),
                    ],
                ),
                Attach::node("bottom"),
            ),
            1,
        ),
        Some(sep),
    );
    let upper = d.add(
        on(
            part(
                PartKind::Tank,
                &[("length", 11.0), ("radius", 2.6), ("propellant", 1.0)],
            ),
            Attach::node("bottom"),
        ),
        Some(adapter),
    );
    d.add(
        stage(
            on(
                part(
                    PartKind::RocketEngine,
                    &[
                        ("thrust_kn", 1100.0),
                        ("expansion", 85.0),
                        ("cycle", 2.0),
                        ("propellant", 1.0),
                        ("gimbal_deg", 6.0),
                    ],
                ),
                Attach::node("bottom"),
            ),
            3,
        ),
        Some(upper),
    );
    let inter = d.add(
        paint(
            stage(
                on(
                    part(PartKind::Decoupler, &[("radius", 2.6), ("height", 5.2)]),
                    Attach::node("bottom"),
                ),
                3,
            ),
            1,
        ),
        Some(upper),
    );
    let core = d.add(
        on(
            part(
                PartKind::Tank,
                &[
                    ("length", 34.0),
                    ("radius", 2.6),
                    ("propellant", 0.0),
                    ("finish", 2.0),
                ],
            ),
            Attach::node("bottom"),
        ),
        Some(inter),
    );
    d.add(
        stage(
            on(
                part(
                    PartKind::RocketEngine,
                    &[
                        ("thrust_kn", 1050.0),
                        ("expansion", 18.0),
                        ("cycle", 0.0),
                        ("propellant", 0.0),
                        ("count", 9.0),
                        ("skirt", 2.6),
                    ],
                ),
                Attach::node("bottom"),
            ),
            1,
        ),
        Some(core),
    );
    let mount = d.add(
        paint(
            stage(
                sym(
                    on(
                        part(PartKind::RadialDecoupler, &[("size", 0.5)]),
                        Attach::surface(0.3, 0.0),
                    ),
                    Symmetry::radial(2),
                ),
                2,
            ),
            3,
        ),
        Some(core),
    );
    let booster = d.add(
        stage(
            on(
                part(
                    PartKind::Booster,
                    &[("length", 26.0), ("radius", 1.2), ("thrust_kn", 4200.0)],
                ),
                // Low enough that its nozzle ends about level with the core's engines.
                Attach::node("side").with_offset(Vec3::new(0.0, 2.4, 0.0)),
            ),
            1,
        ),
        Some(mount),
    );
    d.add(
        paint(
            on(
                part(
                    PartKind::Nose,
                    &[("length", 4.2), ("radius", 1.2), ("shape", 0.0)],
                ),
                Attach::node("top"),
            ),
            1,
        ),
        Some(booster),
    );
    heavy_launcher_marks(&mut d);
    d
}

/// The heavy launcher with a two-crew Moon lander on top in place of its capsule: the
/// lander's cabin with four thruster quads and a reaction wheel, a squat storable-propellant
/// tank on four legs and one throttling engine inside the interstage skirt.
///
/// Stages: 1 the core's engines and the boosters; 2 the boosters go; 3 the core goes and the
/// upper engine lights (it sends the lander to the Moon and brakes it into orbit as far as
/// its propellant goes); 4 the upper stage goes and the lander's engine lights.
pub fn moon_lander() -> CraftDesign {
    let mut d = CraftDesign::new("Moon lander", CraftKind::Rocket);
    d.livery = Livery {
        primary: 0xe9e6dc,
        secondary: 0x23252a,
        accent: 0xc79a2e,
        trim: 0x8a8f96,
        ..Livery::default()
    };
    let cabin = d.add(
        part(
            PartKind::Capsule,
            &[("radius", 1.4), ("height", 2.4), ("crew", 2.0)],
        ),
        None,
    );
    d.add(
        on(
            part(PartKind::DockingPort, &[("radius", 0.6)]),
            Attach::node("top"),
        ),
        Some(cabin),
    );
    // Four thruster quads round the cabin (Apollo's LM had four of 440 N each).
    d.add(
        sym(
            on(
                part(
                    PartKind::Rcs,
                    &[("thrust_n", 440.0), ("propellant_kg", 120.0)],
                ),
                Attach::surface(0.45, 45.0),
            ),
            Symmetry::radial(4),
        ),
        Some(cabin),
    );
    let collar = d.add(
        paint(
            on(
                part(
                    PartKind::Tube,
                    &[
                        ("length", 0.9),
                        ("radius_top", 1.4),
                        ("radius_bottom", 1.95),
                    ],
                ),
                Attach::node("bottom"),
            ),
            1,
        ),
        Some(cabin),
    );
    let tank = d.add(
        paint(
            on(
                part(
                    PartKind::Tank,
                    &[
                        ("length", 2.4),
                        ("radius", 1.95),
                        ("propellant", 3.0),
                        ("fill", 0.95),
                    ],
                ),
                Attach::node("bottom"),
            ),
            3,
        ),
        Some(collar),
    );
    d.add(
        on(
            part(
                PartKind::ReactionWheel,
                &[("radius", 0.5), ("torque_knm", 12.0)],
            ),
            Attach::surface(0.5, 0.0),
        ),
        Some(tank),
    );
    d.add(
        sym(
            on(
                part(PartKind::Leg, &[("length", 3.4)]),
                Attach::surface(0.15, 0.0),
            ),
            Symmetry::radial(4),
        ),
        Some(tank),
    );
    d.add(
        stage(
            on(
                part(
                    PartKind::RocketEngine,
                    &[
                        ("thrust_kn", 60.0),
                        ("expansion", 48.0),
                        ("cycle", 0.0),
                        ("propellant", 3.0),
                        ("gimbal_deg", 6.0),
                    ],
                ),
                Attach::node("bottom"),
            ),
            4,
        ),
        Some(tank),
    );
    let skirt = d.add(
        paint(
            stage(
                on(
                    part(PartKind::Decoupler, &[("radius", 1.95), ("height", 2.4)]),
                    Attach::node("bottom"),
                ),
                4,
            ),
            1,
        ),
        Some(tank),
    );
    let adapter = d.add(
        paint(
            on(
                part(
                    PartKind::Tube,
                    &[
                        ("length", 2.2),
                        ("radius_top", 1.95),
                        ("radius_bottom", 2.6),
                    ],
                ),
                Attach::node("bottom"),
            ),
            1,
        ),
        Some(skirt),
    );
    let upper = d.add(
        on(
            part(
                PartKind::Tank,
                &[("length", 16.0), ("radius", 2.6), ("propellant", 1.0)],
            ),
            Attach::node("bottom"),
        ),
        Some(adapter),
    );
    // Thrusters on the upper stage too: it has to point for the burns to and at the Moon.
    d.add(
        sym(
            on(
                part(
                    PartKind::Rcs,
                    &[("thrust_n", 900.0), ("propellant_kg", 300.0)],
                ),
                Attach::surface(0.9, 45.0),
            ),
            Symmetry::radial(4),
        ),
        Some(upper),
    );
    d.add(
        stage(
            on(
                part(
                    PartKind::RocketEngine,
                    &[
                        ("thrust_kn", 2400.0),
                        ("expansion", 85.0),
                        ("cycle", 2.0),
                        ("propellant", 1.0),
                        ("gimbal_deg", 6.0),
                    ],
                ),
                Attach::node("bottom"),
            ),
            3,
        ),
        Some(upper),
    );
    let inter = d.add(
        paint(
            stage(
                on(
                    part(PartKind::Decoupler, &[("radius", 2.6), ("height", 5.2)]),
                    Attach::node("bottom"),
                ),
                3,
            ),
            1,
        ),
        Some(upper),
    );
    let core = d.add(
        on(
            part(
                PartKind::Tank,
                &[
                    ("length", 40.0),
                    ("radius", 2.6),
                    ("propellant", 0.0),
                    ("finish", 2.0),
                ],
            ),
            Attach::node("bottom"),
        ),
        Some(inter),
    );
    d.add(
        stage(
            on(
                part(
                    PartKind::RocketEngine,
                    &[
                        ("thrust_kn", 1200.0),
                        ("expansion", 18.0),
                        ("cycle", 0.0),
                        ("propellant", 0.0),
                        ("count", 9.0),
                        ("skirt", 2.6),
                    ],
                ),
                Attach::node("bottom"),
            ),
            1,
        ),
        Some(core),
    );
    let mount = d.add(
        paint(
            stage(
                sym(
                    on(
                        part(PartKind::RadialDecoupler, &[("size", 0.5)]),
                        Attach::surface(0.3, 0.0),
                    ),
                    Symmetry::radial(2),
                ),
                2,
            ),
            3,
        ),
        Some(core),
    );
    let booster = d.add(
        stage(
            on(
                part(
                    PartKind::Booster,
                    &[("length", 34.0), ("radius", 1.4), ("thrust_kn", 6500.0)],
                ),
                Attach::node("side").with_offset(Vec3::new(0.0, 2.4, 0.0)),
            ),
            1,
        ),
        Some(mount),
    );
    d.add(
        paint(
            on(
                part(
                    PartKind::Nose,
                    &[("length", 4.2), ("radius", 1.2), ("shape", 0.0)],
                ),
                Attach::node("top"),
            ),
            1,
        ),
        Some(booster),
    );
    d
}

/// Satellites the reusable launcher carries, in two stacks side by side.
pub const REUSABLE_SATELLITES: usize = 60;

/// A big two-stage launcher whose first stage flies back and lands on its legs: nine
/// methane engines under a 7 m booster with four folding legs, four grid fins and cold-gas
/// thrusters on its interstage; an upper stage with one vacuum engine; and a clamshell fairing
/// over two stacks of flat satellites.
///
/// Stages: 1 the booster's engines; 2 the interstage lets go and the upper engine lights;
/// 3 the fairing halves; 4 every satellite.
pub fn reusable_launcher() -> CraftDesign {
    let r = 3.5;
    let mut d = CraftDesign::new("Reusable launcher", CraftKind::Rocket);
    d.livery = Livery {
        primary: 0xf1f1ec,
        secondary: 0x17191d,
        accent: 0x2a6fb8,
        trim: 0x8a8f96,
        ..Livery::default()
    };
    // The upper stage's avionics ring is the payload deck (and the craft's root).
    let deck = d.add(
        paint(
            part(
                PartKind::Probe,
                &[("radius", r), ("height", 0.6), ("fit", 1.0)],
            ),
            1,
        ),
        None,
    );
    let (sat_w, sat_d, sat_t) = (2.6, 3.6, 0.27);
    for side in [-1.0f32, 1.0] {
        let mut below = deck;
        for k in 0..REUSABLE_SATELLITES / 2 {
            let mut at = Attach::node("top");
            if k == 0 {
                at = at.with_offset(Vec3::new(side * (sat_w * 0.5 + 0.03), 0.0, 0.0));
            }
            below = d.add(
                stage(
                    on(
                        part(
                            PartKind::Satellite,
                            &[
                                ("width", sat_w),
                                ("depth", sat_d),
                                ("thickness", sat_t),
                                ("mass_kg", 1_000.0),
                            ],
                        ),
                        at,
                    ),
                    4,
                ),
                Some(below),
            );
        }
    }
    d.add(
        stage(
            sym(
                on(
                    part(
                        PartKind::Fairing,
                        &[("radius", r), ("length", 21.0), ("nose", 0.42)],
                    ),
                    Attach::surface(1.0, 90.0),
                ),
                Symmetry::radial(2),
            ),
            3,
        ),
        Some(deck),
    );
    reusable_stages(&mut d, deck, r, 20.5);
    launcher_marks(&mut d);
    d
}

/// The reusable launcher's two stages under `deck` (the upper stage's avionics ring, radius
/// `r`): the upper stage's tank, thrusters and vacuum engine, the interstage that lets go at
/// stage 2 with the booster's fins and thrusters, and the booster with its nine engines
/// (stage 1) and legs. `upper_m`: the upper stage's tank length.
fn reusable_stages(d: &mut CraftDesign, deck: u32, r: f32, upper_m: f32) {
    let upper = d.add(
        on(
            part(
                PartKind::Tank,
                &[("length", upper_m), ("radius", r), ("propellant", 1.0)],
            ),
            Attach::node("bottom"),
        ),
        Some(deck),
    );
    d.add(
        sym(
            on(
                part(
                    PartKind::Rcs,
                    &[("thrust_n", 2_000.0), ("propellant_kg", 150.0)],
                ),
                Attach::surface(0.9, 45.0),
            ),
            Symmetry::radial(4),
        ),
        Some(upper),
    );
    let vacuum = part(
        PartKind::RocketEngine,
        &[
            ("thrust_kn", 4_500.0),
            ("expansion", 150.0),
            ("cycle", 2.0),
            ("propellant", 1.0),
            ("gimbal_deg", 5.0),
        ],
    );
    let interstage_h = super::physics::rocket_engine(&vacuum.all_params()).length + 1.0;
    d.add(stage(on(vacuum, Attach::node("bottom")), 2), Some(upper));
    let inter = d.add(
        paint(
            stage(
                on(
                    part(
                        PartKind::Decoupler,
                        &[("radius", r), ("height", interstage_h.min(3.0))],
                    ),
                    Attach::node("bottom"),
                ),
                2,
            ),
            1,
        ),
        Some(upper),
    );
    // The rest of the interstage: a carbon tube that stays on the booster, with its fins,
    // thrusters and flight computer.
    let skirt = d.add(
        on(
            part(
                PartKind::Tube,
                &[
                    ("length", (interstage_h - 3.0).max(0.5)),
                    ("radius_top", r),
                    ("radius_bottom", r),
                    ("finish", 4.0),
                ],
            ),
            Attach::node("bottom"),
        ),
        Some(inter),
    );
    d.add(
        sym(
            on(
                part(
                    PartKind::GridFin,
                    &[
                        ("size", 3.6),
                        ("width", 3.0),
                        ("chord", 0.22),
                        ("cells", 7.0),
                    ],
                ),
                Attach::surface(0.85, 45.0),
            ),
            Symmetry::radial(4),
        ),
        Some(skirt),
    );
    d.add(
        sym(
            on(
                part(
                    PartKind::Rcs,
                    &[("thrust_n", 40_000.0), ("propellant_kg", 900.0)],
                ),
                Attach::surface(0.5, 0.0),
            ),
            Symmetry::radial(4),
        ),
        Some(skirt),
    );
    let core = d.add(
        paint(
            on(
                part(
                    PartKind::Probe,
                    &[("radius", r), ("height", 0.5), ("fit", 1.0)],
                ),
                Attach::node("bottom"),
            ),
            1,
        ),
        Some(skirt),
    );
    let booster = d.add(
        on(
            part(
                PartKind::Tank,
                // Flown before: soot from its engines and re-entry burns.
                &[
                    ("length", 40.0),
                    ("radius", r),
                    ("propellant", 1.0),
                    ("wear", 1.0),
                ],
            ),
            Attach::node("bottom"),
        ),
        Some(core),
    );
    d.add(
        stage(
            on(
                part(
                    PartKind::RocketEngine,
                    &[
                        ("thrust_kn", 3_000.0),
                        ("expansion", 34.0),
                        ("cycle", 2.0),
                        ("propellant", 1.0),
                        ("gimbal_deg", 7.0),
                        ("count", 9.0),
                        ("skirt", r),
                    ],
                ),
                Attach::node("bottom"),
            ),
            1,
        ),
        Some(booster),
    );
    d.add(
        sym(
            on(
                part(
                    PartKind::BoosterLeg,
                    &[("length", 14.0), ("width", 2.4), ("swing_deg", 118.0)],
                ),
                Attach::surface(0.03, 0.0),
            ),
            Symmetry::radial(4),
        ),
        Some(booster),
    );
}

/// A crew ship on the reusable launcher, to fly up to the orbital station and dock: a blunt
/// capsule (the craft's root, so it is the ship that flies on) with a docking port on its nose
/// and a heat shield under it, a service module with its storable-propellant tank, a small
/// engine (3 kN, as the Soyuz's approach engine) and four thruster blocks, two solar wings,
/// and an adapter down to the launcher's upper stage.
///
/// Stages: 1 the booster's engines; 2 the interstage lets go and the upper engine lights;
/// 3 the crew ship lets go of the upper stage and its own engine lights.
pub fn crew_launcher() -> CraftDesign {
    let r = 3.5;
    let mut d = CraftDesign::new("Crew launcher", CraftKind::Rocket);
    d.livery = Livery {
        primary: 0xf1f1ec,
        secondary: 0x17191d,
        accent: TEAL,
        trim: 0x8a8f96,
        ..Livery::default()
    };
    let deck = crew_ship(&mut d, true);
    // A shorter upper stage: the crew ship is a fortieth of the satellite stack's mass, and
    // the full one (thrust to weight 0.75 at staging) sagged to 47 km before it gained speed.
    reusable_stages(&mut d, deck, r, 11.0);
    launcher_marks(&mut d);
    d
}

/// The crew ship alone, without its adapter (to start in orbit).
pub fn crew_ship_alone() -> CraftDesign {
    let mut d = CraftDesign::new("Crew ship", CraftKind::Spaceship);
    d.livery = Livery {
        primary: 0xf1f1ec,
        secondary: 0x17191d,
        accent: 0xc8452c,
        trim: 0x8a8f96,
        ..Livery::default()
    };
    crew_ship(&mut d, false);
    d
}

/// Adds the crew ship (see [`crew_launcher`]) as the craft's root, and with `launcher` its
/// separation ring, the adapter and the launcher's deck under it; returns the deck (the upper
/// stage hangs there), or the service module's tank.
fn crew_ship(d: &mut CraftDesign, launcher: bool) -> u32 {
    let (cr, sm) = (1.9, 1.35);
    let capsule = d.add(
        part(
            PartKind::Capsule,
            &[("radius", cr), ("height", 2.6), ("crew", 3.0)],
        ),
        None,
    );
    d.add(
        on(
            part(PartKind::DockingPort, &[("radius", 0.8)]),
            Attach::node("top"),
        ),
        Some(capsule),
    );
    d.add(
        made_of(
            on(
                part(
                    PartKind::HeatShield,
                    &[("radius", cr), ("thickness_cm", 5.0)],
                ),
                Attach::node("bottom"),
            ),
            "pica",
        ),
        Some(capsule),
    );
    // The capsule's own attitude thrusters, for steering its lift on the way down once the
    // service module (and its thrusters) is gone: Soyuz's descent module has eight.
    d.add(
        sym(
            on(
                part(
                    PartKind::Rcs,
                    &[("thrust_n", 120.0), ("propellant_kg", 30.0)],
                ),
                Attach::surface(0.6, 0.0),
            ),
            Symmetry::radial(4),
        ),
        Some(capsule),
    );
    // Coming home: a drogue of 7 m (Orion's) and three mains of 35.7 m (about 7 m/s under
    // them: this capsule, 3.8 m across, is more than twice a Soyuz's weight, so it carries
    // Orion's three mains rather than Soyuz's one of 1 000 m²), packed in the capsule's side,
    // and the soft-landing motor in its base, fired just over the ground (Soyuz's six, as
    // one). Their stages come after the service module's engine: the module let go, the
    // parachutes armed, the motor.
    d.add(
        stage(
            on(
                part(PartKind::Parachute, &[("canopy_m", 7.0), ("radius", 0.3)]),
                Attach::surface(0.82, 0.0),
            ),
            5,
        ),
        Some(capsule),
    );
    d.add(
        stage(
            sym(
                on(
                    part(PartKind::Parachute, &[("canopy_m", 35.7), ("radius", 0.4)]),
                    Attach::surface(0.82, 180.0),
                ),
                Symmetry::radial(3),
            ),
            5,
        ),
        Some(capsule),
    );
    d.add(
        stage(
            on(
                part(
                    PartKind::Booster,
                    &[("length", 1.0), ("radius", 0.1), ("thrust_kn", 110.0)],
                ),
                Attach::node("bottom").with_offset(Vec3::new(0.0, 1.25, 0.0)),
            ),
            6,
        ),
        Some(capsule),
    );
    // The service module under the shield (which has no node of its own below), held by a
    // separation ring that lets it go before entry: storable propellants (hypergolic), 900 kg.
    let ring = d.add(
        stage(
            on(
                part(PartKind::Decoupler, &[("radius", sm), ("height", 0.3)]),
                Attach::node("bottom").with_offset(Vec3::new(0.0, -0.06, 0.0)),
            ),
            4,
        ),
        Some(capsule),
    );
    let tank = d.add(
        on(
            part(
                PartKind::Tank,
                &[
                    ("length", 2.4),
                    ("radius", sm),
                    ("propellant", 3.0),
                    ("fill", 0.08),
                ],
            ),
            Attach::node("bottom"),
        ),
        Some(ring),
    );
    d.add(
        sym(
            on(
                part(
                    PartKind::Rcs,
                    &[("thrust_n", 140.0), ("propellant_kg", 60.0)],
                ),
                Attach::surface(0.75, 45.0),
            ),
            Symmetry::radial(4),
        ),
        Some(tank),
    );
    d.add(
        sym(
            on(
                part(
                    PartKind::SolarPanel,
                    &[("area", 5.0), ("aspect", 3.4), ("cells", 0.0)],
                ),
                Attach::surface(0.35, 90.0).with_rotation(Vec3::new(0.0, 0.0, 0.0)),
            ),
            Symmetry::radial(2),
        ),
        Some(tank),
    );
    let main = part(
        PartKind::RocketEngine,
        &[
            ("thrust_kn", 3.0),
            ("expansion", 60.0),
            ("cycle", 3.0),
            ("propellant", 3.0),
            ("gimbal_deg", 3.0),
        ],
    );
    let skirt_h = super::physics::rocket_engine(&main.all_params()).length + 0.3;
    d.add(stage(on(main, Attach::node("bottom")), 3), Some(tank));
    if !launcher {
        return tank;
    }
    let sep = d.add(
        paint(
            stage(
                on(
                    part(
                        PartKind::Decoupler,
                        &[("radius", sm), ("height", skirt_h.clamp(0.3, 3.0))],
                    ),
                    Attach::node("bottom"),
                ),
                3,
            ),
            1,
        ),
        Some(tank),
    );
    let adapter = d.add(
        on(
            part(
                PartKind::Tube,
                &[
                    ("length", 2.2),
                    ("radius_top", sm),
                    ("radius_bottom", 3.5),
                    ("finish", 4.0),
                ],
            ),
            Attach::node("bottom"),
        ),
        Some(sep),
    );
    d.add(
        paint(
            on(
                part(
                    PartKind::Probe,
                    &[("radius", 3.5), ("height", 0.6), ("fit", 1.0)],
                ),
                Attach::node("bottom"),
            ),
            1,
        ),
        Some(adapter),
    )
}

/// A guided air-to-air missile: seeker, warhead, guidance section, solid motor, canards and
/// tail fins.
pub fn missile() -> CraftDesign {
    let mut d = CraftDesign::new("Missile", CraftKind::Missile);
    d.livery = Livery {
        primary: 0xaab0b6,
        secondary: 0x3b3f45,
        accent: 0xc9a227,
        trim: 0x6d7278,
        ..Livery::default()
    };
    let seeker = d.add(
        part(
            PartKind::Seeker,
            &[
                ("radius", 0.0825),
                ("kind", 0.0),
                ("cone_deg", 40.0),
                ("nav_gain", 4.0),
            ],
        ),
        None,
    );
    let warhead = d.add(
        on(
            part(
                PartKind::Warhead,
                &[("radius", 0.0825), ("length", 0.45), ("mass_kg", 11.0)],
            ),
            Attach::node("bottom"),
        ),
        Some(seeker),
    );
    let guidance = d.add(
        on(
            part(
                PartKind::Tube,
                &[
                    ("length", 0.6),
                    ("radius_top", 0.0825),
                    ("radius_bottom", 0.0825),
                ],
            ),
            Attach::node("bottom"),
        ),
        Some(warhead),
    );
    d.add(
        sym(
            on(
                part(
                    PartKind::Fin,
                    &[
                        ("span", 0.13),
                        ("root_chord", 0.22),
                        ("tip_chord", 0.05),
                        ("sweep_deg", 55.0),
                        ("control", 1.0),
                    ],
                ),
                Attach::surface(0.7, 45.0),
            ),
            Symmetry::radial(4),
        ),
        Some(guidance),
    );
    let motor = d.add(
        stage(
            on(
                part(
                    PartKind::Booster,
                    &[("length", 1.65), ("radius", 0.0825), ("thrust_kn", 14.0)],
                ),
                Attach::node("bottom"),
            ),
            1,
        ),
        Some(guidance),
    );
    d.add(
        sym(
            on(
                part(
                    PartKind::Fin,
                    &[
                        ("span", 0.26),
                        ("root_chord", 0.38),
                        ("tip_chord", 0.14),
                        ("sweep_deg", 40.0),
                        ("control", 1.0),
                    ],
                ),
                Attach::surface(0.08, 45.0),
            ),
            Symmetry::radial(4),
        ),
        Some(motor),
    );
    missile_marks(&mut d);
    d
}

// ---------------------------------------------------------------------------------------
// Markings on the example craft (made-up names and registrations).

/// The `n`th part of a kind (0 first).
fn nth(d: &CraftDesign, kind: PartKind, n: usize) -> Option<u32> {
    d.parts
        .iter()
        .filter(|p| p.part == kind)
        .nth(n)
        .map(|p| p.id)
}

/// Stick `draft` on part `id` at `off` from its middle (craft frame), shot from the side
/// `from` (a unit craft direction away from the part), upright along `up`.
fn mark(d: &mut CraftDesign, id: Option<u32>, off: Vec3, from: Vec3, up: Vec3, draft: &Decal) {
    let Some(id) = id else {
        return;
    };
    if let Some(c) = d.middle(id) {
        let landed = d.stick(id, c + off + from * 40.0, -from, up, draft);
        debug_assert!(landed, "{} missed part {id}", draft.name());
    }
}

/// On both sides of the craft (±X).
fn mark_sides(d: &mut CraftDesign, id: Option<u32>, off: Vec3, draft: &Decal) {
    for s in [1.0, -1.0] {
        mark(
            d,
            id,
            Vec3::new(0.0, off.y, off.z),
            Vec3::X * s,
            Vec3::Y,
            draft,
        );
    }
}

const WHITE: u32 = 0xf2f1ec;
/// The made-up Nordlys colours (flags and roundels of no real country).
const TEAL: u32 = 0x1f6f78;
const GOLD: u32 = 0xd8a62a;

fn twin_jet_marks(d: &mut CraftDesign) {
    let body = nth(d, PartKind::Tube, 0);
    let tail = nth(d, PartKind::Tube, 1);
    let fin = d
        .parts
        .iter()
        .find(|p| p.part == PartKind::Wing && p.symmetry == Symmetry::NONE)
        .map(|p| p.id);
    mark_sides(
        d,
        body,
        Vec3::new(0.0, 1.12, -2.6),
        &Decal::text("NORDSKY", 0.7, DECAL_SECONDARY),
    );
    mark_sides(
        d,
        tail,
        Vec3::new(0.0, 0.42, -2.4),
        &Decal::text("LN-NSK", 0.36, DECAL_SECONDARY),
    );
    mark_sides(
        d,
        fin,
        Vec3::new(0.0, 0.2, 0.3),
        &Decal::new(3, 2.3, DECAL_ACCENT, WHITE),
    );
}

fn prop_plane_marks(d: &mut CraftDesign) {
    let cabin = nth(d, PartKind::Fuselage, 0);
    mark_sides(
        d,
        cabin,
        Vec3::new(0.0, -0.05, -0.2),
        &Decal::new(5, 0.3, DECAL_ACCENT, DECAL_SECONDARY).stretched(1.9),
    );
    mark_sides(
        d,
        cabin,
        Vec3::new(0.0, 0.28, 2.3),
        &Decal::text("LN-KTA", 0.3, DECAL_SECONDARY),
    );
    // The registration under the left wing, read from below, and a bolt on the cowl.
    let wing = nth(d, PartKind::Wing, 0);
    mark(
        d,
        wing,
        Vec3::ZERO,
        Vec3::NEG_Y,
        Vec3::NEG_Z,
        &Decal::text("LN-KTA", 0.62, DECAL_SECONDARY),
    );
}

fn jet_fighter_marks(d: &mut CraftDesign) {
    let body = nth(d, PartKind::Fuselage, 0);
    let wing = nth(d, PartKind::Wing, 0);
    let fin = d
        .parts
        .iter()
        .find(|p| p.part == PartKind::Wing && p.symmetry == Symmetry::NONE)
        .map(|p| p.id);
    let roundel = Decal::new(1, 1.25, TEAL, GOLD);
    mark(d, wing, Vec3::ZERO, Vec3::Y, Vec3::NEG_Z, &roundel);
    mark_sides(
        d,
        body,
        // Behind and above the intakes, so the roundel lies on plain skin.
        Vec3::new(0.0, 0.35, 3.1),
        &Decal {
            size: 0.6,
            ..roundel.clone()
        },
    );
    mark_sides(
        d,
        body,
        Vec3::new(0.0, 0.0, -3.4),
        &Decal::text("217", 0.42, 0x2a2e33),
    );
    mark_sides(
        d,
        fin,
        Vec3::new(0.0, 0.1, 0.2),
        &Decal::new(8, 1.1, DECAL_ACCENT, DECAL_ACCENT),
    );
}

fn launcher_marks(d: &mut CraftDesign) {
    // Down the side of the booster's tank, and a flag on the upper stage.
    let tanks: Vec<(u32, f32)> = d
        .parts
        .iter()
        .filter(|p| p.part == PartKind::Tank)
        .map(|p| (p.id, p.param("length")))
        .collect();
    let Some(&(big, _)) = tanks.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return;
    };
    let name = Decal::text("NORDLYS", 2.4, DECAL_SECONDARY).turned(-90.0);
    let flag = Decal::new(7, 2.2, TEAL, GOLD);
    for side in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        mark(d, Some(big), Vec3::Y * 6.0, side, Vec3::Y, &name);
    }
    let upper = tanks
        .iter()
        .filter(|t| t.0 != big)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|t| t.0);
    for side in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        mark(d, upper, Vec3::ZERO, side, Vec3::Y, &flag);
    }
}

fn van_marks(d: &mut CraftDesign) {
    let body = nth(d, PartKind::CarBody, 0);
    mark_sides(
        d,
        body,
        Vec3::new(0.0, 0.2, -0.05),
        &Decal::text("NORDLYS", 0.3, DECAL_ACCENT),
    );
    mark_sides(
        d,
        body,
        Vec3::new(0.0, -0.18, 0.45),
        &Decal::new(5, 0.3, DECAL_ACCENT, GOLD).stretched(1.05),
    );
}

fn heavy_launcher_marks(d: &mut CraftDesign) {
    // The name down each booster's outboard face and both flanks of the upper stage, the
    // made-up Nordlys flag above it.
    let name = Decal::text("NORDLYS", 1.3, DECAL_SECONDARY).turned(-90.0);
    let boosters: Vec<u32> = d
        .parts
        .iter()
        .filter(|p| p.part == PartKind::Booster)
        .map(|p| p.id)
        .collect();
    for id in boosters {
        // On the face away from the core only: a booster is too slim for more than one.
        let Some(c) = d.middle(id) else {
            continue;
        };
        let out = Vec3::new(c.x, 0.0, c.z).normalize_or(Vec3::X);
        mark(d, Some(id), Vec3::Y * 2.0, out, Vec3::Y, &name);
    }
    let upper = nth(d, PartKind::Tank, 0);
    let small = Decal::text("NORDLYS", 1.1, DECAL_SECONDARY).turned(-90.0);
    let flag = Decal::new(7, 1.6, TEAL, GOLD);
    for side in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        mark(d, upper, Vec3::Y * -1.2, side, Vec3::Y, &small);
        mark(d, upper, Vec3::Y * 4.2, side, Vec3::Y, &flag);
    }
}

fn missile_marks(d: &mut CraftDesign) {
    // Stencils down both flanks, between the fins (made-up maker and type).
    let guidance = nth(d, PartKind::Tube, 0);
    let motor = nth(d, PartKind::Booster, 0);
    let name = Decal::text("NORDSKY NM-9", 0.042, DECAL_SECONDARY).turned(-90.0);
    let case = Decal::text("MOTOR MK 3", 0.034, DECAL_SECONDARY).turned(-90.0);
    for side in [Vec3::Z, Vec3::NEG_Z] {
        mark(d, guidance, Vec3::Y * -0.08, side, Vec3::Y, &name);
        mark(d, motor, Vec3::Y * 0.3, side, Vec3::Y, &case);
    }
}

fn speedboat_marks(d: &mut CraftDesign) {
    let hull = nth(d, PartKind::Hull, 0);
    mark_sides(
        d,
        hull,
        Vec3::new(0.0, 0.42, 2.9),
        &Decal::text("NORDLYS", 0.3, GOLD),
    );
}

fn airship_marks(d: &mut CraftDesign) {
    let env = nth(d, PartKind::Envelope, 0);
    mark_sides(
        d,
        env,
        Vec3::new(0.0, 1.4, -3.0),
        &Decal::text("NORDSKY", 3.6, DECAL_SECONDARY),
    );
    mark_sides(
        d,
        env,
        Vec3::new(0.0, -1.9, -3.0),
        &Decal::new(5, 2.0, DECAL_ACCENT, GOLD).stretched(1.5),
    );
    mark_sides(
        d,
        env,
        Vec3::new(0.0, 0.6, 19.5),
        &Decal::text("LN-NSA", 1.4, DECAL_SECONDARY),
    );
}

fn capsule_marks(d: &mut CraftDesign) {
    let pod = nth(d, PartKind::Capsule, 0);
    mark(
        d,
        pod,
        Vec3::new(0.0, -0.1, 0.0),
        Vec3::X,
        Vec3::Y,
        &Decal::new(7, 0.42, TEAL, GOLD),
    );
    mark(
        d,
        pod,
        Vec3::new(0.0, -0.1, 0.0),
        Vec3::NEG_X,
        Vec3::Y,
        &Decal::text("NORDLYS", 0.3, DECAL_PRIMARY),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_round_trip_through_json() {
        for (name, d) in all() {
            let text = d.to_json();
            let back = CraftDesign::from_json(&text).expect(name);
            assert_eq!(back, d, "{name}");
        }
    }

    #[test]
    fn engines_on_vehicles_push_forward() {
        for (name, d) in all() {
            if d.kind.vertical() {
                continue;
            }
            let placed = resolve(&d);
            if let Some(p) = super::super::compile::propulsion(&placed) {
                for e in &p.engines {
                    assert!(e.direction.z < -0.95, "{name}: {} {}", e.name, e.direction);
                }
            }
        }
    }

    #[test]
    fn cars_stand_on_their_wheels() {
        for name in ["coupe", "pickup"] {
            let d = by_name(name).unwrap();
            let placed = resolve(&d);
            let wheels: Vec<_> = placed
                .iter()
                .filter(|p| p.kind == PartKind::Wheel)
                .collect();
            assert_eq!(wheels.len(), 4, "{name}");
            for w in &wheels {
                let c = w.to_craft(Vec3::new(w.params.get("width") * 0.5, 0.0, 0.0));
                let r = w.params.get("radius");
                // Wheel bottoms near the ground under the body (y = 0).
                assert!((c.y - r).abs() < 0.05, "{name}: {c} r {r}");
                // Tyres at the body's sides.
                assert!(c.x.abs() > 0.6, "{name}: {c}");
            }
        }
    }

    #[test]
    fn wings_lie_flat_and_tails_stand_up() {
        let d = prop_plane();
        let placed = resolve(&d);
        for p in placed.iter().filter(|p| p.kind == PartKind::Wing) {
            let a = crate::craft::stats::panel_aero(p).unwrap();
            let chord_fwd = p.dir_to_craft(Vec3::NEG_Z);
            assert!(chord_fwd.z < -0.9, "{} chord {chord_fwd}", p.index);
            assert!(a.normal.y > 0.9 || a.normal.x.abs() > 0.9, "{}", a.normal);
        }
    }
}
