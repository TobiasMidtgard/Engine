//! Water on fire: a villager's thrown bucket, a water spell, a pump's jet.
//!
//! Water puts a fire out by cooling it: each kilogram that reaches the fire takes about
//! 2.6 MJ to heat to boiling and turn to steam ([`WATER_J_KG`]). Thrown water
//! ([`engine_world::Douse`] from the game, or [`FireCommand::Douse`]) lands on the burning
//! things in reach; what doesn't hit them falls on the
//! ground (wetting its cells) or, in a room, on its walls and floor, and some of what is
//! thrown into a hot room boils off in its hot layer before it lands, cooling the gas.
//!
//! Water on a burning thing stays there as a film ([`Burning::water_kg`]) and keeps the
//! surface it covers from burning ([`Burning::covered`]). The hot surface it lands on
//! boils some away at once (a burst of steam), and the fire's own heat keeps boiling the rest
//! away ([`SURFACE_FEEDBACK`] of its heat reaches its fuel), so one bucket knocks a burning
//! chair down and, if nothing heats it again, out, while a big fire it only half covers dries
//! itself and flares back within a minute. Water is never enough for a room ablaze from wall
//! to wall: the buckets of a village could save the houses beside it, not the house itself.
//!
//! The steam rises white over the fire (a [`SmokeEmission`] with no darkness).

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::{Combustible, SmokeEmission};

use crate::field::FireField;
use crate::lamps::{Lamp, LampKind};
use crate::objects::{Burning, FlameShape};
use crate::rooms::RoomFires;
use crate::sim::FireCommand;

/// Heat a kilogram of water takes from 15 °C to steam, J (4.19 kJ/kg·K × 85 K + 2.26 MJ/kg).
pub const WATER_J_KG: f32 = 2.6e6;
/// Of water thrown from a bucket at a fire, the share that wets what burns (the rest
/// misses, splashes off or runs away under it).
pub const THROWN_REACHES: f32 = 0.3;
/// The share of a burning thing's heat that goes back into its own surface, keeping it
/// burning (about a wood fire's heat of gasification over its heat of combustion): water
/// on that surface takes it instead.
pub const SURFACE_FEEDBACK: f32 = 0.15;
/// The surface a kilogram of water wets, m² (a film about half a millimeter deep where it
/// clings, a bucket wetting a few square meters).
pub const WETS_M2_PER_KG: f32 = 0.35;
/// Wood heated by the fire this deep holds the heat water meets when it lands, kg per m² of
/// the burning face (a centimeter of char and wood at the surface).
const HOT_SURFACE_KG_M2: f32 = 4.0;
/// Specific heat of the hot wood and char, J/kg·K.
const WOOD_CP: f32 = 1500.0;
/// A douse takes the flames' heat for about this long's worth of the fire's heat release, s.
const KNOCK_SECS: f32 = 3.0;
/// Water left standing on a thing that isn't burning dries off in about this long, s.
const DRIES_SECS: f32 = 900.0;
/// Steam drawn as this much smoke per kilogram boiled (most of it stays vapor; the cloud is
/// the part that condenses in the cool air above the fire).
const STEAM_SMOKE_PER_KG: f32 = 0.04;

/// Water landing on burning things this step (a [`FireCommand::Douse`] or
/// [`FireCommand::Extinguish`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Splash {
    at: DVec3,
    radius: f32,
    water_kg: f32,
    /// Share of `water_kg` that reaches what burns (thrown water much less than a spell's).
    reaches: f32,
}

/// Water commands from the queue, handed on by `handle_ignition` (which makes the ground's
/// tiles they land on first).
#[derive(Resource, Debug, Clone, Default)]
pub struct Thrown(pub Vec<FireCommand>);

/// What a douse did, for tests and the AI bridge.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct DouseStats {
    /// Water that landed on burning or hot things, kg, since the start.
    pub on_fire_kg: f32,
    /// Water boiled to steam, kg, since the start.
    pub steam_kg: f32,
    /// Douses since the start.
    pub count: u32,
}

