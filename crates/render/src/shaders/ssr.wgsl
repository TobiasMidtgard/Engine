// Screen-space reflections from the depth prepass. Requires lib_types + lib_frame (group 0 is
// the prepass frame group, whose screen-space maps are stand-ins; the real inputs are in group 1).
//
// Every prepass pixel smoother than `RenderSettings::ssr_max_roughness` marches its reflection
// ray across the screen through the depth buffer (evenly in pixels, perspective-correct depth,
// then a binary search). Where the ray hits a surface, the reflection is that surface as it
// looked in the previous frame's finished image (found through the motion vectors, so moving
// things reflect where they are), gathered over a disc as wide as the GGX lobe at the hit
// distance. Wide discs read a blurred mip of that image (ssr_chain.wgsl) whose blur closes the
// gaps between the taps, so rough and distant reflections are soft glows rather than a sharp
// image broken up by the surface's bumps. Coverage (alpha) fades toward screen edges, the end of
// the ray, rays toward the camera and the roughness limit. Where it falls short, world
// reflections fill in: what probe GI's scene showed a ray along the same direction
// (probe_gi.wgsl `cs_reflect`, half resolution), blurred over the lobe's footprint among
// neighbors on the same surface. `shade_surface` blends the rest from the prefiltered sky.
// Output: reflected radiance (cd/m^2, not pre-exposed), coverage; the coverage is negative
// (at least `TRACED_COVER` across) where the world rays traced every texel alike around the
// pixel, so that `shade_surface` takes what they missed for open sky (`screen_reflection`).

@group(1) @binding(0) var normal_input: texture_2d<f32>;   // prepass normals (octahedral xy, roughness, written)
@group(1) @binding(1) var depth_input: texture_depth_2d;   // prepass depth (reverse-Z)
@group(1) @binding(2) var motion_input: texture_2d<f32>;   // screen motion (uv, current - previous)
@group(1) @binding(3) var previous_color: texture_2d<f32>; // last frame's image, pre-exposed by frame.reflections.y
@group(1) @binding(4) var previous_blur: texture_2d<f32>;  // previous_color at half resolution, blurred more per mip
@group(1) @binding(5) var world_input: texture_2d<f32>;    // world reflections, half resolution (every pixel's in `fs_reflect_resolve`): radiance, hit distance (0 = none; negative: traced, nothing within reach)
// `fs_reflect_resolve` alone: the surface under the chain's texels (ssr_chain.wgsl
// `fs_key_raw`, `fs_key_cover`): the prepass depth scaled by CHAIN_KEY_DEPTH and the world
// normal's x and y, times the share of the pixels drawn, and that share.
@group(1) @binding(6) var chain_key: texture_2d<f32>;

const MAX_STEPS: i32 = 64;
const REFINE_STEPS: i32 = 6;
const GATHER_TAPS: i32 = 8;
const WORLD_TAPS: i32 = 8;
// The cover of a reflection the world rays traced and found nothing in: negative, so that it
// carries the sign, and too little to show.
const TRACED_COVER: f32 = 1.0 / 1024.0;

// World reflections around a pixel (`world_reflection`).
struct World {
    // radiance, and the share of the lobe the rays met something in
    r: vec4<f32>,
    // every texel alike around it was traced (a ray that met nothing saw the sky)
    traced: bool,
};

@vertex
fn vs_ssr(@builtin(vertex_index) i: u32) -> FullscreenOut {
    return fullscreen_vertex(i, 0.0);
}

fn size_i() -> vec2<i32> {
    return vec2<i32>(textureDimensions(depth_input));
}

// Screen uv and view depth (positive, meters) of view-space point `p`.
fn project(p: vec3<f32>) -> vec3<f32> {
    let c = frame.proj * vec4<f32>(p, 1.0);
    let ndc = c.xy / c.w;
    return vec3<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5, -p.z);
}

// View depth of the scene at `uv` (0 where nothing was drawn).
fn scene_depth(uv: vec2<f32>) -> f32 {
    let px = clamp(vec2<i32>(floor(uv * frame.viewport.xy)), vec2<i32>(0), size_i() - 1);
    let z = textureLoad(depth_input, px, 0);
    if (z <= 0.0) { return 0.0; }
    return scene_linear_depth(uv, z);
}

