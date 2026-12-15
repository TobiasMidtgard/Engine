//! How light spells look in the particle module (round 22, engine-design/magic/round-22-plan.md):
//! the looks pure light weaves to ([`LOOK`]), as `vfx.define` takes them.
//!
//! They are magic's own because of what a borrowed look did. A vfx without them borrows the
//! nearest element's by colour, and warm white is nearest storm: a Candle gathered as a
//! crackling ball of lightning with a lamp of thousands of lumens at the hand, and eyes used
//! to a dark cave (the renderer's own, which open two stops a second) saw the cast as a white
//! flash a second long. So light gathers with **no lamp at all**: a few motes drawn in to a
//! point. The light the spell leaves is the lamp, and it kindles slowly (`light::KINDLE_SECS`).

use crate::life_art::{fade, grad};
use serde_json::{Value, json};

/// The look a spell of light alone weaves to (`combine::systemic`): `spell.lumen.*`. (Not
/// "light": a perfect ward's flash has borrowed its look under that name since round 8.)
pub const LOOK: &str = "lumen";

/// Warm lamp light, and the near white of its heart.
const WARM: [f32; 3] = [1.0, 0.9, 0.7];
const WHITE: [f32; 3] = [1.0, 0.97, 0.9];
/// A Firefly's yellow-green (`light::LightKind::Firefly`), and its heart.
const FLY: [f32; 3] = [0.84, 1.0, 0.52];
const FLY_HOT: [f32; 3] = [0.95, 1.0, 0.8];