/// Run the water in the fire command queue: [`FireCommand::Douse`] (thrown water, kg) and
/// [`FireCommand::Extinguish`] (water laid evenly, kg/m²).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn quench(
    mut thrown: ResMut<Thrown>,
    mut field: ResMut<FireField>,
    mut rooms: ResMut<RoomFires>,
    mut stats: ResMut<DouseStats>,
    mut objects: Query<
        (
            &GlobalTransform,
            &mut Combustible,
            Option<&mut Burning>,
            Option<&FlameShape>,
        ),
        Without<Lamp>,
    >,
    mut lamps: Query<(&GlobalTransform, &mut Lamp)>,
    mut smoke: MessageWriter<SmokeEmission>,
    mut doused: MessageReader<engine_world::Douse>,
) {
    let mut splashes = Vec::new();
    // Water from the rest of the game: a villager's bucket, a water spell, a pump.
    for d in doused.read() {
        splashes.push(Splash {
            at: d.at,
            radius: d.radius.max(0.2),
            water_kg: d.water_kg.max(0.0),
            reaches: THROWN_REACHES,
        });
    }
    for c in thrown.0.drain(..) {
        match c {
            FireCommand::Douse {
                at,
                radius,
                water_kg,
            } => {
                splashes.push(Splash {
                    at,
                    radius: radius.max(0.2),
                    water_kg: water_kg.max(0.0),
                    reaches: THROWN_REACHES,
                });
            }
            FireCommand::Extinguish {
                at,
                radius,
                water_kg_m2,
            } => {
                let radius = radius.max(0.2);
                splashes.push(Splash {
                    at,
                    radius,
                    water_kg: water_kg_m2.max(0.0) * std::f32::consts::PI * radius * radius,
                    reaches: 1.0,
                });
            }
            _ => {}
        }
    }
    // The water left on burning things boils off as steam each step (`step_object` boils it):
    // send it up.
    for (gt, c, b, shape) in &mut objects {
        let Some(mut b) = b else { continue };
        if b.steam_kg > 0.0 {
            let shape = shape
                .copied()
                .unwrap_or_else(|| FlameShape::from_fuel(c.fuel_kg));
            send_steam(
                &mut smoke,
                shape.center(gt.translation()),
                shape.radius,
                b.steam_kg,
            );
            stats.steam_kg += b.steam_kg;
            b.steam_kg = 0.0;
        }
    }
    for s in splashes {
        stats.count += 1;
        let mut water = s.water_kg;
        let mut steam_at: Vec<(DVec3, f32, f32)> = Vec::new();
        // Thrown into a hot room, some boils off in its hot layer on the way: the gas gives
        // it the heat.
        let room = rooms.room_at(s.at + DVec3::Y * 0.05);
        if let Some(i) = room {
            let r = &mut rooms.rooms[i];
            let hot = r.layer_c(r.ambient_c);
            if r.layer_kg > 0.01 && hot > 100.0 {
                let share = ((hot - 100.0) / 600.0).clamp(0.0, 0.35);
                let taken = share * water;
                // Never more than cools the layer to 100 °C.
                let spare = (r.layer_j - r.layer_kg * crate::rooms::CP * 373.15).max(0.0);
                let boiled = taken.min(spare / WATER_J_KG);
                r.layer_j -= boiled * WATER_J_KG;
                // The steam joins the layer at 100 °C.
                r.layer_kg += boiled;
                r.layer_j += boiled * crate::rooms::CP * 373.15;
                water -= boiled;
                stats.steam_kg += boiled;
            }
        }
        let reaching = water * s.reaches;
        // On the burning things in reach, by how much of the splash each is under.
        let total: f32 = objects
            .iter()
            .map(|(gt, c, b, shape)| under(&s, gt, c, b, shape))
            .sum();
        let mut used = 0.0;
        if total > 0.0 {
            // At most what the splash covers of them: a bucket on one chair wets the chair,
            // not the whole room.
            let covered = total.min(1.0);
            let on_things = reaching * covered;
            for (gt, mut c, b, shape) in &mut objects {
                let w = under(&s, gt, &c, b.as_deref(), shape);
                if w <= 0.0 {
                    continue;
                }
                let shape = shape
                    .copied()
                    .unwrap_or_else(|| FlameShape::from_fuel(c.fuel_kg));
                let center = shape.center(gt.translation());
                let hot = b
                    .as_ref()
                    .is_some_and(|b| b.intensity > 0.0 || b.glow > 0.0);
                let got = on_things * w / total;
                used += got;
                match b {
                    Some(mut b) => {
                        let boiled = wet(&mut c, &mut b, &shape, got, s.radius);
                        if hot {
                            stats.on_fire_kg += got;
                        }
                        if boiled > 0.0 {
                            steam_at.push((center, shape.radius, boiled));
                            stats.steam_kg += boiled;
                        }
                    }
                    None => {
                        c.moisture = (c.moisture + got / c.fuel_kg.max(0.5)).min(2.0);
                    }
                }
            }
        }
        let rest = (water - used).max(0.0);
        let area = std::f32::consts::PI * s.radius * s.radius;
        match room {
            // Indoors the rest wets the room's walls and floor, where its lining burns.
            Some(i) => {
                let r = &mut rooms.rooms[i];
                r.wet_kg += rest * s.reaches;
            }
            // Outdoors it soaks the ground's cells.
            None => {
                let before = field.heat_release_around(s.at, s.radius);
                field.extinguish(s.at, s.radius, rest * s.reaches / area);
                if before > 0.0 {
                    // Steam off the burning ground: as much as its heat boils in a moment.
                    let boiled = (before * 1.5 / WATER_J_KG).min(rest * s.reaches);
                    steam_at.push((s.at, s.radius, boiled));
                    stats.steam_kg += boiled;
                }
            }
        }
        // Lamps in the splash: a torch or a candle goes out, a lantern under a whole bucket.
        for (gt, mut l) in &mut lamps {
            if !l.lit {
                continue;
            }
            let p = gt.transform_point(l.flame.as_dvec3());
            if p.distance(s.at) as f32 > s.radius + 0.3 {
                continue;
            }
            if l.kind != LampKind::Lantern || s.water_kg >= 3.0 {
                l.lit = false;
                steam_at.push((p, 0.1, 0.02));
            }
        }
        for (p, r, kg) in steam_at {
            send_steam(&mut smoke, p, r, kg);
        }
    }
}

