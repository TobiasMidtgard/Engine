//! Artemis I's trip planned on paper (impulsive burns on the n-body rails): the translunar
//! injection out of the raised first orbit, the outbound powered flyby, the distant
//! retrograde orbit, the return powered flyby and the way home to the entry interface,
//! checked against the dates and places Orion flew.

use engine::prelude::*;
use engine_space::rails::predict;
use engine_space::trip::{self, launch_plane, perigee_height, plan_moon_transfer_in};
use engine_space::{Conic, DAY, dir_from_lat_lon};
use rocket_range::artemis::{self, a1, utc};
use rocket_range::mission::TripBodies;
use rocket_range::{SIM_HZ, sim_app};

fn day(t: f64) -> String {
    rocket_range::shuttle::utc_text(t)
        + &format!(" ({:+.2} d from launch)", (t - artemis::launch_t()) / DAY)
}

#[test]
#[ignore = "plans the whole trip (a minute or two): cargo test -p rocket_range --test artemis_plan -- --ignored --nocapture"]
fn artemis_trip_plans_like_the_flight() {
    let _ = SIM_HZ;
    let mut app = sim_app();
    app.update();
    let b = TripBodies::from_world(&mut app.world).expect("bodies");
    let (earth, moon) = (b.earth, b.moon);
    let list = &b.list;
    let mu = list[earth].mu;
    let re = list[earth].radius_m;
    let t_launch = artemis::launch_t();

    // The first orbit, raised: perigee where the core stage put it, 8 minutes and about
    // 13° downrange; 185 × 1,806 km.
    let n = launch_plane(
        list,
        earth,
        a1::PAD.0,
        a1::PAD.1,
        a1::AZIMUTH_FLOWN_DEG,
        t_launch,
    );
    let turn = trip::bodies_at(list, t_launch)[earth].orientation;
    let pad = turn * dir_from_lat_lon(a1::PAD.0, a1::PAD.1);
    let t_ins = t_launch + 483.0;
    let peri_dir = DQuat::from_axis_angle(n, (-16f64).to_radians()) * pad;
    let rp = re + a1::RAISED_LOW_M;
    let ra = re + a1::FIRST_ORBIT_M.1;
    let a = 0.5 * (rp + ra);
    let vp = (mu * (2.0 / rp - 1.0 / a)).sqrt();
    let park = Conic::new(peri_dir * rp, n.cross(peri_dir) * vp, mu, t_ins);
    println!(
        "parking orbit {:.0} x {:.0} km, period {:.1} min",
        (park.periapsis() - re) / 1e3,
        (park.apoapsis() - re) / 1e3,
        park.period().unwrap() / 60.0
    );

    for (name, t) in [
        ("launch", t_launch),
        ("OPF", utc(a1::OPF_UTC)),
        ("far", utc(a1::DRI_UTC) + 3.0 * DAY),
        ("RPF", utc(a1::RPF_UTC)),
        ("EI", utc(a1::EI_UTC)),
    ] {
        let (m, _) = trip::moon_state(list, earth, moon, t);
        let turn = trip::bodies_at(list, t)[earth].orientation;
        let f = turn.inverse() * m;
        let d = f.normalize();
        println!(
            "Moon at {name}: {:.0} km, declination {:.2}°, over {:.2}° E",
            m.length() / 1e3,
            d.y.asin().to_degrees(),
            d.x.atan2(d.z).to_degrees()
        );
    }
    let t_opf = utc(a1::OPF_UTC);
    for retro in [true, false] {
        let tli = plan_moon_transfer_in(
            list,
            earth,
            moon,
            &park,
            t_launch + 3_000.0,
            a1::OPF_HEIGHT_M,
            retro,
            (4.9 * DAY, 5.5 * DAY),
        );
        match &tli {
            Some(p) => println!(
                "TLI (retrograde {retro}): {:.0} m/s at {}, pass {:.1} km at {} ({:+.1} h from the real one)",
                p.burn.dv.length(),
                day(p.burn.at),
                p.perilune.height_m / 1e3,
                day(p.perilune.t),
                (p.perilune.t - t_opf) / 3600.0
            ),
            None => println!("TLI (retrograde {retro}): none"),
        }
    }

    // The DRO from its far crossing, midway between insertion and departure.
    let (t_dri, t_drd) = (utc(a1::DRI_UTC), utc(a1::DRD_UTC));
    let t_far = 0.5 * (t_dri + t_drd);
    let wall = std::time::Instant::now();
    let dro = artemis::dro_reference(
        list,
        earth,
        moon,
        t_far,
        a1::FARTHEST_M,
        0.5 * (t_drd - t_dri),
    )
    .expect("a DRO");
    println!(
        "DRO: crosses {:.0} km beyond the Moon at {}, {:.0} m/s against it; half lap {:.2} d; \
         DRI point {:.0} km from the Moon, DRD {:.0} km ({:.1} s)",
        dro.beyond_m / 1e3,
        day(dro.t_far),
        dro.far.1.length(),
        dro.half_lap_s / DAY,
        dro.dri.1.length() / 1e3,
        dro.drd.1.length() / 1e3,
        wall.elapsed().as_secs_f64()
    );

    // The way out: the flyby's side chosen for the cheapest flyby burn and insertion.
    let wall = std::time::Instant::now();
    let out = artemis::plan_way_out(
        list,
        earth,
        moon,
        &park,
        t_launch + 3_000.0,
        utc(a1::OPF_PASS_UTC),
        a1::OPF_HEIGHT_M,
        &dro,
    )
    .expect("a way out");
    println!(
        "way out ({:.1} s): TLI {:.0} m/s at {}, pass {:.1} km at {}, turned {:.0}° from retrograde",
        wall.elapsed().as_secs_f64(),
        out.tli.burn.dv.length(),
        day(out.tli.burn.at),
        out.tli.perilune.height_m / 1e3,
        day(out.tli.perilune.t),
        out.turn.to_degrees()
    );
    let opf = &out.opf;
    let v = out
        .tli
        .burn
        .legs
        .iter()
        .find(|l| l.body == moon)
        .map(|l| trip::leg_state_at(l, out.tli.perilune.t).1)
        .unwrap();
    println!(
        "OPF: {:.1} m/s, {:.0}° off the velocity",
        opf.dv.length(),
        opf.dv.angle_between(v).to_degrees(),
    );
    let (ra, va) = artemis::moon_relative(list, earth, moon, &opf.legs, out.t_dri).unwrap();
    let dri = &out.dri;
    println!(
        "DRI at {} ({:+.1} h from the reference): {:.1} m/s; far crossing at {}, {:.0} km out",
        day(out.t_dri),
        (out.t_dri - dro.dri.0) / 3600.0,
        dri.dv.length(),
        day(dri.crossing.t),
        dri.crossing.r.length() / 1e3
    );
    // The DRO, half a lap, to departure; farthest from Earth along it.
    let legs = predict(
        list,
        moon,
        Conic::new(ra, va + dri.dv, list[moon].mu, out.t_dri),
        t_drd,
        8,
    );
    let mut far = (0.0, 0.0);
    let mut t = out.t_dri;
    while t < t_drd {
        let (r, _) = artemis::moon_relative(list, earth, moon, &legs, t).unwrap();
        let d = (r + trip::moon_state(list, earth, moon, t).0).length();
        if d > far.1 {
            far = (t, d);
        }
        t += 600.0;
    }
    println!(
        "farthest from Earth {:.0} km at {} (real 432,210 km)",
        far.1 / 1e3,
        day(far.0)
    );
    let (rq, vq) = artemis::moon_relative(list, earth, moon, &legs, t_drd).unwrap();
    let t_rpf = utc(a1::RPF_UTC) + 0.5 * a1::RPF_BURN_S;
    let coast = Conic::new(rq, vq, list[moon].mu, t_drd);
    let perigee = artemis::perigee_for(mu, re, a1::EI_HEIGHT_M, a1::EI_SPEED_MPS, a1::EI_GAMMA_DEG);
    let wall = std::time::Instant::now();
    let home = artemis::plan_way_home(
        list,
        earth,
        moon,
        &coast,
        moon,
        t_rpf,
        a1::RPF_HEIGHT_M,
        perigee,
        utc(a1::EI_UTC),
        None,
    )
    .expect("a way home");
    let (tp, rp, _) = home.pass;
    println!(
        "way home ({:.1} s): DRD {:.1} m/s; pass {:.1} km at {}, {:.0}° round from the far side; RPF {:.1} m/s",
        wall.elapsed().as_secs_f64(),
        home.drd.dv.length(),
        (rp.length() - list[moon].radius_m) / 1e3,
        day(tp),
        home.angle.to_degrees(),
        home.rpf.dv.length()
    );
    let last = home.rpf.legs.last().unwrap();
    println!(
        "home at {} with perigee {:.1} km (asked {:.1})",
        day(last.end),
        perigee_height(list, &home.rpf.legs, earth).unwrap() / 1e3,
        perigee / 1e3
    );
    let ei = artemis::entry_point(list, earth, &home.rpf.legs, a1::EI_HEIGHT_M);
    if let Some((t, la, lo)) = ei {
        println!(
            "EI (400 kft) at {}: {la:.2}°, {lo:.2}° ({:+.1} min from the real one; real -25.83°, -120.08°)",
            day(t),
            (t - utc(a1::EI_UTC)) / 60.0
        );
    }

    // Against the flight: the burns Orion's service module and the upper stage gave.
    let tli = out.tli.burn.dv.length();
    assert!(
        tli < 3_000.0,
        "TLI {tli:.0} m/s: more than the upper stage gives"
    );
    assert!(
        (150.0..280.0).contains(&opf.dv.length()),
        "OPF {:.0} m/s",
        opf.dv.length()
    );
    assert!(dri.dv.length() < 300.0, "DRI {:.0} m/s", dri.dv.length());
    assert!(
        (far.1 / a1::FARTHEST_M - 1.0).abs() < 0.03,
        "farthest {:.0} km",
        far.1 / 1e3
    );
    let home_dv = home.drd.dv.length() + home.rpf.dv.length();
    assert!(home_dv < 650.0, "DRD and RPF {home_dv:.0} m/s");
    let (t_ei, _, _) = ei.expect("an entry interface");
    assert!(
        (t_ei - utc(a1::EI_UTC)).abs() < 6.0 * 3600.0,
        "EI {:.1} h off",
        (t_ei - utc(a1::EI_UTC)) / 3600.0
    );
}

