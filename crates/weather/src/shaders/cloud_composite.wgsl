// Puts the low-resolution cloud march on screen: over the sky (with the sun disc, the moon
// and the stars drawn at full resolution), and over geometry the clouds are in front of
// (mountains reaching into them, the camera flying through them).
// Requires lib_types + lib_frame.

struct Celestial {
    sun: vec4<f32>,        // direction toward the sun, angular radius (rad)
    sun_color: vec4<f32>,  // color × illuminance (lux, not dimmed by cloud), sky yaw (rad)
    moon: vec4<f32>,       // direction toward the moon, angular radius (rad)
    moon_color: vec4<f32>, // color × luminance of the full disc (cd/m²), earthshine
    pole: vec4<f32>,       // celestial north pole direction, sidereal angle (rad)
    params: vec4<f32>,     // star brightness (0 by day), rainbow sunlight (lux), march texel size (uv)
    veil: vec4<f32>,       // falling rain or snow veils from x (m), fully from y (m) (as the march)
    flash: vec4<f32>,      // a lightning flash inside the cloud: camera-relative position (m), intensity (cd; 0 = none)
    haze: vec4<f32>,       // the damp air under the clouds: extinction at the ground (1/m), scale height (m), drawn out to (m), samples along a ray
    water: vec4<f32>,      // open water round the camera: its level over the camera (m; far below: none)
    dust_front: vec4<f32>, // dust in the air (dust.wgsl, `DustAir`)
    dust_level: vec4<f32>,
    dust_noise: vec4<f32>,
    dust_light: vec4<f32>,
    dust_light_dir: vec4<f32>,
    dust_wind: vec4<f32>,  // the way the wind blows (x, z), how far it has blown (m, wrapped at 3600), how much it tears the dust into streaks 0..1
    sea: vec4<f32>,        // the sea of fog: its top over the camera (m), its depth (m; 0 = none), what its thickest part hides (1/m), drawn out to (m)
    sea_shape: vec4<f32>,  // where the camera is on the shapes of its top (x, z; m, wrapped at 4096), how high its swells stand (m), how full it is 0..1
    glow: vec4<f32>,       // the town's glow (glow.rs): the map's minimum corner relative to the camera (x, z), its side (m; 0 = no light),
                           // the height its lamps stand at over the camera (m)
    glow_air: vec4<f32>,   // the air it lights: what falling rain or snow hides (1/m), the cloud base over the camera (m),
                           // drawn out to (m), how much of the night it is 0..1 (0 = not drawn)
    glow_scale: vec4<f32>, // how many times as wide the town it stands for is; the middle of
                           // its lamps from the camera, x and z (m); how much of the sky
                           // the clouds cover 0..1
};

@group(1) @binding(0) var<uniform> sky: Celestial;
@group(1) @binding(1) var cloud_color: texture_2d<f32>;
@group(1) @binding(2) var cloud_depth: texture_2d<f32>;
@group(1) @binding(3) var clear_sky: texture_2d<f32>;
@group(1) @binding(4) var scene_depth: texture_depth_2d;
@group(1) @binding(5) var dust_noise: texture_3d<f32>;
@group(1) @binding(6) var town_glow: texture_2d<f32>;

fn camera_dir(uv: vec2<f32>) -> vec3<f32> {
    if (frame.exposure.w > 0.5) {
        return normalize(-frame.inv_view[2].xyz);
    }
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    let p = frame.inv_view_proj * ndc;
    return normalize(p.xyz / p.w);
}

// Transmittance of the air from the camera out along `dir` (0 below the horizon).
fn view_transmittance(dir: vec3<f32>) -> vec3<f32> {
    if (frame.planet.w <= 0.0) { return vec3(1.0); }
    let od = optical_depth_to_sun(vec3(0.0), frame.camera_world.w, dir, 6);
    if (od.x < 0.0) { return vec3(0.0); }
    return exp(-extinction(od));
}

// Rotate `v` around unit axis `k` by `angle`.
fn rotate(v: vec3<f32>, k: vec3<f32>, angle: f32) -> vec3<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return v * c + cross(k, v) * s + k * dot(k, v) * (1.0 - c);
}

// Stars: at most one per cell of a grid around the sky, each drawn as a soft dot at least
// a pixel wide so none flicker out between pixels. Its flux follows a magnitude drawn from
// the real distribution (about three times as many stars per fainter magnitude), so a few
// bright ones stand out over thousands of faint ones. cd/m², not pre-exposed.
fn star_field(dir: vec3<f32>) -> vec3<f32> {
    let pixel = 2.0 / (frame.proj[1][1] * frame.viewport.y);
    let sigma = max(pixel * 0.6, 3e-4);
    let scale = 90.0;
    let p = dir * scale;
    let base = floor(p);
    // The dot can spill into the next cell toward which this point leans.
    let lean = select(vec3<f32>(-1.0), vec3<f32>(1.0), fract(p) > vec3(0.5));
    var c = vec3<f32>(0.0);
    for (var k = 0u; k < 8u; k++) {
        let cell = base + lean * vec3<f32>(f32(k & 1u), f32((k >> 1u) & 1u), f32((k >> 2u) & 1u));
        let h = hash13(cell);
        if (h < 0.9) { continue; }
        let u = (h - 0.9) / 0.1;
        let offset = vec3<f32>(hash13(cell + 17.3), hash13(cell + 41.9), hash13(cell + 73.1));
        let star = normalize(cell + 0.2 + 0.6 * offset);
        let a = length(dir - star);
        if (a > sigma * 4.0) { continue; }
        // Magnitude 6.5 at the faint end, a handful brighter than 0.
        let magnitude = 6.5 + 2.0 * log2(max(u, 1e-4)) * 0.30103;
        let flux = 2.5e-6 * exp2(-1.3288 * magnitude);
        let twinkle = 0.8 + 0.2 * sin(frame.time.y * (3.0 + u * 7.0) + h * 400.0);
        // Hot blue-white stars and cool orange ones.
        let t = fract(h * 731.0);
        let tint = mix(vec3(1.0, 0.78, 0.55), vec3(0.78, 0.86, 1.0), t);
        c += tint * flux * twinkle * exp(-0.5 * a * a / (sigma * sigma)) / (TAU * sigma * sigma);
    }
    return c;
}

// The Milky Way: a faint, mottled band across the sky with dark dust lanes. cd/m².
fn milky_way(dir: vec3<f32>) -> vec3<f32> {
    let galactic_pole = normalize(sky.pole.xyz * 0.456 + vec3<f32>(0.89, 0.0, 0.0));
    let b = dot(dir, galactic_pole);
    let band = exp(-b * b / (2.0 * 0.12 * 0.12));
    if (band < 0.01) { return vec3(0.0); }
    let along = normalize(cross(galactic_pole, vec3<f32>(0.0, 0.0, 1.0)));
    let l = atan2(dot(dir, cross(galactic_pole, along)), dot(dir, along));
    let q = vec2<f32>(l * 6.0, b * 30.0);
    let clouds = fbm2(q, 5);
    let dust = smoothstep(0.45, 0.7, fbm2(q * 1.7 + vec2(13.1, 7.7), 4)) * exp(-b * b / (2.0 * 0.04 * 0.04));
    // Brighter toward the galactic center.
    let core = 0.5 + 0.5 * sq(saturate(cos(l) * 0.5 + 0.5));
    return vec3<f32>(0.85, 0.9, 1.0) * 6e-4 * band * core * (0.4 + 1.2 * clouds) * (1.0 - 0.8 * dust);
}

