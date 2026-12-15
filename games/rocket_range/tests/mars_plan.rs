//! The plan for MSL's day on the engine's planets, without flying it: the launch azimuth
//! from the range's pad, the Earth–Mars transfer from 26 November 2011 to 6 August 2012, and
//! an arrival at the entry interface that puts Gale crater in its afternoon (MSL landed at
//! about 3 p.m. local time).

use rocket_range::mars::msl;
use rocket_range::mars_trip::{TripPlanets, aim_arrivals, clock_at, flight, msl_launch, transfer};
use rocket_range::sim_app;

#[test]
fn msl_s_day_plans_a_transfer_and_an_afternoon_arrival() {
    let mut app = sim_app();
    app.update();
    let p = TripPlanets::from_world(&mut app.world).expect("planets");
    let (launch, azimuth) = msl_launch(&p).expect("a launch");
    let (y, mo, d, h, mi) = flight::LAUNCH_UTC;
    assert_eq!(launch, clock_at(y, mo, d, h, mi, 0.0));
    // Due east from the Cape, a little south of it, as the way out to Mars lies.
    assert!((85.0..100.0).contains(&azimuth), "azimuth {azimuth}");
    let (y, mo, d, h, mi, s) = flight::EI_UTC;
    let ei = clock_at(y, mo, d, h, mi, s);
    let tr = transfer(&p.list, p.earth, p.mars, launch + flight::MES2_S, ei).expect("transfer");
    // Mean planets, not the 2011 ephemeris: C3 10.7 km²/s², arriving at 3.5 km/s.
    assert!((9.0..13.0).contains(&tr.c3()), "C3 {}", tr.c3());
    assert!((3_000.0..4_000.0).contains(&tr.v_inf_in.length()));
    let space = app.world.resource::<engine_space::SpaceState>().clone();
    let air = app.world.resource::<engine::world::Atmospheres>().clone();
    let model = rocket_range::mars::entry_model(&space, &air, &Default::default()).expect("entry");
    let arrivals = aim_arrivals(
        &p.list,
        p.mars,
        &model,
        tr.v_inf_in,
        ei,
        msl::TARGET,
        flight::EI_GAMMA_DEG,
    );
    let a = arrivals.first().expect("an arrival");
    assert!(
        (a.t - ei).abs() < 12.0 * 3_600.0,
        "{:.1} h off",
        (a.t - ei) / 3_600.0
    );
    assert!(
        (12.0..18.0).contains(&a.site_hour),
        "Gale at {:.1} h",
        a.site_hour
    );
    assert!((a.gamma_rel_deg - flight::EI_GAMMA_DEG).abs() < 1.0);
    assert!((5_600.0..6_100.0).contains(&a.speed_rel));
}