/// The looks of light, in the `vfx.describe` format:
///
/// * charge: motes drawn in to a small point of warm light in the hand. No lamp.
/// * bolt: a Firefly in flight, a ball of yellow-green light in a soft halo with a thread
///   behind it and motes shed that hang and go out. A small lamp, under the light it leaves.
/// * impact: light landing or let go (a Firefly striking, a Daybreak): a soft flash, a ring
///   of light running out, rays, and motes that hang in the air. A small lamp.
pub fn light_looks() -> Vec<Value> {
    let charge = json!({
        "name": format!("spell.{LOOK}.charge"),
        "description": "Light gathering in a hand (magic, Illusion): a few motes drawn in to a \
            small point of warm light. It has no lamp: the light the spell leaves is the lamp, \
            and a lamp at the hand whites out eyes used to the dark.",
        "emitters": [
            { "name": "core", "rate": 16.0, "steady": true, "local_space": true,
              "speed": [0.0, 0.0], "lifetime": [0.25, 0.25], "size": [0.1, 0.14],
              "color": fade(WHITE, 0.9, 0.2, 0.7), "emissive": 5000.0, "additive": 1.0,
              "soft": 0.0, "wind": 0.0 },
            { "name": "inflow", "rate": 30.0, "local_space": true,
              "shape": { "kind": "sphere", "radius": 0.5, "surface": true },
              "speed": [0.0, 0.0], "attract": 5.0, "drag": 2.0, "lifetime": [0.45, 0.7],
              "size": [0.012, 0.02], "facing": "velocity", "stretch": 0.05,
              "color": grad(&[(0.0, WARM, 0.0), (0.3, WHITE, 0.9), (1.0, WARM, 0.0)]),
              "emissive": 8000.0, "additive": 1.0, "wind": 0.0 }
        ]
    });
    let bolt = json!({
        "name": format!("spell.{LOOK}.bolt"),
        "description": "A thrown light, a Firefly (magic, Illusion): a small ball of \
            yellow-green light in a soft halo, a thread of light behind it, and motes shed \
            along its path that hang and go out.",
        "light": lamp(FLY, 1200.0, 0.25),
        "trail": { "width": 0.04, "lifetime": 0.35, "min_spacing": 0.05,
                   "color": grad(&[(0.0, FLY_HOT, 0.9), (1.0, FLY, 0.0)]),
                   "emissive": 9000.0, "style": "energy" },
        "emitters": [
            { "name": "core", "rate": 30.0, "steady": true, "local_space": true,
              "speed": [0.0, 0.0], "lifetime": [0.12, 0.18], "size": [0.16, 0.2],
              "color": fade(FLY_HOT, 1.0, 0.2, 0.7), "emissive": 18000.0, "additive": 1.0,
              "soft": 0.0, "wind": 0.0 },
            { "name": "halo", "rate": 6.0, "steady": true, "local_space": true,
              "speed": [0.0, 0.0], "lifetime": [0.4, 0.4], "size": [0.6, 0.6],
              "color": fade(FLY, 0.3, 0.3, 0.7), "emissive": 4000.0, "additive": 1.0,
              "soft": 0.0, "wind": 0.0 },
            { "name": "motes", "rate": 14.0, "rate_per_meter": 5.0,
              "shape": { "kind": "sphere", "radius": 0.08, "surface": true },
              "speed": [0.02, 0.2], "drag": 1.5, "turbulence": 0.5, "turbulence_scale": 0.5,
              "lifetime": [0.7, 1.4], "size": [0.014, 0.026],
              "color": grad(&[(0.0, FLY_HOT, 0.0), (0.15, FLY_HOT, 1.0), (0.6, FLY, 0.8),
                              (1.0, FLY, 0.0)]),
              "emissive": 14000.0, "additive": 1.0, "wind": 0.2 }
        ]
    });
    let impact = json!({
        "name": format!("spell.{LOOK}.impact"),
        "description": "Light landing or let go (magic, Illusion: a Firefly striking, a \
            Daybreak): a soft flash, a ring of light running out, rays, and motes of light \
            that hang in the air and go out. Its lamp is small: the light the spell leaves \
            is the lamp.",
        "duration": 3.2,
        "light": lamp(WARM, 1500.0, 0.5),
        "emitters": [
            { "name": "flash", "bursts": [{ "count": 1 }], "local_space": true,
              "speed": [0.0, 0.0], "lifetime": [0.35, 0.35], "size": [1.2, 1.2],
              "size_over_life": [[0.0, 0.5], [1.0, 1.6]],
              "color": grad(&[(0.0, WHITE, 0.8), (1.0, WARM, 0.0)]), "emissive": 9000.0,
              "additive": 1.0, "soft": 0.0, "wind": 0.0 },
            { "name": "ring", "bursts": [{ "count": 1 }], "offset": [0.0, 0.05, 0.0],
              "local_space": true, "speed": [0.0, 0.0], "lifetime": [0.9, 0.9],
              "size": [1.0, 1.0], "size_over_life": [[0.0, 0.3], [1.0, 7.0]],
              "rotation_deg": [0.0, 0.0], "sprite": "ring", "facing": "horizontal",
              "color": grad(&[(0.0, WHITE, 0.0), (0.1, WHITE, 0.9), (1.0, WARM, 0.0)]),
              "emissive": 9000.0, "additive": 1.0, "soft": 0.0, "wind": 0.0 },
            { "name": "rays", "bursts": [{ "count": 10 }],
              "shape": { "kind": "sphere", "radius": 0.2 }, "spread_deg": 180.0,
              "speed": [0.4, 1.2], "drag": 1.2, "lifetime": [0.3, 0.6],
              "size": [0.14, 0.3], "spin_deg": [-90.0, 90.0], "sprite": "star",
              "color": fade(WHITE, 1.0, 0.1, 0.5), "emissive": 20000.0, "additive": 1.0,
              "wind": 0.0 },
            { "name": "motes", "bursts": [{ "count": 50 }],
              "shape": { "kind": "sphere", "radius": 0.8 }, "spread_deg": 180.0,
              "speed": [0.1, 0.9], "velocity": [0.0, 0.25, 0.0], "drag": 1.6,
              "turbulence": 0.5, "turbulence_scale": 0.7, "lifetime": [1.6, 3.0],
              "size": [0.016, 0.03],
              "color": grad(&[(0.0, WHITE, 0.0), (0.1, WHITE, 1.0), (0.7, WARM, 0.7),
                              (1.0, WARM, 0.0)]),
              "emissive": 16000.0, "additive": 1.0, "wind": 0.15 }
        ]
    });
    vec![charge, bolt, impact]
}

fn lamp(color: [f32; 3], lumens: f32, fade_secs: f32) -> Value {
    json!({ "color": color, "intensity_lm": lumens, "range": 7.0, "flicker": 0.1,
            "offset": [0.0, 0.0, 0.0], "fade_secs": fade_secs })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_has_its_own_looks_and_gathers_without_a_lamp() {
        let looks = light_looks();
        // Under the look a spell of light alone weaves to.
        let key = crate::combine::weave(&["light".to_string()]).unwrap().key;
        assert_eq!(key, LOOK);
        for role in ["charge", "bolt", "impact"] {
            let name = format!("spell.{key}.{role}");
            assert!(looks.iter().any(|l| l["name"] == name.as_str()), "{name}");
        }
        let charge = &looks[0];
        assert!(charge.get("light").is_none_or(Value::is_null));
        // No lamp of a look is brighter than the dimmest light a spell leaves (a film hero's
        // Candle at half power), so no cast is a flash before its light.
        for l in &looks {
            let lm = l["light"]["intensity_lm"].as_f64().unwrap_or(0.0) as f32;
            assert!(lm <= crate::light::FIREFLY_LM * 0.5, "{}: {lm}", l["name"]);
        }
    }
}
