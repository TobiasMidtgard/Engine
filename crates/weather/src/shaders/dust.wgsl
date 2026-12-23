// Dust in the air (a sandstorm's wall and the brown air behind it, or a haze of dust all
// round): where it is, how thick, and how the light leaves it. Shared by the clouds' march
// (the wall seen from afar, the environment map) and the composite (the dust close by, at
// full resolution in front of what a pixel shows). Requires lib_types + lib_frame.

struct DustAir {
    front: vec4<f32>,      // the way the dust front moves (x, z), how far the camera is ahead of its face (m;
                           // far behind it: the same dust all round), how far behind the face the dust has all arrived (m)
    level: vec4<f32>,      // what the dust hides at the ground before the face and behind it (1/m), how much
                           // denser the head behind the face is (1: no wall), the camera's height over the ground (m)
    noise: vec4<f32>,      // shape noise origin xyz (world minus drift, wrapped), its period (m)
    light: vec4<f32>,      // key light color × illuminance (lux, not dimmed by cloud or dust)
    light_dir: vec4<f32>,  // toward the key light
};

// The dust thins upward with this scale height (matches DUST_SCALE_HEIGHT_M in presets.rs).
const DUST_SCALE_M: f32 = 380.0;
// How high a wall of dust stands behind its face, m.
const DUST_TOP_M: f32 = 1300.0;
// Above this there is none.
const DUST_CEILING_M: f32 = 1800.0;
// How deep the wall's head is: the churning front of it, taller and denser than the storm
// behind (matches DUST_HEAD_M in sim.rs).
const DUST_HEAD_M: f32 = 3000.0;
// How far the face's lobes bulge forward and hang back, m, and the billows on them.
const DUST_LOBE_M: f32 = 420.0;
const DUST_BILLOW_M: f32 = 200.0;
const DUST_WISP_M: f32 = 40.0;
// How far the face leans forward a few hundred meters up: the ground holds its foot back.
const DUST_NOSE_M: f32 = 240.0;
// What a grain scatters of the light on it (mineral dust takes the blue), and how far
// forward: a strong lobe toward the light.
const DUST_ALBEDO: vec3<f32> = vec3<f32>(0.97, 0.93, 0.86);
const DUST_G: f32 = 0.72;
// What each further scattering leaves of the light's color: thin dust is a pale haze, a
// thick wall in the sun is tan, and its shaded folds are brown.
const DUST_TINT: vec3<f32> = vec3<f32>(1.0, 0.78, 0.5);
// How fast light scattered many times dies out with the dust it has crossed (diffusion in an
// absorbing medium, sqrt(3 (1 - ω) (1 - ω g)) per optical depth): red goes deepest, so the
// day inside goes amber, then rust, then dark.
const DUST_DEEP: vec3<f32> = vec3<f32>(0.17, 0.24, 0.33);
// The bare ground a wall of dust rises from, as it gives the sun back to the wall's foot.
const DUST_BARE_GROUND: vec3<f32> = vec3<f32>(0.36, 0.31, 0.23);
// The far march takes over from the composite between these distances, m.
const DUST_NEAR_M: f32 = 500.0;
const DUST_FAR_M: f32 = 1300.0;

fn dust_present(d: DustAir) -> bool {
    return max(d.level.x, d.level.y) > 0.0;
}

// Height over the dust's ground of camera-relative `p`.
fn dust_height(d: DustAir, p: vec3<f32>) -> f32 {
    return fog_height(p) - fog_height(vec3<f32>(0.0)) + d.level.w;
}

