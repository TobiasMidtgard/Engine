// Volumetric clouds: ray-marched through a layer on the planet's curved shell, shaped by the
// weather map (coverage, cloud type, rain) and 3D noise, lit by the sun or moon with
// multiple-scattering approximations, lightning from inside, and the sky's ambient light.
// Requires lib_types + lib_frame.

struct Clouds {
    layer: vec4<f32>,       // base altitude (m), top altitude (m), extinction (1/m at density 1), max distance (m)
    map: vec4<f32>,         // weather map min corner relative to the camera (x, z), map size (m), 1 if valid
    noise: vec4<f32>,       // noise origin xyz (world minus drift, wrapped), shape noise period (m)
    light: vec4<f32>,       // key light color × illuminance (lux, not dimmed by cloud), march steps
    light_dir: vec4<f32>,   // toward the key light, light steps
    background: vec4<f32>,  // coverage, type, precipitation (0..1), density beyond the map
    flash: vec4<f32>,       // lightning: position relative to the camera, luminous intensity (cd)
    params: vec4<f32>,      // visibility (fades out high above the planet), detail period (m), env steps, night (0 day .. 1 dark night)
    detail: vec4<f32>,      // detail noise origin xyz (wrapped), 1 = draw rain shafts
    veil: vec4<f32>,        // falling rain or snow veils from x (m), fully from y (m); z = snow share 0..1;
                            // w = 1 if the weather map or the background holds any rain or snow
    shadow: vec4<f32>,      // cloud shadow map: the shading light's dimming at the player, samples toward the light;
                            // share of the ambient fill left (the rest comes with the moon), moonlight's glow (0..1)
    far: vec4<f32>,         // far cloud layer drawn by another module: hand over from x to y m of ground distance, z = its weight
    front: vec4<f32>,       // a storm front's squall line: the way it moves (x, z), how far the camera is ahead of
                            // the face of its wall of towers (m), w = how stormy (0 = none)
    dust_front: vec4<f32>,  // dust in the air (dust.wgsl, `DustAir::front` and `level`)
    dust_level: vec4<f32>,
    sea: vec4<f32>,         // the sea of fog: its top over the camera (m), its depth (m; 0 = none), what its thickest
                            // part hides (1/m); w = how much brighter the sun is than the renderer has it for a
                            // camera deep in the fog (1 = as bright)
    glow: vec4<f32>,        // the town's glow (glow.rs): the map's minimum corner relative to the camera (x, z),
                            // its side (m; 0 = no light), the height its lamps stand at over the camera (m)
    glow_scale: vec4<f32>,  // how many times as wide the town it stands for is; the middle of
                            // its lamps from the camera, x and z (m)
    cells: vec4<f32>,       // thunderstorm cells (cells.rs): the way the wind aloft draws their anvils out (x, z),
                            // unused, w = 1 if the storm map holds an anvil
};

@group(1) @binding(0) var<uniform> clouds: Clouds;
@group(1) @binding(1) var shape_noise: texture_3d<f32>;
@group(1) @binding(2) var detail_noise: texture_3d<f32>;
@group(1) @binding(3) var weather_map: texture_2d<f32>;
@group(1) @binding(4) var town_glow: texture_2d<f32>;
@group(1) @binding(5) var storm_map: texture_2d<f32>;

fn remap(v: f32, l0: f32, h0: f32, l1: f32, h1: f32) -> f32 {
    return l1 + (v - l0) * (h1 - l1) / (h0 - l0);
}

// Layer thickness for a cloud type (matches `cloud_thickness_m` in presets.rs).
fn type_thickness(t: f32) -> f32 {
    if (t < 0.5) { return 450.0 + 1350.0 * (t / 0.5); }
    let u = (t - 0.5) / 0.5;
    return 1800.0 + 8200.0 * u * u;
}

fn map_uv(xz: vec2<f32>) -> vec3<f32> {
    let uv = (xz - clouds.map.xy) / clouds.map.z;
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    return vec3<f32>(uv, edge);
}

// The weather beyond the map: what the map's rim holds on that side, evened out along the
// rim. A storm front's sky goes on behind it and the fair sky it drives off goes on ahead.
// With one value all round (the weather before the front), the storm ended 64 km upwind, and
// under its deck a strip of sunlit horizon showed.
fn weather_beyond(uv: vec2<f32>) -> vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(weather_map));
    let lo = 1.5 * texel;
    let c = clamp(uv, lo, vec2(1.0) - lo);
    let out = uv - vec2(0.5);
    let along = normalize(vec2<f32>(-out.y, out.x) + vec2(1e-6, 0.0)) * 5.0 * texel;
    return (textureSampleLevel(weather_map, linear_clamp, c, 0.0) * 2.0
        + textureSampleLevel(weather_map, linear_clamp, clamp(c + along, lo, vec2(1.0) - lo), 0.0)
        + textureSampleLevel(weather_map, linear_clamp, clamp(c - along, lo, vec2(1.0) - lo), 0.0)) * 0.25;
}

// Coverage, type, precipitation, density at a camera-relative X/Z (bilinear: light samples).
fn weather_at(xz: vec2<f32>) -> vec4<f32> {
    let u = map_uv(xz);
    if (clouds.map.w < 0.5) { return clouds.background; }
    if (u.z <= 0.0) { return weather_beyond(u.xy); }
    let m = textureSampleLevel(weather_map, linear_clamp, u.xy, 0.0);
    if (u.z >= 0.08) { return m; }
    return mix(weather_beyond(u.xy), m, smoothstep(0.0, 0.08, u.z));
}

// Same, with a cubic B-spline filter (four bilinear taps) so the map's texel grid never
// shows as creases in the cloud field.
fn weather_at_smooth(xz: vec2<f32>) -> vec4<f32> {
    let u = map_uv(xz);
    if (clouds.map.w < 0.5) { return clouds.background; }
    if (u.z <= 0.0) { return weather_beyond(u.xy); }
    let size = vec2<f32>(textureDimensions(weather_map));
    let p = u.xy * size - 0.5;
    let i = floor(p);
    let f = p - i;
    let f2 = f * f;
    let f3 = f2 * f;
    let w0 = (1.0 - 3.0 * f + 3.0 * f2 - f3) / 6.0;
    let w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
    let w2 = (1.0 + 3.0 * f + 3.0 * f2 - 3.0 * f3) / 6.0;
    let w3 = f3 / 6.0;
    let g0 = w0 + w1;
    let g1 = w2 + w3;
    let h0 = (i - 0.5 + w1 / g0) / size;
    let h1 = (i + 1.5 + w3 / g1) / size;
    let a = textureSampleLevel(weather_map, linear_clamp, vec2<f32>(h0.x, h0.y), 0.0);
    let b = textureSampleLevel(weather_map, linear_clamp, vec2<f32>(h1.x, h0.y), 0.0);
    let c = textureSampleLevel(weather_map, linear_clamp, vec2<f32>(h0.x, h1.y), 0.0);
    let d = textureSampleLevel(weather_map, linear_clamp, vec2<f32>(h1.x, h1.y), 0.0);
    let m = g0.y * (g0.x * a + g1.x * b) + g1.y * (g0.x * c + g1.x * d);
    if (u.z >= 0.08) { return m; }
    return mix(weather_beyond(u.xy), m, smoothstep(0.0, 0.08, u.z));
}

// The light a town's lamps send up, arriving from below at altitude `h` over
// camera-relative `xz`: lux (glow.rs, `TownGlow::light_at`). A lit ground lights a level sheet
// over it with a kernel as wide as the sheet is high, which the map's mip levels give.
const GLOW_BLUR_PER_HEIGHT: f32 = 1.8;
// The height in which a town built small counts as one more time as wide (`SCALE_RISE_M`).
const GLOW_SCALE_RISE_M: f32 = 30.0;
fn town_light(at_xz: vec2<f32>, h: f32) -> vec3<f32> {
    if (clouds.glow.z <= 0.0) { return vec3(0.0); }
    // A town built small stands for a wide one, which is it widened round the middle of
    // its lamps: the light at a place over the wide town is the light here at that place
    // brought in by the scale, height and all. At the roofs the town is as built.
    let over = h - frame.camera_world.w - clouds.glow.w;
    let wide = min(1.0 + max(over, 0.0) / GLOW_SCALE_RISE_M, clouds.glow_scale.x);
    let over_m = over / wide;
    let xz = clouds.glow_scale.yz + (at_xz - clouds.glow_scale.yz) / wide;
    let uv = (xz - clouds.glow.xy) / clouds.glow.z;
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    if (edge <= 0.0) { return vec3(0.0); }
    let cell = clouds.glow.z / f32(textureDimensions(town_glow).x);
    let top = f32(textureNumLevels(town_glow)) - 1.0;
    let lod = min(log2(max(max(over_m, 1.0) * GLOW_BLUR_PER_HEIGHT / cell, 1.0)), top);
    let lo = floor(lod);
    let a = textureSampleLevel(town_glow, linear_clamp, uv, lo).rgb;
    let b = textureSampleLevel(town_glow, linear_clamp, uv, min(lo + 1.0, top)).rgb;
    return mix(a, b, lod - lo) * smoothstep(0.0, 0.1, edge);
}

// How much of the light from below a cloud's underside sends back down, of what a white
// sheet would: a deep deck returns most of it, and swallows hardly any.
const GLOW_RETURNED: f32 = 0.8;

// Vertical density profile for a cloud type: flat sheets, rounded heaps, tall towers.
fn height_profile(h01: f32, t: f32) -> f32 {
    let stratus = smoothstep(0.0, 0.2, h01) * (1.0 - smoothstep(0.45, 1.0, h01));
    let cumulus = smoothstep(0.0, 0.07, h01) * (1.0 - smoothstep(0.3, 1.0, h01));
    let tower = smoothstep(0.0, 0.04, h01) * (1.0 - smoothstep(0.85, 1.0, h01));
    if (t < 0.5) { return mix(stratus, cumulus, t * 2.0); }
    return mix(cumulus, tower, (t - 0.5) * 2.0);
}

// The shelf cloud of a storm front: a smooth roll lying along the gust front under the face
// of the squall line's wall of towers, flat underneath, its rounded nose a kilometer and a
// half ahead of the wall. Behind the face it thins out again, so the storm's torn base
// behind it stands higher (the dark vault spotters call the whale's mouth).
const SHELF_TALL_M: f32 = 450.0;
const SHELF_DEEP_M: f32 = 1500.0;
const SHELF_DENSITY: f32 = 2.0;
// How far behind the wall's face the shelf's tail reaches, meters.
const SHELF_BACK_M: f32 = 2200.0;

