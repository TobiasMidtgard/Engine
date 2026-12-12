// Smoke lighting, once per simulation step: for every voxel, how much smoke lies toward the
// sun, up toward the sky, out toward the horizon and down toward the ground (optical depths),
// and the firelight and lamplight that reach it through the smoke (and from the flames under
// smoke still hot from them).

struct SmokeParams {
    min_rel: vec4<f32>,   // box min (camera-relative), voxel size
    size: vec4<f32>,      // box size (m), blend previous -> current
    dims: vec4<f32>,      // voxels, firelight scale
    look: vec4<f32>,      // detail, max steps, tunnel count, unused
    drift: vec4<f32>,     // billows' drift with the wind (xyz, m), rise (w, m)
    wind: vec4<f32>,      // smoothed wind (xyz, m/s)
    tunnels: array<vec4<f32>, 32>,
};

@group(1) @binding(0) var<uniform> smoke: SmokeParams;
@group(1) @binding(1) var density: texture_3d<f32>;
@group(1) @binding(2) var light_out: texture_storage_3d<rgba16float, write>;
@group(1) @binding(3) var glow_out: texture_storage_3d<rgba16float, write>;
@group(1) @binding(4) var heat: texture_3d<f32>;

const SUN_STEPS: i32 = 32;
const SKY_STEPS: i32 = 16;
const SIDE_STEPS: i32 = 8;
const LAMP_STEPS: i32 = 6;
// Light from one lamp or fire on smoke eases off past this, lux.
const LAMP_KNEE_LUX: f32 = 350.0;
// Smoke this much hotter than the air (°C) starts to be lit by the flames under it...
const FIRELIT_FROM_C: f32 = 40.0;
// ...and fully at this.
const FIRELIT_FULL_C: f32 = 500.0;
// Illuminance from the flames on fully hot smoke, lux.
const FIRELIT_LUX: f32 = 300.0;
const FLAME_COLOR: vec3<f32> = vec3<f32>(1.0, 0.42, 0.12);
// Smoke this much hotter than the air (°C) still rises in its own turbulent plume...
const CHURNS_FROM_C: f32 = 8.0;
// ...and wholly at this (flames give 120 to 570, a flue 60 to 180; smoke cools in seconds).
const CHURNS_FULL_C: f32 = 50.0;
// Smoke indoors this hot (°C over the air) is a burning room's gas: flames start to roll
// through it here (the gas of a room near flashover, ~500 °C)...
const FLAMING_FROM_C: f32 = 450.0;
// ...and fill it at this (a flashed-over room's, the fire module's smoke from a burning
// room is as hot as the room's gas).
const FLAMING_FULL_C: f32 = 800.0;
// A building's walls, floors and roof stop light like this much smoke (1/m): a 25 cm wall
// lets through under 1%. So smoke indoors is lit by the fire in its room and what comes in at
// the open doors and windows, not by the night sky through the roof. Only for smoke indoors:
// the smoke outside a house still sees the sky over and around it as before.
const WALL_SIGMA: f32 = 20.0;

// Walls count for the rays from this voxel (1 indoors, 0 in the open).
var<private> walled: f32 = 0.0;

// Extinction (1/m) at voxel-space point `q` (0 outside the box).
fn sigma_at(q: vec3<f32>) -> f32 {
    let uvw = q / smoke.dims.xyz;
    if (any(uvw < vec3(0.0)) || any(uvw > vec3(1.0))) { return 0.0; }
    return textureSampleLevel(density, linear_clamp, uvw, 0.0).x;
}

// 1 where voxel-space `q` is in a wall (the heat texture's second channel: 1 in a wall, 2
// indoors, 0 in the open), else 0.
fn wall_at(q: vec3<f32>) -> f32 {
    if (walled == 0.0 || any(q < vec3(0.0)) || any(q >= smoke.dims.xyz)) { return 0.0; }
    let w = textureLoad(heat, vec3<i32>(floor(q)), 0).y;
    return select(0.0, 1.0, abs(w - 1.0) < 0.5);
}

// Optical depth from the edge of the voxel at voxel-space `q` along unit `dir`, with steps that
// start at `first` voxels and grow by `growth` each step, until the ray leaves the box. The
// voxel's own smoke doesn't count: in thick smoke the light that reaches the eye is scattered
// near the voxel's sunny edge, not at its center.
fn optical_depth(q: vec3<f32>, dir: vec3<f32>, steps: i32, first: f32, growth: f32) -> f32 {
    var tau = 0.0;
    var step = first;
    var p = q + dir * (0.5 + first * 0.5);
    for (var i = 0; i < steps; i++) {
        if (any(p < vec3(-1.0)) || any(p > smoke.dims.xyz + vec3(1.0))) { break; }
        // Walls are a voxel or two thick: looked for twice a step, so a long step can't
        // pass over one.
        let wall = max(wall_at(p), wall_at(p - dir * (step * 0.5)));
        tau += (sigma_at(p) + wall * WALL_SIGMA) * step;
        p += dir * step;
        step *= growth;
    }
    return tau * smoke.min_rel.w;
}

