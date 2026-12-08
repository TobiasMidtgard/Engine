// Post-processing: tonemapping (HDR pre-exposed -> display LDR) with bloom and grading.
// Requires lib_types only.

struct PostParams {
    // x: tonemapper (0 AgX, 1 ACES, 2 Reinhard, 3 none, 4 AgX punchy, 5 PBR neutral),
    // y: saturation, z: contrast, w: vignette
    params: vec4<f32>,
    // x: bloom intensity (0..1 mix), y: film grain, z: real time, w: bloom normalization
    params2: vec4<f32>,
    // x: sharpening 0..1, y: white balance warm(+)/cool(-), z: pre-exposure, w: night desaturation
    params3: vec4<f32>,
    // x: 1 when the scene is upscaled to the viewport (a render scale under 1), y: the
    // viewport's aspect (width / height), z: tan(vertical field of view / 2), w unused
    params4: vec4<f32>,
    // The sun's glare (`sun_glare_light`): xy where the sun is in the image (uv), z its
    // angular radius (radians), w the glare's strength (0: none)
    sun: vec4<f32>,
    // rgb: the sun's illuminance reaching the camera, pre-exposed; w: the luminance its disc
    // has in the image when nothing covers it, pre-exposed
    sun_light: vec4<f32>,
    // Local exposure (`LocalExposure::uniform`): [0] the highlights' and shadows' scales and
    // their knees (stops); [1] xy uv to the grid's uv, z w the grid's depth at log2 luminance
    // 0 and per stop; [2] x the middle gray's log2, y 1 when on
    local: array<vec4<f32>, 3>,
};

@group(0) @binding(0) var hdr_tex: texture_2d<f32>;
@group(0) @binding(1) var post_sampler: sampler;
@group(0) @binding(2) var<uniform> post: PostParams;
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;
@group(0) @binding(4) var local_grid: texture_3d<f32>;

// The mesopic range, log10 cd/m^2: rods alone below the first, cones alone above the second
// (CIE 191:2010: 0.005 to 5 cd/m^2).
const MESOPIC_LOW_LOG10: f32 = -2.3;
const MESOPIC_HIGH_LOG10: f32 = 0.7;
const LOG10_2: f32 = 0.30103;

// Luminance as the rods see it (Larson, Rushmeier and Piatko 1997, from CIE XYZ), scaled so
// that white daylight keeps its photopic luminance: firelight (1, 0.5, 0.22) reads about a
// third as bright, a blue-white moonlit sky brighter.
fn scotopic_luminance(c: vec3<f32>) -> f32 {
    let x = dot(vec3<f32>(0.4124, 0.3576, 0.1805), c);
    let y = dot(vec3<f32>(0.2126, 0.7152, 0.0722), c);
    let z = dot(vec3<f32>(0.0193, 0.1192, 0.9505), c);
    let v = y * (1.33 * (1.0 + (y + z) / max(x, 1e-9)) - 1.68) / 2.573;
    return clamp(v, 0.0, 4.0 * y);
}

fn agx_contrast(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

// AgX (Troy Sobotka; fit by Benjamin Wrensch) with an ASC CDL look in AgX space: `power`
// adds contrast, `sat` color. (1, 1) is the base look, (1.35, 1.4) Blender's "Punchy".
fn agx(c: vec3<f32>, power: f32, sat: f32) -> vec3<f32> {
    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.842479062253094, 0.0423282422610123, 0.0423756549057051),
        vec3<f32>(0.0784335999999992, 0.878468636469772, 0.0784336),
        vec3<f32>(0.0792237451477643, 0.0791661274605434, 0.879142973793104));
    let inv_mat = mat3x3<f32>(
        vec3<f32>(1.19687900512017, -0.0528968517574562, -0.0529716355144438),
        vec3<f32>(-0.0980208811401368, 1.15190312990417, -0.0980434501171241),
        vec3<f32>(-0.0990297440797205, -0.0989611768448433, 1.15107367264116));
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    var v = agx_mat * max(c, vec3(0.0));
    v = clamp(log2(max(v, vec3(1e-10))), vec3(min_ev), vec3(max_ev));
    v = (v - min_ev) / (max_ev - min_ev);
    v = agx_contrast(v);
    v = pow(max(v, vec3(0.0)), vec3(power));
    let l = dot(v, vec3<f32>(0.2126, 0.7152, 0.0722));
    v = l + sat * (v - l);
    v = inv_mat * v;
    return pow(max(v, vec3(0.0)), vec3(2.2));
}