// What the dust at camera-relative `p`, `h` over the ground, hides per meter.
//
// A wall's face is not a plane: it bulges in lobes a kilometer across that churn as the wall
// moves through them, leans forward over its foot (the ground holds that back), and boils
// in billows a few hundred meters across (`detail` 1 and up; the light's far samples go
// without), with wisps tens of meters across on those close to the camera (`detail` 2). The
// face is firm, as a heap cloud's is: the dust all there within `front.w` meters.
fn dust_sigma(d: DustAir, noise: texture_3d<f32>, p: vec3<f32>, h: f32, detail: i32) -> f32 {
    if (h > DUST_CEILING_M) { return 0.0; }
    let hh = max(h, 0.0);
    let body = exp(-hh / DUST_SCALE_M);
    var behind = -(dot(p.xz, d.front.xy) + d.front.z);
    if (d.level.z <= 1.0) {
        // No wall: the dust comes or goes gently, or lies the same all round.
        return mix(d.level.x, d.level.y, smoothstep(0.0, max(d.front.w, 1.0), behind)) * body;
    }
    let ahead = d.level.x * body;
    if (behind <= -(DUST_LOBE_M + DUST_BILLOW_M + DUST_NOSE_M)) { return ahead; }
    let near_face = 1.0 - smoothstep(2400.0, 3600.0, behind);
    var lobe = 0.5;
    var billow = 0.5;
    var wisp = 0.5;
    if (near_face > 0.0) {
        let np = (p + d.noise.xyz) / d.noise.w;
        let n = textureSampleLevel(noise, linear_repeat, vec3<f32>(np.x, np.y * 0.5, np.z) * 0.8 + vec3(0.43, 0.19, 0.67), 0.0);
        lobe = n.g * 0.65 + n.b * 0.35;
        if (detail >= 1) {
            let s = textureSampleLevel(noise, linear_repeat, np * 2.4 + vec3(0.11, 0.83, 0.29), 0.0);
            billow = s.r * 0.35 + s.g * 0.35 + s.b * 0.2 + s.a * 0.1;
        }
        // Close by, the billows carry wisps down to a few meters: without them the face a few
        // hundred meters off was one smooth blur.
        let close = 1.0 - smoothstep(1200.0, 2600.0, length(p));
        if (detail >= 2 && close > 0.0) {
            let s = textureSampleLevel(noise, linear_repeat, np * 11.0 + vec3(0.61, 0.07, 0.39), 0.0);
            wisp = mix(0.5, s.g * 0.45 + s.b * 0.35 + s.a * 0.2, close);
        }
        behind += ((lobe - 0.5) * 2.0 * DUST_LOBE_M + (billow - 0.5) * 2.0 * DUST_BILLOW_M
            + (wisp - 0.5) * 2.0 * DUST_WISP_M
            + DUST_NOSE_M * smoothstep(0.0, 260.0, hh) * (1.0 - smoothstep(350.0, 1000.0, hh))) * near_face;
    }
    if (behind <= 0.0) { return ahead; }
    let rise = smoothstep(0.0, max(d.front.w, 1.0), behind);
    let head = 1.0 - smoothstep(0.4 * DUST_HEAD_M, DUST_HEAD_M, behind);
    // The wall climbs steeply from its foot and slopes back to its full height; its top
    // stands in heaps, higher over the lobes.
    let top = DUST_TOP_M * sqrt(saturate((behind + 40.0) / 1500.0)) * mix(1.0, 0.55 + 0.9 * lobe, near_face)
        + (billow - 0.5) * 320.0 * near_face;
    let filled = (1.0 - smoothstep(top - 140.0, top, hh)) * (0.45 + 0.55 * exp(-hh / 500.0));
    let profile = mix(body, filled, head);
    let churn = mix(1.0, (0.65 + 0.7 * billow) * (0.6 + 0.8 * wisp), head);
    return mix(ahead, d.level.y * (1.0 + (d.level.z - 1.0) * head) * profile * churn, rise);
}

// How much of the dust at `t` meters along a ray the far march draws (the composite draws the
// rest, close by).
fn dust_far_share(t: f32) -> f32 {
    return smoothstep(DUST_NEAR_M, DUST_FAR_M, t);
}

// The sky's light as dust gives it back.
fn dust_from_sky(sky: vec3<f32>) -> vec3<f32> {
    let grey = vec3<f32>(dot(sky, vec3<f32>(0.2126, 0.7152, 0.0722)));
    return mix(sky, grey, 0.6) * DUST_TINT * DUST_TINT;
}

// What light that has diffused through `tau` optical depths of dust keeps: dimmer all the
// way, but its color stops deepening at a rust orange (followed all the way down, the head of
// a wall at midday was the red of a darkroom lamp, with nothing left of green).
fn dust_deep(tau: f32) -> vec3<f32> {
    return exp(-DUST_DEEP.r * tau) * exp(-(DUST_DEEP - vec3<f32>(DUST_DEEP.r)) * min(tau, 5.0));
}

