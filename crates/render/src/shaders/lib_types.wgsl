// ============================================================================
// Engine shader library: shared types and pure functions (no bindings).
// Every render feature's shader is composed as: lib_types + [lib_frame] + own code.
// ============================================================================

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;
const INV_PI: f32 = 0.31830988618;

// Per-frame data. Matches `FrameUniform` in frame.rs. All positions are CAMERA-RELATIVE:
// the camera sits at the origin; add `camera_world` for (low-precision) world positions.
struct Frame {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    view_proj: mat4x4<f32>,
    inv_view: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
    camera_world: vec4<f32>,       // xyz world position (f32, approximate), w altitude above sea level
    camera_world_frac: vec4<f32>,  // camera position modulo 4096 m: stable world-space tiling coordinates
    viewport: vec4<f32>,           // width, height, 1/width, 1/height
    time: vec4<f32>,               // world seconds, real seconds, world delta, frame index
    sun_dir: vec4<f32>,            // direction TOWARD the sun, w = angular radius (radians)
    sun_color: vec4<f32>,          // linear RGB * illuminance (lux), w = shadows enabled (1/0)
    sun_camera: vec4<f32>,         // sun illuminance reaching the camera through the atmosphere (lux RGB); w: RenderSettings::trial_cuts_more
    ambient: vec4<f32>,            // extra ambient fill radiance (cd/m^2) RGB, w = ground albedo
    fog: vec4<f32>,                // density, height falloff, fog base altitude (m above the planet surface; world y without one), max opacity
    fog_color: vec4<f32>,          // fog albedo RGB (lit by sky and sun), w = sun scattering strength
    wind: vec4<f32>,               // wind velocity (m/s) xyz, w = gust phase
    weather: vec4<f32>,            // wetness, snow cover, cloud cover, precipitation (mm/h)
    planet: vec4<f32>,             // planet center relative to camera (xyz), radius (m)
    atmosphere: vec4<f32>,         // atmosphere thickness (m), rayleigh scale height, mie scale height, mie g
    exposure: vec4<f32>,           // pre-exposure multiplier, ev100, near plane, 1 if orthographic
    shadow_cascades: array<mat4x4<f32>, 4>,  // camera-relative -> light clip space
    shadow_splits: vec4<f32>,      // far camera distance of each cascade
    shadow_params: vec4<f32>,      // depth bias, normal bias (texels), pcf radius (texels), map size
    counts: vec4<u32>,             // point light count, cascade count, debug view, sky volume count
    ground: vec4<f32>,             // planet surface albedo RGB (beyond the terrain), w = ground-bounce weight (fades with altitude)
    sky_occlusion: mat4x4<f32>,    // camera-relative -> top-down sky occlusion map clip space (standard Z, 0 = top)
    sky_occlusion_params: vec4<f32>, // enabled (1/0), covered width (m), texel size (m), depth range (m)
    sky_volumes: array<SkyVolume, 16>, // indoor volumes, nearest first (`counts.w` used)
    unjittered_view_proj: mat4x4<f32>, // view_proj without the TAA jitter (motion vectors)
    jitter: vec4<f32>,             // TAA jitter: NDC xy, pixels zw
    camera_delta: vec4<f32>,       // camera origin - previous origin (m), w = 1 if the previous frame is valid history
    effects: vec4<f32>,            // AO intensity (0 = off), contact shadow length (m), sun penumbra scale, AO radius (m)
    reflections: vec4<f32>,        // screen-space reflections this frame (1/0), previous frame's pre-exposure (0 = none), max perceptual roughness, screen-space GI strength (0 = off)
    volumetrics: vec4<f32>,        // volumetric fog range (m, 0 = off), 1 / depth scale (1/m), 1 / log2(1 + range / depth scale), depth slices
    far_shadow: mat4x4<f32>,       // camera-relative -> far shadow map clip space (big casters beyond the cascades)
    far_shadow_params: vec4<f32>,  // reach (m, 0 = off), texel size (m), clip depth per meter, shadow map layer
    sky: vec4<f32>,                // the sky's flat cloud layer on (1/0), night (0 day .. 1 night, from the main light's illuminance at the camera), stand-in moon glow opposite a sun below the horizon (0..1), unused
    surface_map: vec4<f32>,        // ground weather map (`surface_weather`): min corner relative to the camera (x, z, m), size along x and z (m, 0 = none)
    surface_open: vec4<f32>,       // the open ground's weather in the map's encoding: beyond the map and on roofs over ground they keep dry
    cloud_shadow: mat4x4<f32>,     // camera-relative -> cloud shadow map clip space, projected along the sun onto the cloud base (`cloud_shadow`)
    cloud_shadow_params: vec4<f32>, // drawn this frame (1/0), cloud base height relative to the camera (m), cloud layer thickness (m), sun transmittance beyond the map
    cloud_shadow_area: vec4<f32>,  // camera-relative x and z of the map corner at uv (0, 0) (m), side (m), texels per side
    air_rayleigh: vec4<f32>,       // the air (`Atmosphere`, times its density scale): Rayleigh scattering at the surface (1/m) RGB, w unused
    air_mie: vec4<f32>,            // Mie scattering at the surface (1/m) RGB, less the forward peak (`air_mie_peak`), w unused
    air_mie_extinction: vec4<f32>, // Mie extinction (scattering + absorption) at the surface (1/m) RGB, less the forward peak, w unused
    air_ozone: vec4<f32>,          // ozone absorption at the layer's peak (1/m) RGB, w unused
    air_mie_g: vec4<f32>,          // Mie anisotropy per channel RGB (the whole lobe), w the share of g² passing as unscattered (`Atmosphere::mie_forward_peak`)
    window: vec4<f32>,             // the scene's rectangle in the output image: corner xy, size zw (px); the scene renders at viewport.xy
    gi_volume: vec4<f32>,          // probe GI (probe_gi/mod.rs): the grid's first probe relative to the camera xyz, spacing (m)
    gi_size: vec4<f32>,            // probes along x, y, z; w = indirect light's share where probes cover (0 = off)
    gi_grid: vec4<f32>,            // storage slot of the grid's first probe along x, y, z (scrolling); w = the probes' epoch (0 = off)
    clip_plane: vec4<f32>,         // a mirror's view (planar_reflection.rs): camera-relative plane n.xyz, d; kept where dot(n, rel) + d >= 0 (0 = none)
    aerial: vec4<f32>,             // aerial perspective table (aerial.rs): reach (m, 0 = off), 1 / depth scale (1/m), 1 / log2(1 + reach / depth scale), depth slices
    shading: vec4<f32>,            // x = sun-shadow filter taps (RenderSettings::shadow_filter_taps), y = benders set, z = RenderSettings::debug_skip bits, w = RenderSettings::trial_cuts bits
    benders: array<vec4<f32>, 16>, // GrassBenders nearest the camera: camera-relative center xyz, radius (m) (frame.rs MAX_BENDERS)
    plant_wind: vec4<f32>,         // the wind plants sway in (frame.rs PlantWind): smoothed prevailing xyz (m/s), w its speed
    plant_wind_prev: vec4<f32>,    // the same last frame (motion vectors)
    gusts: GustWaves,              // the gust fronts (engine_world::gusts) this frame
    gusts_prev: GustWaves,         // and last frame
    gust_offset: vec4<f32>,        // the camera's gust coordinates (m from the gust origin, world xz): now xy, last frame zw
    canopy: vec4<f32>,             // the canopy map (canopy.rs): its center relative to the camera (x, z; m), its reference height relative to the camera (m), half its width (m; 0 = off)
    canopy_params: vec4<f32>,      // leaf area scale (RenderSettings::canopy_strength), mip levels, texel (m), unused
    distant_shadows: vec4<f32>,    // screen-space sun shadows past the cascades: march length scale (0 = off); y: people with capsules (after the point lights, capsules.rs); z: inset shadow maps; w: their size (texels)
    shadow_insets: array<mat4x4<f32>, 4>,     // each inset shadow map: camera-relative -> its clip space (shadows.rs ShadowInset)
    shadow_inset_spheres: array<vec4<f32>, 4>, // each inset's body: camera-relative center, radius (m)
    sky_openings: array<vec4<f32>, 64>, // the indoor volumes' openings: packed lowest and highest corner (see sky_volume_opening_rect), face (+x 0, -x 1, +y 2, -y 3, +z 4, -z 5) | light let through * 255 << 3 | SKY_OPENING_INNER, how far open (0..1)
    lamp_shadows: vec4<f32>,       // lamp shadow maps (lamp_shadows.rs): x 1 while drawn and bound, y their size, z the far lamps' (texels)
    lamp_shadow_at: array<vec4<f32>, 4>, // each slot's maps: camera-relative place they were drawn from xyz, their range w (m)
    lamp_far_at: array<vec4<f32>, 123>, // the far lamps' alike (slot 4 + i)
    ground_seen: vec4<f32>,         // the ground the view sees: rgb radiance (cd/m^2), w its weight over `ground` (frame.rs ExposureState::ground)
    ao_reach: vec4<f32>,            // ambient occlusion (gtao.wgsl): view depths its fade starts and ends at (m), least radius far away (px, 0 = none), most radius (m) (frame.rs ao_reach)
    water_line: vec4<f32>,          // waterline stains' grid (waterline.rs): camera-relative x, z of its lowest corner, cell size (m, 0 = none), the camera's absolute height (m)
    water_levels: array<vec4<f32>, 256>, // each cell's water height (absolute m, -1e30 = no water), rows from the lowest corner, x along a row, four to a vec4
};