@compute @workgroup_size(4, 4, 4)
fn cs_light(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = vec3<u32>(smoke.dims.xyz);
    if (any(id >= dims)) { return; }
    let q = vec3<f32>(id) + 0.5;
    let cell = smoke.min_rel.w;
    walled = select(0.0, 1.0, abs(textureLoad(heat, vec3<i32>(id), 0).y - 2.0) < 0.5);

    var tau_sun = 0.0;
    let sun = frame.sun_dir.xyz;
    if (dot(frame.sun_camera.rgb, frame.sun_camera.rgb) > 0.0 && sun.y > -0.2) {
        tau_sun = optical_depth(q, sun, SUN_STEPS, 0.75, 1.12);
    }
    let tau_up = optical_depth(q, vec3(0.0, 1.0, 0.0), SKY_STEPS, 0.75, 1.15);
    let tau_down = optical_depth(q, vec3(0.0, -1.0, 0.0), SKY_STEPS / 2, 0.75, 1.15);
    // Out toward the horizon: the clearest of four directions lets the most sky in.
    var tau_side = 1e9;
    for (var k = 0; k < 4; k++) {
        let a = f32(k) * 1.5707964 + 0.3927;
        let d = vec3<f32>(cos(a), 0.0, sin(a));
        tau_side = min(tau_side, optical_depth(q, d, SIDE_STEPS, 0.75, 1.3));
    }
    textureStore(light_out, id, vec4<f32>(tau_sun, tau_up, tau_down, tau_side));

    // Fires and lamps (point lights), dimmed by the smoke between them and this voxel.
    let rel = smoke.min_rel.xyz + q * cell;
    var glow = vec3(0.0);
    for (var i = 0u; i < frame.counts.x; i++) {
        let light = point_lights[i];
        let to_light = light.position_range.xyz - rel;
        let dist2 = dot(to_light, to_light);
        let range = light.position_range.w;
        if (dist2 > range * range) { continue; }
        // A fire's light stands for flames a meter or two across, not a point: near it the
        // smoke is lit as by a glowing body of the flames' size (1/(d² + s²), s three times the
        // light's radius and at least 1.2 m or two voxels), never by the 1/d² spike at its
        // center that drew a bright ball round every fire light in its plume.
        let soft = max(3.0 * light.color_radius.w, max(2.0 * cell, 1.2));
        let falloff = sq(saturate(1.0 - sq(dist2 / (range * range)))) / (dist2 + soft * soft);
        let dist = sqrt(dist2);
        let dir = to_light / max(dist, 1e-4);
        let span = min(dist / cell, smoke.dims.x + smoke.dims.y + smoke.dims.z);
        let tau = optical_depth(q, dir, LAMP_STEPS, span / f32(LAMP_STEPS), 1.0);
        // And no brighter than the flames themselves light their smoke (a soft knee at a few
        // hundred lux, about what firelit walls get), however strong the light.
        let e = light.color_radius.rgb * falloff * exp(-tau);
        glow += e * (LAMP_KNEE_LUX / (LAMP_KNEE_LUX + max(e.r, max(e.g, e.b))));
    }
    // The flames under a plume light it from below over their whole length, which a few point
    // lights at their centers can't: smoke still hot from the fire (it cools within meters of
    // the flames) gets the flames' light, up to a few hundred lux. It shows at dusk and at
    // night, when the plume's underside glows orange; by day the sun outshines it.
    let hot = saturate((textureLoad(heat, vec3<i32>(id), 0).x - FIRELIT_FROM_C)
        / (FIRELIT_FULL_C - FIRELIT_FROM_C));
    glow += FLAME_COLOR * FIRELIT_LUX * hot * sqrt(hot);
    // How much of this smoke is burning (indoors only: the smoke outside a window is lit by
    // the window's own flames, drawn as flames). The raymarch draws flames rolling through it.
    let flaming = walled * saturate((textureLoad(heat, vec3<i32>(id), 0).x - FLAMING_FROM_C)
        / (FLAMING_FULL_C - FLAMING_FROM_C));
    // Outdoors the alpha says (negated) how much the smoke still churns in its own heat: a
    // fire's plume is turbulent from its buoyancy whatever the air around it does, so the
    // raymarch keeps its billows when still night air smooths the cooled smoke downwind.
    let churning = smoothstep(CHURNS_FROM_C, CHURNS_FULL_C, textureLoad(heat, vec3<i32>(id), 0).x);
    textureStore(glow_out, id, vec4<f32>(glow / smoke.dims.w, select(-churning, flaming, flaming > 0.0)));
}