fn edge_fade(uv: vec2<f32>) -> f32 {
    let d = min(uv, 1.0 - uv);
    return saturate(min(d.x, d.y) / 0.08);
}

struct Hit {
    uv: vec2<f32>,
    along: f32, // 0..1 of the way along the ray
    found: bool,
    // No hit, but the ray stayed on screen and passed over the sky before it went behind
    // anything: it left through open space (a window, a gap in the trees) and sees the sky.
    // `uv` is where it first passed over the sky, `depth` (view depth) and `dist` (from the
    // origin, meters) where it was then.
    escaped: bool,
    depth: f32,
    dist: f32,
};

// March from view-space `origin` along `dir` (unit) for up to `max_len` meters.
fn trace(origin: vec3<f32>, dir: vec3<f32>, max_len: f32, jitter: f32) -> Hit {
    var hit: Hit;
    hit.found = false;
    hit.escaped = false;
    // Keep the end in front of the near plane.
    var len = max_len;
    if (dir.z > 0.0) {
        len = min(len, (-frame.exposure.z * 1.5 - origin.z) / dir.z);
    }
    if (len <= 0.0) { return hit; }
    let a = project(origin);
    let b = project(origin + dir * len);
    // Perspective-correct depth: 1/depth is linear in screen space.
    let inv_a = 1.0 / a.z;
    let inv_b = 1.0 / b.z;
    let pixels = length((b.xy - a.xy) * frame.viewport.xy);
    let steps = clamp(i32(pixels), 1, MAX_STEPS);
    let dk = 1.0 / f32(steps);
    var prev_k = 0.0;
    var k = dk * (0.5 + jitter);
    var hidden = false;
    var open_k = -1.0;
    for (var i = 0; i < steps; i++) {
        let uv = mix(a.xy, b.xy, k);
        if (any(uv < vec2(0.0)) || any(uv > vec2(1.0))) { return hit; }
        let ray = 1.0 / mix(inv_a, inv_b, k);
        let scene = scene_depth(uv);
        // The ray passed behind a surface: accept it if not too far behind (thickness grows
        // with distance and with the depth the step spans).
        let step_span = abs(1.0 / mix(inv_a, inv_b, min(k + dk, 1.0)) - ray);
        let thickness = max(0.1 + 0.02 * scene, step_span * 1.5);
        // Over the sky with nothing in the way so far, the ray is in open space the camera
        // sees through to the sky. Behind something from there on, it is beyond what that
        // something hides (a window's frame and wall seen from inside) and still out in the
        // open; behind something before that, it may have been stopped there.
        if (scene <= 0.0 && !hidden && open_k < 0.0) { open_k = k; }
        hidden = hidden || (scene > 0.0 && ray > scene);
        if (scene > 0.0 && ray > scene && ray - scene < thickness) {
            // Binary search between the last miss and this step.
            var lo = prev_k;
            var hi = k;
            for (var j = 0; j < REFINE_STEPS; j++) {
                let mid = 0.5 * (lo + hi);
                let m_uv = mix(a.xy, b.xy, mid);
                let m_ray = 1.0 / mix(inv_a, inv_b, mid);
                let m_scene = scene_depth(m_uv);
                if (m_scene > 0.0 && m_ray > m_scene) { hi = mid; } else { lo = mid; }
            }
            hit.uv = mix(a.xy, b.xy, hi);
            hit.along = hi;
            hit.found = true;
            return hit;
        }
        prev_k = k;
        k += dk;
    }
    if (open_k >= 0.0) {
        hit.uv = mix(a.xy, b.xy, open_k);
        hit.along = open_k;
        hit.escaped = true;
        hit.depth = 1.0 / mix(inv_a, inv_b, open_k);
        // Depth changes linearly along the ray.
        hit.dist = select(open_k * len, (-hit.depth - origin.z) / dir.z, abs(dir.z) > 1e-3);
        hit.dist = clamp(hit.dist, 0.0, len);
    }
    return hit;
}