/// How much of a splash lands on a thing: 1 under its middle, falling to 0 at the edge of
/// its reach; half as much for what isn't burning or glowing (the thrower aims at flames).
fn under(
    s: &Splash,
    gt: &GlobalTransform,
    c: &Combustible,
    b: Option<&Burning>,
    shape: Option<&FlameShape>,
) -> f32 {
    let shape = shape
        .copied()
        .unwrap_or_else(|| FlameShape::from_fuel(c.fuel_kg));
    let center = shape.center(gt.translation());
    let reach = s.radius + shape.radius;
    let d = (center.distance(s.at) as f32 - shape.height * 0.25).max(0.0);
    if d > reach {
        return 0.0;
    }
    let hot = b.is_some_and(|b| b.intensity > 0.0 || b.glow > 0.0);
    (1.0 - d / reach) * if hot { 1.0 } else { 0.5 }
}

/// Lay `water_kg` on a thing: the hot surface boils some off at once (returned, kg), the
/// rest stays on it.
pub fn wet(
    c: &mut Combustible,
    b: &mut Burning,
    shape: &FlameShape,
    water_kg: f32,
    splash_m: f32,
) -> f32 {
    if water_kg <= 0.0 {
        return 0.0;
    }
    // Knocked down: the water boiling in the flames takes their heat for a moment, as much
    // as a few seconds of the fire's own, over the part of the fire the splash reaches. The
    // flames build back as fast as they first grew.
    if b.intensity > 0.0 {
        let reach = (splash_m * splash_m / (shape.radius * shape.radius).max(0.01)).min(1.0);
        let knock = (water_kg * WATER_J_KG / (b.hrr_w.max(1e3) * KNOCK_SECS)).min(0.9) * reach;
        b.knock = 1.0 - (1.0 - b.knock) * (1.0 - knock);
    }
    // The heat in the burning face above boiling: the char and wood the fire has heated.
    let face = shape.face_area().max(0.05);
    let wetted = (water_kg * WETS_M2_PER_KG).min(face);
    let hot_kg = HOT_SURFACE_KG_M2 * wetted;
    let spare = hot_kg * WOOD_CP * (c.temperature_c - 100.0).max(0.0);
    let boiled = water_kg.min(spare / WATER_J_KG);
    // Cooled where it landed: the share of the face it wetted comes down toward 100 °C.
    if hot_kg > 0.0 {
        let share = wetted / face;
        let drop = boiled * WATER_J_KG / (HOT_SURFACE_KG_M2 * face * WOOD_CP);
        c.temperature_c -= drop.min((c.temperature_c - 100.0).max(0.0)) * share.max(0.25);
    }
    // The glowing char it covers goes black.
    b.glow *= 1.0 - (wetted / face).clamp(0.25, 1.0);
    b.water_kg += water_kg - boiled;
    boiled
}