// An indoor space (`SkyLightVolume`): sky light comes in only through its open faces.
struct SkyVolume {
    to_local: array<vec4<f32>, 3>, // rows of camera-relative -> box-local (meters, no scale)
    half_fade: vec4<f32>,          // half extents xyz (m), fade distance from open faces (m)
    params: vec4<f32>,             // sky light left inside, mask of faces with an opening (+x -x +y -y +z -z bits), its openings in frame.sky_openings (bits: first | count << 16), its engine_world room (bits, 0 for none)
};

struct PointLight {
    position_range: vec4<f32>,  // camera-relative position, range (m)
    color_radius: vec4<f32>,    // linear RGB * luminous intensity (cd), source radius (m)
};

fn saturate(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }
fn saturate3(x: vec3<f32>) -> vec3<f32> { return clamp(x, vec3(0.0), vec3(1.0)); }
fn luminance(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }
fn sq(x: f32) -> f32 { return x * x; }

// ---------------------------------------------------------------- hashing & noise
fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn hash13(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

// Interleaved gradient noise (Jimenez 2014): cheap per-pixel noise that a 3x3 neighborhood
// (or temporal anti-aliasing) averages out well. `pixel` in pixels.
fn interleaved_gradient_noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

// Octahedral encoding of a unit vector into [-1, 1]^2 (precise in 16-bit floats).
fn oct_encode(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    if (n.z >= 0.0) { return p; }
    return (1.0 - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
}

fn oct_decode(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    let t = saturate(-n.z);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

// The value noises take their lattice corners as whole numbers and turn each into a float
// on its own, so a corner hashes the same from both cells that share it. Added as floats
// (`floor(p) + 1.0`), a GPU compiler may hash `(i + 1) * 0.1031` as `i * 0.1031 + 0.1031`,
// two roundings. A thousand cells or more from the origin, about a fifth of the corners then
// hash differently from the two sides, and a surface's detail breaks into straight seams along
// the lattice: the Brightsund sea's glints broke off at them on an RTX 5080, while lavapipe
// rounds once and showed none. The corners are the same as before, so the noise is the same
// wherever it was already right.
fn noise_corner2(i: vec2<i32>, dx: i32, dy: i32) -> f32 {
    return hash12(vec2<f32>(i + vec2<i32>(dx, dy)));
}

fn noise_corner3(i: vec3<i32>, dx: i32, dy: i32, dz: i32) -> f32 {
    return hash13(vec3<f32>(i + vec3<i32>(dx, dy, dz)));
}

fn value_noise2(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(noise_corner2(i, 0, 0), noise_corner2(i, 1, 0), u.x),
               mix(noise_corner2(i, 0, 1), noise_corner2(i, 1, 1), u.x), u.y);
}

fn value_noise3(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(noise_corner3(i, 0, 0, 0), noise_corner3(i, 1, 0, 0), u.x),
                mix(noise_corner3(i, 0, 1, 0), noise_corner3(i, 1, 1, 0), u.x), u.y);
    let b = mix(mix(noise_corner3(i, 0, 0, 1), noise_corner3(i, 1, 0, 1), u.x),
                mix(noise_corner3(i, 0, 1, 1), noise_corner3(i, 1, 1, 1), u.x), u.y);
    return mix(a, b, u.z);
}

fn fbm2(p: vec2<f32>, octaves: i32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    for (var i = 0; i < octaves; i++) {
        sum += amp * value_noise2(q);
        q = q * 2.03 + vec2(17.1, 9.2);
        amp *= 0.5;
    }
    return sum;
}

fn fbm3(p: vec3<f32>, octaves: i32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    for (var i = 0; i < octaves; i++) {
        sum += amp * value_noise3(q);
        q = q * 2.03 + vec3(17.1, 9.2, 3.7);
        amp *= 0.5;
    }
    return sum;
}

// ---------------------------------------------------------------- PBR (Filament-style)
fn d_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = n_dot_h * roughness;
    let k = roughness / max(1.0 - n_dot_h * n_dot_h + a * a, 1e-5);
    return k * k * INV_PI;
}

fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let a2 = roughness * roughness;
    let gv = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let gl = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

// Henyey-Greenstein phase function (1/sr): the share of light scattered by a medium at angle
// acos(cos_t) from its direction of travel. g > 0 scatters forward (fog glows around the sun and
// lamps you look toward), g = 0 evenly, g < 0 back.
fn henyey_greenstein(cos_t: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(max(1.0 + g2 - 2.0 * g * cos_t, 1e-4), 1.5));
}

fn f_schlick(f0: vec3<f32>, v_dot_h: f32) -> vec3<f32> {
    let f = pow(1.0 - v_dot_h, 5.0);
    return f + f0 * (1.0 - f);
}

// Analytic approximation of the split-sum environment BRDF (Karis, mobile).
fn env_brdf_approx(f0: vec3<f32>, roughness: f32, n_dot_v: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

// Inputs to `shade_surface` (lib_frame.wgsl).
struct Surface {
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,      // perceptual roughness
    reflectance: f32,    // dielectric F0 control (0.5 = 4%)
    normal: vec3<f32>,   // world-space unit normal
    emissive: vec3<f32>, // radiance (cd/m^2), not yet pre-exposed
    occlusion: f32,
    subsurface: f32,     // 0..1 light wrap for foliage/skin
    // The normal without normal-map or detail bumps (the interpolated vertex normal, on the
    // same side as `normal`), for large-scale lookups such as how much sky the surface sees:
    // cover doesn't change wrinkle by wrinkle. Zero (the default) means `normal`.
    smooth_normal: vec3<f32>,
};

fn default_surface() -> Surface {
    return Surface(vec3(0.8), 0.0, 0.6, 0.5, vec3(0.0, 1.0, 0.0), vec3(0.0), 1.0, 0.0, vec3(0.0));
}

// `s.smooth_normal` as a unit vector, or `s.normal` when it is unset.
fn surface_smooth_normal(s: Surface) -> vec3<f32> {
    let m = s.smooth_normal;
    let len2 = dot(m, m);
    return select(s.normal, m * inverseSqrt(max(len2, 1e-12)), len2 > 1e-8);
}

// Direction <-> equirectangular UV (u around +Y starting at -Z, v from +Y down).
fn dir_to_equirect(d: vec3<f32>) -> vec2<f32> {
    let u = atan2(d.x, -d.z) * (0.5 * INV_PI) + 0.5;
    let v = acos(clamp(d.y, -1.0, 1.0)) * INV_PI;
    return vec2<f32>(u, v);
}

fn equirect_to_dir(uv: vec2<f32>) -> vec3<f32> {
    let phi = (uv.x - 0.5) * TAU;
    let theta = uv.y * PI;
    return vec3<f32>(sin(theta) * sin(phi), cos(theta), -sin(theta) * cos(phi));
}

// Fullscreen triangle: call with 3 vertices, no buffers.
struct FullscreenOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

fn fullscreen_vertex(index: u32, depth: f32) -> FullscreenOut {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: FullscreenOut;
    out.position = vec4<f32>(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), depth, 1.0);
    out.uv = uv;
    return out;
}