// Khronos PBR Neutral tone mapping.
fn pbr_neutral(color: vec3<f32>) -> vec3<f32> {
    let start = 0.8 - 0.04;
    let desat = 0.15;
    let x = min(color.r, min(color.g, color.b));
    var offset = 0.04;
    if (x < 0.08) { offset = x - 6.25 * x * x; }
    var c = color - offset;
    let peak = max(c.r, max(c.g, c.b));
    if (peak < start) { return c; }
    let d = 1.0 - start;
    let new_peak = 1.0 - d * d / (peak + d - start);
    c *= new_peak / peak;
    let g = 1.0 - 1.0 / (desat * (peak - new_peak) + 1.0);
    return mix(c, vec3(new_peak), g);
}

fn aces_fitted(c: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let cc = 2.43;
    let d = 0.59;
    let e = 0.14;
    return saturate3((c * (a * c + b)) / (c * (cc * c + d) + e));
}

@vertex
fn vs_fullscreen(@builtin(vertex_index) i: u32) -> FullscreenOut {
    return fullscreen_vertex(i, 0.0);
}

struct TonemapOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // How much of the sun's disc shows (0..1), the same for every pixel.
    @location(1) @interpolate(flat) sun_visible: f32,
};

// The tonemap's fullscreen triangle. Its three vertices also measure how much of the sun's
// disc shows: the image's luminance at the disc's middle and on a ring at half its radius,
// against what the uncovered disc has. Trees, clouds, mist and the edge of the image all cover
// it, so the glare fades with them.
@vertex
fn vs_tonemap(@builtin(vertex_index) i: u32) -> TonemapOut {
    let f = fullscreen_vertex(i, 0.0);
    var out: TonemapOut;
    out.position = f.position;
    out.uv = f.uv;
    out.sun_visible = 0.0;
    if (post.sun.w > 0.0 && post.sun_light.w > 0.0) {
        let center = post.sun.xy;
        // The disc's radius in uv (y), and in x for the image's aspect.
        let r = tan(post.sun.z) / (2.0 * post.params4.z);
        let ruv = vec2<f32>(r / post.params4.y, r);
        var lum = luminance(textureSampleLevel(hdr_tex, post_sampler, center, 0.0).rgb);
        for (var k = 0; k < 6; k++) {
            let a = f32(k) * (TAU / 6.0);
            let p = center + vec2<f32>(cos(a), sin(a)) * ruv * 0.5;
            lum += luminance(textureSampleLevel(hdr_tex, post_sampler, p, 0.0).rgb);
        }
        // The disc's limb is darker (the sky shader's `limb`); the ring reads about 0.92.
        let shown = saturate(lum / 7.0 / (0.95 * post.sun_light.w));
        // Off the image's edge the taps read the edge: fade the glare out there.
        let edge = min(min(center.x, 1.0 - center.x), min(center.y, 1.0 - center.y));
        out.sun_visible = shown * smoothstep(0.0, 0.03, edge);
    }
    return out;
}

// The sun's glare at `uv` (pre-exposed): light the eye's (and a lens') optics scatter around a
// bright source. The shape is the halo of Spencer et al.'s glare point spread function for the
// eye (SIGGRAPH 1995, "Physically-Based Glare Effects for Digital Images"), P(θ) = 0.478 f1 +
// 0.138 f2 per steradian with θ in degrees, scaled by `post.sun.w` (1: the eye's full glare,
// which washes out several degrees around the sun): the light at angle θ from the sun is its
// illuminance times P(θ). The disc itself is the sky's.
fn sun_glare(uv: vec2<f32>, visible: f32) -> vec3<f32> {
    if (visible <= 0.0) { return vec3(0.0); }
    // Angle from the sun, from the offset on the image plane (exact on the sun's axis, close
    // enough off it for a glow that fades within a few degrees).
    let d = (uv - post.sun.xy) * vec2<f32>(post.params4.y, 1.0) * 2.0 * post.params4.z;
    let theta = max(degrees(atan(length(d))), degrees(post.sun.z));
    let t = theta + 0.02;
    let psf = 0.478 * 20.91 / (t * t * t) + 0.138 * 72.37 / (t * t);
    return post.sun_light.rgb * (psf * post.sun.w * visible);
}