// World reflections around pixel `px` (view depth `depth`, world normal `n`, squared roughness
// `alpha`), blurred over the reflection lobe's footprint: radiance and the share of it they
// cover (0 where their rays hit nothing, which leaves the sky to `shade_surface`), and whether
// every texel alike was traced. Texel `t` was traced from pixel 2t; taps off this surface
// (another depth or facing) don't count.
fn world_reflection(px: vec2<i32>, depth: f32, n: vec3<f32>, alpha: f32, noise: f32) -> World {
    let texels = vec2<i32>(textureDimensions(world_input));
    let center = (vec2<f32>(px) + 0.5) * 0.5;
    let near = textureLoad(world_input, clamp(px / 2, vec2<i32>(0), texels - 1), 0);
    // About alpha radians wide at the hit distance, as seen at this surface's depth.
    let pixel_size = 2.0 * depth / (frame.proj[1][1] * frame.viewport.y);
    let hit_dist = select(4.0, near.w, near.w > 0.0);
    let radius = clamp(hit_dist * alpha / max(pixel_size, 1e-5) * 0.5, 0.75, 24.0);
    var color = vec3<f32>(0.0);
    var hits = 0.0;
    var weight = 0.0;
    var traced = 0.0;
    let angle0 = noise * TAU;
    for (var i = 0; i < WORLD_TAPS; i++) {
        let t = (f32(i) + 0.5) / f32(WORLD_TAPS);
        let a = angle0 + f32(i) * 2.39996323;
        let o = vec2<f32>(cos(a), sin(a)) * sqrt(t) * radius;
        let texel = clamp(vec2<i32>(floor(center + o)), vec2<i32>(0), texels - 1);
        let from_px = min(texel * 2, size_i() - 1);
        let z = textureLoad(depth_input, from_px, 0);
        if (z <= 0.0) { continue; }
        let tap_depth = scene_linear_depth((vec2<f32>(from_px) + 0.5) * frame.viewport.zw, z);
        let tap_n = oct_decode(textureLoad(normal_input, from_px, 0).xy);
        let w = select(0.0, 1.0, abs(tap_depth - depth) < 0.03 * depth + 0.05)
            * pow(saturate(dot(tap_n, n)), 16.0);
        let tap = textureLoad(world_input, texel, 0);
        weight += w;
        traced += select(0.0, w, tap.w != 0.0);
        if (tap.w > 0.0) {
            color += tap.rgb * w;
            hits += w;
        }
    }
    var out: World;
    if (weight <= 1e-4) {
        // Nothing alike nearby (a thin edge): the nearest texel alone.
        out.r = select(vec4<f32>(0.0), vec4<f32>(near.rgb, 1.0), near.w > 0.0);
        out.traced = near.w != 0.0;
        return out;
    }
    out.r = vec4<f32>(color / max(hits, 1e-4), hits / weight);
    out.traced = traced >= weight * 0.999;
    return out;
}

// Reflection `r` (radiance, coverage) as `fs_ssr` writes it: its coverage negative where the
// world rays traced the pixel's surroundings (`World::traced`).
fn written(r: vec4<f32>, traced: bool) -> vec4<f32> {
    return select(r, vec4<f32>(r.rgb, -max(r.a, TRACED_COVER)), traced);
}

