//! Juno's trip planned on the engine's planets, without flying it: the launch azimuth from
//! the range's pad on 5 August 2011, the deep space burn's point a year out, the Earth flyby
//! of 9 October 2013 and the way on to Jupiter for perijove on 5 July 2016.

use rocket_range::juno::{flight, juno_launch};
use rocket_range::mars_trip::TripPlanets;
use rocket_range::sim_app;

#[test]
fn juno_s_dates_plan_a_flyby_and_a_way_on_to_jupiter() {
    let mut app = sim_app();
    app.update();
    let p = TripPlanets::from_world(&mut app.world).expect("planets");
    let (_, azimuth, plan) = juno_launch(&p).expect("a launch");
    println!(
        "azimuth {azimuth:.1}, C3 {:.2}, DSM {:.0} m/s, flyby {:.0} km at {:.2} km/s (out {:.2}), \
         Jupiter {:.2} km/s, DSM point {:.3} AU",
        plan.c3(),
        plan.dsm_ms,
        (plan.flyby_r - p.list[p.earth].radius_m) / 1e3,
        plan.flyby_in.length() / 1e3,
        plan.flyby_out.length() / 1e3,
        plan.jupiter_in.length() / 1e3,
        plan.dsm_point.length() / engine_space::AU
    );
    assert!((80.0..110.0).contains(&azimuth), "azimuth {azimuth}");
    // Juno's launch energy was about 31 km²/s², its deep space burns 344 + 388 m/s.
    assert!((28.0..35.0).contains(&plan.c3()), "C3 {}", plan.c3());
    assert!((600.0..850.0).contains(&plan.dsm_ms), "DSM {}", plan.dsm_ms);
    // The flyby: in as fast as out, low over Earth (Juno: 559 km).
    assert!((plan.flyby_in.length() - plan.flyby_out.length()).abs() < 3.0);
    let h = plan.flyby_r - p.list[p.earth].radius_m;
    assert!((300e3..2_000e3).contains(&h), "flyby {h}");
    assert!((4_500.0..6_500.0).contains(&plan.jupiter_in.length()));
    // Out past Mars's orbit (Juno's aphelion was about 2.3 AU).
    let au = plan.dsm_point.length() / engine_space::AU;
    assert!((2.0..2.5).contains(&au), "{au} AU");
    let _ = flight::JOI_MS;
}