// Sun disc, moon with its phase, and the turning star field (pre-exposed).
fn celestial(dir: vec3<f32>) -> vec3<f32> {
    var c = vec3(0.0);
    let sun = sky.sun.xyz;
    let cos_sun = cos(sky.sun.w);
    let cd = dot(dir, sun);
    let moon = sky.moon.xyz;
    let sin_moon = sin(sky.moon.w);
    let md = dot(dir, moon);
    let in_moon = md > cos(sky.moon.w);
    if (cd <= cos_sun && !in_moon && sky.params.x <= 0.0) { return c; }
    let tr = view_transmittance(dir);
    if (cd > cos_sun) {
        let solid_angle = PI * sky.sun.w * sky.sun.w;
        let mu = saturate((cd - cos_sun) / (1.0 - cos_sun));
        let limb = 0.4 + 0.6 * sqrt(mu);
        c += sky.sun_color.rgb / solid_angle * tr * limb;
    }
    if (in_moon) {
        // Point on the moon's sphere this pixel sees; lit where it faces the sun.
        let o = (dir - moon * md) / sin_moon;
        let n = o - moon * sqrt(saturate(1.0 - dot(o, o)));
        let lit = smoothstep(-0.05, 0.1, dot(n, sun));
        // Dark maria and bright highlands.
        let side = normalize(cross(moon, vec3<f32>(0.0, 1.0, 0.0001)));
        let uv = vec2<f32>(dot(o, side), dot(o, cross(side, moon)));
        let maria = 0.72 + 0.28 * smoothstep(0.35, 0.65, fbm2(uv * 3.0 + vec2(4.7, 1.3), 4));
        let edge = smoothstep(1.0, 0.96, length(o));
        // The night exposure would burn the moon to a white blob; the eye sees its face,
        // so its brightness rolls off a few times above the scene's white.
        let moon_light = pre_expose(sky.moon_color.rgb * (lit + sky.moon_color.w) * maria * tr);
        c = pre_expose(c) + moon_light * 6.0 / (6.0 + max(moon_light.r, max(moon_light.g, moon_light.b))) * edge;
        return c;
    } else if (sky.params.x > 0.0) {
        // Into the sky's own axes (they turn when the world's frame turns), then the
        // turning of the Earth.
        let sky_dir = rotate(dir, vec3<f32>(0.0, 1.0, 0.0), sky.sun_color.w);
        let star_dir = rotate(sky_dir, sky.pole.xyz, -sky.pole.w);
        c += (star_field(star_dir) + milky_way(star_dir)) * sky.params.x * tr;
    }
    return pre_expose(c);
}

// One wavelength band of a rainbow: angle from the antisolar point where it peaks (deg) and
// the color it adds (columns sum to white).
struct Band {
    angle: f32,
    color: vec3<f32>,
};

fn rainbow_band(i: i32) -> Band {
    // 410, 450, 490, 530, 570, 610, 660 nm. The primary bow's angle runs from 40.6° (violet)
    // to 42.3° (red); the secondary's from 53.4° (violet) to 50.4° (red).
    var angle = array<f32, 7>(40.65, 40.95, 41.25, 41.55, 41.8, 42.05, 42.3);
    var color = array<vec3<f32>, 7>(
        vec3(0.35, 0.0, 0.6), vec3(0.0, 0.1, 1.0), vec3(0.0, 0.6, 0.6), vec3(0.1, 1.0, 0.1),
        vec3(0.7, 0.8, 0.0), vec3(1.0, 0.35, 0.0), vec3(0.9, 0.0, 0.0),
    );
    var b: Band;
    b.angle = angle[i];
    b.color = color[i] / vec3(3.05, 2.85, 2.3);
    return b;
}

// Rainbow radiance (cd/m² per lux of sunlight on the rain) seen in direction `dir`: the
// primary bow with its bright inside, the fainter reversed secondary, and the dark band
// between them. The sun's disc and the drop sizes blur each color by about half a degree.
fn rainbow(dir: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let theta = degrees(acos(clamp(dot(dir, -sun), -1.0, 1.0)));
    if (theta > 56.0 || theta < 25.0) { return vec3(0.0); }
    var c = vec3<f32>(0.0);
    for (var i = 0; i < 7; i++) {
        let b = rainbow_band(i);
        // Primary: a sharp outer edge, light spilling inward.
        let p = theta - b.angle;
        var primary = exp(-p * p / (2.0 * 0.35 * 0.35));
        if (p < 0.0) { primary = max(primary, 0.12 * exp(p / 6.0)); }
        // Secondary: reversed colors, a sharp inner edge, about 40% as bright.
        let s_angle = 50.4 + (42.3 - b.angle) * (3.0 / 1.65);
        let q = theta - s_angle;
        var secondary = exp(-q * q / (2.0 * 0.5 * 0.5));
        if (q > 0.0) { secondary = max(secondary, 0.1 * exp(-q / 5.0)); }
        c += b.color * (primary + 0.4 * secondary);
    }
    return c * 0.05 * INV_PI;
}

// Clouds sampled with a small tent filter (hides the march's per-pixel jitter).
fn clouds_at(uv: vec2<f32>) -> vec4<f32> {
    let o = sky.params.zw * 0.5;
    var c = textureSampleLevel(cloud_color, linear_clamp, uv + vec2(-o.x, -o.y), 0.0);
    c += textureSampleLevel(cloud_color, linear_clamp, uv + vec2(o.x, -o.y), 0.0);
    c += textureSampleLevel(cloud_color, linear_clamp, uv + vec2(-o.x, o.y), 0.0);
    c += textureSampleLevel(cloud_color, linear_clamp, uv + vec2(o.x, o.y), 0.0);
    return c * 0.25;
}

// The cloud's front and back (km) at `uv`: those of the nearest of the four march texels around
// it, not their blend. Blended with a clear texel's front (the march's far end), a cloud's edge
// seemed to lie far behind the ground and dropped out texel by texel: stair-stepped cloud edges
// over hills and over the planet seen from high up.
fn cloud_span(uv: vec2<f32>) -> vec2<f32> {
    let size = vec2<i32>(textureDimensions(cloud_depth));
    let base = vec2<i32>(floor(uv * vec2<f32>(size) - 0.5));
    var span = vec2<f32>(1e9);
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            let d = textureLoad(cloud_depth, clamp(base + vec2<i32>(x, y), vec2<i32>(0), size - 1), 0).xy;
            if (d.x < span.x) { span = d; }
        }
    }
    return span;
}

// The renderer's fog in front of the sky (`apply_full_sky_fog`) only out to `far` meters along
// `dir`: what lies in front of rain or snow thick enough to hide the rest. Built the same way:
// the volumetric fog to its range, then the analytic height fog, shaded by the far shadow map
// and the cloud shadows, then `limit_fog_opacity`. Its light in rgb, what it lets through in
// alpha; no air, which the march already put over its clouds and rain.
fn fog_in_front(dir: vec3<f32>, pixel: vec2<f32>, far: f32) -> vec4<f32> {
    var end = far;
    if (frame.planet.w > 0.0) {
        let ground = ray_shell_mu(frame.camera_world.w, dot(dir, normalize(-frame.planet.xyz)), 0.0);
        if (ground.x > 0.0) { end = min(end, ground.x); }
    }
    var fog = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var start = 0.0;
    if (frame.volumetrics.x > 0.0) {
        // The range is a view depth: toward the screen's edges it ends further along the ray.
        let depth = max(view_depth(dir), 1e-3);
        fog = volumetric_fog_at(dir, min(frame.volumetrics.x, end * depth));
        start = frame.volumetrics.x / depth;
    }
    if (frame.fog.x > 0.0 && start < end) {
        let tr = exp(-height_fog_optical_depth(dir, start, end));
        if (tr < 0.9999) {
            let sun = height_fog_sun_visibility(dir, start, end, tr, frame_noise(pixel));
            let at = height_fog_scatter_point(dir, start, end, tr);
            let l = pre_expose(height_fog_radiance(dir, at, 1.0, sun)) * (1.0 - tr);
            fog = vec4<f32>(fog.rgb + l * fog.a, fog.a * tr);
        }
    }
    return limit_fog_opacity(fog);
}

// How far the channel's light spreads inside the cloud before it leaves it, m: the glow's core.
const FLASH_SPREAD_M: f32 = 250.0;
// How much of the flash's light a cloud sends on toward the eye: nearly all of it, many
// times scattered (a lit cloud is the brightest thing in a storm after the channel itself).
const FLASH_ON_CLOUD: f32 = 6.0;
// How fast the cloud swallows the flash's light with distance, per m.
const FLASH_FADE: f32 = 0.0003;

// How much of the lit cloud the rain before it hides.
const FLASH_RAIN_HIDES: f32 = 0.6;

// A lightning flash's light on cloud or rain at camera-relative `p` (pre-exposed, for a
// fully opaque cloud): the light diffuses through kilometers of droplets, so the whole base
// around the channel glows and the towers beside it stand out lit from within.
fn flash_at(p: vec3<f32>) -> vec3<f32> {
    let to_flash = sky.flash.xyz - p;
    let d2 = dot(to_flash, to_flash);
    return pre_expose(vec3<f32>(0.75, 0.82, 1.0) * sky.flash.w / (d2 + FLASH_SPREAD_M * FLASH_SPREAD_M)
        * exp(-sqrt(d2) * FLASH_FADE) * (FLASH_ON_CLOUD / (4.0 * PI)));
}