@fragment
fn fs_ssr(in: FullscreenOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(floor(in.position.xy));
    let nr = textureLoad(normal_input, px, 0);
    let z = textureLoad(depth_input, px, 0);
    let max_roughness = frame.reflections.z;
    if (z <= 0.0 || nr.w < 0.5 || nr.z > max_roughness || frame.reflections.y <= 0.0) {
        return vec4<f32>(0.0);
    }
    let roughness = nr.z;
    let alpha = roughness * roughness;
    let uv = (vec2<f32>(px) + 0.5) * frame.viewport.zw;
    let pos = view_position(uv, z);
    let world_n = oct_decode(nr.xy);
    let n = normalize((frame.view * vec4<f32>(world_n, 0.0)).xyz);
    let v = normalize(-pos);
    // Reflect around the lobe's dominant direction (as `shade_surface` does for the sky).
    let r = reflect(-v, n);
    let dir = normalize(mix(n, r, (1.0 - alpha) * (sqrt(1.0 - alpha) + alpha)));
    let depth = -pos.z;
    let origin = pos + n * (0.02 + 0.002 * depth);
    let noise = interleaved_gradient_noise(vec2<f32>(px) + frame.time.w * 5.588238);
    // Fade out evenly over the upper half of the roughness range: a narrow band would turn
    // the reflection on and off across a surface whose roughness varies a little around it.
    let rough_fade = saturate(2.0 - 2.0 * roughness / max_roughness);
    let found = world_reflection(px, depth, world_n, alpha, noise);
    let traced = found.traced;
    let world = vec4<f32>(min(found.r.rgb, vec3<f32>(60000.0)), found.r.a * rough_fade);
    let hit = trace(origin, dir, min(depth * 3.0 + 30.0, 1000.0), noise);
    if (!hit.found && !hit.escaped) { return written(world, traced); }

    let hit_px = clamp(vec2<i32>(floor(hit.uv * frame.viewport.xy)), vec2<i32>(0), size_i() - 1);
    var facing = 1.0;
    var hit_depth = hit.depth;
    var hit_dist = hit.dist;
    if (hit.found) {
        // The hit surface must face the ray.
        let hit_n = normalize((frame.view * vec4<f32>(oct_decode(textureLoad(normal_input, hit_px, 0).xy), 0.0)).xyz);
        facing = saturate(-dot(hit_n, dir) * 4.0);
        hit_depth = scene_depth(hit.uv);
        let hit_pos = view_position(hit.uv, textureLoad(depth_input, hit_px, 0));
        hit_dist = distance(hit_pos, origin);
    }
    // Where the hit surface (or the sky) was in the previous frame.
    let prev_uv = hit.uv - textureLoad(motion_input, hit_px, 0).xy;

    // Gather over the reflection lobe's footprint: about alpha radians wide at the hit distance
    // (in pixels, at most a quarter of the screen).
    let pixel_size = 2.0 * hit_depth / (frame.proj[1][1] * frame.viewport.y);
    let footprint = min(hit_dist * alpha / max(pixel_size, 1e-5), frame.viewport.y * 0.25);
    let radius = footprint * frame.viewport.zw;
    // The taps lie about 0.6 footprints apart. Footprints wider than a few pixels read the mip
    // whose blur (about 1.3 * 2^level pixels) is a quarter of the footprint, which closes the
    // gaps; narrow ones read the sharp image.
    let blurred = saturate(footprint * 0.5 - 1.0);
    let lod = clamp(log2(max(footprint, 1.0)) - 2.4, 0.0, f32(textureNumLevels(previous_blur) - 1u));
    var color = vec3<f32>(0.0);
    var weight = 0.0;
    let angle0 = noise * TAU;
    for (var i = 0; i < GATHER_TAPS; i++) {
        // Vogel disc.
        let t = (f32(i) + 0.5) / f32(GATHER_TAPS);
        let a = angle0 + f32(i) * 2.39996323;
        let o = vec2<f32>(cos(a), sin(a)) * sqrt(t) * radius;
        let p = prev_uv + o;
        let w = edge_fade(p);
        var c = textureSampleLevel(previous_blur, linear_clamp, p, lod).rgb;
        if (blurred < 1.0) {
            c = mix(textureSampleLevel(previous_color, linear_clamp, p, 0.0).rgb, c, blurred);
        }
        color += c * w;
        weight += w;
    }
    if (weight <= 1e-3) { return written(world, traced); }
    color = color / weight / frame.reflections.y;
    if (hit.escaped) {
        // A mirror shows the sky in exactly the ray's direction (where the camera sees it is
        // off by the parallax); a glossy reflection is what the camera sees around where the
        // ray went out (sky, window frame and wall).
        let sky_light = sample_env_rough((frame.inv_view * vec4<f32>(dir, 0.0)).xyz, roughness) + frame.ambient.rgb;
        color = mix(sky_light, color, saturate(footprint / 12.0 - 0.33));
    }

    var coverage = facing * edge_fade(hit.uv) * edge_fade(prev_uv);
    if (hit.found) {
        coverage *= 1.0 - smoothstep(0.75, 1.0, hit.along);
    }
    coverage *= rough_fade;
    // Rays toward the camera mostly hit the backs of things the camera can't see.
    coverage = saturate(coverage * (1.0 - smoothstep(0.3, 0.8, dir.z)));
    // World reflections under what the screen covers.
    let total = coverage + (1.0 - coverage) * world.a;
    if (total <= 1e-4) { return written(vec4<f32>(0.0), traced); }
    color = (min(color, vec3<f32>(60000.0)) * coverage + world.rgb * world.a * (1.0 - coverage)) / total;
    return written(vec4<f32>(color, total), traced);
}