// ---------------------------------------------------------------- plant sway
// How a vertex of a swaying material (`StandardMaterial::wind_sway`, `sway` meters at its top)
// moves in the wind: camera-relative `rel`, gust coordinates `at` (meters from the gust
// origin, world xz), `height01` up the mesh. `wind`: the smoothed prevailing wind (xyz m/s, w
// speed); `g`: the gust fronts, so a gust is seen rolling through a field of bushes into the
// trees, as through the grass (Ghost of Tsushima's wind); `t`: world seconds. `rest`: one pose
// that doesn't change with time (shadow maps too coarse to show motion). The scene, the
// prepass (with last frame's inputs, for motion vectors) and the shadow maps all call this.
fn plant_sway(at: vec2<f32>, height01: f32, sway: f32, wind: vec4<f32>, g: GustWaves, t: f32, rest: bool) -> vec3<f32> {
    if (sway <= 0.0) { return vec3<f32>(0.0); }
    let speed = wind.w;
    let dir = select(vec3<f32>(1.0, 0.0, 0.0), wind.xyz / max(speed, 1e-3), speed > 0.01);
    let phase = dot(at, vec2<f32>(0.13, 0.17));
    var front = 0.0;
    var motion = 0.6;
    if (!rest) {
        front = gust_waves(g, at);
        // Slow sway, and a flutter that grows on a front.
        motion = 0.6 + 0.4 * sin(t * 0.7 + phase * 0.3) * sin(t * 1.9 + phase)
            + sin(t * 6.0 + phase * 3.0) * 0.15 * (1.0 + front);
    }
    let strength = sway * height01 * height01 * min(speed * (1.0 + front) / 10.0, 1.5);
    return (dir + vec3<f32>(0.0, -0.1, 0.0)) * strength * motion;
}