fn shelf_density(p: vec3<f32>, h: f32) -> f32 {
    if (clouds.front.w <= 0.0) { return 0.0; }
    let up = (h - clouds.layer.x) / SHELF_TALL_M;
    if (up <= 0.0 || up >= 1.0) { return 0.0; }
    var ahead = dot(p.xz, clouds.front.xy) + clouds.front.z;
    if (ahead > SHELF_DEEP_M + 600.0 || ahead < -SHELF_BACK_M - 600.0) { return 0.0; }
    // The line bows forward and back along its length, a few kilometers a scallop.
    let np = (p + clouds.noise.xyz) / clouds.noise.w;
    let bow = textureSampleLevel(shape_noise, linear_repeat, vec3<f32>(np.x, 0.37, np.z) * 0.3 + vec3(0.21, 0.0, 0.63), 0.0).g;
    ahead += (bow - 0.5) * 1100.0;
    let nose = max(ahead, 0.0) / SHELF_DEEP_M;
    let roof = sqrt(max(1.0 - nose * nose, 0.0)) * smoothstep(-SHELF_BACK_M, -700.0, ahead);
    // Laminar: a firm skin, no frayed billows.
    return smoothstep(0.0, 0.1, roof - up) * smoothstep(0.0, 0.04, up) * SHELF_DENSITY * clouds.front.w;
}

// --- The anvil of a thunderstorm ---
// A storm's tower stops at the tropopause and spreads there: a sheet of ice cloud two
// kilometers deep by the tower, flat on top, that the wind aloft draws out tens of
// kilometers downwind, thinner and more combed out the farther it has gone. Under it, a few
// kilometers from the tower, the mammatus hang. The weather's storm cells say where
// (cells.rs, the storm map: anvil cover, how fibrous, mammatus, virga).

// The anvil's top over the cloud base, meters: the tallest towers' turrets (10 km) stand
// a few hundred meters over it, as a storm's overshooting top does.
const ANVIL_TOP_M: f32 = 9300.0;
// How deep it is by the tower, and at its thin far end, meters.
const ANVIL_DEEP_M: f32 = 2600.0;
const ANVIL_THIN_M: f32 = 500.0;
const ANVIL_FLARE_M: f32 = 1100.0;
const ANVIL_SHEET: f32 = 0.7;
// How far the mammatus hang below its underside, meters.
const MAMMATUS_HANG_M: f32 = 480.0;
// Ice is thin stuff: the anvil's density by the tower, of a water cloud's 1 (measured: 20
// per km by a storm's core against a water cloud's 50 to 100, an optical depth of some
// fifty through it: the sun does not shine through), and at its far end (3 per km, an
// optical depth of one or two: the sun shows as through a veil).
const ANVIL_DENSE: f32 = 0.22;
const ANVIL_FAINT: f32 = 0.035;

// What the storm cells add over camera-relative `xz`.
fn storm_at(xz: vec2<f32>) -> vec4<f32> {
    let u = map_uv(xz);
    if (clouds.map.w < 0.5 || u.z <= 0.0) { return vec4<f32>(0.0); }
    return textureSampleLevel(storm_map, linear_clamp, u.xy, 0.0) * smoothstep(0.0, 0.04, u.z);
}

fn anvil_density(p: vec3<f32>, h: f32) -> f32 {
    if (clouds.cells.w < 0.5) { return 0.0; }
    // Meters under the anvil's top.
    let below = clouds.layer.x + ANVIL_TOP_M - h;
    if (below <= 0.0 || below >= 1.3 * ANVIL_DEEP_M + ANVIL_FLARE_M + MAMMATUS_HANG_M + 100.0) { return 0.0; }
    let a = storm_at(p.xz);
    if (a.r <= 0.004) { return 0.0; }
    let world = p + clouds.noise.xyz;
    let np = world / clouds.noise.w;
    // Lumps a few kilometers across break the map's smooth outline; streaks many times
    // longer than wide, lying along the wind aloft, comb it out where it is old.
    let lump = textureSampleLevel(shape_noise, linear_repeat, vec3<f32>(np.x, 0.43, np.z) * 0.31 + vec3(0.61, 0.0, 0.27), 0.0).g;
    let wind = clouds.cells.xy;
    let along = dot(world.xz, wind);
    let across = dot(world.xz, vec2<f32>(-wind.y, wind.x));
    let fibres = textureSampleLevel(shape_noise, linear_repeat,
        vec3<f32>(along * 0.09, below * 0.6, across * 0.9) / clouds.noise.w + vec3(0.13, 0.77, 0.41), 0.0);
    let streak = fibres.g * 0.55 + fibres.b * 0.45;
    // Where it is young its rim stands in knuckles a kilometer or two across.
    let knuckle = textureSampleLevel(shape_noise, linear_repeat, np * 1.3 + vec3(0.57, 0.21, 0.83), 0.0).b;
    let rough = mix(lump * 0.6 + knuckle * 0.4, streak, a.g);
    // The map's cover says the sheet up to ANVIL_SHEET and the tower's flare above it.
    let flare = saturate((a.r - ANVIL_SHEET) / (1.0 - ANVIL_SHEET));
    let c = saturate(a.r / ANVIL_SHEET) + (rough - 0.5) * mix(0.45, 1.1, a.g);
    // A firm rim where it is young, a frayed one where it is old.
    let body = smoothstep(0.1, mix(0.3, 0.55, a.g), c);
    if (body <= 0.0) { return 0.0; }
    var deep = mix(ANVIL_THIN_M, ANVIL_DEEP_M, smoothstep(0.2, 0.9, c) * (1.0 - 0.6 * a.g));
    // Its underside is no table: it hangs in swells, and in long furrows where it is combed.
    deep *= 0.7 + 0.6 * rough;
    // The tower flares into it like a trumpet's bell.
    deep += ANVIL_FLARE_M * flare * flare * (0.7 + 0.6 * lump);
    // Mammatus: the underside sags in pouches a kilometer or two across, smooth and round.
    var soft = 260.0;
    if (a.b > 0.02) {
        let pouch = textureSampleLevel(shape_noise, linear_repeat, vec3<f32>(np.x, 0.19, np.z) * 0.62 + vec3(0.33, 0.0, 0.58), 0.0).g;
        deep += a.b * MAMMATUS_HANG_M * smoothstep(0.3, 0.8, pouch);
        soft = mix(soft, 70.0, saturate(a.b * 2.0));
    }
    let top = smoothstep(0.0, 140.0, below);
    let bottom = 1.0 - smoothstep(deep - soft, deep, below);
    let texture = mix(0.75 + 0.5 * lump, 0.35 + 1.3 * streak, a.g);
    return mix(ANVIL_FAINT, ANVIL_DENSE, smoothstep(0.25, 0.9, c) * (1.0 - 0.5 * a.g)) * body * top * bottom * texture;
}

// Cloud density (0..1, times the map's density) at camera-relative `p` with altitude `h`.
fn cloud_density(p: vec3<f32>, h: f32, w: vec4<f32>, with_detail: bool) -> f32 {
    return max(max(cloud_body_density(p, h, w, with_detail), shelf_density(p, h)), anvil_density(p, h));
}

// The clouds the weather map holds (all but a front's shelf cloud).
fn cloud_body_density(p: vec3<f32>, h: f32, w: vec4<f32>, with_detail: bool) -> f32 {
    if (w.r <= 0.002) { return 0.0; }
    let thickness = type_thickness(w.g);
    let h01 = (h - clouds.layer.x) / thickness;
    if (h01 <= 0.0 || h01 >= 1.0) { return 0.0; }
    let np = (p + clouds.noise.xyz) / clouds.noise.w;
    // Big lumps break up the map's smooth outlines (towers, cloud streets, gaps).
    let lump = textureSampleLevel(shape_noise, linear_repeat, np * 0.27 + vec3(0.37, 0.11, 0.73), 0.0).g;
    // Fair-weather heaps come in families: a few big ones where neighbors have merged, small
    // ones around them, open sky between the groups. Without it every heap was the same
    // round puff, spread evenly like popcorn.
    let family = textureSampleLevel(shape_noise, linear_repeat, np * 0.55 + vec3(0.71, 0.29, 0.13), 0.0).g;
    let heaped = smoothstep(0.3, 0.5, w.g) * (1.0 - smoothstep(0.6, 0.8, w.g)) * (1.0 - smoothstep(0.6, 0.85, w.r));
    let tower = smoothstep(0.55, 0.9, w.g);
    // Towers boil up in turrets one to three kilometers across (and smaller ones on those):
    // they bulge from the flanks and stand on the top. At a third of that size a squall
    // line's face was a quilt of equal pebbles. Without them a storm cell
    // was one smooth egg, its outline the weather map's soft blob filled solid.
    var turret = 0.5;
    if (tower > 0.0) {
        let s2 = textureSampleLevel(shape_noise, linear_repeat, np * 0.7 + vec3(0.17, 0.53, 0.91), 0.0);
        turret = s2.g * 0.7 + s2.b * 0.3;
    }
    // Towers narrow as they climb, then spread into an anvil under the tropopause.
    let anvil = smoothstep(0.75, 1.0, w.g) * smoothstep(0.72, 0.92, h01);
    var cov = w.r * (0.72 + 0.56 * lump) * mix(1.0, 0.75 + 0.65 * smoothstep(0.3, 0.75, family), heaped)
        - tower * 0.3 * smoothstep(0.1, 0.7, h01) + anvil * 0.55 * smoothstep(0.4, 0.8, w.r);
    // Even a tower's core never fills solid: where the turret noise is low the cover drops
    // to a third, so the shape noise carves the gaps between turrets right into the flanks.
    cov = saturate(cov);
    // The carve moves the outline only: what stands keeps the tower's full density, so the
    // storm still shades the valley.
    let carved = cov * mix(1.0, 0.35 + 0.9 * smoothstep(0.3, 0.7, turret), tower);
    if (carved <= 0.002) { return 0.0; }
    let s = textureSampleLevel(shape_noise, linear_repeat, np, 0.0);
    // Heaped clouds end in cauliflower tops, not one smooth dome: the top sinks between
    // the billows.
    let billows = s.g * 0.7 + s.b * 0.3;
    let hb = h01 + smoothstep(0.35, 0.9, w.g) * 0.35 * (0.7 - billows) + tower * 0.12 * (0.65 - turret);
    if (hb >= 1.0) { return 0.0; }
    // Raining decks (nimbostratus, the bases of storms) hang in ragged lumps instead of one
    // flat ceiling; fair-weather heaps keep their flat bases.
    let ragged = smoothstep(0.5, 0.9, w.r) * smoothstep(0.02, 0.15, w.b)
        * (1.0 - smoothstep(0.55, 0.85, w.g));
    let carve = ragged * (1.0 - billows) * 380.0 / thickness;
    let profile = height_profile(saturate(hb), w.g) * smoothstep(carve, carve + 0.06, h01);
    let fbm = s.g * 0.625 + s.b * 0.25 + s.a * 0.125;
    let shape = remap(s.r, fbm - 1.0, 1.0, 0.0, 1.0);
    var d = saturate(remap(shape * profile, 1.0 - carved, 1.0, 0.0, 1.0)) * cov;
    if (d <= 0.0) { return 0.0; }
    if (with_detail) {
        // The shape noise already sampled here swirls the detail noise around by up to ±40 m
        // (Schneider 2015 uses a curl-noise texture "to fake the swirly distortions from
        // atmospheric turbulence"; reusing this sample costs nothing). Without it the detail
        // was the Worley cells' round pits, plain to see on a flight through.
        let swirl = (s.gba - 0.5) * 0.12;
        let dp = (p + clouds.detail.xyz) / clouds.params.y + swirl;
        let dn = textureSampleLevel(detail_noise, linear_repeat, dp, 0.0);
        let dfbm = dn.r * 0.625 + dn.g * 0.25 + dn.b * 0.125;
        // Wispy at the bottom, billowy at the top.
        var m = mix(dfbm, 1.0 - dfbm, saturate(h01 * 5.0));
        // Close by, a finer octave (an eighth of the tile: cells of 11 to 44 m) frays the
        // edges and stirs the inside, which holds 50% more and less water from eddy to eddy.
        // The coarse detail's smallest cells are 90 m, so a flight through a heap was one
        // flat grey wall 12 m deep; now lumps and gaps rush past. Only near the camera: far
        // away the octave is finer than a pixel and would only shimmer.
        let close = 1.0 - smoothstep(250.0, 900.0, length(p));
        if (close > 0.0) {
            let fine_n = textureSampleLevel(detail_noise, linear_repeat, dp * 8.0 + swirl * 6.0, 0.0);
            let ffbm = fine_n.r * 0.6 + fine_n.g * 0.3 + fine_n.b * 0.1;
            m = mix(m, m * 0.6 + ffbm * 0.55, close);
            d *= mix(1.0, 0.45 + 1.1 * ffbm, close);
        }
        d = saturate(remap(d, m * mix(0.45, 0.32, tower), 1.0, 0.0, 1.0));
        // Real clouds end abruptly: droplets evaporate within meters of the edge. Lift the
        // thin fringe the noise leaves so billows get crisp outlines instead of a cotton-wool
        // blur; the cores keep their density.
        d = max(d, 0.3 * smoothstep(0.0, 0.1, d));
    }
    // Towers are far denser than fair-weather heaps: solid, hard-edged, dark underneath.
    return d * w.a * (1.0 + 1.5 * tower);
}