// The lit cloud's brightness in the picture (pre-exposed) from where it rolls off, and how
// steeply: the eye keeps the shape of a cloud lit from within where a camera set for the
// night would burn it out flat, so a tower still shades from its core to its rim.
const FLASH_ROLL_OFF: f32 = 0.4;
const FLASH_ROLL_POWER: f32 = 0.6;
// How far round a pixel the cloud's mean brightness is taken for its heaps (march texels),
// and how strongly the heaps show in the flash.
const FLASH_HEAP_TEXELS: f32 = 6.0;
const FLASH_HEAP_POWER: f32 = 2.0;

// The flash on what the march found along `dir`: its cloud (from the cloud's front, a little
// inside) and the rain falling in front of it. Added here each frame at full strength: the
// march's own picture is gathered over many frames and a stroke lasts a few.
fn flash_glow(dir: vec3<f32>, uv: vec2<f32>, cloud: vec4<f32>, depth: vec4<f32>) -> vec3<f32> {
    let through = cloud.a;
    if (sky.flash.w <= 0.0 || through >= 0.999) { return vec3<f32>(0.0); }
    let covered = 1.0 - through;
    let rain = min(1.0 - exp(-depth.z), covered);
    // Each of the four march texels round the pixel has its own cloud (a near deck's edge
    // before a far tower): the flash on each, blended, or a lit tower's rim is stairs.
    let size = vec2<i32>(textureDimensions(cloud_depth));
    let at = uv * vec2<f32>(size) - 0.5;
    let base = vec2<i32>(floor(at));
    let f = at - floor(at);
    var glow = vec3<f32>(0.0);
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            let front = textureLoad(cloud_depth, clamp(base + vec2<i32>(x, y), vec2<i32>(0), size - 1), 0).x;
            let w = mix(1.0 - f.x, f.x, f32(x)) * mix(1.0 - f.y, f.y, f32(y));
            glow += flash_at(dir * (front * 1000.0 + 150.0)) * w;
        }
    }
    // The cloud's heaps show in the flash as they do in the light of the sky: where the
    // cloud's own picture is brighter or darker than the cloud round it (a heap's crown, a
    // cleft between two), the flash is too.
    let reach = sky.params.zw * FLASH_HEAP_TEXELS;
    var round_it = vec2<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let o = vec2<f32>(f32(i & 1) * 2.0 - 1.0, f32(i >> 1) * 2.0 - 1.0) * reach;
        let c = textureSampleLevel(cloud_color, linear_clamp, uv + o, 0.0);
        round_it += vec2<f32>(dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 1.0 - c.a);
    }
    let own = dot(cloud.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)) / max(covered, 0.05);
    let heap = own / max(round_it.x / max(round_it.y, 0.05), 1e-6);
    let bright = dot(glow, vec3<f32>(0.2126, 0.7152, 0.0722));
    glow /= 1.0 + pow(bright / FLASH_ROLL_OFF, FLASH_ROLL_POWER);
    glow *= clamp(pow(heap, FLASH_HEAP_POWER), 0.4, 1.8);
    // (The channel's glow in the rain round it is the precipitation's: `flash_through_rain`.)
    return glow * (covered - rain * FLASH_RAIN_HIDES);
}

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> FullscreenOut {
    return fullscreen_vertex(i, 0.0);
}

// Sky pixels: clear sky + sun/moon/stars, clouds in front, the renderer's fog in front of all
// (replaces the sky's own picture).
@fragment
fn fs_sky(in: FullscreenOut) -> @location(0) vec4<f32> {
    let dir = camera_dir(in.uv);
    let cl = clouds_at(in.uv);
    var bg = textureSampleLevel(clear_sky, linear_clamp, in.uv, 0.0).rgb;
    bg += celestial(dir);
    var c = cl.rgb + bg * cl.a;
    // A rainbow on sunlit rain opposite a low sun.
    if (sky.params.y > 0.0) {
        let rain = 1.0 - exp(-textureSampleLevel(cloud_depth, linear_clamp, in.uv, 0.0).z);
        c += pre_expose(rainbow(dir, sky.sun.xyz) * sky.params.y) * rain;
    }
    c += flash_glow(dir, in.uv, cl, textureSampleLevel(cloud_depth, linear_clamp, in.uv, 0.0));
    // Rain or snow thick enough to hide the distance hides the fog beyond it too: in front of
    // the veil lies the fog out to where it is half opaque. Without it a snowfall's grey sky
    // took the far fog's color and the hills, veiled by the snow, stood out against it.
    let depth = textureSampleLevel(cloud_depth, linear_clamp, in.uv, 0.0);
    let veil = 1.0 - exp(-depth.z);
    // The renderer's fog in front of all of it (the sky this replaces gets the same), so a
    // fogged hillside fades into a fogged sky instead of ending in a hard bright edge.
    var fogged = c;
    let w = veil_weight(veil);
    if (w < 1.0) { fogged = apply_full_sky_fog(c, dir, in.position.xy); }
    if (w > 0.0) {
        let back_km = textureSampleLevel(clear_sky, linear_clamp, in.uv, 0.0).a;
        let near = fog_in_front(dir, in.position.xy, rain_distance(half_opacity_depth(depth.z), depth, back_km));
        fogged = mix(fogged, c * near.a + near.rgb, w);
    }
    // A wall of dust a few kilometers off has only the fog in front of it as well. With the
    // fog of the whole ray over it (down to the far ground, in the wall's own shadow there),
    // its foot seen from the air was a dark veil with black holes, ruled off at the horizon.
    if (dust_present(dust_air())) {
        let front = cloud_span(in.uv).x;
        let close = (1.0 - cl.a) * (1.0 - smoothstep(8.0, 16.0, front));
        if (close > 0.01) {
            let near = fog_in_front(dir, in.position.xy, front * 1000.0);
            fogged = mix(fogged, c * near.a + near.rgb, close);
        }
    }
    return vec4<f32>(min(fogged, vec3(60000.0)), 1.0);
}

// Sky pixels when the sky draws no clouds of its own: blend the clouds over it. The sky
// behind has the renderer's fog all the way out; rain or snow thick enough to hide it has
// only the fog in front of it, as in `fs_sky`.
@fragment
fn fs_sky_over(in: FullscreenOut) -> @location(0) vec4<f32> {
    let dir = camera_dir(in.uv);
    let cl = clouds_at(in.uv);
    let depth = textureSampleLevel(cloud_depth, linear_clamp, in.uv, 0.0);
    var c = cl.rgb;
    if (sky.params.y > 0.0) {
        c += pre_expose(rainbow(dir, sky.sun.xyz) * sky.params.y) * (1.0 - exp(-depth.z));
    }
    c += flash_glow(dir, in.uv, cl, depth);
    let w = veil_weight(1.0 - exp(-depth.z));
    if (w > 0.0) {
        let back_km = textureSampleLevel(clear_sky, linear_clamp, in.uv, 0.0).a;
        let near = fog_in_front(dir, in.position.xy, rain_distance(half_opacity_depth(depth.z), depth, back_km));
        c = mix(c, c * near.a + near.rgb * (1.0 - cl.a), w);
    }
    return vec4<f32>(min(c, vec3(60000.0)), cl.a);
}

// How much of a pixel's fog is the fog in front of its rain or snow, from the veil's
// opacity: none below 1%, all above 99% (where the far fog is not worth evaluating).
fn veil_weight(veil: f32) -> f32 {
    return saturate((veil - 0.01) / 0.98);
}

@vertex
fn vs_geo(@builtin(vertex_index) i: u32) -> FullscreenOut {
    return fullscreen_vertex(i, 1.0);
}

// How much rain the march counts out to `t` meters: it fades the rain in from `veil.x` to
// `veil.y` (400 m to 2.5 km for rain; up close the rain is particles), so this is the
// integral of that fade.
fn rain_reach(t: f32) -> f32 {
    let span = max(sky.veil.y - sky.veil.x, 1.0);
    let x = saturate((t - sky.veil.x) / span);
    return span * (x * x * x - 0.5 * x * x * x * x) + max(t - sky.veil.y, 0.0);
}