// Contrast-adaptive sharpening (after AMD FidelityFX CAS): pushes each pixel away from its four
// neighbors, less where the neighborhood is already contrasty, and never beyond the
// neighborhood's range, so temporal anti-aliasing's softness goes without halos. Works on
// compressed values (c / (1 + c)) so bright edges don't ring.
fn sharpened(uv: vec2<f32>, amount: f32) -> vec3<f32> {
    if (post.params4.x > 0.0) {
        return sharpened_upscale(uv, amount);
    }
    let px = vec2<i32>(uv * vec2<f32>(textureDimensions(hdr_tex)));
    let size = vec2<i32>(textureDimensions(hdr_tex)) - 1;
    let c = textureLoad(hdr_tex, px, 0).rgb;
    if (amount <= 0.0) { return c; }
    let n = textureLoad(hdr_tex, clamp(px + vec2<i32>(0, -1), vec2<i32>(0), size), 0).rgb;
    let s = textureLoad(hdr_tex, clamp(px + vec2<i32>(0, 1), vec2<i32>(0), size), 0).rgb;
    let e = textureLoad(hdr_tex, clamp(px + vec2<i32>(1, 0), vec2<i32>(0), size), 0).rgb;
    let w = textureLoad(hdr_tex, clamp(px + vec2<i32>(-1, 0), vec2<i32>(0), size), 0).rgb;
    return cas(c, n, s, e, w, amount);
}

// A scene rendered smaller than the viewport (render scale): filtered between its pixels, then
// sharpened against its neighbors a scene pixel away, which restores the edges the filter
// softened without the blockiness of picking the nearest pixel.
fn sharpened_upscale(uv: vec2<f32>, amount: f32) -> vec3<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(hdr_tex));
    let c = textureSampleLevel(hdr_tex, post_sampler, uv, 0.0).rgb;
    if (amount <= 0.0) { return c; }
    let n = textureSampleLevel(hdr_tex, post_sampler, uv - vec2<f32>(0.0, texel.y), 0.0).rgb;
    let s = textureSampleLevel(hdr_tex, post_sampler, uv + vec2<f32>(0.0, texel.y), 0.0).rgb;
    let e = textureSampleLevel(hdr_tex, post_sampler, uv + vec2<f32>(texel.x, 0.0), 0.0).rgb;
    let w = textureSampleLevel(hdr_tex, post_sampler, uv - vec2<f32>(texel.x, 0.0), 0.0).rgb;
    return cas(c, n, s, e, w, amount);
}

fn cas(c: vec3<f32>, n: vec3<f32>, s: vec3<f32>, e: vec3<f32>, w: vec3<f32>, amount: f32) -> vec3<f32> {
    let cc = c / (1.0 + c);
    let nc = n / (1.0 + n);
    let sc = s / (1.0 + s);
    let ec = e / (1.0 + e);
    let wc = w / (1.0 + w);
    let lo = min(cc, min(min(nc, sc), min(ec, wc)));
    let hi = max(cc, max(max(nc, sc), max(ec, wc)));
    // Less sharpening where the local contrast is already high.
    let headroom = saturate3(min(lo, 1.0 - hi) / max(hi, vec3<f32>(1e-4)));
    let k = -sqrt(headroom) * mix(0.125, 0.2, amount);
    let r = clamp((cc + (nc + sc + ec + wc) * k) / (1.0 + 4.0 * k), lo, hi);
    return r / max(1.0 - r, vec3<f32>(1e-4));
}

