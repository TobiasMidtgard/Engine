//! How wind looks in the particle module (round 29, engine-design/magic/round-29-plan.md), as
//! `vfx.define` takes it.
//!
//! Air is seen by what it carries, so nothing here glows: every look is dust lit by the sun,
//! torn leaves and grass, pale streaks of air that follow their own flight, and a little
//! bending of what stands behind. A funnel is a funnel because its dust turns: the particle
//! module's `orbit_speed`, `vortex` and `attract` hold each mote on a circle round the look's
//! up axis (it settles where its speed squared over the pull equals its distance), and it
//! climbs as it turns. Its dust is drawn out along its own flight (`band`) and fine: round
//! puffs a metre wide read as cotton wool, hundreds of thin smears read as moving air.
//!
//! * [`LOOK`] (`spell.wind.*`): what a spell of wind alone weaves to. Its gathering, its gust
//!   (a cone's gout), a puff where it lands or fails.
//! * `spell.whirl.field` and its three kin: a cyclone, and the fire whirl, the lightning
//!   whirl and the blizzard it becomes when a spell is thrown into it (`wind::Cyclone`).
//! * `spell.updraft.field`: a rising column. `spell.windwall.wall`: one piece of a curtain,
//!   lying along the look's up axis (`wind` lays each piece along its wall).
//! * `wind.*`: single moments (a leap's ring of dust, a rider's wake, a landing, a cyclone
//!   breaking up, a spell turned aside or taken up).
//!
//! Sizes: a field look at scale 1 is a work 2 m in radius (`SpellLook::scale`).

use crate::life_art::{fade, grad};
use serde_json::{Value, json};

/// The look a spell of wind alone weaves to (`combine`).
pub const LOOK: &str = "wind";
/// The looks of wind's works, as `SpellLook::look`.
pub const WHIRL: &str = "whirl";
pub const WHIRL_FIRE: &str = "whirl_fire";
pub const WHIRL_STORM: &str = "whirl_storm";
pub const WHIRL_FROST: &str = "whirl_frost";
pub const UPDRAFT: &str = "updraft";
/// The same two over water: a waterspout, and a column of spray.
pub const WHIRL_WET: &str = "whirl_wet";
pub const UPDRAFT_WET: &str = "updraft_wet";
pub const WALL: &str = "windwall";
/// The air a windrider trails (`wind::RideWake`).
pub const RIDE: &str = "windride";

/// Blown dust (a spell of wind's colour), the pale of moving air, a torn leaf, dry grass.
pub const AIR: [f32; 3] = [0.74, 0.7, 0.6];
const DUST: [f32; 3] = [0.62, 0.55, 0.43];
const PALE: [f32; 3] = [0.93, 0.96, 0.97];
/// A streak of air: between the pale of the air and the dust it carries.
const STREAK: [f32; 3] = [0.85, 0.84, 0.79];
const LEAF: [f32; 3] = [0.2, 0.3, 0.09];
const STRAW: [f32; 3] = [0.55, 0.47, 0.24];
/// Water torn off a surface: spray in the light, and the grey of it where it is thick.
const SPRAY: [f32; 3] = [0.9, 0.94, 0.96];
const WET: [f32; 3] = [0.62, 0.7, 0.74];

/// Fine dust: a small soft mote, lit, thinning into wisps. Small on purpose: the first
/// pictures of a funnel built of metre-wide puffs showed a tower of cotton wool.
fn dust(name: &str, peak: f32) -> Value {
    json!({
        "name": name, "sprite": "dust", "lit": 1.0, "soft": 0.4, "erode": 0.4,
        "spin_deg": [-40.0, 40.0], "turbulence": 0.7, "turbulence_scale": 1.3,
        "size_over_life": [[0.0, 0.6], [1.0, 1.5]], "color": dusty(peak), "wind": 0.0
    })
}

/// Streaming dust: a smear of dust drawn out along its own flight (`secs_per_m_s` of length
/// for its speed), so what turns shows the bands a dust devil has and what races shows its
/// speed. A work of wind is made of many of these, thin, and few round puffs.
fn band(name: &str, peak: f32, secs_per_m_s: f32) -> Value {
    json!({
        "name": name, "sprite": "smoke", "facing": "velocity", "stretch": secs_per_m_s,
        "lit": 1.0, "soft": 0.4, "erode": 0.55, "turbulence": 0.5, "turbulence_scale": 1.2,
        "size_over_life": [[0.0, 0.7], [1.0, 1.4]], "color": dusty(peak), "wind": 0.0
    })
}

/// The colour of what the air carries over a mote's life: `thick` as it is taken up,
/// thinning to `thin`.
fn thinning(thick: [f32; 3], thin: [f32; 3], peak: f32) -> Value {
    grad(&[
        (0.0, thick, 0.0),
        (0.12, thick, peak),
        (0.6, thin, peak * 0.7),
        (1.0, thin, 0.0),
    ])
}

/// Dust: off the ground, thinning to the pale of the air.
fn dusty(peak: f32) -> Value {
    thinning(DUST, AIR, peak)
}

/// Spray: grey where it is thick, white in the light.
fn misty(peak: f32) -> Value {
    thinning(WET, SPRAY, peak)
}

/// How an emitter moves, without how it looks: for the same motion in another stuff.
fn motion(e: &Value) -> Value {
    let mut out = serde_json::Map::new();
    for key in [
        "rate",
        "shape",
        "offset",
        "speed",
        "spread_deg",
        "velocity",
        "orbit_speed",
        "vortex",
        "attract",
        "gravity",
        "drag",
        "lifetime",
    ] {
        if let Some(v) = e.get(key) {
            out.insert(key.to_string(), v.clone());
        }
    }
    Value::Object(out)
}

/// Drops thrown off the water, falling back as they go round.
fn drops(name: &str) -> Value {
    json!({
        "name": name, "sprite": "droplet", "facing": "velocity", "stretch": 0.02, "lit": 1.0,
        "soft": 0.1, "size": [0.03, 0.06], "color": fade(SPRAY, 0.9, 0.1, 0.7), "wind": 0.0
    })
}

/// The ring a work of wind draws on the water under it, spreading.
fn water_ring(every: f32, from: f32, to: f32) -> Value {
    json!({
        "name": "rings", "bursts": [{ "count": 1, "repeat": every }],
        "offset": [0.0, 0.05, 0.0], "local_space": true, "speed": [0.0, 0.0],
        "lifetime": [1.2, 1.2], "size": [1.0, 1.0],
        "size_over_life": [[0.0, from], [1.0, to]], "rotation_deg": [0.0, 0.0],
        "sprite": "ripple", "facing": "horizontal", "lit": 1.0,
        "color": grad(&[(0.0, SPRAY, 0.0), (0.2, SPRAY, 0.5), (1.0, SPRAY, 0.0)]),
        "soft": 0.2, "wind": 0.0
    })
}