/// Steam rising off a fire that has been doused.
fn send_steam(smoke: &mut MessageWriter<SmokeEmission>, at: DVec3, radius: f32, kg: f32) {
    if kg <= 1e-5 {
        return;
    }
    smoke.write(SmokeEmission {
        position: at + DVec3::Y * 0.2,
        velocity: Vec3::Y * 2.0,
        radius: radius.clamp(0.15, 1.5),
        mass_kg: kg * STEAM_SMOKE_PER_KG,
        temperature_c: 100.0,
        darkness: 0.0,
    });
}

/// How long a splash takes to knock flames down, s.
const KNOCKS_IN_SECS: f32 = 0.25;

/// Knock the flames down by what the last splashes took ([`Burning::knock`]), over
/// [`KNOCKS_IN_SECS`] (`step_object`).
pub fn knock_down(b: &mut Burning, dt: f32) {
    if b.knock <= 0.0 {
        return;
    }
    let share = (dt / KNOCKS_IN_SECS).min(1.0);
    // The same total as at once: (1 - k)^share each step until it is all taken.
    let now = if share >= 1.0 || b.knock < 1e-3 {
        b.knock
    } else {
        1.0 - (1.0 - b.knock).powf(share)
    };
    b.intensity *= 1.0 - now;
    b.knock = if now >= b.knock {
        0.0
    } else {
        1.0 - (1.0 - b.knock) / (1.0 - now)
    };
    if b.knock < 1e-3 {
        b.knock = 0.0;
    }
}

/// Boil off and dry the water on a thing this step (`step_object`): a burning one's own
/// heat ([`SURFACE_FEEDBACK`] of it) and a hot one's stored heat boil it; one that's cold
/// dries slowly. The boiled water is added to [`Burning::steam_kg`].
pub fn dry(c: &mut Combustible, b: &mut Burning, shape: &FlameShape, dt: f32) {
    if b.water_kg <= 0.0 {
        return;
    }
    let mut boiled = 0.0;
    // The flames' own heat on the surface (the share that would have kept it burning).
    if b.hrr_w > 0.0 {
        boiled += SURFACE_FEEDBACK * b.hrr_w * dt / WATER_J_KG;
    }
    // A hot surface (glowing char, wood the fire heated) boils what lies on it as it cools.
    if c.temperature_c > 100.0 {
        let face = shape.face_area().max(0.05);
        let hot_kg = HOT_SURFACE_KG_M2 * face;
        let spare = hot_kg * WOOD_CP * (c.temperature_c - 100.0);
        // It gives its heat up over a few seconds, not at once.
        let give = spare * (dt / 4.0).min(1.0);
        let b_kg = (give / WATER_J_KG).min(b.water_kg - boiled.min(b.water_kg));
        c.temperature_c -= b_kg * WATER_J_KG / (hot_kg * WOOD_CP);
        boiled += b_kg;
    }
    let boiled = boiled.min(b.water_kg);
    // Coals under water don't glow: what it covers dies down in a couple of seconds.
    b.glow *= 1.0 - b.covered(shape) * (dt / 2.0).min(1.0);
    b.water_kg -= boiled;
    b.steam_kg += boiled;
    // And it dries in the air.
    b.water_kg *= (-dt / DRIES_SECS).exp();
    if b.water_kg < 1e-4 {
        b.water_kg = 0.0;
    }
}