// Local exposure (local_exposure.rs): the mean log luminance around the pixel among pixels
// about as bright (the bilateral grid, sliced at the pixel's place and its own luminance) is
// the base the pixel's detail sits on. A base beyond the knees over or under the middle gray
// is pulled toward it by the scales; the detail stays. A pixel unlike its neighbors (a
// flame's core in a dark room) is its own base.
fn local_exposure(uv: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    if (post.local[2].y <= 0.0) { return c; }
    let log_l = log2(max(luminance(max(c, vec3<f32>(0.0))), 1e-10));
    let at = vec3<f32>(uv * post.local[1].xy, log_l * post.local[1].w + post.local[1].z);
    let g = textureSampleLevel(local_grid, post_sampler, at, 0.0).xy;
    let base = mix(log_l, g.x / max(g.y, 1e-6), saturate(g.y * 20.0));
    let d = base - post.local[2].x;
    let knee_hi = post.local[0].z;
    let knee_lo = post.local[0].w;
    var pulled = d;
    if (d > knee_hi) {
        pulled = knee_hi + (d - knee_hi) * post.local[0].x;
    } else if (d < -knee_lo) {
        pulled = -knee_lo + (d + knee_lo) * post.local[0].y;
    }
    return c * exp2(pulled - d);
}

@fragment
fn fs_tonemap(in: TonemapOut) -> @location(0) vec4<f32> {
    var c = sharpened(in.uv, post.params3.x);
    let bloom = textureSampleLevel(bloom_tex, post_sampler, in.uv, 0.0).rgb * post.params2.w;
    c = mix(c, bloom, post.params2.x);
    c += sun_glare(in.uv, in.sun_visible);
    // Night vision: as the light falls the rods take over from the cones, from about 5 cd/m^2
    // down to wholly at 0.005 (CIE 191:2010's mesopic range), read in log luminance. What the
    // rods see has no color (shown a little blue, as night is) and is as bright as they find
    // it: the scotopic luminance, which red firelight barely stirs and moonlight's blue-white
    // does. So a hearth-lit room at night stays warm and darkens where the hearth's light
    // fades, rather than turning a cold daylight gray, while moonlit grass turns blue-gray.
    let night = post.params3.w;
    if (night > 0.0) {
        let l_abs = luminance(c) / max(post.params3.z, 1e-12);
        let rods = (1.0 - smoothstep(MESOPIC_LOW_LOG10, MESOPIC_HIGH_LOG10, log2(max(l_abs, 1e-9)) * LOG10_2)) * night;
        c = mix(c, vec3(scotopic_luminance(c)) * vec3(0.75, 0.9, 1.25), rods);
    }
    // White balance: simple warm/cool tint that preserves luminance.
    let wb = post.params3.y;
    if (wb != 0.0) {
        let tint = vec3<f32>(1.0 + 0.1 * wb, 1.0, 1.0 - 0.1 * wb);
        c = c * tint * (luminance(c) / max(luminance(c * tint), 1e-6));
    }
    c = local_exposure(in.uv, c);
    let mode = u32(post.params.x);
    var mapped: vec3<f32>;
    if (mode == 0u) {
        mapped = agx(c, 1.0, 1.0);
    } else if (mode == 1u) {
        mapped = aces_fitted(c * 0.8);
    } else if (mode == 2u) {
        mapped = c / (1.0 + c);
    } else if (mode == 4u) {
        mapped = agx(c, 1.35, 1.4);
    } else if (mode == 5u) {
        mapped = pbr_neutral(c);
    } else {
        mapped = saturate3(c);
    }
    // Saturation & contrast grading.
    let l = luminance(mapped);
    mapped = mix(vec3(l), mapped, post.params.y);
    mapped = saturate3((mapped - 0.18) * post.params.z + 0.18);
    // Vignette.
    let d = distance(in.uv, vec2(0.5));
    mapped *= 1.0 - post.params.w * smoothstep(0.4, 0.85, d);
    // Film grain.
    let grain = (hash12(in.uv * 1000.0 + post.params2.z) - 0.5) * post.params2.y;
    mapped = max(mapped + grain, vec3(0.0));
    // Dither by one 8-bit step in display (sRGB) space so skies and fog don't band.
    let px = in.uv * 4096.0;
    let dither = (hash12(px + fract(post.params2.z) * 61.0) + hash12(px.yx + 17.3) - 1.0) / 255.0;
    let encoded = pow(mapped, vec3(1.0 / 2.2)) + dither;
    mapped = pow(max(encoded, vec3(0.0)), vec3(2.2));
    return vec4<f32>(mapped, 1.0);
}