// The distance `rain_reach` counts `reach` meters of rain out to.
fn rain_reach_inverse(reach: f32) -> f32 {
    let span = max(sky.veil.y - sky.veil.x, 1.0);
    if (reach >= 0.5 * span) { return sky.veil.y + reach - 0.5 * span; }
    // Inside the fade x³ - x⁴/2 rises steadily over 0..1.
    var lo = 0.0;
    var hi = 1.0;
    for (var i = 0; i < 10; i++) {
        let m = 0.5 * (lo + hi);
        if (span * (m * m * m - 0.5 * m * m * m * m) < reach) { lo = m; } else { hi = m; }
    }
    return sky.veil.x + span * 0.5 * (lo + hi);
}

// Where a ray's rain begins, in meters of rain (`rain_reach`), from where the march found 10%
// (`front`) and 90% (`back`) of it: the even spread between those two carried back to zero,
// but never to before the veil's own start.
fn rain_start(front: f32, back: f32) -> f32 {
    return max(front - 0.125 * max(back - front, 1.0), 0.0);
}

// The share of a ray's rain reached `reach` meters of rain out (`rain_reach`), from where the
// march found 10% (`front`) and 90% (`back`): even in between, as the march spreads each
// step's rain over its meters of rain, and the same slope after. In meters of rain that slope
// is exact for rain all the way out, and rain that begins far away leaves the ground in front
// of it clear. Before `front` the share rises evenly from the rain's start (`rain_start`): with
// most of the rain far along the ray (a downpour here, a break behind it, then 30 km of storm)
// the slope between the two points carried back gave a share of several percent, of an optical
// depth of 60, right where the veil begins. The veil was opaque from its first meter, so the
// fog in front of it was cut off there on some rays and ran kilometers out on their
// neighbors: pale slabs of fog on the horizon in a downpour.
fn rain_share(reach: f32, front: f32, back: f32) -> f32 {
    if (reach < front) {
        let start = rain_start(front, back);
        return 0.1 * saturate((reach - start) / max(front - start, 1.0));
    }
    return min(0.1 + 0.8 * (reach - front) / max(back - front, 1.0), 1.0);
}

// Where the rain along this pixel's ray reaches optical depth `tau` (m): `depth` and `back_km`
// are the march's outputs (total optical depth, 10% and 90% points). Inverts `rain_share`.
fn rain_distance(tau: f32, depth: vec4<f32>, back_km: f32) -> f32 {
    let front = rain_reach(depth.w * 1000.0);
    let back = rain_reach(back_km * 1000.0);
    let share = tau / max(depth.z, 1e-6);
    var reach = front + (share - 0.1) / 0.8 * max(back - front, 1.0);
    if (share < 0.1) {
        let start = rain_start(front, back);
        reach = start + share * 10.0 * (front - start);
    }
    return rain_reach_inverse(max(reach, 0.0));
}

// The optical depth at which a veil of optical depth `tau` has reached half its opacity: most
// of its light comes from in front of that (ln 2 once it is opaque).
fn half_opacity_depth(tau: f32) -> f32 {
    return -log(0.5 * (1.0 + exp(-tau)));
}

// How far along `dir` the open water round the camera lies (`sky.water.x`: its level over
// the camera), m; 0 where the ray never comes down to it, with no open water near, or with
// the camera under it. Past the water's own shore this is the planet's ground at that level:
// the sky's picture of it has its veil already, and a second one over it does not show.
fn open_water_distance(dir: vec3<f32>) -> f32 {
    let level = sky.water.x;
    if (level > -0.05 || level < -1.0e5) { return 0.0; }
    if (frame.planet.w > 0.0) {
        let mu = dot(dir, normalize(-frame.planet.xyz));
        let hit = ray_shell_mu(frame.camera_world.w, mu, frame.camera_world.w + level).x;
        if (hit > 0.0) { return hit; }
        // Water drawn as a level sheet reaches up to the level horizon, a little over the
        // curved one: that last strip is as far off as water gets.
        return select(0.0, 2.0e5, mu < 0.0);
    }
    if (dir.y > -1.0e-5) { return 0.0; }
    return level / dir.y;
}

// Geometry pixels: only the part of the rain and cloud in front of the surface. A hill inside
// the rain is veiled by the rain between it and the camera, toward the color of the sky right
// behind it, so in a downpour the far hills and mountains fade into the grey instead of
// standing crisp in front of the curtains.
@fragment
fn fs_geo(in: FullscreenOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.position.xy);
    let d = textureLoad(scene_depth, px, 0);
    var dir = camera_dir(in.uv);
    var dist = 0.0;
    if (d > 0.0) {
        let ndc = vec4<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, d, 1.0);
        let p = frame.inv_view_proj * ndc;
        dist = length(p.xyz / p.w);
        dir = p.xyz / (p.w * dist);
    } else {
        // Open water is drawn over the sky after this depth was copied, so a sea or a lake
        // with nothing solid under it reads as sky here and went without its veil: under a
        // storm the far water stayed clear and bright to the horizon below a dark sky, and
        // clouds seen from above ended where the water began.
        dist = open_water_distance(dir);
        if (dist <= 0.0) { discard; }
    }
    let depth = textureSampleLevel(cloud_depth, linear_clamp, in.uv, 0.0);
    // The rain's optical depth reached at the surface. The march gives where 10% and 90% of
    // it is reached; between them the rain is about even along the ray, and showers beyond
    // the hill don't veil it.
    var veil = 0.0;
    var veil_mid = dist;
    if (depth.z > 0.0 && dist > sky.veil.x) {
        let back_km = textureSampleLevel(clear_sky, linear_clamp, in.uv, 0.0).a;
        let front = rain_reach(depth.w * 1000.0);
        let back = rain_reach(back_km * 1000.0);
        let tau = depth.z * rain_share(rain_reach(dist), front, back);
        veil = 1.0 - exp(-tau);
        veil_mid = min(dist, rain_distance(half_opacity_depth(tau), depth, back_km));
    }
    // The part of the cloud between its front and back (mountains reaching into it).
    let span = cloud_span(in.uv);
    let in_cloud = saturate((dist - span.x * 1000.0) / max((span.y - span.x) * 1000.0, 1.0));
    if (veil <= 0.0 && in_cloud <= 0.0) { discard; }
    let cl = clouds_at(in.uv);
    // Share of everything the sky shows in front of the surface: the rain's, then the cloud's.
    let k_rain = saturate(veil / max(1.0 - cl.a, 1e-3));
    let k = k_rain + (1.0 - k_rain) * in_cloud;
    // The surface already has the renderer's fog over it; what this pass puts in front lies
    // behind that fog too (as the sky's clouds do, `apply_full_sky_fog`). Without it far hills in
    // night rain faded to the unfogged black deck under a glowing fogged sky. The rain's light
    // only lies behind the fog out to where the rain is half opaque, as over the sky: fogged
    // all the way to a hill kilometers away, snow hid the hill in tan. The march already put
    // the air over its rain and clouds, so this is the fog alone.
    let k_cloud = k - k_rain;
    var through = 0.0;
    var inscatter = vec3(0.0);
    if (k_rain > 1e-4) {
        let f = fog_in_front(dir, in.position.xy, veil_mid);
        through += k_rain * f.a;
        inscatter += k_rain * f.rgb;
    }
    if (k_cloud > 1e-4) {
        let f = fog_in_front(dir, in.position.xy, dist);
        through += k_cloud * f.a;
        inscatter += k_cloud * f.rgb;
    }
    let alpha = 1.0 - (1.0 - cl.a) * k;
    let rgb = cl.rgb * through + inscatter * (1.0 - cl.a);
    return vec4<f32>(min(rgb, vec3(60000.0)), alpha);
}

// ---------------------------------------------------------------- damp air and sun shafts
// What the haze scatters of the light on it: water droplets, nearly white.
const HAZE_ALBEDO: vec3<f32> = vec3<f32>(0.95, 0.96, 0.98);
// Its phase function: a narrow lobe toward the sun (the glare round it and the brightness of a
// shaft seen looking up it) on a wide one (shafts seen from the side still show).
const HAZE_G_NARROW: f32 = 0.8;
const HAZE_G_WIDE: f32 = 0.25;
const HAZE_NARROW_SHARE: f32 = 0.4;
// How much of the sky's light the haze passes on, next to the sun's: the grey of shaded haze,
// which a shaft stands out against. Too much and the shafts drown in it.
const HAZE_SKY_LIGHT: f32 = 0.5;

// The light of the sky above on the haze. Not the renderer's `fog_sky_light`, which counts
// the ground too: wet ground under street lamps lit the whole night sky's haze brown.
fn haze_sky_light() -> vec3<f32> {
    return textureSampleLevel(env_irradiance, env_sampler, vec2<f32>(0.5, 0.0), 0.0).rgb * HAZE_SKY_LIGHT;
}