/// The translunar injection's cost against the launch azimuth, at the real launch time (the
/// engine's Moon sits elsewhere in the sky in 2022, so the real azimuth's plane may not hold
/// it).
#[test]
#[ignore = "a scan: cargo test --release -p rocket_range --test artemis_plan azimuth -- --ignored --nocapture"]
fn tli_cost_against_azimuth() {
    let mut app = sim_app();
    app.update();
    let b = TripBodies::from_world(&mut app.world).expect("bodies");
    let (earth, moon) = (b.earth, b.moon);
    let list = &b.list;
    let mu = list[earth].mu;
    let re = list[earth].radius_m;
    let t_launch = artemis::launch_t();
    let mut best_all = (f64::INFINITY, 0.0, 0.0);
    for h in 0..=12 {
        let dt_min = 510.0 + 10.0 * h as f64;
        for k in 0..=14 {
            let az = 58.0 + 1.0 * k as f64;
            let peri_deg: f64 = -16.0;
            let shift = 0.0;
            let t_l = t_launch + dt_min * 60.0;
            let n = launch_plane(list, earth, a1::PAD.0, a1::PAD.1, az, t_l);
            let turn = trip::bodies_at(list, t_l)[earth].orientation;
            let pad = turn * dir_from_lat_lon(a1::PAD.0, a1::PAD.1);
            let peri_dir = DQuat::from_axis_angle(n, peri_deg.to_radians()) * pad;
            let rp = re + a1::RAISED_LOW_M;
            let ra = re + a1::FIRST_ORBIT_M.1;
            let a = 0.5 * (rp + ra);
            let vp = (mu * (2.0 / rp - 1.0 / a)).sqrt();
            let park = Conic::new(peri_dir * rp, n.cross(peri_dir) * vp, mu, t_l + 483.0);
            let mut best = (f64::INFINITY, 0.0, 0.0);
            for k in 0..12 {
                let turn = std::f64::consts::TAU * k as f64 / 12.0;
                if let Some(p) = trip::plan_moon_flyby(
                    list,
                    earth,
                    moon,
                    &park,
                    t_l + 3_000.0,
                    utc(a1::OPF_PASS_UTC) + shift,
                    a1::OPF_HEIGHT_M,
                    turn,
                ) && p.burn.dv.length() < best.0
                {
                    best = (p.burn.dv.length(), p.burn.at, turn);
                }
            }
            if best.0 < best_all.0 {
                best_all = (best.0, dt_min, az);
                println!(
                    "launch {dt_min:+.0} min, azimuth {az:.0}: TLI {:.0} m/s at {:.0} min",
                    best.0,
                    (best.1 - t_l) / 60.0
                );
            }
        }
    }
}