fn hg(cos_t: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(max(1.0 + g2 - 2.0 * g * cos_t, 1e-4), 1.5));
}

// Strong forward lobe (silver lining) plus a little back-scatter.
fn cloud_phase(cos_t: f32, k: f32) -> f32 {
    return mix(hg(cos_t, -0.2 * k), hg(cos_t, 0.8 * k), 0.75);
}

struct CloudResult {
    radiance: vec3<f32>,    // in-scattered radiance (cd/m², not pre-exposed)
    transmittance: f32,
    front: f32,             // distance where the cloud starts (m)
    back: f32,              // distance where it has become nearly opaque (m)
    rain: f32,              // optical depth of the rain shafts along the ray (rainbows, veiling
                            // hills; opacity would saturate long before a far hill does)
    rain_front: f32,        // where the rain shafts' optical depth reaches 10% and 90% of
    rain_back: f32,         // its total along the ray (m)
};

// How much of the clouds at camera-relative `p` to draw: another module's far cloud layer
// (space's cloud tops seen from high up) takes over beyond `clouds.far.x` of ground distance,
// fully by `clouds.far.y`, as much as it is drawn (`FarCloudLayer::near_share`).
fn near_share(p: vec3<f32>) -> f32 {
    if (clouds.far.z <= 0.0 || frame.planet.w <= 0.0) { return 1.0; }
    let a = normalize(p - frame.planet.xyz);
    let b = normalize(-frame.planet.xyz);
    let ground = frame.planet.w * asin(min(length(cross(a, b)), 1.0));
    let t = saturate((ground - clouds.far.x) / max(clouds.far.y - clouds.far.x, 1e-3));
    return 1.0 - clouds.far.z * t * t * (3.0 - 2.0 * t);
}

// Whether the march itself lights the cloud with a lightning flash. Not on screen: the screen's
// march fills one pixel in sixteen a frame and a stroke is over in three, so the flash showed
// as a few specks, if at all, and then lingered. There the composite adds it each frame
// (`flash_glow` in cloud_composite.wgsl); the environment map keeps it here.
var<private> flash_in_march: bool = true;

// How much of its blue the sky's light loses on its way down through a deep deck.
const DEEP_GREY: f32 = 0.35;
// How much more cloud than the light march samples shades a point (see march_clouds).
const SELF_SHADOW: f32 = 2.0;