// Extinction of the damp air at camera-relative `rel`, 1/m: thickest on the ground, thinning
// upward with the scale height.
fn haze_density(rel: vec3<f32>) -> f32 {
    let h = fog_height(rel) - frame.fog.z;
    return sky.haze.x * exp(-max(h, -100.0) / max(sky.haze.y, 1.0));
}

// The damp air between the camera and what a pixel shows, lit where the sun gets through the
// clouds and past the hills and dark where it does not: shafts of light under a breaking sky.
// Every pixel, sky and ground alike (the renderer's own haze is too thin and too low to show
// the clouds' shadows in the air). Its light in rgb, what it lets through in alpha.
@fragment
fn fs_haze(in: FullscreenOut) -> @location(0) vec4<f32> {
    if (sky.haze.x <= 0.0 || frame.exposure.w > 0.5) { discard; }
    let d = textureLoad(scene_depth, vec2<i32>(in.position.xy), 0);
    var dir = camera_dir(in.uv);
    var end = sky.haze.z;
    if (d > 0.0) {
        let ndc = vec4<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, d, 1.0);
        let p = frame.inv_view_proj * ndc;
        let dist = length(p.xyz / p.w);
        dir = p.xyz / (p.w * max(dist, 1e-4));
        end = min(end, dist);
    } else if (frame.planet.w > 0.0) {
        let ground = ray_shell_mu(frame.camera_world.w, dot(dir, normalize(-frame.planet.xyz)), 0.0);
        if (ground.x > 0.0) { end = min(end, ground.x); }
    }
    // Above about six scale heights there is none left: a ray climbing out ends there, and a
    // camera above it looking up sees none.
    let top = 6.0 * sky.haze.y;
    let h0 = fog_height(vec3<f32>(0.0)) - frame.fog.z;
    let climb = fog_height(dir * 1000.0) - frame.fog.z - h0; // m gained per km along the ray
    var begin = 0.0;
    if (climb > 1e-3) {
        end = min(end, max(top - h0, 0.0) / climb * 1000.0);
    } else if (h0 > top) {
        if (climb > -1e-3) { discard; }
        begin = (h0 - top) / -climb * 1000.0;
    }
    if (end - begin < 1.0) { discard; }

    let mu = dot(dir, frame.sun_dir.xyz);
    let phase = mix(henyey_greenstein(mu, HAZE_G_WIDE), henyey_greenstein(mu, HAZE_G_NARROW), HAZE_NARROW_SHARE);
    // The sun through the air above, taken once where most of a ray's haze lies.
    let sun = frame.sun_color.rgb * sun_transmittance(dir * (begin + min(end - begin, 3.0 * sky.haze.y))) * phase;
    let sky_light = haze_sky_light();

    // Samples crowd toward the camera (the square of an even spacing): near shafts are sharp,
    // far ones a few hundred meters of haze each, as the clouds' shadow map resolves them.
    let steps = i32(clamp(sky.haze.w, 4.0, 48.0));
    let jitter = frame_noise(in.position.xy);
    var light = vec3<f32>(0.0);
    var through = 1.0;
    var dims = 0.0;
    let span = end - begin;
    // Falling rain or snow hides the haze behind it as it hides a hill (`fs_geo`): without
    // this the haze kilometers off was drawn over a downpour at full strength.
    let rain = textureSampleLevel(cloud_depth, linear_clamp, in.uv, 0.0);
    var rain_front = 0.0;
    var rain_back = 1.0;
    if (rain.z > 0.0) {
        rain_front = rain_reach(rain.w * 1000.0);
        rain_back = rain_reach(textureSampleLevel(clear_sky, linear_clamp, in.uv, 0.0).a * 1000.0);
    }
    for (var i = 0; i < steps; i++) {
        let u0 = f32(i) / f32(steps);
        let u1 = f32(i + 1) / f32(steps);
        let um = (f32(i) + jitter) / f32(steps);
        let t = begin + span * um * um;
        let at = dir * t;
        let tau = haze_density(at) * span * (u1 * u1 - u0 * u0);
        let lit = cloud_shadow(at) * far_shadow_sun(at);
        let part = 1.0 - exp(-tau);
        // The renderer's fog lies in the same air: haze behind a bank of fog is hidden by it
        // (drawn over the fogged scene without this, a foggy morning got a tan sky; see the
        // end too).
        let fog = exp(-height_fog_optical_depth(dir, 0.0, t));
        var shown = 1.0;
        if (rain.z > 0.0 && t > sky.veil.x) {
            shown = exp(-rain.z * rain_share(rain_reach(t), rain_front, rain_back));
        }
        light += through * fog * shown * part * (sun * lit + sky_light);
        // Haze behind the rain does not dim the rain's own light either.
        dims += through * shown * part;
        through *= 1.0 - part;
    }
    // What the pixel shows is the fog's own light from close by and, through the fog, the
    // scene: the haze dims only the second (dimming both drew a dark band over a fogged sky).
    let seen = exp(-height_fog_optical_depth(dir, 0.0, end));
    return vec4<f32>(min(pre_expose(light * HAZE_ALBEDO), vec3(60000.0)), 1.0 - dims * seen);
}

// --- The air over a lit town ---
// The light a town's lamps send up (glow.rs) shows in whatever hangs in the air over its
// roofs: falling rain or snow, fog, haze. Close to a lamp the renderer's fog is lit by the
// lamp itself, as far as the lamp reaches; this is all the lamps together, from above them to
// the cloud base, where each one's own reach has long ended: the dome of light a town stands
// under on a wet night.

// As `town_light` in clouds.wgsl: the lamps' light arriving from below `over_m` over them
// at camera-relative `xz`, lux.
const GLOW_BLUR_PER_HEIGHT: f32 = 1.8;
const GLOW_SCALE_RISE_M: f32 = 30.0;
fn town_light_over(at_xz: vec2<f32>, over: f32) -> vec3<f32> {
    let wide = min(1.0 + max(over, 0.0) / GLOW_SCALE_RISE_M, sky.glow_scale.x);
    return town_light_as(at_xz, over, wide);
}
// The same of the town `wide` times as wide as it is built (1: as built, which is what the
// fog in its own streets is lit by).
fn town_light_as(at_xz: vec2<f32>, over: f32, wide: f32) -> vec3<f32> {
    if (sky.glow.z <= 0.0) { return vec3(0.0); }
    let over_m = over / wide;
    let xz = sky.glow_scale.yz + (at_xz - sky.glow_scale.yz) / wide;
    let uv = (xz - sky.glow.xy) / sky.glow.z;
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    if (edge <= 0.0) { return vec3(0.0); }
    let cell = sky.glow.z / f32(textureDimensions(town_glow).x);
    let top = f32(textureNumLevels(town_glow)) - 1.0;
    let lod = min(log2(max(max(over_m, 1.0) * GLOW_BLUR_PER_HEIGHT / cell, 1.0)), top);
    let lo = floor(lod);
    let a = textureSampleLevel(town_glow, linear_clamp, uv, lo).rgb;
    let b = textureSampleLevel(town_glow, linear_clamp, uv, min(lo + 1.0, top)).rgb;
    return mix(a, b, lod - lo) * smoothstep(0.0, 0.1, edge);
}

const GLOW_STEPS: i32 = 10;
// How much of the light coming up at it a drop or droplet sends on toward a viewer looking
// across or up, of what it would send were it to scatter evenly: drops throw most of their
// light forward, and the lamps' light has been through a few of them by then.
const GLOW_SIDEWAYS: f32 = 0.4;
// Light from all of the half-space below adds up to twice what falls on a level sheet;
// scattered evenly, a 4π-th of it goes each way.
const GLOW_PER_LUX: f32 = 2.0 / (4.0 * PI);
// The lamps' own light reaches this far up in the renderer's fog (the dome starts above it).
const GLOW_OVER_LAMPS_M: f32 = 8.0;