/// A streak of air: a thin line along its own flight, lit like the dust and nearly its
/// colour. Faint and few (its peak is taken down here): white, and a hundred to a work, they
/// read as rain going the wrong way in the second pictures.
fn streak(name: &str, peak: f32, secs_per_m_s: f32) -> Value {
    json!({
        "name": name, "sprite": "spark", "facing": "velocity", "stretch": secs_per_m_s,
        "lit": 1.0, "soft": 0.2, "color": fade(STREAK, peak * 0.42, 0.2, 0.6), "wind": 0.0
    })
}

/// Torn leaves and bits of grass, tumbling.
fn litter(name: &str, color: [f32; 3]) -> Value {
    json!({
        "name": name, "sprite": "shard", "debris": "shard", "lit": 1.0,
        "spin_deg": [-720.0, 720.0], "size": [0.04, 0.09],
        "color": grad(&[(0.0, color, 1.0), (0.85, color, 1.0), (1.0, color, 0.0)]),
        "wind": 0.0
    })
}

/// `base` with `more` laid over it (an emitter from one of the makers above, made particular).
fn with(mut base: Value, more: Value) -> Value {
    if let (Some(b), Some(m)) = (base.as_object_mut(), more.as_object()) {
        for (k, v) in m {
            b.insert(k.clone(), v.clone());
        }
    }
    base
}

/// The emitters every funnel has, whatever it has taken up: bands of dust turning up it, the
/// fine dust between them, the skirt of dust drawn in at its foot, streaks of air, litter,
/// and the bend of the air. `thin`: how much of the dust shows (a fire whirl's is mostly
/// flame).
fn funnel(thin: f32) -> Vec<Value> {
    vec![
        // The funnel itself: bands of dust going round and up, three hundred a second.
        with(
            band("funnel", 0.2 * thin, 0.11),
            json!({
                "rate": 300.0, "shape": { "kind": "ring", "radius": 0.6, "thickness": 0.5 },
                "offset": [0.0, 0.2, 0.0], "speed": [0.1, 0.5], "spread_deg": 180.0,
                "velocity": [0.0, 3.8, 0.0], "orbit_speed": 7.0, "vortex": 4.0, "attract": 26.0,
                "gravity": -0.25, "drag": 0.6, "lifetime": [1.4, 2.0], "size": [0.3, 0.5]
            }),
        ),
        // Its body: fine dust between the bands, so the sky does not show through it.
        with(
            dust("body", 0.15 * thin),
            json!({
                "rate": 110.0, "shape": { "kind": "ring", "radius": 0.5, "thickness": 0.5 },
                "offset": [0.0, 0.3, 0.0], "speed": [0.1, 0.4], "spread_deg": 180.0,
                "velocity": [0.0, 3.6, 0.0], "orbit_speed": 6.0, "vortex": 4.0, "attract": 24.0,
                "gravity": -0.25, "drag": 0.6, "lifetime": [1.4, 2.0], "size": [0.45, 0.75]
            }),
        ),
        // The skirt: dust drawn in over the ground toward its foot.
        with(
            band("skirt", 0.22 * thin, 0.12),
            json!({
                "rate": 130.0, "shape": { "kind": "ring", "radius": 2.6, "thickness": 1.0 },
                "offset": [0.0, 0.12, 0.0], "speed": [0.0, 0.4], "spread_deg": 180.0,
                "orbit_speed": 5.0, "vortex": 2.0, "attract": 10.0, "drag": 0.8,
                "lifetime": [0.9, 1.4], "size": [0.3, 0.5]
            }),
        ),
        with(
            streak("streaks", 0.55, 0.07),
            json!({
                "rate": 44.0, "shape": { "kind": "ring", "radius": 1.2, "thickness": 0.9 },
                "offset": [0.0, 0.4, 0.0], "speed": [0.0, 0.3], "spread_deg": 180.0,
                "velocity": [0.0, 3.6, 0.0], "orbit_speed": 9.0, "vortex": 4.5, "attract": 46.0,
                "drag": 0.5, "lifetime": [0.4, 0.75], "size": [0.03, 0.05]
            }),
        ),
        with(
            litter("leaves", LEAF),
            json!({
                "rate": 34.0, "shape": { "kind": "ring", "radius": 1.0, "thickness": 0.8 },
                "offset": [0.0, 0.2, 0.0], "speed": [0.2, 0.8], "spread_deg": 180.0,
                "velocity": [0.0, 3.2, 0.0], "orbit_speed": 7.0, "vortex": 3.0, "attract": 28.0,
                "gravity": 0.15, "drag": 0.4, "lifetime": [1.4, 2.2]
            }),
        ),
        with(
            litter("straw", STRAW),
            json!({
                "rate": 26.0, "shape": { "kind": "ring", "radius": 1.3, "thickness": 0.8 },
                "offset": [0.0, 0.2, 0.0], "speed": [0.2, 0.8], "spread_deg": 180.0,
                "velocity": [0.0, 2.6, 0.0], "orbit_speed": 6.0, "vortex": 3.0, "attract": 20.0,
                "gravity": 0.2, "drag": 0.4, "lifetime": [1.2, 2.0], "size": [0.05, 0.12]
            }),
        ),
        json!({
            "name": "bend", "rate": 5.0, "shape": { "kind": "line", "length": 4.0 },
            "offset": [0.0, 3.0, 0.0], "speed": [0.0, 0.0], "lifetime": [0.7, 1.0],
            "size": [3.0, 3.8], "sprite": "haze", "local_space": true,
            "color": fade([1.0, 1.0, 1.0], 0.55, 0.3, 0.7), "wind": 0.0
        }),
    ]
}

/// A waterspout's emitters: the funnel of [`funnel`] in spray, a skirt of spray on the water,
/// drops going round and falling out, streaks of air, the rings it draws on the surface and
/// the bend of the air.
fn spout() -> Vec<Value> {
    let mut out = Vec::new();
    for e in funnel(1.0) {
        let name = e["name"].as_str().unwrap_or_default().to_string();
        match name.as_str() {
            // The same motion in spray, a little denser than dust.
            "funnel" => out.push(with(e, json!({ "color": misty(0.26) }))),
            "body" => out.push(with(e, json!({ "color": misty(0.2) }))),
            "skirt" => out.push(with(e, json!({ "color": misty(0.3) }))),
            // Where the land funnel carries leaves, this one carries drops.
            "leaves" => out.push(with(
                with(drops("drops"), motion(&e)),
                json!({ "rate": 70.0, "gravity": 0.5 }),
            )),
            "straw" => {}
            _ => out.push(e),
        }
    }
    out.push(water_ring(0.45, 2.0, 7.0));
    out
}