// Every pixel's reflection (`trial_cut_more::RAY_REFLECTIONS`), in place of `fs_ssr`: the trace
// of ray_reflect.wgsl (`cs_reflect_full`, bound as `world_input` at the view's size: radiance,
// the distance to what it met, 0 for nothing known, -1 for open sky) marched the screen and took
// last frame's picture already, so this pass only blurs it over the pixel's reflection lobe.
// The lobe is about alpha radians wide at the distance of what it met, and on a flat surface
// the pixels around reflect it that far apart where they are as far from the camera as its
// mirror image (the surface's depth and the hit's distance). The taps are the pixels on the
// same surface within that radius (in the surface's plane, facing about as it does) that the
// trace traced: the trace itself where the radius is a few pixels, its chain where it is wider
// (`previous_blur` here: ssr_chain.wgsl `fs_chain_raw` and `fs_chain_cover`, radiance times
// the share that met something, and that share), whose level spans about the taps' spacing.
// The chain averages every pixel around that met something, whatever surface it lies on, so a
// tap takes it only as far as its key (`chain_key`) says that it lies on the tap's surface:
// as deep there, facing the same way. (Without it a small glossy thing in front of a floor
// showed mostly the floor's reflection, and the floor beside a wall the wall's.) The coverage
// is the share of the taps that met something (the rest is the sky's, `shade_surface`),
// negative where every tap was traced to an end (`written`).
const RESOLVE_TAPS: i32 = 12;
// ssr_chain.wgsl `CHAIN_KEY_DEPTH`.
const CHAIN_KEY_DEPTH: f32 = 1024.0;

// How much of the chain's average at a tap lies on the tap's surface, from the chain's key
// `key` there against the tap's prepass depth `qz` and the pixel's world normal `n`;
// `tolerance` is the plane's, relative to the depth. The depth is reverse-Z, which is linear
// across a flat surface on the screen, so a flat surface's mean is its depth at the tap; where
// something nearer or farther shares the chain's texels the mean is off it, and a corner's
// other face (a wall over a floor) moves the mean normal.
fn chain_on_surface(key: vec4<f32>, qz: f32, n: vec3<f32>, tolerance: f32) -> f32 {
    if (key.w <= 1e-3) { return 0.0; }
    let mean = key.xyz / key.w;
    let off = abs(mean.x / (qz * CHAIN_KEY_DEPTH) - 1.0) / max(tolerance, 1e-4);
    return (1.0 - smoothstep(1.0, 2.0, off)) * (1.0 - smoothstep(0.25, 0.5, length(mean.yz - n.xy)));
}