// The light the dust at camera-relative `p` (`h` over the ground, hiding `sigma` per meter)
// sends along a ray: `key` is the key light there above the dust (lux), `sky` the clear sky's
// light on it from above (cd/m²), `cos_t` the cosine between the ray and the light. cd/m² per
// unit of what the step hides.
//
// The key light through the dust toward it (`light_steps` samples, each two and a half times
// the last, then the dust overhead), scattered once in a strong forward lobe and again and
// again in octaves that reach deeper, lose direction and take more of the blue each time; deep
// inside, what has diffused down from the top, amber going to rust. The sky's light comes the
// same way from straight above.
fn dust_light(d: DustAir, noise: texture_3d<f32>, p: vec3<f32>, h: f32, sigma: f32,
              key: vec3<f32>, sky: vec3<f32>, cos_t: f32, light_steps: i32) -> vec3<f32> {
    let l = d.light_dir.xyz;
    var tau = 0.0;
    var lt = 0.0;
    var ls = 70.0;
    var last = sigma;
    for (var j = 0; j < light_steps; j++) {
        let at = lt + ls * 0.5;
        last = dust_sigma(d, noise, p + l * at, h + l.y * at, select(0, 1, j == 0));
        tau += last * ls;
        lt += ls;
        ls *= 2.5;
    }
    // The rest of the way out: up through what lies over the last sample, or along a low
    // light's path through it for a few kilometers.
    tau += last * min(DUST_SCALE_M / max(l.y, 0.05), 5000.0);
    // The dust straight overhead, for the sky's light.
    let over = dust_sigma(d, noise, p + vec3<f32>(0.0, 200.0, 0.0), h + 200.0, 0);
    let tau_up = sigma * 100.0 + over * (100.0 + DUST_SCALE_M);
    // A wall's face and the hollow under its nose look out on the open country before it:
    // the sky down to the horizon there and the sunlit ground.
    var open_side = vec3<f32>(0.0);
    if (d.level.z > 1.0) {
        let out = vec3<f32>(d.front.x, 0.0, d.front.y);
        let a = dust_sigma(d, noise, p + out * 30.0, h, 1);
        let b = dust_sigma(d, noise, p + out * 120.0, h, 0);
        let tau_out = sigma * 15.0 + a * 60.0 + b * 245.0;
        // The ground a wall of dust comes over is bare and pale, whatever the country's far
        // ground is: by a green planet's color the hollows at the wall's foot were olive holes.
        let far = frame.ground.rgb;
        let bare = mix(mix(vec3<f32>(dot(far, vec3<f32>(0.2126, 0.7152, 0.0722))), far, 0.4), DUST_BARE_GROUND, 0.7);
        let ground = bare * key * saturate(l.y) * INV_PI;
        open_side = (dust_from_sky(sky) + ground * DUST_TINT) * 0.5 * dust_deep(tau_out);
    }

    var light = vec3<f32>(exp(-tau) * henyey_greenstein(cos_t, DUST_G));
    var reach = 0.5;
    var share = 1.0;
    var lobe = 0.5;
    var tint = DUST_TINT;
    for (var o = 1; o < 4; o++) {
        light += share * tint * henyey_greenstein(cos_t, DUST_G * lobe) * exp(-tau * reach);
        reach *= 0.45;
        share *= 0.7;
        lobe *= 0.5;
        tint *= DUST_TINT;
    }
    let down = saturate(l.y + 0.04);
    light = max(light, down * INV_PI * 0.3 * DUST_TINT * dust_deep(tau * max(l.y, 0.3)));
    // The sky above, through the dust overhead. Dust scatters it many times before it comes
    // back out and keeps little of its blue: a wall's shaded side is brown, not the sky's
    // color (lit by the plain sky it stood teal against the evening sun).
    let ambient = dust_from_sky(sky) * 0.6 * dust_deep(tau_up) + open_side + frame.ambient.rgb;
    return (key * light + ambient) * DUST_ALBEDO;
}