/// The emitters of a rising column ten metres high: long streaks of air climbing it, what
/// the air carries (the ground's dust, or the water's spray when `wet`) going up its whole
/// height in bands and drawn in over the ground at its foot, leaves or drops, a ring on the
/// ground or the water, and the bend of the air.
fn column(wet: bool) -> Vec<Value> {
    let stuff = |peak: f32| if wet { misty(peak) } else { dusty(peak) };
    let carried = if wet {
        with(
            drops("drops"),
            json!({
                "rate": 90.0, "shape": { "kind": "disc", "radius": 1.6 },
                "offset": [0.0, 0.1, 0.0], "speed": [0.3, 1.2], "spread_deg": 50.0,
                "velocity": [0.0, 6.4, 0.0], "orbit_speed": 1.5, "gravity": 0.7,
                "drag": 0.3, "lifetime": [0.9, 1.5]
            }),
        )
    } else {
        with(
            litter("leaves", LEAF),
            json!({
                "rate": 30.0, "shape": { "kind": "disc", "radius": 1.6 },
                "offset": [0.0, 0.2, 0.0], "speed": [0.2, 0.8], "spread_deg": 180.0,
                "velocity": [0.0, 5.6, 0.0], "orbit_speed": 1.5, "gravity": 0.1, "drag": 0.3,
                "turbulence": 2.0, "lifetime": [1.4, 2.0]
            }),
        )
    };
    let ring = if wet {
        water_ring(0.5, 1.6, 6.5)
    } else {
        json!({
            "name": "ring", "bursts": [{ "count": 1, "repeat": 1.1 }],
            "offset": [0.0, 0.06, 0.0], "local_space": true, "speed": [0.0, 0.0],
            "lifetime": [1.0, 1.0], "size": [1.0, 1.0],
            "size_over_life": [[0.0, 1.2], [1.0, 4.2]], "rotation_deg": [0.0, 0.0],
            "sprite": "ring", "facing": "horizontal", "lit": 1.0,
            "color": grad(&[(0.0, PALE, 0.0), (0.2, PALE, 0.3), (1.0, AIR, 0.0)]),
            "soft": 0.3, "wind": 0.0
        })
    };
    vec![
        with(
            streak("streaks", 0.6, 0.15),
            json!({
                "rate": 56.0, "shape": { "kind": "disc", "radius": 1.7 },
                "offset": [0.0, 0.2, 0.0], "speed": [0.0, 0.2],
                "velocity": [0.0, 7.6, 0.0], "orbit_speed": 2.0, "attract": 5.0, "drag": 0.15,
                "lifetime": [1.0, 1.4], "size": [0.03, 0.05]
            }),
        ),
        // (They go round as they go up, held in by a pull that balances the turn: a column
        // of straight risers read as a fountain.)
        with(
            band("rising", 0.2, 0.14),
            json!({
                "rate": 170.0, "shape": { "kind": "ring", "radius": 1.3, "thickness": 0.9 },
                "offset": [0.0, 0.2, 0.0], "speed": [0.0, 0.3],
                "velocity": [0.0, 6.6, 0.0], "orbit_speed": 2.3, "attract": 6.5, "drag": 0.2,
                "lifetime": [1.2, 1.6], "size": [0.35, 0.6], "color": stuff(0.2)
            }),
        ),
        // (Soft motes, many and faint: slow bands at the foot stood about as commas.)
        with(
            dust("foot", 0.13),
            json!({
                "rate": 130.0, "shape": { "kind": "ring", "radius": 2.8, "thickness": 0.9 },
                "offset": [0.0, 0.14, 0.0], "speed": [0.0, 0.3],
                "velocity": [0.0, 0.6, 0.0], "orbit_speed": 1.5, "attract": 9.0, "drag": 0.8,
                "lifetime": [0.7, 1.0], "size": [0.5, 0.8], "color": stuff(0.13)
            }),
        ),
        carried,
        ring,
        json!({
            "name": "bend", "rate": 4.0, "shape": { "kind": "line", "length": 7.0 },
            "offset": [0.0, 4.5, 0.0], "speed": [0.0, 0.0], "velocity": [0.0, 2.0, 0.0],
            "lifetime": [0.8, 1.1], "size": [3.2, 4.0], "sprite": "haze",
            "local_space": true, "color": fade([1.0, 1.0, 1.0], 0.5, 0.3, 0.7),
            "wind": 0.0
        }),
    ]
}

fn field(name: &str, description: &str, light: Option<Value>, emitters: Vec<Value>) -> Value {
    let mut v = json!({
        "name": format!("spell.{name}.field"), "description": description, "prewarm": 0.6,
        "emitters": emitters
    });
    if let Some(l) = light {
        v["light"] = l;
    }
    v
}

fn lamp(color: [f32; 3], lumens: f32, range: f32) -> Value {
    json!({ "color": color, "intensity_lm": lumens, "range": range, "flicker": 0.35,
            "offset": [0.0, 2.5, 0.0], "fade_secs": 0.5 })
}

/// A single moment: `count` particles thrown at once from each emitter.
fn moment(name: &str, description: &str, secs: f32, emitters: Vec<Value>) -> Value {
    json!({ "name": name, "description": description, "duration": secs, "emitters": emitters })
}