/// The way home alone, from the reference DRO at the departure: a quick check of the
/// departure and return flyby planners.
#[test]
#[ignore = "plans the way home (a minute): cargo test --release -p rocket_range --test artemis_plan way_home -- --ignored --nocapture"]
fn way_home_from_the_reference_dro() {
    let mut app = sim_app();
    app.update();
    let b = TripBodies::from_world(&mut app.world).expect("bodies");
    let (earth, moon) = (b.earth, b.moon);
    let list = &b.list;
    let (t_dri, t_drd) = (utc(a1::DRI_UTC), utc(a1::DRD_UTC));
    let dro = artemis::dro_reference(
        list,
        earth,
        moon,
        0.5 * (t_dri + t_drd),
        a1::FARTHEST_M,
        0.5 * (t_drd - t_dri),
    )
    .expect("a DRO");
    // ARTEMIS_DRD_STATE (from a flight's ARTEMIS_DUMP_DRD): the way home from that state.
    let coast = match std::env::var("ARTEMIS_DRD_STATE") {
        Ok(text) => {
            let x: Vec<f64> = text.split(',').map(|v| v.parse().unwrap()).collect();
            Conic::new(
                DVec3::new(x[0], x[1], x[2]),
                DVec3::new(x[3], x[4], x[5]),
                list[moon].mu,
                x[6],
            )
        }
        Err(_) => Conic::new(dro.drd.1, dro.drd.2, list[moon].mu, dro.drd.0),
    };
    // Leaving where the reference orbit leaves, in the frame turning with the Moon.
    let t_drd = artemis::drd_time(list, earth, moon, moon, &coast, &dro).expect("a departure time");
    let (rq, vq) =
        artemis::moon_state_on(list, earth, moon, moon, &coast, t_drd).expect("a state there");
    println!(
        "departure {:+.2} h from the state given",
        (t_drd - coast.epoch) / 3600.0
    );
    let coast = Conic::new(rq, vq, list[moon].mu, t_drd);
    let perigee = artemis::perigee_for(
        list[earth].mu,
        list[earth].radius_m,
        a1::EI_HEIGHT_M,
        a1::EI_SPEED_MPS,
        a1::EI_GAMMA_DEG,
    );
    let wall = std::time::Instant::now();
    let home = artemis::plan_way_home(
        list,
        earth,
        moon,
        &coast,
        moon,
        utc(a1::RPF_UTC) + 0.5 * a1::RPF_BURN_S,
        a1::RPF_HEIGHT_M,
        perigee,
        utc(a1::EI_UTC),
        None,
    )
    .expect("a way home");
    let last = home.rpf.legs.last().unwrap();
    println!(
        "way home ({:.1} s): DRD {:.1} m/s, RPF {:.1} m/s, home {:+.1} h from the real EI, perigee {:.1} km",
        wall.elapsed().as_secs_f64(),
        home.drd.dv.length(),
        home.rpf.dv.length(),
        (last.end - utc(a1::EI_UTC)) / 3600.0,
        perigee_height(list, &home.rpf.legs, earth).unwrap() / 1e3
    );
    assert!(home.drd.dv.length() + home.rpf.dv.length() < 650.0);
}