// Interleaved gradient noise: a per-pixel start offset that hides banding. Any 3x3 pixels of
// it hold an even spread of offsets, which the composite's tent filter averages away, but only
// among pixels that share one shift: so the pattern moves (Jimenez's 5.588238 px step) once
// for each pass over the blocks (`turn`), not every frame. Moved every frame, the sixteen
// pixels of a block each had their own shift and the image was plain noise: corduroy streaks
// down a storm wall's face at 1440p. A fixed pattern left wood-grain contours across smooth
// storm decks.
fn ign(px: vec2<f32>, turn: f32) -> f32 {
    let p = px + 5.588238 * turn;
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

// Transmittance of the air above camera-relative `rel` toward the clouds' key light. Not
// `sun_transmittance`: that follows the renderer's brightest light, which can be the other
// one (the moon under a storm's dimmed sun at dusk).
fn key_transmittance(rel: vec3<f32>) -> vec3<f32> {
    if (frame.planet.w <= 0.0) { return vec3(1.0); }
    let h = planet_height(rel);
    let mu = dot(normalize(rel - frame.planet.xyz), clouds.light_dir.xyz);
    return transmittance_to_space(h, mu) * sun_above_horizon(h, mu);
}

fn march_clouds(dir: vec3<f32>, steps: i32, light_steps: i32, jitter: f32) -> CloudResult {
    var r: CloudResult;
    r.radiance = vec3(0.0);
    r.transmittance = 1.0;
    r.front = clouds.layer.w;
    r.back = clouds.layer.w;
    if (clouds.params.x <= 0.001 || frame.planet.w <= 0.0) { return r; }

    let h0 = frame.camera_world.w;
    let base = clouds.layer.x;
    let top = clouds.layer.y;
    let inner = ray_shell(vec3(0.0), h0, dir, base);
    let outer = ray_shell(vec3(0.0), h0, dir, top);
    var t0 = 0.0;
    var t1 = 0.0;
    if (h0 < base) {
        if (ray_shell(vec3(0.0), h0, dir, 0.0).x > 0.0) { return r; }
        t0 = inner.y;
        t1 = outer.y;
    } else if (h0 > top) {
        if (outer.x <= 0.0) { return r; }
        t0 = outer.x;
        t1 = select(outer.y, inner.x, inner.x > 0.0);
    } else {
        t1 = select(outer.y, inner.x, inner.x > 0.0);
    }
    t1 = min(t1, clouds.layer.w);
    if (t1 <= t0) { return r; }

    let ldir = clouds.light_dir.xyz;
    let cos_t = dot(dir, ldir);
    let extinction = clouds.layer.z;
    // Light arriving at the clouds: the key light through the air above the entry point.
    let entry = dir * t0;
    let key = clouds.light.rgb * key_transmittance(entry + vec3(0.0, 50.0, 0.0));
    // Ambient: the clear sky above the clouds, the lit ground below.
    let sky = atmosphere(entry, vec3<f32>(0.0, 1.0, 0.0), 1e12, 6).radiance * clouds.light.rgb * 1.4;
    // Light bounced off the ground below. The ground's color only tints it (a meadow doesn't
    // turn the cloud base green), and under the deck itself the ground is in the cloud's
    // shadow (scaled per sample by the cover there).
    let albedo = weathered_ground();
    let ground_tint = mix(vec3(dot(albedo, vec3<f32>(0.2126, 0.7152, 0.0722))), albedo, 0.4);
    let ground_sun = ground_tint * key * saturate(ldir.y) * INV_PI;
    let ground_sky = ground_tint * sky * 0.4;
    // The sky's light that has come down through a deep deck: scattered so often on the way
    // that little of its blue is left. Taken at full blue, a thundercloud's base at dusk was
    // navy and the rain under it fell from a blue sky.
    let sky_through = mix(sky, vec3<f32>(dot(sky, vec3<f32>(0.2126, 0.7152, 0.0722))), DEEP_GREY);
    let fill = frame.ambient.rgb * clouds.shadow.z;

    // Big strides through empty air; on touching cloud, step back and walk it finely. Steps
    // also grow with distance (Nubis's adaptive stepping): cloud right by the camera, flying
    // through or past it, is walked in meters, not in one stride of hundreds of meters that
    // left a flight through cumulus a mess of jittered blotches.
    let len = t1 - t0;
    // A front's shelf cloud is a few hundred meters tall: the big strides would step over it
    // on most rays and leave it a speckle. Where the ray crosses its slab the strides stay fine.
    var shelf = vec2<f32>(1e12, -1e12);
    if (clouds.front.w > 0.0 && h0 < base) {
        let over = ray_shell(vec3(0.0), h0, dir, base + SHELF_TALL_M).y;
        let along = dot(dir.xz, clouds.front.xy);
        let toward = select(along, 1e-4, abs(along) < 1e-4);
        let a = (-SHELF_BACK_M - clouds.front.z) / toward;
        let b = (SHELF_DEEP_M + 600.0 - clouds.front.z) / toward;
        shelf = vec2<f32>(max(t0, min(a, b)), min(min(t1, over), max(a, b)));
    }
    let coarse_far = clamp(len / f32(steps) * 1.5, 40.0, 1200.0);
    let fine_far = clamp(len / f32(steps) * 0.5, 20.0, 300.0);
    var t = t0 + min(coarse_far, max(t0 * 0.3, 24.0)) * jitter;
    var fine = false;
    var empty = 0;
    var hit = false;
    var last = 0.0;
    for (var i = 0; i < steps * 2; i++) {
        if (t >= t1) { break; }
        let fine_dt = min(fine_far, max(t * 0.1, 6.0));
        var coarse_dt = min(coarse_far, max(t * 0.3, 24.0));
        if (t < shelf.y) {
            if (t >= shelf.x) {
                coarse_dt = min(coarse_dt, max(fine_dt, 250.0));
            } else {
                coarse_dt = min(coarse_dt, shelf.x - t + fine_dt * jitter);
            }
        }
        let p = dir * t;
        let h = planet_height(p);
        let w = weather_at_smooth(p.xz);
        let coarse = cloud_density(p, h, w, false);
        if (coarse <= 0.0) {
            if (fine) {
                empty += 1;
                if (empty > 8) { fine = false; }
                last = fine_dt;
            } else {
                last = coarse_dt;
            }
            t += last;
            continue;
        }
        if (!fine) {
            fine = true;
            empty = 0;
            t = max(t - last + fine_dt * jitter, t0);
            continue;
        }
        empty = 0;
        let dt = fine_dt;
        let d = cloud_density(p, h, w, true);
        let share = near_share(p);
        if (d > 0.0 && share > 0.0) {
            let sigma = d * extinction;
            // Optical depth toward the light over samples that double in length, 1.24 km in
            // all however many there are (5 on screen: 40 m to 640 m), so the environment
            // map's cheaper 2-sample march sees as much cloud toward the light as the screen
            // does (it used to reach only 120 m).
            let first = 1240.0 / (exp2(f32(light_steps)) - 1.0);
            // Far off the march strides hundreds of meters, and a tower is opaque within
            // twenty: the sample lands deep inside, where no sunlight is, though what the eye
            // sees is the tower's skin, in full sun. So a stride many optical depths long
            // stands for its slab seen from outside. The light is asked for where the ray
            // came into the cloud (found by halving the stride four times), not at the
            // sample: asked for at the sample, the lit face came out in terraces, one to
            // each shell of samples. What is left of the stride between that point and the
            // skin is not counted against the light (`own`), and the slab returns what a lit
            // surface of it would (half, for light and eye on the same side).
            // Without it a thunderhead's flank toward a low sun was as grey as its far side.
            let slab = smoothstep(1.0, 4.0, sigma * dt);
            var lp = p;
            var lh = h;
            var own_m = dt;
            if (slab > 0.0 && r.transmittance > 0.3) {
                var lo = t - dt;
                var hi = t;
                for (var k = 0; k < 4; k++) {
                    let m = 0.5 * (lo + hi);
                    let pm = dir * m;
                    if (cloud_density(pm, planet_height(pm), weather_at_smooth(pm.xz), false) > 0.0) {
                        hi = m;
                    } else {
                        lo = m;
                    }
                }
                lp = dir * hi;
                lh = planet_height(lp);
                own_m = dt * 0.0625;
            }
            var od = 0.0;
            var lt = 0.0;
            for (var j = 0; j < light_steps; j++) {
                let ls = first * exp2(f32(j));
                let q = lp + ldir * (lt + ls * 0.5);
                lt += ls;
                od += cloud_density(q, planet_height(q), weather_at(q.xz), j < 2) * ls;
            }
            // Two coarse samples further out: towers kilometers thick shade themselves.
            for (var j = 0; j < 2; j++) {
                let ls = 1500.0 * f32(j + 1);
                let q = lp + ldir * (lt + ls * 0.5);
                lt += ls;
                od += cloud_density(q, planet_height(q), weather_at(q.xz), false) * ls * 0.7;
            }
            od *= extinction;
            // Single scattering (strong forward lobe: silver linings) plus multiple scattering
            // as octaves that each reach deeper, scatter less and lose direction (Wrenninge
            // et al.): sunlit sides bright, shaded sides several times darker but never black.
            // Clouds scatter ~all light they absorb (albedo ≈ 1), so the higher orders carry
            // most of the energy of a thick cloud.
            // The march toward the light skips most detail noise and thins its far samples, so
            // it sees about half the cloud really there: without the doubling, heaps lit from
            // the side or seen from above looked evenly bright, with no shaded flanks.
            let own = min(od, sigma * own_m) * slab;
            let shade = (od - own) * SELF_SHADOW;
            var light = exp(-shade) * cloud_phase(cos_t, 1.0) * (1.0 - 0.5 * slab);
            var oa = 0.25;
            var ob = 1.2;
            var oc = 0.5;
            for (var o = 1; o < 4; o++) {
                light += ob * cloud_phase(cos_t, oc) * exp(-shade * oa);
                oa *= 0.25;
                ob *= 0.6;
                oc *= 0.5;
            }
            // Deep in a thick cloud the octaves die out exponentially, but sunlight still
            // diffuses down through it like through frosted glass, white and without direction:
            // two-stream transmittance 1 / (1 + 0.75 (1 - g) τ), g ≈ 0.85. Without it a storm
            // deck's base was lit only by the blue sky and turned navy.
            // Under the moon the light keeps some of its forward bias through the first few
            // optical depths: seen from below, a deck of moderate depth glows broadly where the
            // moon is behind it. Without it a moonlit deck was one flat grey and the moon behind
            // it left no trace. Only a gain, as from the lit side the same light comes back
            // diffusely reflected (dimming it made sunlit heaps grey); and not by day, when
            // the octaves above and the bright sky around already give the sun its glow, and the
            // extra light flattened the heaps' shading and filled in their shadows.
            let aureole = 1.0 + clouds.shadow.w * max(4.0 * PI * hg(cos_t, 0.5 * exp(-0.15 * od)) - 1.0, 0.0);
            light = max(light, saturate(ldir.y + 0.05) * INV_PI / (1.0 + 0.11 * od) * aureole);
            // Dark edges facing the light ("powder"): fewer photons scattered back out.
            let powder = 1.0 - 0.45 * exp(-sigma * 150.0);
            // (Heights are the lit point's, as the light is.)
            var h01 = saturate((lh - base) / type_thickness(w.g));
            // An anvil hangs kilometers over the heaps the map holds under it: what counts
            // for its light is how high a sample stands in the sheet, not over those heaps
            // (taken as over them, all of it was a cloud top under the open sky, and its
            // underside shone white).
            if (clouds.cells.w > 0.5 && lh - base > type_thickness(w.g)) {
                h01 = saturate(1.0 - (base + ANVIL_TOP_M - lh) / ANVIL_DEEP_M);
            }
            // Rain clouds have dark bellies.
            let belly = 1.0 - 0.55 * saturate(w.b * 6.0) * (1.0 - h01);
            let cover = saturate(w.r * 1.2);
            // Under the deck the ground gets what the deck lets through, of the sky as of the sun.
            let ground_below = (ground_sun + ground_sky) * (1.0 - 0.85 * cover);
            // The ambient fill is light from all around: a cloud scattering nearly all it gets
            // shines with it as fog does (darkening it made night decks several times darker
            // than the fog under them).
            // The blue sky over the top diffuses down through a thick deck like the sun does
            // (the last term): without it an overcast's underside took only the sun's color
            // and a snowfall looked beige.
            // The sky's light comes from above: under a turret's overhang and down in the folds
            // between billows the cloud overhead hides most of it, while the tops see it all.
            // On a face turned from the sun that is all the relief there is: without it a storm
            // tower's shaded side was one smooth dark dome.
            let up = normalize(p - frame.planet.xyz);
            let above = cloud_density(lp + up * 120.0, lh + 120.0, w, false)
                + cloud_density(lp + up * 360.0, lh + 360.0, w, false);
            let sky_seen = mix(0.3, 1.0, exp(-1.5 * above));
            var s = key * light * powder * mix(belly, 1.0, 0.4)
                + mix(ground_below, sky * sky_seen, sqrt(h01)) * belly * (0.5 + 0.5 * h01) + fill
                + sky_through * (1.0 - sqrt(h01)) * mix(belly, 1.0, 0.4) / (1.0 + 0.11 * od);
            // A town's lamps light the cloud over it from below: its base glows their color,
            // less with every optical depth of cloud the light has had to climb through (the
            // same two streams as the sun's light coming down).
            if (clouds.glow.z > 0.0) {
                let climbed = sigma * max(h - base, 0.0) * 0.5;
                s += town_light(p.xz, h) * (GLOW_RETURNED * INV_PI) / (1.0 + 0.11 * climbed);
            }
            // Lightning lights the cloud from inside: the light diffuses through kilometers of
            // droplets, so the whole cloud base around the channel glows.
            if (clouds.flash.w > 0.0 && flash_in_march) {
                let to_flash = clouds.flash.xyz - p;
                let d2 = dot(to_flash, to_flash);
                s += vec3<f32>(0.75, 0.82, 1.0) * clouds.flash.w / (d2 + 90000.0)
                    * exp(-sqrt(d2) * 0.0007) * (2.0 / (4.0 * PI));
            }
            let tr = mix(1.0, exp(-sigma * dt), share);
            r.radiance += r.transmittance * s * (1.0 - tr);
            if (!hit && r.transmittance * tr < 0.97) {
                hit = true;
                r.front = t;
            }
            r.transmittance *= tr;
            if (r.transmittance < 0.15 && r.back >= clouds.layer.w) { r.back = t; }
            if (r.transmittance < 0.01) {
                // Treat the rest as opaque (keeps the sun disc from shining through
                // overcast), keeping the light gathered so far at full strength.
                r.radiance /= 1.0 - r.transmittance;
                r.transmittance = 0.0;
                break;
            }
        }
        last = dt;
        t += dt;
    }
    if (!hit) {
        r.transmittance = 1.0;
        r.radiance = vec3(0.0);
        return r;
    }
    r.back = min(max(r.back, r.front + 1.0), t1);
    // Far clouds fade toward the layer's draw distance.
    let fade = 1.0 - smoothstep(clouds.layer.w * 0.75, clouds.layer.w, r.front);
    let vis = clouds.params.x * fade;
    // Air between the camera and the cloud: dims it and adds haze in front of it. Under a
    // deck that haze lies in the clouds' shadow and takes their grey light instead of the
    // sun's; lit by the sun over tens of kilometers it glowed tan along the horizon.
    let air = atmosphere(vec3(0.0), dir, r.front, 6);
    let sunlit = select(sun_under_clouds(dir, r.front), 1.0, h0 > top);
    let deck = r.radiance / max(1.0 - r.transmittance, 1e-3);
    let haze = air.radiance * frame.sun_color.rgb * sunlit
        + (vec3(1.0) - air.transmittance) * deck * (1.0 - sunlit) * 0.8;
    r.radiance = (r.radiance * air.transmittance + haze * (1.0 - r.transmittance)) * vis;
    r.transmittance = mix(1.0, r.transmittance, vis);
    return r;
}

// How much of the air along `dir` out to `t` (m) the sun reaches through the clouds above
// it, 0..1.
// The stretches it looks at lie at the same distances on every ray (each 35% longer than the
// one before, 66 km in all), and only the last one is cut at `t`. Four stretches that were
// quarters of `t` slid along the ray with it: under a storm's deck, whose lumpy base sets `t`,
// one row of pixels counted the sunlit air before the front and the next did not, and the
// haze under the deck came out in level stripes of tan and grey.
fn sun_under_clouds(dir: vec3<f32>, t: f32) -> f32 {
    var lit = 0.0;
    var a = 0.0;
    var b = 300.0;
    for (var i = 0; i < 18; i++) {
        if (a >= t) { break; }
        let e = select(min(b, t), t, i == 17);
        let p = dir * (0.5 * (a + e));
        lit += (1.0 - 0.9 * saturate(weather_at(p.xz).r * 1.2)) * (e - a);
        a = e;
        b *= 1.35;
    }
    return lit / max(t, 1.0);
}

// How much rain the march counts out to `t` meters along a ray: the rain fades in from
// `veil.x` to `veil.y` (up close it is particles), so this is the integral of that fade.
// The composite's `rain_reach` is the same, so it can place the rain the march found.
fn veil_reach(t: f32) -> f32 {
    let span = max(clouds.veil.y - clouds.veil.x, 1.0);
    let x = saturate((t - clouds.veil.x) / span);
    return span * (x * x * x - 0.5 * x * x * x * x) + max(t - clouds.veil.y, 0.0);
}

// The distance `veil_reach` counts `reach` meters of rain out to.
fn veil_reach_inverse(reach: f32) -> f32 {
    let span = max(clouds.veil.y - clouds.veil.x, 1.0);
    if (reach >= 0.5 * span) { return clouds.veil.y + reach - 0.5 * span; }
    // Inside the fade x³ - x⁴/2 rises steadily over 0..1.
    var lo = 0.0;
    var hi = 1.0;
    for (var i = 0; i < 10; i++) {
        let m = 0.5 * (lo + hi);
        if (span * (m * m * m - 0.5 * m * m * m * m) < reach) { lo = m; } else { hi = m; }
    }
    return clouds.veil.x + span * 0.5 * (lo + hi);
}

// The rain march's far steps: up to 16 of 2.5 km, out to `RAIN_FAR_M`.
const RAIN_FAR_M: f32 = 40000.0;
const RAIN_FAR_STEPS: i32 = 16;

// Edge `i` of the rain march's `steps` steps: `near` steps from `t0` to `tn`, then steps
// whose edges lie `stride` apart from `origin` on, at the same distances on every ray, with
// the last one cut at `t1`. As even shares of the way to `t1` the far steps all slid along
// the ray with it, and `t1` is where the ray meets the clouds' lumpy base: a squall line's
// narrow core was caught by one row of pixels and missed by the next, and the curtain under
// a far front came out in level stripes.
fn shaft_edge(i: i32, near: i32, steps: i32, t0: f32, tn: f32, t1: f32, origin: f32, stride: f32) -> f32 {
    if (i <= near && near > 0) { return mix(t0, tn, f32(i) / f32(near)); }
    if (i >= steps) { return t1; }
    return clamp(origin + f32(i - near) * stride, tn, t1);
}

// The light the underside of the clouds over camera-relative `at` gives off, shaded as the
// march shades a cloud's base (rgb), and how much of a deck stands over the spot (a). `w` is
// the weather there.
fn light_under_deck(at: vec3<f32>, w: vec4<f32>) -> vec4<f32> {
    let up = normalize(at - frame.planet.xyz);
    let base_p = at + up * (clouds.layer.x - planet_height(at));
    // From the weather map alone, not the cloud's own lumps: the light under a deck is the
    // sum of kilometers of it, and one sample's lump or gap banded the rain from ray to ray.
    let mean_density = 0.5 * w.r * w.a * (1.0 + 1.5 * smoothstep(0.55, 0.9, w.g));
    // As deep as the march's own look toward the light reaches (4.4 km).
    let od = mean_density * min(type_thickness(w.g), 4400.0) * clouds.layer.z;
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    let key = clouds.light.rgb * key_transmittance(base_p + up * 50.0);
    let sky = atmosphere(base_p, vec3<f32>(0.0, 1.0, 0.0), 1e12, 6).radiance * clouds.light.rgb * 1.4;
    let albedo = weathered_ground();
    let ground_tint = mix(vec3(dot(albedo, luma)), albedo, 0.4);
    let sun_up = saturate(clouds.light_dir.y);
    let ground_below = ground_tint * (key * sun_up * INV_PI + sky * 0.4) * (1.0 - 0.85 * saturate(w.r * 1.2));
    let sky_through = mix(sky, vec3(dot(sky, luma)), DEEP_GREY);
    let belly = 1.0 - 0.55 * saturate(w.b * 6.0);
    let through = mix(belly, 1.0, 0.4) / (1.0 + 0.11 * od);
    var light = ground_below * belly * 0.5 + frame.ambient.rgb * clouds.shadow.z
        + (sky_through + key * saturate(clouds.light_dir.y + 0.05) * INV_PI) * through;
    // Over a lit town the deck's underside shines with the lamps' light.
    light += town_light(base_p.xz, clouds.layer.x) * (GLOW_RETURNED * INV_PI);
    return vec4<f32>(light, smoothstep(0.2, 0.6, w.r));
}

// The light under the clouds that rain on `dir` is lit by: their underside's color, and how
// much of a deck there is. `c` is the clouds' own march along `dir`; `at_t` is how far out
// the rain seen on the ray falls on average, and `w` is the weather over that rain.
fn rain_deck(dir: vec3<f32>, c: CloudResult, at_t: f32, w: vec4<f32>) -> vec4<f32> {
    let cover = 1.0 - c.transmittance;
    var deck = vec4<f32>(c.radiance / max(cover, 1e-3), smoothstep(0.05, 0.6, cover));
    // A ray that runs low under the deck (down at the ground, or toward the horizon) sees no
    // cloud, or the deck tens of kilometers off through all the haze in between, or the sunlit
    // face of a storm's wall, yet the rain on it falls from the deck above it and is lit by
    // that deck's underside: work that out where the rain is. Lit by what the ray saw, that
    // rain showed as a blue band below the horizon, a pale stripe along it under every storm,
    // and a white block in the dark under a sunlit front.
    // Only for rays below 7 degrees up: a steeper one reaches the deck over its own rain.
    let up = normalize(-frame.planet.xyz);
    let low = 1.0 - smoothstep(0.06, 0.12, dot(dir, up));
    if (low > 0.0 && frame.planet.w > 0.0 && frame.camera_world.w < clouds.layer.x) {
        let over = light_under_deck(dir * at_t, w);
        deck = mix(deck, vec4<f32>(mix(deck.rgb, over.rgb, over.a), max(deck.a, over.a)), low);
    }
    return deck;
}

// How much the rain or snow falling under weather `w` hides per meter (`snow` 0..1).
// Visibility in rain: ~10 km at 1 mm/h, ~1 km at 50 mm/h; drizzle thins to nothing. Snow hides
// far more for the water it carries: ~1 km at 1 mm/h, ~500 m at 2.5 mm/h, under 300 m in a
// blizzard.
fn rain_extinction(w: vec4<f32>, snow: f32) -> f32 {
    let mm_h = w.b * 50.0;
    if (mm_h <= 0.0) { return 0.0; }
    return mix(0.00025 * pow(mm_h, 0.65), 0.003 * pow(mm_h, 0.7), snow) * saturate(mm_h * 10.0);
}

// How far downwind of where it now hangs a streak of rain left the cloud, per meter fallen:
// the storm travels with the wind aloft and the rain under it lags behind, so its streaks
// lean.
const SHAFT_LEAN: f32 = 0.45;
// How much of the sunlight falling on a storm's rain shaft comes back out of it, over what
// one scattering gives (drops scatter many times and absorb nothing).
const RAIN_SUN: f32 = 1.6;

// The rain `t` along `dir` (the weather over it in rgb+a as `weather_at` gives it, and its
// extinction in the fifth place, here `.w` of the second vector). Under thunderstorm cells
// the rain hangs in streaks that lean back from the storm's way, thick and thin side by
// side, and from a dying cell it dries up on the way down (virga); under every other
// cloud it is the even veil the map says.
struct RainAt {
    w: vec4<f32>,
    sigma: f32,
}

fn rain_at(dir: vec3<f32>, t: f32, h0: f32, base: f32, snow: f32) -> RainAt {
    var xz = dir.xz * t;
    if (clouds.cells.w < 0.5) {
        let w = weather_at(xz);
        return RainAt(w, rain_extinction(w, snow));
    }
    let h = h0 + dir.y * t;
    let fallen = clamp(base - h, 0.0, base);
    xz += clouds.cells.xy * (SHAFT_LEAN * fallen);
    let w = weather_at(xz);
    var sigma = rain_extinction(w, snow);
    if (sigma > 0.0) {
        let streak = textureSampleLevel(shape_noise, linear_repeat,
            vec3<f32>(xz.x + clouds.noise.x, 0.0, xz.y + clouds.noise.z) / 5200.0 + vec3(0.21, 0.37, 0.69), 0.0);
        // (Thinner than the map's even rain by two thirds: a single shaft is seen from the side,
        // and at the full figure it stood as a solid slab with ruled edges.)
        sigma *= 0.3 * max(2.8 * (streak.g * 0.6 + streak.b * 0.4) - 0.7, 0.04);
        let virga = storm_at(xz).a;
        if (virga > 0.0) {
            sigma *= mix(1.0, smoothstep(0.25, 0.9, saturate(h / base)), virga);
        }
    }
    return RainAt(w, sigma);
}

// Rain or snow falling below the clouds: grey curtains in the distance, and in snowfall a
// white-out a few hundred meters away. Starts a little away from the camera (`clouds.veil`):
// rain right around the player is particles and fog, snow only the flakes close by.
// `c` is the clouds' own march along `dir`: the rain stops at their front and is lit by their
// underside (`rain_deck`). The rain's light is the same all along the ray, so the march only
// adds up how much of it reaches the camera, and the light is worked out only for rays that
// meet any rain: most rays meet none, and in dry weather none do (`clouds.veil.w`).
fn rain_shafts(dir: vec3<f32>, c: CloudResult) -> CloudResult {
    var r: CloudResult;
    r.radiance = vec3(0.0);
    r.transmittance = 1.0;
    r.front = clouds.layer.w;
    r.back = clouds.layer.w;
    let h0 = frame.camera_world.w;
    let base = clouds.layer.x;
    // Climbing up into the cloud base the rain below fades out over 300 m instead of
    // vanishing the moment the camera crosses the base.
    let below_base = 1.0 - smoothstep(base, base + 300.0, h0);
    if (clouds.detail.w < 0.5 || clouds.veil.w < 0.5 || clouds.params.x <= 0.001
        || frame.planet.w <= 0.0 || below_base <= 0.0) {
        return r;
    }
    let max_t = c.front;
    var t0 = clouds.veil.x;
    var t1 = min(max_t, RAIN_FAR_M);
    let shell = ray_shell(vec3(0.0), h0, dir, base);
    if (h0 <= base) {
        if (shell.y > 0.0) { t1 = min(t1, shell.y); }
    } else {
        // Above the base the rain starts where the ray comes down through it.
        if (shell.x <= 0.0) { return r; }
        t0 = max(t0, shell.x);
    }
    let ground = ray_shell(vec3(0.0), h0, dir, 0.0);
    if (ground.x > 0.0) { t1 = min(t1, ground.x); }
    if (t1 <= t0) { return r; }
    let snow = clouds.veil.z;
    // Snow hides the view within a few hundred meters, so it gets four more steps over its
    // first 2 km: the far steps are kilometers long.
    let tn = select(t0, min(t1, mix(t0, 2000.0, snow)), snow > 0.0);
    let near = select(0, 4, tn > t0 + 1.0);
    let origin = mix(clouds.veil.x, 2000.0, snow);
    let stride = (RAIN_FAR_M - origin) / f32(RAIN_FAR_STEPS);
    let steps = near + clamp(i32(ceil((t1 - origin) / stride)), 1, RAIN_FAR_STEPS);
    // Each step counts its sample's rain times the fade's integral over the step (the
    // fade changes a lot within one step), in "meters of rain" as `veil_reach` counts them.
    var od: array<f32, 20>;
    var reach: array<f32, 21>;
    reach[0] = veil_reach(t0);
    var total = 0.0;
    // The share of the rain's light that reaches the camera: each step's opacity, dimmed by
    // the rain in front of it.
    var seen = 0.0;
    // Each step takes the rain at its two ends and its middle, not at one spot: a squall
    // line's core is narrower than a far step, and as the steps slid along the rays from one
    // row of pixels to the next, a single sample fell in and out of it: the curtain under a
    // far front came out in level bands.
    let first = rain_at(dir, t0, h0, base, snow);
    var w_a = first.w;
    var s_a = first.sigma * below_base;
    // The rain the camera sees, each step by its share of `seen`: the weather over it, how
    // far out it is (in meters of rain) and how much of the air in front of it the sun
    // reaches. Its light is worked out from these. Taken at the one spot where the veil
    // reaches half its opacity, the light jumped from ray to ray wherever that spot jumped
    // from thin rain close by to the core behind it: a far front's rain stood under it in
    // flat columns with ruled edges, and along the horizon in a pale strip.
    var w_seen = vec4<f32>(0.0);
    var reach_seen = 0.0;
    var sun_seen = 0.0;
    var sun_m = t0 * (1.0 - 0.9 * saturate(w_a.r * 1.2));
    for (var i = 0; i < steps; i++) {
        let a = shaft_edge(i, near, steps, t0, tn, t1, origin, stride);
        let b = shaft_edge(i + 1, near, steps, t0, tn, t1, origin, stride);
        reach[i + 1] = veil_reach(b);
        let mid = rain_at(dir, 0.5 * (a + b), h0, base, snow);
        let end = rain_at(dir, b, h0, base, snow);
        let w_m = mid.w;
        let w_b = end.w;
        let s_m = mid.sigma * below_base;
        let s_b = end.sigma * below_base;
        let sigma = 0.25 * (s_a + 2.0 * s_m + s_b);
        let open = (1.0 - 0.9 * saturate(w_m.r * 1.2)) * (b - a);
        od[i] = 0.0;
        if (sigma > 0.0) {
            od[i] = sigma * (reach[i + 1] - reach[i]);
            let tr = exp(-od[i]);
            let part = r.transmittance * (1.0 - tr);
            seen += part;
            r.transmittance *= tr;
            total += od[i];
            // Where in the step its light comes from: the middle of thin rain, the near
            // end of rain too thick to see into.
            let into = select(0.5, 1.0 / od[i] - tr / (1.0 - tr), od[i] > 1e-3);
            w_seen += (s_a * w_a + 2.0 * s_m * w_m + s_b * w_b) * (0.25 * part / sigma);
            reach_seen += part * mix(reach[i], reach[i + 1], into);
            sun_seen += part * (sun_m + into * open) / max(mix(a, b, into), 1.0);
        }
        sun_m += open;
        s_a = s_b;
        w_a = w_b;
    }
    if (total < 1e-5) {
        r.transmittance = 1.0;
        return r;
    }
    // Where the rain's optical depth reaches 10% and 90% of its total, each step's share spread
    // evenly over the step's meters of rain. Unlike the first and last wet sample these slide
    // smoothly as the samples move along the ray from pixel to pixel, so far hills don't get
    // bands of veil; the composite reads them back the same way (`rain_share`).
    let lo = total * 0.1;
    let hi = total * 0.9;
    var front_r = reach[0];
    var back_r = reach[steps];
    var sum = 0.0;
    var found = false;
    for (var i = 0; i < steps; i++) {
        let next = sum + od[i];
        let per_depth = (reach[i + 1] - reach[i]) / max(od[i], 1e-12);
        if (!found && next >= lo) {
            front_r = reach[i] + (lo - sum) * per_depth;
            found = true;
        }
        if (next >= hi) {
            back_r = reach[i] + (hi - sum) * per_depth;
            break;
        }
        sum = next;
    }
    r.front = veil_reach_inverse(front_r);
    r.back = veil_reach_inverse(back_r);
    let at_t = veil_reach_inverse(reach_seen / seen);
    let deck = rain_deck(dir, c, at_t, w_seen / seen);
    let sky = atmosphere(vec3(0.0), vec3<f32>(0.0, 1.0, 0.0), 1e12, 6).radiance * clouds.light.rgb;
    // Rain is lit by the grey light under the clouds and a little by the sun from the side.
    let open_sky = sky * 0.55 + clouds.light.rgb * saturate(clouds.light_dir.y) * INV_PI * 0.06 + frame.ambient.rgb;
    // Under a deck the rain sees the deck above and the darker ground below: a little
    // darker than the deck's underside, less so over fresh snow.
    let below = mix(0.7, 0.9, saturate(frame.surface_open.z * SURFACE_SNOW_SCALE_M * 10.0));
    var lit = mix(open_sky, deck.rgb * below + frame.ambient.rgb, deck.a);
    // The rain shaft of a single storm stands in the open: a low sun shines in under the
    // anvil and lights it from the side (pale against the dark base, with the sun behind
    // the eye; a glowing veil, looking toward the sun). A high sun leaves it in the storm's
    // own shadow, slate grey.
    if (clouds.cells.w > 0.5) {
        let at = dir * at_t;
        let h_at = h0 + dir.y * at_t;
        let l = clouds.light_dir.xyz;
        let run = l.xz / max(l.y, 0.03);
        // Where the light's ray to that rain comes down through the cloud base, and
        // through the anvils' height.
        let under = weather_at(at.xz + run * max(base - h_at, 0.0)).r;
        let anvil = storm_at(at.xz + run * max(base + ANVIL_TOP_M - 0.5 * ANVIL_DEEP_M - h_at, 0.0)).r;
        let sunlit = (1.0 - smoothstep(0.35, 0.8, under)) * (1.0 - smoothstep(0.1, 0.5, anvil));
        let phase = 0.6 * 0.0796 + 0.4 * hg(dot(dir, l), 0.7);
        lit += clouds.light.rgb * key_transmittance(at + vec3<f32>(0.0, 50.0, 0.0)) * (sunlit * phase * RAIN_SUN);
        // A shaft is streaks side by side, some catching more light than others: lit
        // evenly, it stood under the storm as a sheet of card.
        let fell = at.xz + clouds.cells.xy * (SHAFT_LEAN * clamp(base - h_at, 0.0, base));
        let fine = textureSampleLevel(shape_noise, linear_repeat,
            vec3<f32>(fell.x + clouds.noise.x, 0.0, fell.y + clouds.noise.z) / 1900.0 + vec3(0.63, 0.11, 0.29), 0.0);
        lit *= 0.62 + 0.76 * (fine.g * 0.5 + fine.b * 0.5);
    }
    r.radiance = lit * seen;
    // The air in front dims the veil and adds its own light. Under the deck that air is lit
    // as the veil is, by the deck's grey (dimming alone turned far rain and snow tan); the
    // air before a far front stands in the sun and is as blue as the air before the front's
    // clouds (`sun_under_clouds`), or their rain stood out of them in another color.
    let air = atmosphere(vec3(0.0), dir, at_t, 4);
    let shaded = deck.a * (1.0 - sun_seen / seen);
    let haze = mix(air.radiance * frame.sun_color.rgb, (vec3(1.0) - air.transmittance) * lit, shaded);
    r.radiance = (r.radiance * air.transmittance + haze * (1.0 - r.transmittance)) * clouds.params.x;
    r.transmittance = mix(1.0, r.transmittance, clouds.params.x);
    r.rain = select(-log(max(r.transmittance, 1e-30)), total, clouds.params.x >= 1.0);
    return r;
}

// ---------------------------------------------------------------- dust
fn dust_air() -> DustAir {
    return DustAir(clouds.dust_front, clouds.dust_level, clouds.noise, vec4<f32>(clouds.light.rgb, 0.0), clouds.light_dir);
}

// Whether the march draws all the dust along a ray (the environment map), or only what lies
// beyond the composite's reach (the screen: `fs_dust` in cloud_composite.wgsl draws the dust
// close by at full resolution, in front of what each pixel shows).
var<private> dust_whole: bool = true;

// The dust along `dir`: a sandstorm's wall seen from afar, the brown air inside it, a haze of
// dust to the horizon. `front` is where it starts to show and `back` where it has hidden
// what lies behind (or, for a haze that never does, where the ray leaves it), so a hill
// inside it is veiled by its share (`fs_geo`).
//
// Long strides through thin dust; on meeting a wall, step back and walk its face finely, as
// the clouds are walked: a stride of 600 m at 5 km stepped over the billows of its face and
// top, and left them a blur.
fn march_dust(dir: vec3<f32>, jitter: f32) -> CloudResult {
    var r: CloudResult;
    r.radiance = vec3(0.0);
    r.transmittance = 1.0;
    r.front = clouds.layer.w;
    r.back = clouds.layer.w;
    let d = dust_air();
    if (!dust_present(d) || clouds.params.x <= 0.001 || frame.planet.w <= 0.0) { return r; }
    let h0 = frame.camera_world.w;
    let ceiling = h0 - d.level.w + DUST_CEILING_M;
    let out = ray_shell(vec3(0.0), h0, dir, ceiling);
    var t0 = 0.0;
    var t1 = out.y;
    if (h0 > ceiling) {
        if (out.x <= 0.0) { return r; }
        t0 = out.x;
    }
    let ground = ray_shell(vec3(0.0), h0, dir, 0.0).x;
    if (ground > 0.0) { t1 = min(t1, ground); }
    t1 = min(t1, clouds.layer.w);
    if (!dust_whole) { t0 = max(t0, DUST_NEAR_M); }
    if (t1 <= t0) { return r; }

    let cos_t = dot(dir, d.light_dir.xyz);
    // Only a ray at the sun has to know how little the dust lets through once it has hidden
    // what lies behind: the sun's disc shows through ten optical depths, nothing else does.
    let at_sun = cos_t > 0.9997;
    let key = clouds.light.rgb * key_transmittance(dir * t0 + vec3(0.0, 50.0, 0.0));
    let sky = dust_sky_light(d, h0) * clouds.light.rgb;
    var t = t0 + max(t0 * 0.12, 30.0) * jitter;
    var fine = false;
    var thin = 0;
    var last = 0.0;
    var hit = false;
    var seen = t0;
    for (var i = 0; i < 128; i++) {
        if (t >= t1) { break; }
        let coarse_dt = max(t * 0.12, 30.0);
        let p = dir * t;
        let h = dust_height(d, p);
        let sigma = dust_sigma(d, shape_noise, p, h, 2);
        // Fine steps hide a quarter each at most and are no finer than a pixel is deep; through
        // thin dust they lengthen (at one length a ray along the wall's ragged foot ran out
        // of steps and left a hole), but not to a stride: the walk up to the face must not
        // step over it.
        let fine_dt = clamp(0.25 / max(sigma, 1e-6), max(t * 0.008, 8.0), max(t * 0.02, 16.0));
        let dense = sigma * coarse_dt > 0.5;
        if (dense && !fine) {
            fine = true;
            thin = 0;
            t = max(t - last + fine_dt * jitter, t0);
            last = 0.0;
            continue;
        }
        if (fine && !dense) {
            thin += 1;
            if (thin > 6) { fine = false; }
        } else {
            thin = 0;
        }
        let dt = select(coarse_dt, fine_dt, fine);
        let share = select(dust_far_share(t), 1.0, dust_whole);
        let tau = sigma * share * dt;
        if (tau > 1e-4) {
            let tr = exp(-tau);
            // Past where the dust has hidden all but a hundredth, its own light no longer
            // shows, but what it lets through still counts: the sun is a hundred thousand
            // times brighter than the dust, and shows as a pale disc through ten optical
            // depths of it.
            if (r.transmittance >= 0.01) {
                let s = dust_light(d, shape_noise, p, h, sigma, key, sky, cos_t, 3);
                r.radiance += r.transmittance * s * (1.0 - tr);
                if (r.transmittance * tr < 0.01) { r.radiance /= 1.0 - r.transmittance * tr; }
            }
            if (!hit && r.transmittance * tr < 0.97) {
                hit = true;
                r.front = t;
            }
            r.transmittance *= tr;
            seen = t + dt;
            if (r.transmittance < 0.15 && r.back >= clouds.layer.w) { r.back = t; }
            if (r.transmittance < select(0.01, 1e-7, at_sun)) {
                r.transmittance = 0.0;
                break;
            }
        }
        last = dt;
        t += dt;
    }
    if (!hit) {
        r.transmittance = 1.0;
        r.radiance = vec3(0.0);
        return r;
    }
    r.back = min(max(min(r.back, seen), r.front + 1.0), t1);
    let fade = 1.0 - smoothstep(clouds.layer.w * 0.75, clouds.layer.w, r.front);
    let vis = clouds.params.x * fade;
    // The air between the camera and the dust: in the wall's shadow where a low sun stands
    // behind it (lit all the way, the evening air before a wall glowed and the wall behind
    // it looked like haze).
    let air = atmosphere(vec3(0.0), dir, r.front, 6);
    let lit = 0.5 * (exp(-dust_shadow_depth(d, shape_noise, dir * r.front * 0.35))
        + exp(-dust_shadow_depth(d, shape_noise, dir * r.front * 0.8)));
    r.radiance = (r.radiance * air.transmittance
        + air.radiance * clouds.light.rgb * mix(0.15, 1.0, lit) * (1.0 - r.transmittance)) * vis;
    r.transmittance = mix(1.0, r.transmittance, vis);
    return r;
}

// `c` (clouds and rain) with the dust along the ray: in front of them where it starts nearer.
fn with_dust(c: CloudResult, dust: CloudResult) -> CloudResult {
    if (dust.transmittance >= 1.0) { return c; }
    var o = c;
    if (dust.front <= c.front) {
        o.radiance = dust.radiance + c.radiance * dust.transmittance;
        o.front = dust.front;
        // Dust that hides what is behind it ends the span; a haze shares it with the cloud.
        if (dust.transmittance < 0.15 || c.transmittance >= 1.0) {
            o.back = dust.back;
        } else {
            o.back = max(dust.back, c.back);
        }
    } else {
        o.radiance = c.radiance + dust.radiance * c.transmittance;
    }
    o.transmittance = c.transmittance * dust.transmittance;
    return o;
}

// Clouds plus rain shafts in front of them, and the dust in the air. `front` and `back`
// stay the clouds' and the dust's own; the rain's span is kept apart so hills inside the rain
// are veiled by the rain in front of them.
fn clouds_and_rain(dir: vec3<f32>, steps: i32, light_steps: i32, jitter: f32) -> CloudResult {
    var c = march_clouds(dir, steps, light_steps, jitter);
    c.rain_front = clouds.layer.w;
    c.rain_back = clouds.layer.w;
    let s = rain_shafts(dir, c);
    if (s.transmittance < 1.0) {
        c.radiance = s.radiance + c.radiance * s.transmittance;
        c.transmittance *= s.transmittance;
        c.rain = s.rain;
        c.rain_front = s.front;
        c.rain_back = s.back;
    }
    return with_dust(c, march_dust(dir, jitter));
}

// The open ground's color as the weather leaves it (`frame.surface_open`): snow whitens it
// and rain darkens it. The cloud bases and the far ground in the environment map (which lights
// the fog and everything from below) see this, so in a snowfall the valley is lit from below by
// white snow rather than a green planet, and the falling snow hazes white instead of tan.
fn weathered_ground() -> vec3<f32> {
    let open = frame.surface_open;
    let snow = saturate(open.z * SURFACE_SNOW_SCALE_M * 10.0);
    let wet = mix(1.0, 0.6, saturate(open.x));
    return mix(frame.ground.rgb * wet, vec3<f32>(0.8), snow);
}

// The planet's surface far away (as in sky.wgsl).
fn planet_ground(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let p = dir * t;
    let n = normalize(p - frame.planet.xyz);
    let sun = frame.sun_dir.xyz;
    let n_dot_l = dot(n, sun);
    let sun_light = frame.sun_color.rgb * sun_transmittance(p + n * 10.0) * saturate(n_dot_l);
    let sky_light = frame.sun_color.rgb * 0.12 * smoothstep(-0.15, 0.3, n_dot_l);
    let albedo = weathered_ground();
    return albedo * (sun_light + sky_light) * INV_PI + frame.ambient.rgb * albedo;
}

// The sky without sun disc, moon, stars or clouds (cd/m², not pre-exposed).
fn clear_sky(dir: vec3<f32>) -> vec3<f32> {
    let a = atmosphere(vec3(0.0), dir, 1e12, 16);
    // The sky over a sea of fog is lit by the whole sun, however little of it reaches the
    // camera down in the fog.
    let c = a.radiance * frame.sun_color.rgb * max(clouds.sea.w, 1.0);
    if (a.ground_t > 0.0) {
        return c + planet_ground(dir, a.ground_t) * a.transmittance;
    }
    // Night sky floor (airglow), params.w = how dark the night is.
    return c + vec3(0.002, 0.003, 0.006) * clouds.params.w;
}

fn camera_dir(uv: vec2<f32>) -> vec3<f32> {
    if (frame.exposure.w > 0.5) {
        return normalize(-frame.inv_view[2].xyz);
    }
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    let p = frame.inv_view_proj * ndc;
    return normalize(p.xyz / p.w);
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> FullscreenOut {
    return fullscreen_vertex(i, 0.0);
}

struct MarchOut {
    @location(0) color: vec4<f32>,   // pre-exposed radiance, transmittance
    @location(1) depth: vec4<f32>,   // cloud front, back (km), rain optical depth, rain 10% (km)
    @location(2) sky: vec4<f32>,     // pre-exposed clear sky, rain 90% (km)
};

// Which pixel of each block of the cloud image this frame's march covers (see
// cloud_reproject.wgsl): x, y within the block, block side; then the image's size.
struct MarchSlot {
    offset: vec4<f32>,
    size: vec4<f32>,
    turn: vec4<f32>, // y: which pass over the blocks this is (0..63)
};
@group(2) @binding(0) var<uniform> slot: MarchSlot;

// Low-resolution march of the whole view (no scene depth; composited per pixel later), one
// pixel of each block of the cloud image per frame.
@fragment
fn fs_march(in: FullscreenOut) -> MarchOut {
    let px = floor(in.position.xy) * slot.offset.z + slot.offset.xy + 0.5;
    let dir = camera_dir(px / slot.size.xy);
    flash_in_march = false;
    dust_whole = false;
    let r = clouds_and_rain(dir, i32(clouds.light.w), i32(clouds.light_dir.w), ign(px, slot.turn.y));
    var out: MarchOut;
    out.color = vec4<f32>(min(pre_expose(r.radiance), vec3(60000.0)), r.transmittance);
    out.depth = vec4<f32>(r.front * 0.001, r.back * 0.001, r.rain, r.rain_front * 0.001);
    out.sky = vec4<f32>(min(pre_expose(clear_sky(dir)), vec3(60000.0)), r.rain_back * 0.001);
    return out;
}

// The sea of fog (cloud_composite.wgsl draws it) over the sky map's light `c` from `dir`: seen
// from inside, the fog's own even light takes the sky's place all round, which is what lights
// the ground under it; from above, the low country is a bright floor.
fn sea_over(c: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let depth = clouds.sea.y;
    let sigma = clouds.sea.z;
    if (depth <= 0.0 || sigma <= 0.0) { return c; }
    let u0 = clouds.sea.x / depth;
    let over = sigma * depth * sea_column(clamp(u0, 0.0, 1.0));
    let tau_all = sigma * depth * SEA_COLUMN_ALL;
    // The level sea along this direction: up to its top, or down to its floor.
    var tau = 0.0;
    if (dir.y >= 0.0) {
        if (u0 <= 0.0) { return c; }
        tau = over / max(dir.y, 0.03);
    } else {
        tau = (tau_all - over) / max(-dir.y, 0.03);
    }
    let through = exp(-tau);
    let key_dir = clouds.light_dir.xyz;
    let mu0 = max(key_dir.y, 0.06);
    let key = clouds.light.rgb * sun_transmittance(vec3<f32>(0.0, 20.0, 0.0)) * saturate(key_dir.y * 12.0 + 0.3);
    var sky_up = frame.ambient.rgb;
    if (frame.planet.w > 0.0) {
        let zenith = normalize(-frame.planet.xyz);
        sky_up += atmosphere_sky_irradiance(max(frame.camera_world.w, 0.0), dot(zenith, key_dir)) * clouds.light.rgb;
    }
    // (As `fs_sea` has it: `SEA_SKY_COLOR`.)
    sky_up = mix(vec3<f32>(dot(sky_up, vec3<f32>(0.2126, 0.7152, 0.0722))), sky_up, 0.55);
    sky_up = sea_sky_under_cover(sky_up, key, key_dir.y, smoothstep(0.3, 0.8, clouds.background.x));
    let glow = key * mu0 * INV_PI * sea_streams(tau_all, over, 1.0 / (0.5 + mu0))
        + sky_up * sea_streams(tau_all, over, 1.0);
    return c * through + glow * SEA_ALBEDO * (1.0 - through);
}

// Environment map (ambient light and reflections): clear sky with cheaper clouds over it,
// not pre-exposed.
@vertex
fn vs_env(@builtin(vertex_index) i: u32) -> FullscreenOut {
    return fullscreen_vertex(i, 0.5);
}

@fragment
fn fs_env(in: FullscreenOut) -> @location(0) vec4<f32> {
    let dir = equirect_to_dir(in.uv);
    let texel = vec2<f32>(abs(dpdx(in.uv.x)), abs(dpdy(in.uv.y)));
    let steps = i32(clouds.params.z);
    let ground_t = ray_shell(vec3(0.0), frame.camera_world.w, dir, 0.0).x;
    if (ground_t > 0.0 && frame.planet.w > 0.0) {
        // The ground far away, lit by the sky above it as it is now (overcast skies light it
        // softly instead of leaving it black) and by the sun through the clouds.
        let up = normalize(vec3<f32>(dir.x, -dir.y + 0.7, dir.z));
        let r = clouds_and_rain(up, steps, 2, 0.5);
        let sky_up = r.radiance + clear_sky(up) * r.transmittance;
        let a = atmosphere(vec3(0.0), dir, 1e12, 8);
        // Under a deck the far ground, and the haze in front of it, lie in the clouds'
        // shadow too.
        let shade = mix(0.2, 1.0, r.transmittance);
        let lit = planet_ground(dir, ground_t) * shade + weathered_ground() * sky_up * 0.8;
        let haze = a.radiance * frame.sun_color.rgb * shade
            + (vec3(1.0) - a.transmittance) * sky_up * (1.0 - shade) * 0.8;
        // A sea of fog under the camera lies on that ground, behind the air's own haze (near
        // the horizon most of the light from below is that haze, and a sea that hid it left
        // everything above the fog in the dark); round the camera it is in front of both.
        let over_sea = clouds.sea.x <= 0.0;
        var c = haze + select(lit, sea_over(lit, dir), over_sea) * a.transmittance;
        // Dust between the camera and the ground: inside a sandstorm the light from below
        // is the dust's too.
        let dust = march_dust(dir, 0.5);
        c = dust.radiance + c * dust.transmittance;
        if (!over_sea) { c = sea_over(c, dir); }
        return vec4<f32>(min(c, vec3(60000.0)), 1.0);
    }
    if (abs(dir.y) > 0.25) {
        let r = clouds_and_rain(dir, steps, 2, 0.5);
        let c = sea_over(r.radiance + clear_sky(dir) * r.transmittance, dir);
        return vec4<f32>(min(c, vec3(60000.0)), 1.0);
    }
    // Near the horizon a ray crosses tens of kilometers of cloud layer in a few strides, so
    // one ray per texel lands on different noise from its neighbors and the map gets streaks
    // in azimuth, which the renderer's fog (lit by the horizon color) repeats down the whole
    // screen. Average four rays across the texel, with staggered strides and more of them.
    var c = vec3(0.0);
    for (var k = 0; k < 4; k++) {
        let o = (vec2<f32>(f32(k & 1), f32(k >> 1u)) - 0.5) * 0.5;
        let d = equirect_to_dir(in.uv + o * texel);
        let r = clouds_and_rain(d, steps * 2, 2, (f32(k) + 0.5) * 0.25);
        c += (r.radiance + clear_sky(d) * r.transmittance) * 0.25;
    }
    return vec4<f32>(min(sea_over(c, dir), vec3(60000.0)), 1.0);
}

// The renderer's cloud shadow map (`cloud_shadows`): per texel, the sunlight that comes down
// through the clouds to the cloud base plane, along the light the renderer shades with
// (`frame.sun_dir`: the sun, or the moon at night). Relative to the dimming the weather already
// gave that light for the deck at the player (`clouds.shadow.x`), so overcast isn't darkened
// twice and the ground under a break in it stays at the dimmed sun.
// Sunlight through the clouds at the cloud shadow map's `uv` (see the renderer's
// cloud_shadows.rs).
fn cloud_shadow_at(uv: vec2<f32>) -> vec4<f32> {
    let l = frame.sun_dir.xyz;
    if (l.y <= 0.0 || frame.planet.w <= 0.0) { return vec4<f32>(1.0); }
    let start = cloud_shadow_plane_point(uv);
    // From where the ray enters the layer (the plane sits a little below a curved layer far
    // away) to the highest tops, at most 30 km along a low sun.
    let h = planet_height(start);
    let rise = max(dot(l, normalize(start - frame.planet.xyz)), 0.05);
    let t0 = max(clouds.layer.x - h, 0.0) / rise;
    let t1 = min(max(clouds.layer.y - h, 0.0) / rise, t0 + 30000.0);
    var od = 0.0;
    if (t1 > t0) {
        let steps = i32(clouds.shadow.y);
        let dt = (t1 - t0) / f32(steps);
        for (var i = 0; i < steps; i++) {
            let q = start + l * (t0 + dt * (f32(i) + 0.5));
            od += cloud_density(q, planet_height(q), weather_at_smooth(q.xz), true) * dt;
        }
        od *= clouds.layer.z;
    }
    // Light scattered forward through the cloud softens thin cloud's shadow; under a thick
    // deck only the sky's light is left.
    var through = max(exp(-od), 0.2 * exp(-0.3 * od));
    // A wall of dust lays its shadow on the ground too: on the ground this ray comes down
    // to. (Under the cloud base the map holds one value for all heights.)
    let dust = dust_air();
    if (dust_present(dust)) {
        let down = max(dust_height(dust, start), 0.0) / rise;
        through *= exp(-dust_shadow_depth(dust, shape_noise, start - l * down));
    }
    let t = saturate(through / max(clouds.shadow.x, 1e-4));
    return vec4<f32>(t, t, t, 1.0);
}

// The cloud shadow map is kept in a cache that stays put in the world (texel (x, y) of the
// world's texel grid lives at (x, y) mod size), so the clouds' shadows are marched for a
// quarter of its rows per frame (a band, scissored: skipping scattered pixels saves nothing on
// a GPU, whose lanes wait for the busiest) and copied into the renderer's map, which is
// cleared every frame. Clouds drift a few meters in the frames a texel waits; texels that
// scroll in at the edge wait the same few frames inside the map's faded rim.
struct ShadowCache {
    min_index: vec4<i32>,  // the map's corner in world texels (x, z)
    params: vec4<u32>,     // texels per side
};
@group(2) @binding(1) var<uniform> shadow_cache: ShadowCache;
@group(2) @binding(2) var shadow_cached: texture_2d<f32>;

fn wrap(i: vec2<i32>, n: i32) -> vec2<i32> {
    return ((i % n) + n) % n;
}

@fragment
fn fs_cloud_shadow_update(in: FullscreenOut) -> @location(0) vec4<f32> {
    let n = i32(shadow_cache.params.x);
    let m = shadow_cache.min_index.xy;
    // The world texel this cache texel holds now.
    let w = m + wrap(vec2<i32>(floor(in.position.xy)) - m, n);
    return cloud_shadow_at((vec2<f32>(w - m) + 0.5) / f32(n));
}

@fragment
fn fs_cloud_shadow_copy(in: FullscreenOut) -> @location(0) vec4<f32> {
    let n = i32(shadow_cache.params.x);
    let w = shadow_cache.min_index.xy + vec2<i32>(floor(in.position.xy));
    return textureLoad(shadow_cached, wrap(w, n), 0);
}