/// The looks of wind, in the `vfx.describe` format.
pub fn wind_looks() -> Vec<Value> {
    let fire = [1.0, 0.46, 0.12];
    let fire_hot = [1.0, 0.8, 0.42];
    let storm = [0.62, 0.74, 1.0];
    let storm_hot = [0.9, 0.94, 1.0];
    let frost = [0.72, 0.87, 1.0];
    let snow = [0.94, 0.97, 1.0];

    // ---- a spell of wind alone
    let charge = json!({
        "name": format!("spell.{LOOK}.charge"),
        "description": "Wind gathering (magic, Shaping): streaks of air and a little dust \
            drawn in round the hand, turning. No light: air does not glow.",
        "emitters": [
            with(streak("streaks", 0.6, 0.03), json!({
                "rate": 40.0, "shape": { "kind": "sphere", "radius": 0.32, "surface": true },
                "speed": [0.0, 0.2], "orbit_speed": 3.2, "vortex": 2.0, "attract": 16.0,
                "drag": 1.2, "lifetime": [0.3, 0.55], "size": [0.02, 0.035]
            })),
            with(dust("dust", 0.22), json!({
                "rate": 12.0, "shape": { "kind": "sphere", "radius": 0.28 },
                "speed": [0.0, 0.2], "orbit_speed": 1.8, "attract": 5.0, "drag": 1.5,
                "lifetime": [0.4, 0.7], "size": [0.07, 0.13]
            })),
        ]
    });
    let bolt = json!({
        "name": format!("spell.{LOOK}.bolt"),
        "description": "A knot of wind in flight (magic, Shaping): a tight turning of air \
            with dust and streaks torn off behind it.",
        "emitters": [
            with(streak("streaks", 0.6, 0.03), json!({
                "rate": 60.0, "rate_per_meter": 6.0,
                "shape": { "kind": "sphere", "radius": 0.2 }, "speed": [0.2, 1.0],
                "spread_deg": 180.0, "orbit_speed": 4.0, "drag": 1.5,
                "lifetime": [0.2, 0.4], "size": [0.02, 0.035]
            })),
            with(dust("wake", 0.2), json!({
                "rate": 20.0, "rate_per_meter": 5.0,
                "shape": { "kind": "sphere", "radius": 0.15 }, "speed": [0.0, 0.3],
                "drag": 2.0, "lifetime": [0.4, 0.7], "size": [0.14, 0.24]
            })),
        ]
    });
    let cone = moment(
        &format!("spell.{LOOK}.cone"),
        "A gust (magic, Shaping): a gout of air along the look's up axis, seen as long \
         streaks flying with it, the dust it tears along drawn out into smears, and litter. \
         Played four times along a cone, growing.",
        0.5,
        vec![
            with(
                streak("streaks", 0.65, 0.07),
                json!({
                    "bursts": [{ "count": 24 }], "shape": { "kind": "cone", "angle_deg": 17.0,
                    "radius": 0.3 }, "speed": [12.0, 24.0], "drag": 1.5,
                    "lifetime": [0.3, 0.5], "size": [0.03, 0.05]
                }),
            ),
            with(
                // Seen from behind the caster a gust flies away from the eye, so its
                // dust shows by how wide it fans and how long it hangs, not by its streaks.
                band("dust", 0.2, 0.1),
                json!({
                    "bursts": [{ "count": 90 }], "shape": { "kind": "cone", "angle_deg": 25.0,
                    "radius": 0.5 }, "speed": [9.0, 22.0], "drag": 2.3,
                    "lifetime": [0.9, 1.6], "size": [0.28, 0.5]
                }),
            ),
            with(
                litter("litter", STRAW),
                json!({
                    "bursts": [{ "count": 12 }], "shape": { "kind": "cone", "angle_deg": 22.0,
                    "radius": 0.4 }, "speed": [7.0, 14.0], "gravity": 0.6, "drag": 0.8,
                    "lifetime": [0.6, 1.1]
                }),
            ),
            json!({
                "name": "bend", "bursts": [{ "count": 2 }], "speed": [3.0, 6.0],
                "drag": 1.5, "lifetime": [0.35, 0.5], "size": [1.6, 2.2], "sprite": "haze",
                "color": fade([1.0, 1.0, 1.0], 0.7, 0.2, 0.6), "wind": 0.0
            }),
        ],
    );
    let puff = |role: &str, description: &str| {
        moment(
            &format!("spell.{LOOK}.{role}"),
            description,
            0.4,
            vec![
                with(
                    dust("puff", 0.3),
                    json!({
                        "bursts": [{ "count": 12 }], "shape": { "kind": "sphere", "radius": 0.2 },
                        "speed": [0.6, 2.2], "spread_deg": 180.0, "drag": 2.2,
                        "lifetime": [0.5, 0.9], "size": [0.2, 0.36]
                    }),
                ),
                with(
                    streak("streaks", 0.6, 0.04),
                    json!({
                        "bursts": [{ "count": 12 }], "shape": { "kind": "sphere", "radius": 0.1 },
                        "speed": [3.0, 7.0], "spread_deg": 180.0, "drag": 3.0,
                        "lifetime": [0.2, 0.35], "size": [0.025, 0.04]
                    }),
                ),
            ],
        )
    };
    let impact = puff(
        "impact",
        "Wind landing (magic, Shaping): a puff of dust and air.",
    );
    let fizzle = puff(
        "fizzle",
        "Wind that failed (magic, Shaping): a breath and nothing.",
    );

    // ---- cyclones
    let whirl = field(
        WHIRL,
        "A cyclone (magic, Shaping): a funnel six metres high, wider at the top, of fine \
         dust drawn out into bands that turn and climb, with a skirt of dust drawn in over \
         the ground at its foot, streaks of air, leaves and straw going round and up, and \
         the air bent behind it.",
        None,
        funnel(1.0),
    );
    let mut flames = funnel(0.3);
    flames.extend([
        // The fire itself: whole fires standing one in another up the funnel, a wide one
        // at its foot and a thin one to its top, each swaying and crossfading. One sprite
        // each: flame built of many bright puffs burnt out to cream in the first pictures.
        json!({
            "name": "fire", "rate": 3.0, "shape": { "kind": "disc", "radius": 0.25 },
            "speed": [0.0, 0.0], "lifetime": [0.9, 1.3], "size": [4.6, 5.4],
            "rotation_deg": [0.0, 0.0], "local_space": true, "steady": true,
            "sprite": "blaze", "facing": "axis", "stretch": 0.68,
            "color": fade([1.0, 0.5, 0.16], 1.0, 0.3, 0.7), "emissive": 9000.0,
            "additive": 0.5, "soft": 0.05, "wind": 0.0
        }),
        json!({
            "name": "core", "rate": 3.0, "shape": { "kind": "disc", "radius": 0.12 },
            "speed": [0.0, 0.0], "lifetime": [0.8, 1.2], "size": [6.4, 7.4],
            "rotation_deg": [0.0, 0.0], "local_space": true, "steady": true,
            "sprite": "blaze", "facing": "axis", "stretch": 0.32,
            "color": fade([1.0, 0.58, 0.22], 1.0, 0.3, 0.7), "emissive": 10000.0,
            "additive": 0.5, "soft": 0.05, "wind": 0.0
        }),
        // Tongues torn off it, going round and up, each drawn along its own flight.
        json!({
            "name": "tongues", "rate": 150.0,
            "shape": { "kind": "ring", "radius": 0.75, "thickness": 0.5 },
            "offset": [0.0, 0.2, 0.0], "speed": [0.1, 0.5], "spread_deg": 180.0,
            "velocity": [0.0, 4.4, 0.0], "orbit_speed": 6.5, "vortex": 4.0, "attract": 32.0,
            "gravity": -0.3, "drag": 0.6, "lifetime": [0.7, 1.2], "size": [0.55, 0.95],
            "size_over_life": [[0.0, 0.5], [0.3, 1.0], [1.0, 0.5]], "sprite": "flame",
            "facing": "velocity", "stretch": 0.12,
            "color": grad(&[(0.0, fire_hot, 0.0), (0.1, fire_hot, 0.9), (0.5, fire, 0.8),
                            (1.0, [0.5, 0.1, 0.03], 0.0)]),
            "emissive": 9000.0, "additive": 0.6, "soft": 0.25, "wind": 0.0
        }),
        json!({
            "name": "embers", "rate": 220.0,
            "shape": { "kind": "ring", "radius": 1.0, "thickness": 0.8 },
            "offset": [0.0, 0.3, 0.0], "speed": [0.2, 1.0], "spread_deg": 180.0,
            "velocity": [0.0, 3.6, 0.0], "orbit_speed": 8.0, "vortex": 4.0, "attract": 34.0,
            "gravity": -0.2, "drag": 0.5, "lifetime": [1.0, 1.8], "size": [0.015, 0.03],
            "sprite": "spark", "facing": "velocity", "stretch": 0.05,
            "color": fade(fire_hot, 1.0, 0.1, 0.6), "emissive": 22000.0, "additive": 1.0,
            "soft": 0.0, "wind": 0.0
        }),
        json!({
            "name": "smoke", "rate": 26.0, "shape": { "kind": "disc", "radius": 1.2 },
            "offset": [0.0, 5.4, 0.0], "speed": [0.2, 0.6], "velocity": [0.0, 2.6, 0.0],
            "orbit_speed": 3.0, "drag": 0.8, "lifetime": [1.6, 2.4], "size": [0.7, 1.1],
            "size_over_life": [[0.0, 0.6], [1.0, 2.0]], "sprite": "smoke", "lit": 1.0,
            "soft": 0.5, "erode": 0.55, "turbulence": 0.8, "turbulence_scale": 1.5,
            "color": grad(&[(0.0, [0.1, 0.09, 0.08], 0.0), (0.15, [0.1, 0.09, 0.08], 0.4),
                            (1.0, [0.2, 0.19, 0.18], 0.0)]),
            "wind": 0.4
        }),
    ]);
    let whirl_fire = field(
        WHIRL_FIRE,
        "A fire whirl (magic: a cyclone that fire was thrown into): a column of fire stands \
         in the funnel to its top, tongues of flame tear off it and go round, embers fly, \
         and black smoke turns off its top.",
        Some(lamp(fire, 12000.0, 16.0)),
        flames,
    );
    let bolt_colors = grad(&[
        (0.0, storm_hot, 1.0),
        (0.6, storm, 1.0),
        (1.0, [0.45, 0.55, 1.0], 0.0),
    ]);
    let mut arcs = funnel(0.75);
    arcs.extend([
        // Arcs leap out of the funnel: each a jagged channel from its axis, re-striking.
        json!({
            "name": "arcs", "rate": 13.0, "shape": { "kind": "line", "length": 4.4 },
            "offset": [0.0, 3.0, 0.0], "speed": [0.0, 0.0], "lifetime": [0.12, 0.28],
            "size": [2.4, 4.2], "rotation_deg": [0.0, 360.0], "local_space": true,
            "sprite": "arc", "color": bolt_colors.clone(), "emissive": 60000.0,
            "additive": 1.0, "soft": 0.0, "wind": 0.0
        }),
        // And crawl out over the ground from its foot.
        json!({
            "name": "ground", "rate": 5.0, "offset": [0.0, 0.05, 0.0], "speed": [0.0, 0.0],
            "lifetime": [0.2, 0.4], "size": [3.0, 5.0], "rotation_deg": [0.0, 360.0],
            "local_space": true, "sprite": "arc", "facing": "horizontal",
            "color": bolt_colors, "emissive": 60000.0, "additive": 1.0, "soft": 0.0,
            "wind": 0.0
        }),
        json!({
            "name": "sparks", "rate": 60.0,
            "shape": { "kind": "ring", "radius": 1.3, "thickness": 0.9 },
            "offset": [0.0, 0.6, 0.0], "speed": [2.0, 9.0], "spread_deg": 180.0,
            "velocity": [0.0, 4.0, 0.0], "orbit_speed": 9.0, "attract": 30.0, "drag": 2.5,
            "turbulence": 14.0, "turbulence_scale": 0.5, "lifetime": [0.1, 0.24],
            "size": [0.03, 0.06], "sprite": "spark", "facing": "velocity", "stretch": 0.07,
            "color": fade(storm_hot, 1.0, 0.1, 0.5), "emissive": 60000.0, "additive": 1.0,
            "soft": 0.0, "wind": 0.0
        }),
        json!({
            "name": "glow", "rate": 10.0, "shape": { "kind": "line", "length": 4.0 },
            "offset": [0.0, 3.0, 0.0], "speed": [0.0, 0.0], "lifetime": [0.12, 0.3],
            "size": [2.4, 3.8], "sprite": "glow", "local_space": true,
            "color": fade(storm, 0.5, 0.2, 0.5), "emissive": 12000.0, "additive": 1.0,
            "wind": 0.0
        }),
    ]);
    let whirl_storm = field(
        WHIRL_STORM,
        "A lightning whirl (magic: a cyclone that storm was thrown into): arcs leap out of \
         the funnel and crawl over the ground at its foot, sparks snap round it, and it \
         flickers blue-white from inside.",
        Some(lamp(storm, 14000.0, 16.0)),
        arcs,
    );
    let mut flakes = Vec::new();
    for e in funnel(1.0) {
        let name = e["name"].as_str().unwrap_or_default().to_string();
        match name.as_str() {
            // The same motion in frozen mist.
            "funnel" => flakes.push(with(e, json!({ "color": thinning(frost, snow, 0.26) }))),
            "body" => flakes.push(with(e, json!({ "color": thinning(frost, snow, 0.2) }))),
            "skirt" => flakes.push(with(e, json!({ "color": thinning(snow, snow, 0.28) }))),
            "leaves" | "straw" => {}
            _ => flakes.push(e),
        }
    }
    flakes.push(json!({
        "name": "snow", "rate": 420.0,
        "shape": { "kind": "ring", "radius": 1.0, "thickness": 1.0 },
        "offset": [0.0, 0.2, 0.0], "speed": [0.2, 1.0], "spread_deg": 180.0,
        "velocity": [0.0, 3.4, 0.0], "orbit_speed": 7.5, "vortex": 4.0, "attract": 30.0,
        "gravity": -0.15, "drag": 0.5, "lifetime": [1.2, 1.9], "size": [0.02, 0.045],
        "sprite": "glow", "lit": 1.0, "color": fade(snow, 0.95, 0.1, 0.7), "wind": 0.0
    }));
    let whirl_frost = field(
        WHIRL_FROST,
        "A blizzard (magic: a cyclone that frost was thrown into): the funnel is white with \
         driven snow and frozen mist.",
        None,
        flakes,
    );

    let whirl_wet = field(
        WHIRL_WET,
        "A waterspout (magic: a cyclone over water): the funnel is spray torn off the \
         surface, drops go round it and fall out, and rings run out over the water from \
         its foot.",
        None,
        spout(),
    );

    // ---- a rising column, ten metres at scale 1, and the same over water
    let updraft = field(
        UPDRAFT,
        "An updraft (magic, Shaping): a column of rising air ten metres high, seen as long \
         streaks climbing it, the ground's dust drawn in at its foot and carried up its \
         whole height in bands, and leaves going up with it.",
        None,
        column(false),
    );
    let updraft_wet = field(
        UPDRAFT_WET,
        "An updraft over water (magic, Shaping): a column of rising air ten metres high, \
         seen as long streaks climbing it, spray drawn off the surface and carried up its \
         whole height, drops falling out of it, and rings running out over the water.",
        None,
        column(true),
    );

    // ---- one piece (a metre and a half) of a curtain of air, three to four metres high
    // with a ragged top (`wind::WALL_HIGH`). The piece lies along the look's up axis, so a
    // line there is a sheet no thicker than a band; what drives its air up is an
    // acceleration, which is the world's up whichever way it lies. (Each rises at about
    // acceleration / drag: 2.2 m by the shortest life's fading and 4.3 m by the longest's.)
    let wall = json!({
        "name": format!("spell.{WALL}.wall"),
        "description": "A piece of a wind wall (magic, Shaping), lying along the look's up \
            axis: air driven straight up from the ground in a thin sheet twice a man's \
            height, seen as a curtain of long threads of the dust it carries, with a few \
            fast streaks in it, fine dust at its foot and the bend of what stands behind \
            it.",
        "prewarm": 0.6,
        "emitters": [
            // Threads, not puffs: a hand wide and drawn out two to three metres by their
            // own rise. Half a metre wide they stood as a hedge of cotton wool (third
            // pictures).
            with(band("curtain", 0.12, 0.3), json!({
                "rate": 150.0, "shape": { "kind": "line", "length": 1.6 },
                "speed": [0.0, 0.0], "acceleration": [0.0, 24.0, 0.0], "drag": 2.2,
                "lifetime": [0.6, 0.9], "size": [0.13, 0.24]
            })),
            with(band("wisps", 0.1, 0.18), json!({
                "rate": 22.0, "shape": { "kind": "line", "length": 1.6 },
                "speed": [0.0, 0.0], "acceleration": [0.0, 21.0, 0.0], "drag": 2.2,
                "lifetime": [0.6, 0.9], "size": [0.28, 0.42]
            })),
            with(streak("streaks", 0.62, 0.1), json!({
                "rate": 22.0, "shape": { "kind": "line", "length": 1.6 },
                "speed": [0.0, 0.0], "acceleration": [0.0, 26.0, 0.0], "drag": 2.2,
                "lifetime": [0.5, 0.8], "size": [0.03, 0.05]
            })),
            with(dust("foot", 0.12), json!({
                "rate": 40.0, "shape": { "kind": "line", "length": 1.6 },
                "speed": [0.2, 1.2], "spread_deg": 180.0, "acceleration": [0.0, 5.0, 0.0],
                "drag": 2.2, "lifetime": [0.6, 0.95], "size": [0.2, 0.36]
            })),
            json!({
                "name": "bend", "rate": 3.0, "shape": { "kind": "line", "length": 1.2 },
                "speed": [0.0, 0.0], "acceleration": [0.0, 20.0, 0.0], "drag": 2.2,
                "lifetime": [0.6, 0.9], "size": [1.8, 2.3], "sprite": "haze",
                "color": fade([1.0, 1.0, 1.0], 0.6, 0.3, 0.7), "wind": 0.0
            }),
        ]
    });

    // ---- the air a windrider trails: the look's up axis is the way the rider came
    let riding = json!({
        "name": format!("spell.{RIDE}.field"),
        "description": "A windrider's air (magic, Shaping): streaks of air streaming off the \
            body along the look's up axis (the way the rider came) and a few wisps of dust \
            left hanging where they passed. No light.",
        "emitters": [
            with(streak("streaks", 0.6, 0.08), json!({
                "rate": 64.0, "shape": { "kind": "cone", "angle_deg": 9.0, "radius": 0.8 },
                "speed": [5.0, 10.0], "drag": 0.8, "lifetime": [0.45, 0.8],
                "size": [0.03, 0.05]
            })),
            with(dust("wisps", 0.11), json!({
                "rate": 4.0, "rate_per_meter": 0.6,
                "shape": { "kind": "sphere", "radius": 0.5 }, "speed": [0.1, 0.5],
                "drag": 1.5, "lifetime": [0.8, 1.3], "size": [0.3, 0.5]
            })),
        ]
    });

    // ---- single moments
    let ground_ring = |name: &str, to: f32, secs: f32| {
        json!({
            "name": name, "bursts": [{ "count": 1 }], "offset": [0.0, 0.06, 0.0],
            "local_space": true, "speed": [0.0, 0.0], "lifetime": [secs, secs],
            "size": [1.0, 1.0], "size_over_life": [[0.0, 0.6], [1.0, to]],
            "rotation_deg": [0.0, 0.0], "sprite": "ring", "facing": "horizontal", "lit": 1.0,
            "color": grad(&[(0.0, PALE, 0.0), (0.15, PALE, 0.55), (1.0, AIR, 0.0)]),
            "soft": 0.3, "wind": 0.0
        })
    };
    let gust = moment(
        "wind.gust",
        "A gust leaving the hand (magic, Shaping): the air snaps outward along the up axis.",
        0.3,
        vec![
            with(
                streak("streaks", 0.7, 0.04),
                json!({
                    "bursts": [{ "count": 22 }], "shape": { "kind": "cone", "angle_deg": 30.0,
                    "radius": 0.15 }, "speed": [10.0, 20.0], "drag": 2.4,
                    "lifetime": [0.2, 0.4], "size": [0.03, 0.05]
                }),
            ),
            json!({
                "name": "snap", "bursts": [{ "count": 1 }], "speed": [0.0, 0.0],
                "lifetime": [0.3, 0.3], "size": [1.4, 1.4],
                "size_over_life": [[0.0, 0.4], [1.0, 1.6]], "sprite": "haze",
                "color": fade([1.0, 1.0, 1.0], 0.9, 0.1, 0.5), "wind": 0.0
            }),
        ],
    );
    // (Low over the ground: half of what spreads downward is under the grass and unseen.)
    let sweep = moment(
        "wind.sweep",
        "A gust passing over the ground (magic, Shaping): the ground's dust torn off across \
         the gust's width and rolling away low along the look's up axis, with bits of grass.",
        0.5,
        vec![
            with(
                band("dust", 0.2, 0.1),
                json!({
                    "bursts": [{ "count": 48 }], "shape": { "kind": "cone", "angle_deg": 16.0,
                    "radius": 1.3 }, "speed": [4.0, 11.0], "drag": 2.0,
                    "lifetime": [1.0, 1.7], "size": [0.3, 0.5]
                }),
            ),
            with(
                litter("grass", LEAF),
                json!({
                    "bursts": [{ "count": 10 }], "shape": { "kind": "line", "length": 2.4 },
                    "speed": [6.0, 12.0], "spread_deg": 16.0, "gravity": 0.5, "drag": 0.8,
                    "lifetime": [0.6, 1.0]
                }),
            ),
        ],
    );
    let leap = moment(
        "wind.leap",
        "A wind leap's launch (magic, Shaping): the ground's dust thrown outward in a ring \
         under the feet, and a column of air going up after the body.",
        0.5,
        vec![
            ground_ring("ring", 7.0, 0.6),
            with(
                band("blast", 0.26, 0.1),
                json!({
                    "bursts": [{ "count": 44 }],
                    "shape": { "kind": "ring", "radius": 0.5, "thickness": 0.3 },
                    "offset": [0.0, 0.15, 0.0], "direction": [0.0, 0.2, 0.0],
                    "speed": [0.0, 0.3], "attract": -9.0, "velocity": [0.0, 0.5, 0.0],
                    "drag": 1.6, "lifetime": [0.7, 1.2], "size": [0.3, 0.5]
                }),
            ),
            with(
                streak("column", 0.65, 0.09),
                json!({
                    "bursts": [{ "count": 54 }], "shape": { "kind": "disc", "radius": 0.7 },
                    "offset": [0.0, 0.2, 0.0], "speed": [0.0, 0.3],
                    "velocity": [0.0, 13.0, 0.0], "drag": 1.6, "lifetime": [0.35, 0.6],
                    "size": [0.04, 0.06]
                }),
            ),
            with(
                litter("litter", STRAW),
                json!({
                    "bursts": [{ "count": 16 }],
                    "shape": { "kind": "ring", "radius": 0.6, "thickness": 0.4 },
                    "offset": [0.0, 0.2, 0.0], "speed": [1.0, 3.0], "spread_deg": 60.0,
                    "velocity": [0.0, 5.0, 0.0], "attract": -5.0, "gravity": 0.7, "drag": 0.5,
                    "lifetime": [0.9, 1.5]
                }),
            ),
        ],
    );
    let ride = moment(
        "wind.ride",
        "A windride beginning (magic, Shaping): the air gathers round the body, a few \
         streaks and motes of dust.",
        0.3,
        vec![
            with(
                streak("streaks", 0.5, 0.05),
                json!({
                    "bursts": [{ "count": 7 }], "shape": { "kind": "sphere", "radius": 0.7 },
                    "speed": [1.5, 4.0], "spread_deg": 25.0, "orbit_speed": 1.5, "drag": 1.4,
                    "lifetime": [0.4, 0.7], "size": [0.03, 0.05]
                }),
            ),
            with(
                dust("wisp", 0.12),
                json!({
                    "bursts": [{ "count": 2 }], "shape": { "kind": "sphere", "radius": 0.5 },
                    "speed": [0.2, 0.8], "drag": 1.5, "lifetime": [0.6, 1.0],
                    "size": [0.3, 0.5]
                }),
            ),
        ],
    );
    let land = moment(
        "wind.land",
        "A body the wind let go landing (magic, Shaping): dust knocked out of the ground.",
        0.4,
        vec![
            ground_ring("ring", 3.5, 0.45),
            with(
                dust("puff", 0.34),
                json!({
                    "bursts": [{ "count": 20 }],
                    "shape": { "kind": "ring", "radius": 0.3, "thickness": 0.2 },
                    "offset": [0.0, 0.1, 0.0], "speed": [0.0, 0.3], "attract": -6.0,
                    "velocity": [0.0, 0.6, 0.0], "drag": 2.0, "lifetime": [0.6, 1.0],
                    "size": [0.28, 0.46]
                }),
            ),
        ],
    );
    let burst = moment(
        "wind.burst",
        "A cyclone breaking up (magic, Shaping): its dust and litter thrown outward and let \
         fall.",
        0.5,
        vec![
            with(
                band("dust", 0.26, 0.1),
                json!({
                    "bursts": [{ "count": 110 }],
                    "shape": { "kind": "ring", "radius": 1.2, "thickness": 1.0 },
                    "speed": [0.2, 1.0], "spread_deg": 180.0, "orbit_speed": 5.0,
                    "attract": -7.0, "drag": 1.2, "lifetime": [1.0, 1.7], "size": [0.35, 0.6]
                }),
            ),
            with(
                litter("leaves", LEAF),
                json!({
                    "bursts": [{ "count": 40 }],
                    "shape": { "kind": "sphere", "radius": 1.6 }, "speed": [1.0, 4.0],
                    "spread_deg": 180.0, "orbit_speed": 6.0, "attract": -4.0, "gravity": 0.5,
                    "drag": 0.6, "lifetime": [1.4, 2.4]
                }),
            ),
            with(
                streak("streaks", 0.6, 0.07),
                json!({
                    "bursts": [{ "count": 60 }],
                    "shape": { "kind": "sphere", "radius": 1.0 }, "speed": [4.0, 10.0],
                    "spread_deg": 180.0, "drag": 2.5, "lifetime": [0.3, 0.5],
                    "size": [0.04, 0.06]
                }),
            ),
        ],
    );
    let turn = moment(
        "wind.turn",
        "A thrown spell turned aside at a wind wall (magic, Shaping): a slap of air.",
        0.3,
        vec![
            with(
                streak("streaks", 0.7, 0.04),
                json!({
                    "bursts": [{ "count": 16 }], "shape": { "kind": "cone", "angle_deg": 50.0,
                    "radius": 0.1 }, "speed": [6.0, 14.0], "drag": 3.0,
                    "lifetime": [0.2, 0.35], "size": [0.03, 0.05]
                }),
            ),
            json!({
                "name": "snap", "bursts": [{ "count": 1 }], "speed": [0.0, 0.0],
                "lifetime": [0.3, 0.3], "size": [1.2, 1.2],
                "size_over_life": [[0.0, 0.4], [1.0, 1.8]], "sprite": "haze",
                "color": fade([1.0, 1.0, 1.0], 0.9, 0.1, 0.5), "wind": 0.0
            }),
        ],
    );
    let takes = moment(
        "wind.takes",
        "A cyclone taking up a spell thrown into it (magic, Shaping): a bright ring running \
         up the funnel as it changes.",
        0.5,
        vec![json!({
            "name": "ring", "bursts": [{ "count": 3, "repeat": 0.12, "cycles": 3 }],
            "local_space": true, "speed": [0.0, 0.0], "velocity": [0.0, 7.0, 0.0],
            "lifetime": [0.5, 0.5], "size": [1.0, 1.0],
            "size_over_life": [[0.0, 2.2], [1.0, 4.6]], "rotation_deg": [0.0, 0.0],
            "sprite": "ring", "facing": "horizontal",
            "color": grad(&[(0.0, PALE, 0.0), (0.15, PALE, 0.9), (1.0, PALE, 0.0)]),
            "emissive": 6000.0, "additive": 1.0, "soft": 0.2, "wind": 0.0
        })],
    );
    vec![
        charge,
        bolt,
        cone,
        impact,
        fizzle,
        whirl,
        whirl_fire,
        whirl_storm,
        whirl_frost,
        whirl_wet,
        updraft,
        updraft_wet,
        wall,
        riding,
        gust,
        sweep,
        leap,
        ride,
        land,
        burst,
        turn,
        takes,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_has_its_own_looks_and_none_of_them_is_a_lamp() {
        let looks = wind_looks();
        let key = crate::combine::weave(&["wind".to_string()]).unwrap().key;
        assert_eq!(key, LOOK);
        for name in [
            "spell.wind.charge",
            "spell.wind.cone",
            "spell.whirl.field",
            "spell.whirl_fire.field",
            "spell.whirl_storm.field",
            "spell.whirl_frost.field",
            "spell.whirl_wet.field",
            "spell.updraft.field",
            "spell.updraft_wet.field",
            "spell.windwall.wall",
            "spell.windride.field",
            "wind.gust",
            "wind.sweep",
            "wind.leap",
            "wind.ride",
            "wind.land",
            "wind.burst",
            "wind.turn",
            "wind.takes",
        ] {
            assert!(looks.iter().any(|l| l["name"] == name), "{name}");
        }
        // Air does not glow: only what a cyclone took up lights anything.
        for l in &looks {
            let name = l["name"].as_str().unwrap();
            let lit = !l["light"].is_null();
            assert_eq!(
                lit,
                name.contains("_fire") || name.contains("_storm"),
                "{name}"
            );
        }
        // Every emitter says what it is and what it draws with.
        for l in &looks {
            for e in l["emitters"].as_array().unwrap() {
                assert!(
                    e["name"].is_string() && e["sprite"].is_string(),
                    "{}",
                    l["name"]
                );
            }
        }
    }

    #[test]
    fn a_funnel_holds_its_dust_at_about_its_radius() {
        // A mote settles where speed squared over the pull is its distance from the axis,
        // and the swirl keeps the speed at vortex over drag.
        let looks = wind_looks();
        let whirl = looks
            .iter()
            .find(|l| l["name"] == "spell.whirl.field")
            .unwrap();
        let funnel = &whirl["emitters"][0];
        let (vortex, drag, pull) = (
            funnel["vortex"].as_f64().unwrap(),
            funnel["drag"].as_f64().unwrap(),
            funnel["attract"].as_f64().unwrap(),
        );
        let speed = vortex / drag;
        let r = speed * speed / pull;
        assert!((1.2..2.2).contains(&r), "{r}");
    }

    #[test]
    fn dust_is_fine_and_a_funnel_draws_it_out() {
        // The first pictures: funnels of metre-wide puffs read as cotton wool. Only the
        // black smoke off a fire whirl's top is a puff.
        let looks = wind_looks();
        for l in &looks {
            for e in l["emitters"].as_array().unwrap() {
                let sprite = e["sprite"].as_str().unwrap();
                if !(sprite == "smoke" || sprite == "dust") || e["name"] == "smoke" {
                    continue;
                }
                let widest = e["size"][1].as_f64().unwrap();
                assert!(widest <= 0.8, "{} {}: {widest}", l["name"], e["name"]);
            }
        }
        for name in [
            "whirl",
            "whirl_fire",
            "whirl_storm",
            "whirl_frost",
            "whirl_wet",
        ] {
            let field = format!("spell.{name}.field");
            let whirl = looks.iter().find(|l| l["name"] == field.as_str()).unwrap();
            let drawn = whirl["emitters"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["sprite"] == "smoke" && e["facing"] == "velocity")
                .count();
            assert!(drawn >= 2, "{name}");
        }
    }

    #[test]
    fn a_wall_piece_is_a_sheet_along_its_axis_driven_up_by_the_world() {
        // The piece lies along the wall, so nothing of it may move in the look's own
        // frame: its air is driven by an acceleration, which is the world's up.
        let looks = wind_looks();
        let wall = looks
            .iter()
            .find(|l| l["name"] == "spell.windwall.wall")
            .unwrap();
        for e in wall["emitters"].as_array().unwrap() {
            assert_eq!(e["shape"]["kind"], "line", "{}", e["name"]);
            assert!(
                e["acceleration"][1].as_f64().unwrap() > 0.0,
                "{}",
                e["name"]
            );
            assert!(
                e["velocity"].is_null() && e["offset"].is_null(),
                "{}",
                e["name"]
            );
        }
    }

    #[test]
    fn a_column_shows_its_whole_height() {
        // What it carries must still be alive ten metres up: speed over drag, less what
        // the drag has taken by the end of the shortest life.
        for wet in [false, true] {
            for e in column(wet) {
                if e["name"] != "streaks" && e["name"] != "rising" {
                    continue;
                }
                let (v, drag, life) = (
                    e["velocity"][1].as_f64().unwrap(),
                    e["drag"].as_f64().unwrap(),
                    e["lifetime"][0].as_f64().unwrap(),
                );
                let rise = v / drag * (1.0 - (-drag * life).exp());
                assert!((6.5..11.0).contains(&rise), "{}: {rise}", e["name"]);
            }
        }
    }
}