// The clear sky's light on dust at height `h` over the planet (cd/m² per lux of the key
// light; one table lookup).
fn dust_sky_light(d: DustAir, h: f32) -> vec3<f32> {
    if (frame.planet.w <= 0.0) { return vec3<f32>(0.0); }
    let up = normalize(-frame.planet.xyz);
    return atmosphere_sky_irradiance(max(h, 0.0), dot(up, d.light_dir.xyz));
}

// The optical depth of the dust from the ground at camera-relative `p` toward the key light:
// the shadow a wall of dust lays on the ground, and how much it dims the day inside.
fn dust_shadow_depth(d: DustAir, noise: texture_3d<f32>, p: vec3<f32>) -> f32 {
    if (!dust_present(d)) { return 0.0; }
    let l = d.light_dir.xyz;
    let h = max(dust_height(d, p), 0.0);
    var tau = 0.0;
    var lt = 0.0;
    var ls = 120.0;
    var last = 0.0;
    for (var j = 0; j < 5; j++) {
        let at = lt + ls * 0.5;
        last = dust_sigma(d, noise, p + l * at, h + l.y * at, 0);
        tau += last * ls;
        lt += ls;
        ls *= 2.0;
    }
    return tau + last * min(DUST_SCALE_M / max(l.y, 0.05), 5000.0);
}

// ---------------------------------------------------------------- the sea of fog
// Fog that fills the low country to a level (sea.rs): what the composite, which draws it, and
// the clouds' sky map, which is lit through it, share.
// What a droplet scatters of the light on it, and how far forward (the two-stream share that
// turns back is 1 - g).
const SEA_ALBEDO: vec3<f32> = vec3<f32>(0.97, 0.975, 0.985);
const SEA_G: f32 = 0.85;

// The fog's density down through it, `u` = depth under the top over the sea's depth
// (`profile` in sea.rs): nothing above the top, thinning in the top fifth, thickest under
// that, 0.55 on the ground.
fn sea_profile(u: f32) -> f32 {
    if (u <= 0.0) { return 0.0; }
    if (u < 0.2) { return u * 5.0; }
    if (u < 0.35) { return 1.0; }
    if (u < 1.0) { return 1.0 - 0.45 * (u - 0.35) / 0.65; }
    return 0.55;
}

// The profile summed from the top down to `u`: the fog overhead, in sea depths of the
// thickest fog.
fn sea_column(u: f32) -> f32 {
    if (u <= 0.0) { return 0.0; }
    if (u < 0.2) { return u * u * 2.5; }
    if (u < 0.35) { return u - 0.1; }
    if (u < 1.0) {
        let v = u - 0.35;
        return 0.25 + v - (0.45 / 1.3) * v * v;
    }
    return 0.75375 + 0.55 * (u - 1.0);
}

// The whole profile summed: the sea's optical depth straight down, in sea depths of its
// thickest fog.
const SEA_COLUMN_ALL: f32 = 0.75375;

// The sky's light on the fog (`sky_up`, from the clear sky's table) when clouds cover `cover`
// of the sky: no longer the blue of the open sky but the deck's own light, grey, with the
// tone of the key light as it reaches the clouds while that stands `key_height` (the sine of
// its elevation) well up; a sun on the horizon lights a deck from the side and reddens only
// its edge. (A rain's mist under an overcast stood in the pit sky blue, under a tan sky.)
fn sea_sky_under_cover(sky_up: vec3<f32>, key: vec3<f32>, key_height: f32, cover: f32) -> vec3<f32> {
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    let lum = dot(sky_up, luma);
    let key_lum = dot(key, luma);
    var tone = vec3<f32>(1.0);
    if (key_lum > 1e-4) { tone = mix(vec3<f32>(1.0), key / key_lum, 0.6 * saturate(key_height * 4.0)); }
    return mix(sky_up, lum * tone, saturate(cover));
}

// The light from above that is left in a sea of fog `tau_all` deep with `over` of it
// overhead, coming down and coming back up, as a share of what falls on its top (two streams
// through a slab that swallows nothing; `slant` stretches the depths along a low sun).
fn sea_streams(tau_all: f32, over: f32, slant: f32) -> f32 {
    let turned = 1.0 - SEA_G;
    return (1.0 + turned * (tau_all - over) * slant) / (2.0 + turned * tau_all * slant);
}