@fragment
fn fs_glow(in: FullscreenOut) -> @location(0) vec4<f32> {
    if (sky.glow.z <= 0.0 || sky.glow_air.w <= 0.0 || frame.exposure.w > 0.5) { discard; }
    let d = textureLoad(scene_depth, vec2<i32>(in.position.xy), 0);
    var dir = camera_dir(in.uv);
    var end = sky.glow_air.z;
    if (d > 0.0) {
        let ndc = vec4<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, d, 1.0);
        let p = frame.inv_view_proj * ndc;
        let dist = length(p.xyz / p.w);
        dir = p.xyz / (p.w * max(dist, 1e-4));
        end = min(end, dist);
    }
    // The lit air lies between the lamps and the cloud base.
    let floor_m = sky.glow.w + GLOW_OVER_LAMPS_M;
    let roof_m = max(sky.glow_air.y, floor_m + 1.0);
    var begin = 0.0;
    if (abs(dir.y) > 1e-4) {
        let a = floor_m / dir.y;
        let b = roof_m / dir.y;
        begin = max(min(a, b), 0.0);
        end = min(end, max(a, b));
    } else if (0.0 < floor_m || 0.0 > roof_m) {
        discard;
    }
    if (end - begin < 1.0) { discard; }

    let jitter = frame_noise(in.position.xy);
    let span = end - begin;
    var light = vec3<f32>(0.0);
    var od_before = height_fog_optical_depth(dir, 0.0, begin);
    var t0 = begin;
    for (var i = 0; i < GLOW_STEPS; i++) {
        // Samples crowd toward the camera, as the haze's do.
        let u1 = f32(i + 1) / f32(GLOW_STEPS);
        let um = (f32(i) + jitter) / f32(GLOW_STEPS);
        let t1 = begin + span * u1 * u1;
        let t = begin + span * um * um;
        let od_after = height_fog_optical_depth(dir, 0.0, t1);
        // What scatters along this stretch: the renderer's fog and haze, and the rain or snow.
        let tau = (od_after - od_before) + sky.glow_air.x * (t1 - t0);
        // And what hides it from here: the same, up to its middle.
        let before = 0.5 * (od_before + od_after) + sky.glow_air.x * t;
        let at = dir * t;
        light += town_light_over(at.xz, at.y - sky.glow.w) * (1.0 - exp(-tau)) * exp(-before);
        od_before = od_after;
        t0 = t1;
    }
    light *= GLOW_PER_LUX * GLOW_SIDEWAYS * sky.glow_air.w;
    return vec4<f32>(min(pre_expose(light), vec3(60000.0)), 1.0);
}


// ---------------------------------------------------------------- dust close by
fn dust_air() -> DustAir {
    return DustAir(sky.dust_front, sky.dust_level, sky.dust_noise, sky.dust_light, sky.dust_light_dir);
}

// Samples of the dust along a pixel's ray out to where the march takes over.
const DUST_STEPS: i32 = 20;
// They crowd toward the camera by this power of an even spacing.
const DUST_CROWD: f32 = 2.5;

// How the wind tears the dust near the camera into streaks: curtains a hundred meters long
// and ribbons a few meters across that race past downwind, thick and thin by turns (a
// sandstorm's air is never even, and through it a street's far end comes and goes). A factor
// on what the dust at camera-relative `at` hides, 1 beyond a few hundred meters, where the
// streaks are too fine to tell.
fn dust_streaks(at: vec3<f32>, t: f32) -> f32 {
    let near = sky.dust_wind.w * (1.0 - smoothstep(180.0, 460.0, t));
    if (near <= 0.0) { return 1.0; }
    let q = at + sky.dust_noise.xyz;
    let wind = sky.dust_wind.xy;
    let a = dot(q.xz, wind) - sky.dust_wind.z;
    let c = dot(q.xz, vec2<f32>(-wind.y, wind.x));
    let big = textureSampleLevel(dust_noise, linear_repeat, vec3<f32>(a / 400.0, q.y / 60.0, c / 90.0), 0.0);
    let thick = smoothstep(0.2, 0.8, big.g);
    var m = 0.25 + 1.9 * thick * thick;
    let close = 1.0 - smoothstep(40.0, 130.0, t);
    if (close > 0.0) {
        let small = textureSampleLevel(dust_noise, linear_repeat, vec3<f32>(a / 90.0, q.y / 15.0, c / 20.0) + vec3(0.37, 0.11, 0.73), 0.0);
        m *= mix(1.0, 0.45 + 2.6 * small.g * small.b, close);
    }
    return mix(1.0, m, near);
}

// The dust between the camera and what a pixel shows, out to `DUST_FAR_M` (beyond, the
// clouds' march has it): the brown air inside a sandstorm that takes a street's far end, and
// the wall's face as it closes the last kilometer. At full resolution and against the scene's
// depth, so a lamp post ten meters off stands clear of the house behind it. Its light in rgb,
// what it lets through in alpha.
@fragment
fn fs_dust(in: FullscreenOut) -> @location(0) vec4<f32> {
    let da = dust_air();
    if (!dust_present(da) || frame.exposure.w > 0.5) { discard; }
    let d = textureLoad(scene_depth, vec2<i32>(in.position.xy), 0);
    var dir = camera_dir(in.uv);
    var end = DUST_FAR_M;
    if (d > 0.0) {
        let ndc = vec4<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, d, 1.0);
        let p = frame.inv_view_proj * ndc;
        let dist = length(p.xyz / p.w);
        dir = p.xyz / (p.w * max(dist, 1e-4));
        end = min(end, dist);
    } else if (frame.planet.w > 0.0) {
        let ground = ray_shell_mu(frame.camera_world.w, dot(dir, normalize(-frame.planet.xyz)), 0.0);
        if (ground.x > 0.0) { end = min(end, ground.x); }
    }
    // The dust ends at its ceiling: a ray climbing out ends there, and a camera above it
    // looking up sees none.
    let h0 = dust_height(da, vec3<f32>(0.0));
    let climb = (dust_height(da, dir * 1000.0) - h0) * 0.001;
    var begin = 0.0;
    if (climb > 1e-6) {
        end = min(end, max(DUST_CEILING_M - h0, 0.0) / climb);
    } else if (h0 > DUST_CEILING_M) {
        if (climb > -1e-6) { discard; }
        begin = (h0 - DUST_CEILING_M) / -climb;
    }
    if (end - begin < 0.5) { discard; }

    let cos_t = dot(dir, da.light_dir.xyz);
    let key = da.light.rgb * sun_transmittance(vec3<f32>(0.0, 50.0, 0.0));
    let sky_light = dust_sky_light(da, frame.camera_world.w) * da.light.rgb;
    let jitter = frame_noise(in.position.xy);
    let span = end - begin;
    // Only a ray at the sun has to know how little gets through once the dust has hidden
    // what lies behind it.
    let at_sun = d <= 0.0 && cos_t > 0.9997;
    var light = vec3<f32>(0.0);
    var through = 1.0;
    for (var i = 0; i < DUST_STEPS; i++) {
        let u0 = f32(i) / f32(DUST_STEPS);
        let u1 = f32(i + 1) / f32(DUST_STEPS);
        let um = (f32(i) + jitter) / f32(DUST_STEPS);
        let t = begin + span * pow(um, DUST_CROWD);
        let at = dir * t;
        let h = dust_height(da, at);
        let sigma = dust_sigma(da, dust_noise, at, h, 2) * dust_streaks(at, t);
        let tau = sigma * (1.0 - dust_far_share(t)) * span * (pow(u1, DUST_CROWD) - pow(u0, DUST_CROWD));
        if (tau <= 1e-5) { continue; }
        let part = 1.0 - exp(-tau);
        // Past where the dust has hidden all but a few thousandths its own light no longer
        // shows, but what it lets through still counts (the sun's pale disc).
        if (through >= 0.004) {
            light += through * part * dust_light(da, dust_noise, at, h, sigma, key, sky_light, cos_t, 3);
            if (through * (1.0 - part) < 0.004) { light /= 1.0 - through * (1.0 - part); }
        }
        through *= 1.0 - part;
        if (through < select(0.004, 1e-7, at_sun)) {
            through = 0.0;
            break;
        }
    }
    if (through > 0.9995) { discard; }
    var rgb = min(pre_expose(light), vec3(60000.0));
    // The sun through the dust: a pale disc, amber where the dust is deep. The sky's own
    // disc is capped at the brightest the picture holds, a few times under the sun's real
    // brightness, so through dust that passes a hundred-thousandth it was lost in the dust's
    // glow, where the real sun still shows. Give back what the cap took.
    let cos_sun = cos(sky.sun.w);
    let cd = dot(dir, sky.sun.xyz);
    if (d <= 0.0 && cd > cos_sun && through > 0.0) {
        let mu = saturate((cd - cos_sun) / (1.0 - cos_sun));
        let disc = pre_expose(sky.sun_color.rgb / (PI * sky.sun.w * sky.sun.w)
            * view_transmittance(dir) * (0.4 + 0.6 * sqrt(mu)));
        let behind = clouds_at(in.uv).a;
        let deep = saturate(-log(max(through * behind, 1e-9)) / 9.0);
        let seen = disc * behind * through * mix(vec3<f32>(1.0), vec3<f32>(1.0, 0.7, 0.4), deep);
        rgb += max(min(seen, vec3(60000.0)) - min(disc, vec3(60000.0)) * behind * through, vec3(0.0));
    }
    return vec4<f32>(rgb, through);
}