@fragment
fn fs_reflect_resolve(in: FullscreenOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(floor(in.position.xy));
    let nr = textureLoad(normal_input, px, 0);
    let z = textureLoad(depth_input, px, 0);
    let max_roughness = frame.reflections.z;
    if (z <= 0.0 || nr.w < 0.5 || nr.z > max_roughness) {
        return vec4<f32>(0.0);
    }
    let roughness = nr.z;
    let alpha = roughness * roughness;
    let uv = (vec2<f32>(px) + 0.5) * frame.viewport.zw;
    let pos = view_position(uv, z);
    let depth = -pos.z;
    let world_n = oct_decode(nr.xy);
    let n = normalize((frame.view * vec4<f32>(world_n, 0.0)).xyz);
    let rough_fade = saturate(2.0 - 2.0 * roughness / max_roughness);
    let own = textureLoad(world_input, px, 0);
    let own_cover = select(0.0, rough_fade, own.w > 0.0);
    // Meters a pixel spans at the mirror image (a constant width when orthographic).
    let pixel_angle = 2.0 / max(abs(frame.proj[1][1]) * frame.viewport.y, 1e-6);
    let hit_dist = select(4.0, own.w, own.w > 0.0);
    let pixel_size = select((depth + hit_dist) * pixel_angle, pixel_angle, frame.exposure.w > 0.5);
    let radius = min(hit_dist * alpha / max(pixel_size, 1e-6), frame.viewport.y * 0.25);
    if (radius < 0.75) {
        // About a mirror: the pixel's own reflection.
        return written(vec4<f32>(own.rgb, own_cover), own.w != 0.0);
    }
    let size = size_i();
    // At a grazing angle the reflection's lobe is as tall on screen as `radius` (along the
    // surface's normal drawn on the screen: up the picture for a floor) but narrower across it
    // by n·v: a lamp or a lit window mirrored in a wet street is a streak toward the camera,
    // not a round blur (Stachowiak and Uludag 2015 narrow their cone so at grazing angles;
    // the elongation of a GGX lobe seen edge-on, Karis 2013). The taps spread over that ellipse
    // and the blurred chain is read at the width across.
    let n_dot_v = saturate(dot(n, normalize(-pos)));
    let along_screen = vec2<f32>(n.x, -n.y);
    let tilt = length(along_screen);
    let up = select(vec2<f32>(0.0, -1.0), along_screen / max(tilt, 1e-6), tilt > 1e-3);
    let across = mix(1.0, max(n_dot_v, 0.1), saturate(tilt * 4.0));
    let blurred = saturate(radius * across * 0.5 - 1.0);
    let lod = clamp(log2(max(radius * across, 1.0)) - 2.0, 0.0, f32(textureNumLevels(previous_blur) - 1u));
    let noise = interleaved_gradient_noise(vec2<f32>(px) + frame.time.w * 5.588238);
    let angle0 = noise * TAU;
    // How far from the surface's plane a tap may lie (its own bumps, and the depth's steps).
    let plane = 0.02 * depth + 0.02;
    let tolerance = plane / max(depth, 1e-3);
    var color = vec3<f32>(0.0);
    var hits = 0.0;
    var weight = 0.0;
    var traced = 0.0;
    for (var i = 0; i < RESOLVE_TAPS; i++) {
        let t = (f32(i) + 0.5) / f32(RESOLVE_TAPS);
        let a = angle0 + f32(i) * 2.39996323;
        let e = vec2<f32>(cos(a), sin(a)) * sqrt(t) * radius;
        let o = up * e.x + vec2<f32>(-up.y, up.x) * (e.y * across);
        let q = clamp(vec2<i32>(floor(vec2<f32>(px) + 0.5 + o)), vec2<i32>(0), size - 1);
        let qz = textureLoad(depth_input, q, 0);
        let q_nr = textureLoad(normal_input, q, 0);
        // A pixel the trace skipped (rougher than the limit, or not drawn with a normal) tells
        // nothing: counted as a miss it darkened the floor beside a rough rug.
        if (qz <= 0.0 || q_nr.w < 0.5 || q_nr.z > max_roughness) { continue; }
        let q_uv = (vec2<f32>(q) + 0.5) * frame.viewport.zw;
        let q_pos = view_position(q_uv, qz);
        let q_n = oct_decode(q_nr.xy);
        let w = select(0.0, 1.0, abs(dot(q_pos - pos, n)) < plane)
            * pow(saturate(dot(q_n, world_n)), 16.0);
        if (w <= 0.0) { continue; }
        let tap = textureLoad(world_input, q, 0);
        weight += w;
        traced += select(0.0, w, tap.w != 0.0);
        if (tap.w > 0.0) {
            var c = tap.rgb;
            if (blurred > 0.0) {
                let chain = textureSampleLevel(previous_blur, linear_clamp, q_uv, lod);
                if (chain.a > 1e-3) {
                    let key = textureSampleLevel(chain_key, linear_clamp, q_uv, lod);
                    let on = chain_on_surface(key, qz, world_n, tolerance);
                    c = mix(c, chain.rgb / chain.a, blurred * on);
                }
            }
            color += c * w;
            hits += w;
        }
    }
    if (weight <= 1e-4) {
        // Nothing alike nearby (a thin edge): the pixel's own.
        return written(vec4<f32>(own.rgb, own_cover), own.w != 0.0);
    }
    let cover = hits / weight * rough_fade;
    let c = min(color / max(hits, 1e-4), vec3<f32>(60000.0));
    return written(vec4<f32>(c, cover), traced >= weight * 0.999);
}