// ---------------------------------------------------------------- benders
// How far beyond a bender's radius swaying plants give way (m).
const BENDER_REACH: f32 = 0.3;
// The most a plant's vertex gives way to all benders together (m).
const BENDER_MAX_PUSH: f32 = 1.5;

// How a swaying plant's vertex at camera-relative `rel` gives way to a bender (`GrassBender`;
// `b`: camera-relative center xyz, radius w): pushed sideways out of the sphere's way and
// pressed down a little, not at all at its root (`height01` 0) and most at its top, times the
// vertex's wind weight. Where every vertex gives way fully it ends just outside the reach, and
// the push never folds the plant over (a vertex further out stays further out). A vertex above
// the sphere lets go, so a crown overhead stays put. Unreal's interactive foliage (a sphere
// mask on world position offset) and Ghost of Tsushima's grass (tilted away from characters)
// work the same way.
fn bender_push(rel: vec3<f32>, b: vec4<f32>, height01: f32, weight: f32) -> vec3<f32> {
    let to = rel - b.xyz;
    let reach = b.w + BENDER_REACH;
    let flat = vec2<f32>(to.x, to.z);
    let dist = length(flat);
    if (dist >= reach || to.y > reach || to.y < -b.w - 4.0) { return vec3<f32>(0.0); }
    let under = 1.0 - smoothstep(b.w * 0.5, reach, to.y);
    let k = (reach - dist) * under * saturate(weight) * sqrt(saturate(height01));
    let away = select(vec2<f32>(1.0, 0.0), flat / max(dist, 1e-6), dist > 1e-3);
    return vec3<f32>(away.x * k, -0.35 * k, away.y * k);
}

// The sum of `bender_push`es, at most `BENDER_MAX_PUSH` long.
fn bender_limit(o: vec3<f32>) -> vec3<f32> {
    let l = length(o);
    return select(o, o * (BENDER_MAX_PUSH / max(l, 1e-6)), l > BENDER_MAX_PUSH);
}