// ---------------------------------------------------------------- the sea of fog
// Fog that fills the low country to a level (sea.rs): seen from inside as a bright blank, from
// its shore as a white floor the hills stand out of, from the air as a sea to the horizon.
// Samples along a pixel's ray through it.
const SEA_STEPS: i32 = 14;
// They crowd toward where the ray enters the fog by this power of an even spacing.
const SEA_CROWD: f32 = 1.6;
// A ray is followed until the fog has hidden all but a thousandth of what lies behind.
const SEA_OPAQUE: f32 = 7.0;
// How high the banks on the sea's top stand, in swell heights.
const SEA_BANKS: f32 = 1.6;
// And the chop and tufts on those.
const SEA_FINE: f32 = 1.5;
// How much of its color the sky's light keeps in the fog: fog in the shade under a blue sky
// is blue as shaded snow is, which a camera shows and the eye discounts; all of it and a
// pit of fog reads as a pool of water.
const SEA_SKY_COLOR: f32 = 0.55;

// How far camera-relative `p` lies under the sea's level top, in sea depths.
fn sea_under(p: vec3<f32>) -> f32 {
    return (sky.sea.x - (fog_height(p) - fog_height(vec3<f32>(0.0)))) / max(sky.sea.y, 0.5);
}

// The banks on the sea's top over camera-relative `p`, a few hundred meters across, 0..1.
// They lie askew on the domes (`domes` 0..1), not in step with them.
fn sea_banks(p: vec3<f32>, domes: f32) -> f32 {
    let w = p.xz + sky.sea_shape.xy + (domes - 0.5) * 900.0;
    return textureSampleLevel(dust_noise, linear_repeat, vec3<f32>(w / 2048.0, 0.71), 0.0).b;
}

// The swells on the top over camera-relative `p`: long, low and slow, as a fog sea's are.
// Domes a mile and more across (x, 0..1) carry banks (y, 0..1), and on those chop a hundred
// meters across with tufts of thirty (z, 0..1: what a pit too small for a bank has for a
// top); w is their height in sea depths, added to the depth under the level top. (Lengths
// that divide the tile the camera's place is wrapped to in clouds.rs.)
fn sea_swell(p: vec3<f32>) -> vec4<f32> {
    let q = p.xz + sky.sea_shape.xy;
    let domes = textureSampleLevel(dust_noise, linear_repeat, vec3<f32>(q / 8192.0, 0.37), 0.0).g;
    let banks = sea_banks(p, domes);
    let chop = textureSampleLevel(dust_noise, linear_repeat, vec3<f32>(q / 512.0, 0.13), 0.0);
    let fine = chop.r * 0.6 + chop.a * 0.4;
    let height = (domes - 0.6) * 2.0 + (banks - 0.6) * SEA_BANKS + (fine - 0.5) * SEA_FINE;
    return vec4<f32>(domes, banks, fine, height * sky.sea_shape.z / max(sky.sea.y, 0.5));
}

// The optical depth of the level sea along a ray from `t0` to `t`, whose height over the top
// changes by `a` per meter from `u0` sea depths under it (no swells, no wisps, a flat world:
// good for telling how far the ray is worth following).
fn sea_level_depth(u0: f32, a: f32, t0: f32, t: f32) -> f32 {
    let depth = max(sky.sea.y, 0.5);
    let u1 = u0 - a * (t - t0) / depth;
    if (abs(a) < 1e-4) { return sky.sea.z * sea_profile(u0) * (t - t0); }
    return sky.sea.z * depth / abs(a) * abs(sea_column(u1) - sea_column(u0));
}

// The lamps' light scattered toward the eye by the fog along the view ray `view` between
// `near` and `far` meters: for each lamp the airlight integral of its 1/d² light along that
// stretch (as `lamps_through_rain`), dimmed by the fog it crosses on the way to the ray and
// on to the eye. A lantern in the fog stands in a glow; one far inside is only the glow.
fn lamps_through_sea(view: vec3<f32>, near: f32, far: f32) -> vec3<f32> {
    let count = frame.counts.x;
    if (count == 0u || far <= near) { return vec3<f32>(0.0); }
    let lamps = lamp_mask(view * max(near, 1.0), count);
    let n = select(min(count, 16u), count, lamps.tiled);
    var c = vec3<f32>(0.0);
    for (var w = 0u; w * 32u < n; w++) {
        var bits = lamp_word(lamps, w, n);
        loop {
            if (bits == 0u) { break; }
            let i = w * 32u + firstTrailingBit(bits);
            bits &= bits - 1u;
            let l = point_lights[i];
            if (lamp_room(l) != 0u) { continue; }
            let at = l.position_range.xyz;
            let range = l.position_range.w;
            // A lightning flash is no lantern.
            if (range > 500.0) { continue; }
            let s0 = dot(at, view);
            let h2 = max(dot(at, at) - s0 * s0, 0.0);
            if (h2 >= range * range) { continue; }
            let chord = sqrt(range * range - h2);
            let lo = max(near, s0 - chord);
            let hi = min(far, s0 + chord);
            if (hi <= lo) { continue; }
            let h = sqrt(max(h2, 0.04));
            let j = (atan((hi - s0) / h) - atan((lo - s0) / h)) / h;
            let sc = clamp(s0, lo, hi);
            let dc2 = h2 + sq(sc - s0);
            let window = sq(saturate(1.0 - sq(dc2 / (range * range))));
            // The fog where the ray passes the lamp: what it scatters there, and what it
            // hides between lamp, ray and eye.
            let sigma = sky.sea.z * sea_profile(sea_under(view * sc));
            if (sigma <= 0.0) { continue; }
            let hidden = exp(-sigma * (sqrt(dc2) * 0.6 + (sc - near) * 0.8));
            // Fog throws most of its light on forward, but scatters it again and again: a
            // glow round the lamp as the eye sees it on a wide soft one.
            let to_lamp = normalize(at - view * lo);
            let phase = 0.5 + 2.2 * pow(saturate(dot(view, to_lamp)), 8.0);
            c += l.color_radius.rgb * (phase * window * j * sigma * hidden);
        }
    }
    return c * INV_PI * 0.15;
}

// The sea of fog between the camera and what a pixel shows. At full resolution and against
// the scene's depth: a hill or a tower cuts the fog pixel by pixel and its shore thins out by
// itself where the ground rises through the top. Its light in rgb, what it lets through in
// alpha.
@fragment
fn fs_sea(in: FullscreenOut) -> @location(0) vec4<f32> {
    let depth_m = sky.sea.y;
    if (depth_m <= 0.0 || sky.sea.z <= 0.0 || frame.exposure.w > 0.5) { discard; }
    let d = textureLoad(scene_depth, vec2<i32>(in.position.xy), 0);
    var dir = camera_dir(in.uv);
    var end = sky.sea.w;
    if (d > 0.0) {
        let ndc = vec4<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, d, 1.0);
        let p = frame.inv_view_proj * ndc;
        let dist = length(p.xyz / p.w);
        dir = p.xyz / (p.w * max(dist, 1e-4));
        end = min(end, dist);
    } else {
        if (frame.planet.w > 0.0) {
            let ground = ray_shell_mu(frame.camera_world.w, dot(dir, normalize(-frame.planet.xyz)), 0.0);
            if (ground.x > 0.0) { end = min(end, ground.x); }
        }
        let water = open_water_distance(dir);
        if (water > 0.0) { end = min(end, water); }
    }
    // The ray's height over the camera's as a + b t: on a planet the level top falls away
    // from a straight ray.
    let h1 = fog_height(dir * 1000.0) - fog_height(vec3<f32>(0.0));
    let h2 = fog_height(dir * 2000.0) - fog_height(vec3<f32>(0.0));
    let a = (4.0 * h1 - h2) / 2000.0;
    let b = max((h2 - 2.0 * h1) / 2.0e6, 0.0);
    // Where it is under the highest a swell stands: none of the sea lies outside that.
    let lid = sky.sea.x + 2.7 * sky.sea_shape.z;
    var begin = 0.0;
    if (b > 1e-12) {
        let disc = a * a + 4.0 * b * lid;
        if (disc <= 0.0) { discard; }
        let root = sqrt(disc);
        let t_in = (-a - root) / (2.0 * b);
        let t_out = (-a + root) / (2.0 * b);
        if (t_out <= 0.0) { discard; }
        begin = max(t_in, 0.0);
        end = min(end, t_out);
    } else if (a > 1e-6) {
        if (lid <= 0.0) { discard; }
        end = min(end, lid / a);
    } else if (lid < 0.0) {
        if (a > -1e-6) { discard; }
        begin = lid / a;
    }
    if (end - begin < 0.25) { discard; }

    // How far the ray is worth following: to where the level sea has hidden what is behind.
    let u_begin = (sky.sea.x - (a * begin + b * begin * begin)) / max(depth_m, 0.5);
    let a_begin = a + 2.0 * b * begin;
    var cap = end;
    var capped = false;
    if (sea_level_depth(u_begin, a_begin, begin, end) > SEA_OPAQUE) {
        var lo = begin;
        var hi = end;
        for (var k = 0; k < 9; k++) {
            let mid = 0.5 * (lo + hi);
            if (sea_level_depth(u_begin, a_begin, begin, mid) > SEA_OPAQUE) { hi = mid; } else { lo = mid; }
        }
        // The swells may have the fog start a little later than the level sea does.
        cap = min(end, hi + 3.0 * sky.sea_shape.z / max(abs(a_begin), 0.02));
        capped = true;
    }

    let key_dir = sky.dust_light_dir.xyz;
    let cos_t = dot(dir, key_dir);
    let mu0 = max(key_dir.y, 0.06);
    let key = sky.dust_light.rgb * sun_transmittance(dir * begin + vec3<f32>(0.0, 20.0, 0.0)) * saturate(key_dir.y * 12.0 + 0.3);
    // Droplets: a sharp forward lobe (the glare round a low sun through the fog) on a wide one.
    let phase = 0.55 * henyey_greenstein(cos_t, SEA_G) + 0.45 * henyey_greenstein(cos_t, 0.25);
    // The sky's light on the fog from the sky's table, not the sky map: that holds the fog
    // itself (clouds.wgsl), and the dimmed sun's sky when the camera is deep in it.
    var sky_up = frame.ambient.rgb;
    if (frame.planet.w > 0.0) {
        let zenith = normalize(-frame.planet.xyz);
        sky_up += atmosphere_sky_irradiance(max(frame.camera_world.w, 0.0), dot(zenith, key_dir)) * sky.dust_light.rgb;
    }
    sky_up = mix(vec3<f32>(dot(sky_up, vec3<f32>(0.2126, 0.7152, 0.0722))), sky_up, SEA_SKY_COLOR);
    sky_up = sea_sky_under_cover(sky_up, key, key_dir.y, sky.glow_scale.w);
    // The whole sea's optical depth, straight down and along the light.
    let tau_all = sky.sea.z * depth_m * SEA_COLUMN_ALL;
    let slant = 1.0 / (0.5 + mu0);

    // Toward the sun over the ground (x, z), how much of the sun's direction lies along the
    // ground, and its climb per meter that way.
    let along = length(key_dir.xz);
    let sunward = vec3<f32>(key_dir.xz / max(along, 1e-4), along);
    let tan_sun = max(key_dir.y, 0.0) / max(along, 1e-4);

    let jitter = frame_noise(in.position.xy);
    let span = cap - begin;
    var light = vec3<f32>(0.0);
    var through = 1.0;
    for (var i = 0; i < SEA_STEPS; i++) {
        let u0 = f32(i) / f32(SEA_STEPS);
        let u1 = f32(i + 1) / f32(SEA_STEPS);
        let um = (f32(i) + jitter) / f32(SEA_STEPS);
        let t = begin + span * pow(um, SEA_CROWD);
        let at = dir * t;
        let swell = sea_swell(at);
        let u = sea_under(at) + swell.w;
        var sigma = sky.sea.z * sea_profile(u);
        if (sigma <= 0.0) { continue; }
        // Wisps in the top of it, lifting off: none deeper down, where fog is even.
        let shell = 1.0 - smoothstep(0.08, 0.45, u);
        if (shell > 0.0) {
            let q = at.xz + sky.sea_shape.xy;
            let n = textureSampleLevel(dust_noise, linear_repeat, vec3<f32>(q / 95.0, u * depth_m / 42.0) + vec3<f32>(0.13, 0.57, 0.31), 0.0);
            sigma *= mix(1.0, 0.25 + 1.5 * n.g * (0.6 + 0.8 * n.b), shell);
        }
        let tau = sigma * span * (pow(u1, SEA_CROWD) - pow(u0, SEA_CROWD));
        let part = 1.0 - exp(-tau);
        // The fog overhead, and under: how much of the light from above is left here, coming
        // down and coming back up (two streams through a slab that swallows nothing).
        let over = min(sky.sea.z * depth_m * sea_column(u), tau_all);
        let both = sea_streams(tau_all, over, slant);
        let both_sky = sea_streams(tau_all, over, 1.0);
        // The sun where it comes in through the top over this spot: the clouds' shadows and
        // the hills' lie on the sea.
        let up = min(max(u, 0.0) * depth_m / mu0, 600.0);
        var lit = cloud_shadow(at + key_dir * up) * far_shadow_sun(at + key_dir * min(up, 60.0));
        // The swells: a slope toward the sun takes more of it, and under a low sun a swell
        // lays its shadow over the fog behind it. Only the top of the sea shows either.
        var mu = mu0;
        if (u < 0.7 && sunward.z > 0.0) {
            // (The banks alone: the domes hardly rise over these few hundred meters.)
            let toward = vec3<f32>(sunward.x, 0.0, sunward.y);
            let scale = SEA_BANKS * sky.sea_shape.z;
            let near_rise = (sea_banks(at + toward * 100.0, swell.x) - swell.y) * scale;
            let far_rise = (sea_banks(at + toward * 400.0, swell.x) - swell.y) * scale;
            let slope = near_rise / 100.0;
            let facing = (key_dir.y - slope * sunward.z) / sqrt(1.0 + slope * slope);
            let top = 1.0 - smoothstep(0.3, 0.7, u);
            mu = mix(mu0, clamp(facing, 0.02, 1.0), top);
            let soft = 0.35 * sky.sea_shape.z;
            let hidden = max(
                smoothstep(0.0, soft, near_rise - 100.0 * tan_sun),
                smoothstep(0.0, soft, far_rise - 400.0 * tan_sun));
            lit *= 1.0 - 0.85 * hidden * top;
        }
        let sun = key * lit * (exp(-over / mu) * phase + mu * INV_PI * both);
        // Under the open sky a crest of the top sees more of it than the hollow beside it.
        let open = mix(1.0, 0.62 + 0.76 * swell.z, 1.0 - smoothstep(0.15, 0.6, u));
        // A lit town under the fog lights it from below: the same two streams, turned over.
        var town = vec3<f32>(0.0);
        if (sky.glow.z > 0.0) {
            // And from above, by what the clouds over the town send back down of it.
            // (A deep deck returns most of the light from below: `GLOW_RETURNED` in clouds.wgsl.)
            let returned = town_light_over(at.xz, sky.glow_air.y - sky.glow.w) * (0.8 * INV_PI * sky.glow_scale.w * sky.glow_air.w);
            town = returned * both_sky * open;
            let from_below = sea_streams(tau_all, max(tau_all - over, 0.0), 1.0);
            town += town_light_as(at.xz, max(at.y - sky.glow.w, 1.0), 1.0) * INV_PI * from_below;
        }
        light += through * part * (sun + sky_up * both_sky * open + town);
        through *= 1.0 - part;
        if (through < 0.001) { break; }
    }
    if (capped && through < 0.05) { through = 0.0; }
    light += lamps_through_sea(dir, begin, min(cap, begin + 400.0));
    if (through > 0.9995 && dot(light, vec3<f32>(1.0)) <= 0.0) { discard; }
    return vec4<f32>(min(pre_expose(light * SEA_ALBEDO), vec3(60000.0)), through);
}
