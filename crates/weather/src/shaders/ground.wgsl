// What rain and snow did to the ground, drawn from the simulated ground cover around the
// camera: puddles in the dips that mirror the world (screen-space reflections, the sky where
// they run off screen) with raindrop rings, wet darkening, and snow lying in the open.
// The renderer already wets and whitens everything by the amount at the camera; this pass
// adds what differs from place to place. Requires lib_types + lib_frame.

struct GroundFx {
    map: vec4<f32>,     // cover map min corner relative to the camera (x, z), size (m), texels per side
    rain: vec4<f32>,    // rain intensity 0..1, time (s, wrapped), ripples (1/0), puddle depth at 1.0 in the map (m)
    params: vec4<f32>,  // reflection steps, snow meters per unit in the map, height map offset to camera-relative (m), height map valid (1/0)
    sand: vec4<f32>,    // sand blowing over the ground: how much 0..1, the way the wind blows (x, z), how far it has blown (m, wrapped)
    faces: vec4<f32>,   // water running down steep faces: on (1/0), how far from the camera (m)
};

@group(1) @binding(0) var<uniform> fx: GroundFx;
@group(1) @binding(1) var cover: texture_2d<f32>;      // wetness, puddle depth (0..1 of max), snow, scorch
@group(1) @binding(2) var scene_color: texture_2d<f32>;
@group(1) @binding(3) var scene_depth: texture_depth_2d;
@group(1) @binding(4) var ground_height: texture_2d<f32>; // m above a reference, huge = unknown

// How far `rel` sits above the ground (m), from the cached ground heights (bilinear between
// cell centers), and the ground's steepest slope there (rise over run); (0, 0) where the ground
// isn't known yet.
fn above_ground(rel: vec3<f32>) -> vec2<f32> {
    if (fx.params.w < 0.5) { return vec2(0.0); }
    let size = vec2<i32>(textureDimensions(ground_height));
    let g = (rel.xz - fx.map.xy) / fx.map.z * vec2<f32>(size) - 0.5;
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    let h00 = textureLoad(ground_height, clamp(i, vec2(0), size - 1), 0).r;
    let h10 = textureLoad(ground_height, clamp(i + vec2(1, 0), vec2(0), size - 1), 0).r;
    let h01 = textureLoad(ground_height, clamp(i + vec2(0, 1), vec2(0), size - 1), 0).r;
    let h11 = textureLoad(ground_height, clamp(i + vec2(1, 1), vec2(0), size - 1), 0).r;
    if (max(max(h00, h10), max(h01, h11)) > 1e20) { return vec2(0.0); }
    let h = mix(mix(h00, h10, f.x), mix(h01, h11, f.x), f.y) + fx.params.z;
    let cell = fx.map.z / f32(size.x);
    let rise = max(max(abs(h10 - h00), abs(h11 - h01)), max(abs(h01 - h00), abs(h11 - h10)));
    return vec2<f32>(rel.y - h, rise / cell);
}

fn rel_at(px: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(scene_depth));
    let q = clamp(px, vec2<i32>(0), size - 1);
    let d = textureLoad(scene_depth, q, 0);
    let uv = (vec2<f32>(q) + 0.5) / vec2<f32>(size);
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, max(d, 1e-7), 1.0);
    let p = frame.inv_view_proj * ndc;
    return vec4<f32>(p.xyz / p.w, d);
}

// Rings spreading from raindrops hitting standing water. Returns a normal tilt (x, z).
// `footprint` is the pixel's size on the ground (m): rings finer than a pixel fade out
// instead of turning into glittering noise.
fn ripples(p: vec2<f32>, t: f32, footprint: f32) -> vec2<f32> {
    var g = vec2<f32>(0.0);
    for (var layer = 0; layer < 3; layer++) {
        let fl = f32(layer);
        let scale = 2.2 + fl * 1.3;
        // Ring spacing on the ground is about 1 / (scale * 12) m.
        let resolved = saturate(1.6 - footprint * scale * 12.0 * 1.5);
        if (resolved <= 0.0) { continue; }
        let q = p * scale + vec2<f32>(fl * 3.7, fl * 1.3);
        let cell = floor(q);
        let f = fract(q) - 0.5;
        let h = hash12(cell + vec2<f32>(fl * 17.0, 3.0));
        let phase = fract(t * (0.9 + 0.3 * fl) + h);
        let center = (vec2<f32>(hash12(cell + vec2(3.1, 0.2)), hash12(cell + vec2(7.7, 5.3))) - 0.5) * 0.5;
        let d = f - center;
        let r = length(d);
        let x = (r - phase * 0.55) * 12.0;
        let wave = sin(x * PI) * exp(-x * x * 0.5) * sq(1.0 - phase);
        g += d / max(r, 1e-3) * wave * resolved;
    }
    return g * 0.3;
}

// Screen-space reflection along `dir` from camera-relative `start`. rgb pre-exposed, a = hit.
fn reflect_scene(start: vec3<f32>, dir: vec3<f32>, steps: i32) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(scene_color));
    var t = 0.15;
    var step = 0.2;
    for (var i = 0; i < steps; i++) {
        let q = start + dir * t;
        let clip = frame.view_proj * vec4<f32>(q, 1.0);
        if (clip.w <= 0.0) { break; }
        let ndc = clip.xyz / clip.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (any(uv < vec2(0.0)) || any(uv > vec2(1.0))) { break; }
        let px = vec2<i32>(uv * size);
        let scene = textureLoad(scene_depth, px, 0);
        // Reverse-Z: larger is closer. Hit when the ray passes just behind a surface.
        if (scene > ndc.z && scene > 0.0) {
            let near = frame.exposure.z;
            let behind = near / ndc.z - near / scene;
            if (behind < max(step * 2.0, 0.5)) {
                let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
                return vec4<f32>(textureLoad(scene_color, px, 0).rgb, smoothstep(0.0, 0.08, edge));
            }
        }
        t += step;
        step *= 1.18;
    }
    return vec4<f32>(0.0);
}

// What the screen shows far off along `dir` (the pixel the direction itself falls on), for a
// reflection that met nothing close by: the sky between the houses at a lane's end as the
// picture has it, rain and dusk and all, or the house front that closes the lane. Alpha 0
// where that is off screen.
fn reflect_far(dir: vec3<f32>) -> vec4<f32> {
    let clip = frame.view_proj * vec4<f32>(dir, 0.0);
    if (clip.w <= 1e-4) { return vec4<f32>(0.0); }
    let ndc = clip.xy / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (any(uv < vec2(0.0)) || any(uv > vec2(1.0))) { return vec4<f32>(0.0); }
    let size = vec2<f32>(textureDimensions(scene_color));
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    return vec4<f32>(textureLoad(scene_color, vec2<i32>(uv * size), 0).rgb, smoothstep(0.0, 0.08, edge));
}

// How much of the sky a reflection leaving camera-relative `start` along `dir` reaches, from
// the top-down height map: 0 where a house or a wall stands in its way within 40 m. A puddle
// in a lane whose reflection missed the screen showed the open sky's horizon, far brighter
// than the walls really round it: pale sheets like snow along every lane in the rain.
fn reflection_reaches_sky(start: vec3<f32>, dir: vec3<f32>) -> f32 {
    if (frame.sky_occlusion_params.x < 0.5) { return 1.0; }
    let size = vec2<f32>(textureDimensions(sky_occlusion_map));
    var open = 1.0;
    var t = 1.2;
    for (var i = 0; i < 6; i++) {
        let q = start + dir * t;
        let c = frame.sky_occlusion * vec4<f32>(q.x, 0.0, q.z, 1.0);
        if (max(abs(c.x), abs(c.y)) >= 0.98) { break; }
        let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
        let top = textureLoad(sky_occlusion_map, vec2<i32>(uv * size), 0);
        if (top < 1.0) {
            // How far the highest surface there stands over the ray, m.
            let over = (c.z - top) * frame.sky_occlusion_params.w - q.y;
            open = min(open, 1.0 - smoothstep(0.0, 0.25 * t, over));
        }
        t *= 2.0;
    }
    return open;
}

// How thick the spray over a surface in a downpour is when looked at straight down (optical
// depth): a hand's height of fine drops.
const SPRAY_DEPTH: f32 = 0.05;

// How thick the sand running over the ground in a sandstorm is when looked at straight down
// (optical depth, where no ribbon runs), and its color.
const SAND_DEPTH: f32 = 0.09;
const SAND_COLOR: vec3<f32> = vec3<f32>(1.0, 0.82, 0.58);

// Water's own roughness (GGX alpha): calm standing water, a little blurred by ripples.
const WATER_ALPHA: f32 = 0.03;

// The highlights of the sun (or the moon, whichever is the main light) and the lamps on a
// puddle's water at camera-relative `rel`, facing `wn`, seen along `view` (radiance, not yet
// pre-exposed). The reflection carries the sky and the screen; a lamp's or the moon's own
// glint is too small or off screen for it, and without this a puddle beside a lantern reads as a
// black hole in the lit wet ground around it.
// `sn` is the surface the water lies or runs on (its shadows are looked up as that surface's),
// `sun_share` how much of the main light's own highlight shows.
fn water_highlights(rel: vec3<f32>, wn: vec3<f32>, view: vec3<f32>, alpha: f32, sn: vec3<f32>, sun_share: f32) -> vec3<f32> {
    let v = -view;
    let n_dot_v = max(dot(wn, v), 1e-3);
    let f0 = vec3<f32>(0.02);
    var out = vec3<f32>(0.0);
    let l = frame.sun_dir.xyz;
    let n_dot_l = dot(wn, l);
    if (n_dot_l > 0.0 && sun_share > 0.0) {
        // The sun's disc widens its glint (Karis's sphere lights).
        let a = saturate(alpha + 0.5 * frame.sun_dir.w);
        let h = normalize(l + v);
        let spec = d_ggx(saturate(dot(wn, h)), a) * sq(alpha / a)
            * v_smith_ggx_correlated(n_dot_v, n_dot_l, a) * f_schlick(f0, saturate(dot(l, h)));
        let light = frame.sun_color.rgb * sun_transmittance(rel) * cloud_shadow(rel);
        out += spec * n_dot_l * light * shadow_factor(rel, sn) * sun_share;
    }
    let count = frame.counts.x;
    let lamps = lamp_mask(rel, count);
    let here = select(0u, sky_volume_at(rel + sn * 0.05), count > 0u);
    let noise = select(0.0, frame_noise(pixel_of(rel)), count > 0u);
    for (var w = 0u; w * 32u < count; w++) {
        var bits = lamp_word(lamps, w, count);
        loop {
            if (bits == 0u) { break; }
            let i = w * 32u + firstTrailingBit(bits);
            bits &= bits - 1u;
            let light = point_lights[i];
            let to_light = light.position_range.xyz - rel;
            let dist2 = dot(to_light, to_light);
            let range = light.position_range.w;
            if (dist2 > range * range) { continue; }
            let dist = sqrt(dist2);
            let pl = to_light / max(dist, 1e-4);
            let nl = dot(wn, pl);
            if (nl <= 0.0) { continue; }
            var reach = lamp_reach(lamp_room(light), here, light.position_range.xyz, rel);
            if (reach <= 0.0) { continue; }
            reach *= lamp_shadow(light, rel, sn, noise);
            if (reach <= 0.0) { continue; }
            let falloff = reach * sq(saturate(1.0 - sq(dist2 / (range * range))))
                / max(dist2, sq(light.color_radius.w));
            // A lamp's flame or globe widens its glint the nearer it is.
            let a = saturate(alpha + 0.5 * light.color_radius.w / max(dist, 1e-3));
            let h = normalize(pl + v);
            let spec = d_ggx(saturate(dot(wn, h)), a) * sq(alpha / a)
                * v_smith_ggx_correlated(n_dot_v, nl, a) * f_schlick(f0, saturate(dot(pl, h)));
            out += spec * nl * light.color_radius.rgb * falloff;
        }
    }
    return out;
}

// ---------------------------------------------------------------- water on steep faces

// Rain does not wet a rock face or a wall evenly. What falls on the top above gathers at the
// low spots of its lip and at the joints and comes down the face in bands a stride or two
// wide, which break into rivulets a hand wide further down; right under the lip the whole
// face runs. A film creeps down at about 0.2 m/s, a rivulet at up to 1 m/s. And dark stone
// hardly darkens when wet (to about 0.7 of its dry colour, where sand halves): what shows
// the water is its sheen, a smooth skin of 2 % reflectance over the rough stone, moving.
// (Numbers: game-engine-research/weather/wet-rock-quarry-rain-2026-12-23.md.)

// How far behind a face its top is looked for in the top-down height map, m (twice: thin
// parapets and thick rock), and the least that top stands over a spot for water to come
// down on it (a post, a person or a tree has no top in the map behind it: none runs).
const FACE_REACH_M: f32 = 0.9;
const FACE_MIN_LIP_M: f32 = 0.25;
// Roughness (GGX alpha) of running water on stone and of the thin film between the rivulets.
// Both far rougher than a puddle's skin: the water lies over rough stone and its skin follows
// it, so a lantern on the wall throws a wide sheen round itself rather than one mirror point.
const RIVULET_ALPHA: f32 = 0.14;
const FILM_ALPHA: f32 = 0.36;
const RIVULET_M_S: f32 = 0.7;
// How much darker stone is under the film of a wet face, and darker again where water runs
// over it.
const FILM_DARKER: f32 = 0.1;
const FACE_DARKER: f32 = 0.2;
// Threads of running water tilt every way, and the ones that face the open sky mirror it at a
// steep angle, where water reflects far more than its 2 %: this much of the sky's light.
const THREAD_MIRRORS: f32 = 0.13;
// The most of what lies in the mirror's direction that running water on a face shows, seen
// along it.
const FACE_MIRRORS_MOST: f32 = 0.1;
// Faces run out to `fx.faces.y` meters from the camera (the weather's own map of the wet
// reaches 256 m). The top-down height map reaches half as far: past it a steep face is taken
// to have a top that sheds onto it, which a quarry bench or a cliff does and a tree trunk a
// furlong off, two pixels wide, may as well.

// The highest surface at camera-relative x/z from the top-down height map (camera-relative
// height, and 1 where the map knows it, 0 where nothing stands, -1 past the map's edge).
fn top_at(xz: vec2<f32>) -> vec2<f32> {
    if (frame.sky_occlusion_params.x < 0.5) { return vec2<f32>(0.0); }
    let c = frame.sky_occlusion * vec4<f32>(xz.x, 0.0, xz.y, 1.0);
    if (max(abs(c.x), abs(c.y)) >= 0.97) { return vec2<f32>(0.0, -1.0); }
    let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let size = vec2<f32>(textureDimensions(sky_occlusion_map));
    let top = textureLoad(sky_occlusion_map, vec2<i32>(uv * size), 0);
    if (top >= 1.0) { return vec2<f32>(0.0); }
    return vec2<f32>((c.z - top) * frame.sky_occlusion_params.w, 1.0);
}

struct FaceWater {
    run: f32,           // water running here, 0..1
    film: f32,          // the wet film between the rivulets, 0..1
    normal: vec3<f32>,  // the water's skin
    threads: f32,       // threads of it that catch the sky, 0..1
};

// The water on a steep face at camera-relative `rel` (surface normal `n`, world position `p`
// for the patterns, so they stay put as the camera moves).
fn face_water(rel: vec3<f32>, n: vec3<f32>, p: vec3<f32>) -> FaceWater {
    var out: FaceWater;
    out.run = 0.0;
    out.film = 0.0;
    out.normal = n;
    out.threads = 0.0;
    let flat = length(n.xz);
    let far = length(rel.xz);
    let reach = fx.faces.y;
    if (flat < 0.6 || far > reach || fx.faces.x < 0.5) { return out; }
    let nh = n.xz / flat;
    // The top this face hangs under.
    let near_top = top_at(rel.xz - nh * (FACE_REACH_M * 0.4));
    let far_top = top_at(rel.xz - nh * FACE_REACH_M);
    var below = 6.0;
    var open = 1.0;
    // How well the height map knows this spot: fading to its edge, so the band under a lip
    // does not end in a line across a far bench.
    var known = 0.0;
    if (near_top.y > -0.5 && far_top.y > -0.5) {
        if (near_top.y + far_top.y < 0.5) { return out; }
        let top = max(select(-1e9, near_top.x, near_top.y > 0.5), select(-1e9, far_top.x, far_top.y > 0.5));
        below = top - rel.y;
        if (below < FACE_MIN_LIP_M) { return out; }
        // Under an overhang the water falls clear of the face. (Looked up a little to the
        // side by a noise, or the map's half-meter squares show as steps in the wet.)
        let side = vec2<f32>(-nh.y, nh.x) * ((value_noise2(vec2<f32>(dot(p.xz, vec2<f32>(-nh.y, nh.x)) * 2.3, p.y * 1.9)) - 0.5) * 0.8);
        let before = top_at(rel.xz + side + nh * 0.7);
        let further = top_at(rel.xz + side + nh * 1.4);
        var over = -1e9;
        if (before.y > 0.5) { over = before.x - rel.y; }
        if (further.y > 0.5) { over = max(over, further.x - rel.y - 0.6); }
        open = 1.0 - smoothstep(0.4, 2.4, over);
        let c = frame.sky_occlusion * vec4<f32>(rel.x, 0.0, rel.z, 1.0);
        known = 1.0 - smoothstep(0.72, 0.94, max(abs(c.x), abs(c.y)));
    } else if (frame.sky_occlusion_params.x < 0.5) {
        return out;
    }
    // How wet the top is: it goes on running a while after the rain.
    let top_uv = (rel.xz - nh * FACE_REACH_M - fx.map.xy) / fx.map.z;
    let here_uv = (rel.xz + nh * 0.5 - fx.map.xy) / fx.map.z;
    let wet = max(textureSampleLevel(cover, linear_clamp, top_uv, 0.0).r,
        textureSampleLevel(cover, linear_clamp, here_uv, 0.0).r);
    let flow = saturate(1.5 * fx.rain.x + 0.3 * wet - 0.08) * open
        * (1.0 - smoothstep(0.75 * reach, reach, far));
    out.film = wet * open * (1.0 - smoothstep(0.75 * reach, reach, far));
    if (flow <= 0.0) { return out; }

    // Along the face (horizontal) and down it.
    let along = vec2<f32>(-nh.y, nh.x);
    let s = dot(p.xz, along);
    // A rivulet wanders a little on its way down.
    let wander = (value_noise2(vec2<f32>(p.y * 0.35, s * 0.11)) - 0.5) * 0.7;
    let q = p.xz + along * wander;
    let band = fbm2(q * 0.33, 3);
    let rivulet = value_noise2(q * 2.7 + vec2<f32>(11.3, 4.1));
    // Right under the lip the whole face runs.
    let lip = exp(-below / 1.1) * known;
    let wide = 0.1 * flow;
    var run = smoothstep(0.56 - wide, 0.78 - wide, band) * smoothstep(0.25, 0.7, rivulet + 0.45 * lip);
    run = saturate(run + 0.7 * lip);
    // Rivulets finer than a pixel run together into a duller band.
    let pixel = length(rel) * 2.0 / (frame.proj[1][1] * frame.viewport.y);
    let fine = saturate(1.6 - pixel * 12.0);
    let fall = p.y + fx.rain.y * RIVULET_M_S;
    let slow = p.y + fx.rain.y * RIVULET_M_S * 0.45;
    // The water comes down in pulses: sheets a few strides long that chase each other.
    let pulse = 0.55 + 0.9 * value_noise2(vec2<f32>(s * 0.9 + 2.3, fall * 0.22));
    out.run = saturate(run * flow * pulse);
    // A face seen nearly edge-on shows no bands, only that it is wet: drawn there they are
    // blots a pixel or two wide with the sky in them.
    let edge_on = 1.0 - smoothstep(0.08, 0.35, dot(normalize(-rel), n));
    out.run = mix(out.run, 0.35 * flow, edge_on);
    // The skin: ripples running down the rivulets, glints that travel.
    let g1 = value_noise2(vec2<f32>(s * 6.0, fall * 1.4)) - 0.5;
    let g2 = value_noise2(vec2<f32>(s * 17.0 + 3.7, slow * 3.1)) - 0.5;
    let g3 = value_noise2(vec2<f32>(s * 4.0 + 9.1, fall * 2.3)) - 0.5;
    let tilt = (g1 * 0.9 + g2 * 0.6) * fine * out.run;
    let nod = g3 * 0.6 * fine * out.run;
    out.normal = normalize(n + vec3<f32>(along.x, 0.0, along.y) * tilt + vec3<f32>(0.0, 1.0, 0.0) * nod);
    // Threads a finger to a hand wide and a stride long, running down and wandering as they
    // go (or they stand in ruled lines). The finger-wide ones only where a pixel can hold one.
    let sw = s + (value_noise2(vec2<f32>(s * 1.7 + 6.1, p.y * 0.55)) - 0.5) * 0.3;
    let t1 = value_noise2(vec2<f32>(sw * 11.0, fall * 0.7));
    let t2 = value_noise2(vec2<f32>(sw * 24.0 + 5.0, slow * 1.6));
    let hand = smoothstep(0.6, 0.88, t1);
    let finger = smoothstep(0.56, 0.9, t1 * 0.62 + t2 * 0.5);
    let thread = mix(hand, finger, saturate(1.5 - pixel * 50.0));
    out.threads = out.run * mix(0.16, thread, saturate(1.6 - pixel * 9.0));
    return out;
}

@vertex
fn vs_ground(@builtin(vertex_index) i: u32) -> FullscreenOut {
    return fullscreen_vertex(i, 1.0);
}

@fragment
fn fs_ground(in: FullscreenOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.position.xy);
    let c = rel_at(px);
    if (c.w <= 0.0) { discard; }
    let rel = c.xyz;
    // Normal from the depth buffer, using the closer neighbor on each axis (clean edges).
    let r = rel_at(px + vec2<i32>(1, 0)).xyz - rel;
    let l = rel - rel_at(px - vec2<i32>(1, 0)).xyz;
    let d = rel_at(px + vec2<i32>(0, 1)).xyz - rel;
    let u = rel - rel_at(px - vec2<i32>(0, 1)).xyz;
    let dx = select(l, r, dot(r, r) < dot(l, l));
    let dy = select(u, d, dot(d, d) < dot(u, u));
    // At the screen edge a neighbor is missing and the normal can't be found.
    let cr = cross(dy, dx);
    if (dot(cr, cr) < 1e-20) { discard; }
    var n = normalize(cr);
    if (dot(n, -rel) < 0.0) { n = -n; }

    let uv = (rel.xz - fx.map.xy) / fx.map.z;
    if (any(uv <= vec2(0.0)) || any(uv >= vec2(1.0))) { discard; }
    let cov = textureSampleLevel(cover, linear_clamp, uv, 0.0);
    let pos = tiling_pos(rel).xz;
    let ground = above_ground(rel);
    let snow_m = cov.b * fx.params.y;

    // Snow buries whatever stands lower than its surface (grass, the foot of a post) on
    // ground flat enough to hold it. The surface drifts, so the taller blades poke out.
    var buried = 0.0;
    if (snow_m > 0.01 && ground.x > 0.02 && ground.y < 0.6) {
        let surface = snow_m * (0.7 + 0.6 * value_noise2(pos * 1.3));
        buried = 1.0 - smoothstep(surface * 0.8, surface, ground.x);
    }
    // In a downpour the drops shatter on whatever they hit, and a low spray stands over roofs,
    // decks and stone: pale against anything dark, thickest where the eye looks along the
    // surface, and dancing. Up close the splashes themselves show instead.
    var spray = 0.0;
    let downpour = smoothstep(0.55, 1.0, fx.rain.x);
    if (downpour > 0.0 && n.y > 0.45) {
        let dist = length(rel);
        let along = max(dot(-rel / max(dist, 1e-3), n), 0.06);
        let dance = 0.55 + 0.9 * value_noise2(pos * 7.0 + vec2<f32>(fx.rain.y * 5.0, fx.rain.y * 3.1));
        let layer = 1.0 - exp(-SPRAY_DEPTH * dance / along);
        spray = downpour * layer * smoothstep(0.45, 0.7, n.y) * smoothstep(3.0, 10.0, dist)
            * sky_map_visibility(rel, vec3<f32>(0.0, 1.0, 0.0));
    }
    // In a sandstorm the sand runs over the ground in streamers: ribbons a hand high and a
    // stride wide that snake downwind faster than a man runs, over a thin sheet of it. Pale
    // against the ground, thickest where the eye looks along the surface.
    var sand = 0.0;
    if (fx.sand.x > 0.0 && n.y > 0.45) {
        let dist = length(rel);
        let along = max(dot(-rel / max(dist, 1e-3), n), 0.05);
        let wind = fx.sand.yz;
        let a = dot(pos, wind) - fx.sand.w;
        let c = dot(pos, vec2<f32>(-wind.y, wind.x));
        // Each ribbon wanders from side to side as it goes.
        let snake = (value_noise2(vec2<f32>(a * 0.035, c * 0.05)) - 0.5) * 7.0;
        let band = fbm2(vec2<f32>(a * 0.045, (c + snake) * 0.8), 3);
        let fine = value_noise2(vec2<f32>(a * 0.3, (c + snake) * 4.0));
        // Past a stone's throw the ribbons run together into the sheet: drawn each on its
        // own there they are ruled lines, thinner than a pixel.
        let apart = 1.0 - smoothstep(50.0, 140.0, dist);
        let ribbon = mix(0.3, smoothstep(0.42, 0.8, band) * (0.6 + 0.8 * fine), apart);
        // Pulses run down the ribbons: a gust lifts more.
        let pulse = 0.6 + 0.8 * value_noise2(vec2<f32>(a * 0.012 + fx.rain.y * 0.7, c * 0.03));
        let layer = 1.0 - exp(-SAND_DEPTH * (0.25 + 3.0 * ribbon) * pulse / along);
        // Not past where the eye could tell a ribbon from the next: there the dust in the
        // air has it.
        sand = fx.sand.x * layer * smoothstep(0.45, 0.7, n.y) * (1.0 - smoothstep(120.0, 260.0, dist))
            * mix(0.35, 1.0, sky_map_visibility(rel, vec3<f32>(0.0, 1.0, 0.0)));
    }
    // Steep faces: the water that runs down them.
    if (n.y < 0.45 && buried < 0.01) {
        if (n.y < -0.3 || (fx.rain.x <= 0.0 && cov.r < 0.02)) { discard; }
        let face = face_water(rel, n, tiling_pos(rel));
        let shine = max(face.run, 0.4 * face.film);
        if (shine < 0.01) { discard; }
        let view = normalize(rel);
        let wn = face.normal;
        let refl = reflect(view, wn);
        let cos_v = saturate(dot(-view, wn));
        // Water over rough stone is no pond: seen along the face its skin breaks the sky up
        // rather than mirroring it whole, and the thin film between the rivulets hardly
        // mirrors at all.
        let fresnel = min(0.02 + 0.98 * pow(1.0 - cos_v, 5.0), FACE_MIRRORS_MOST);
        let base = textureLoad(scene_color, px, 0).rgb;
        let alpha = mix(FILM_ALPHA, RIVULET_ALPHA, saturate(face.run * 1.5));
        // What the skin mirrors: the sky's light from that way, blurred as a rough skin blurs
        // it, where the face stands open. Never the sky map's lower half: that is the land as
        // seen from above (by day a pit's pale mist), and a wall mirrored it below the eye's
        // height in a band with a ruled edge, and in blots wherever a ripple tipped the skin
        // under the level. What really stands before a wall's foot is the wet ground, as dark
        // as the wall.
        let sky_way = normalize(vec3<f32>(refl.x, max(refl.y, 0.2), refl.z));
        let mirror = pre_expose(sample_env_rough(sky_way, sqrt(alpha))) * sky_map_visibility(rel, n);
        // While it rains the sun is behind the deck and its light comes from the whole sky:
        // the dimmed sun the renderer keeps would lay a sheen along every wall that faces it,
        // which a rough film spreads wide. After the rain, with the sun out, wet rock shines.
        let sun_share = 1.0 - 0.95 * saturate(fx.rain.x * 4.0);
        let glints = pre_expose(water_highlights(rel + n * 0.02, wn, view, alpha, n, sun_share));
        let sky = pre_expose(sky_ambient(vec3<f32>(0.0, 1.0, 0.0))) * sky_map_visibility(rel, n);
        let col = base * (1.0 - FILM_DARKER * face.film) * (1.0 - FACE_DARKER * face.run)
            + mirror * fresnel * mix(0.2 * face.film, 1.0, face.run) + glints * shine
            + sky * (THREAD_MIRRORS * face.threads);
        return vec4<f32>(min(col, vec3(60000.0)), 1.0);
    }
    if (n.y < 0.75 && buried < 0.01 && spray < 0.004 && sand < 0.004) { discard; }
    let flat_ground = smoothstep(0.85, 0.97, n.y);

    // Standing water: the shore runs where the simulated water depth meets the ground's small
    // unevenness (noise). The depth map is smooth between its 1 m cells, so the shore sits
    // part way up the depth, not at its thin edge, which would spread every puddle into the
    // cells around it. Water stands only once the dips hold a few millimeters, and not under snow.
    let shore = fbm2(pos * 0.45, 4) - 0.5 + (value_noise2(pos * 3.1) - 0.5) * 0.25;
    let depth_mm = cov.g * fx.rain.w * 1000.0;
    let level = (depth_mm - 5.0 + shore * 8.0) / 3.0;
    let snowed = saturate(cov.b * fx.params.y * 40.0);
    // Water stands on the ground itself, not on grass blades, benches or tabletops.
    let on_ground = 1.0 - smoothstep(0.04, 0.08, ground.x);
    let water = smoothstep(0.0, 0.1, level) * flat_ground * (1.0 - snowed) * on_ground;
    // A dark rim of soaked ground around the water, also once the ground around it dries.
    let damp = smoothstep(-1.2, 0.0, level);
    // Wetness and snow the renderer didn't already give the surface: it shades materials that
    // take weather from the same ground state, per pixel (`surface_weather`).
    let applied = surface_weather(rel);
    let extra_wet = saturate(max(cov.r, damp) - applied.x) * step(0.75, n.y);
    let applied_snow = saturate(applied.z * SURFACE_SNOW_SCALE_M * 10.0);
    let lying = saturate(saturate(snow_m * 10.0) - applied_snow) * smoothstep(0.75, 0.9, n.y);
    let extra_snow = max(lying, buried);
    if (water < 0.003 && extra_wet < 0.01 && extra_snow < 0.01 && spray < 0.004 && sand < 0.004) { discard; }

    let base = textureLoad(scene_color, px, 0).rgb;
    var col = base * (1.0 - 0.4 * extra_wet);

    if (water > 0.003) {
        var tilt = vec2<f32>(0.0);
        let view = normalize(rel);
        if (fx.rain.z > 0.5 && fx.rain.x > 0.0) {
            // Pixel size on the ground, stretched along the view at grazing angles.
            let pixel = 2.0 / (frame.proj[1][1] * frame.viewport.y);
            let footprint = length(rel) * pixel / max(abs(view.y), 0.08);
            tilt = ripples(pos, fx.rain.y, footprint) * fx.rain.x;
        }
        let wn = normalize(vec3<f32>(-tilt.x, 1.0, -tilt.y));
        let refl = reflect(view, wn);
        let cos_v = saturate(dot(-view, wn));
        let fresnel = 0.02 + 0.98 * pow(1.0 - cos_v, 5.0);
        // The sky (from the environment map) where the reflection leaves the screen, dimmed
        // under cover.
        // Where a wall stands in the reflection's way it shows that wall, not the sky: about
        // as bright as the ground around the puddle is.
        let open = reflection_reaches_sky(rel + wn * 0.05, refl);
        var reflection = mix(base * 0.8, pre_expose(sample_env(refl)), open)
            * sky_map_visibility(rel, vec3<f32>(0.0, 1.0, 0.0));
        let steps = i32(fx.params.x);
        if (steps > 0) {
            let far = reflect_far(refl);
            reflection = mix(reflection, far.rgb, far.a);
            let hit = reflect_scene(rel + wn * 0.02, refl, steps);
            reflection = mix(reflection, hit.rgb, hit.a);
        }
        // Under the film the ground is soaked dark.
        let under = base * 0.55;
        // Rain on the water blurs the glints.
        let alpha = WATER_ALPHA + 0.15 * length(tilt);
        let puddle = mix(under, reflection, saturate(fresnel * 1.15))
            + pre_expose(water_highlights(rel, wn, view, alpha, vec3<f32>(0.0, 1.0, 0.0), 1.0));
        col = mix(col, puddle, water);
    }

    if (extra_snow > 0.01) {
        // Buried pixels show the snow's own surface, which faces up.
        let sn = normalize(mix(n, vec3<f32>(0.0, 1.0, 0.0), buried));
        let sun = frame.sun_camera.rgb * saturate(dot(sn, frame.sun_dir.xyz)) * shadow_factor(rel, sn) * INV_PI;
        let lit = (sky_ambient(sn) * sky_map_visibility(rel, sn) + sun) * 0.9;
        let grain = 0.85 + 0.15 * value_noise2(pos * 6.0);
        col = mix(col, pre_expose(lit) * grain, extra_snow);
    }
    if (spray > 0.0) {
        // Lit by the sky like the falling rain.
        let lit = sample_env(vec3<f32>(0.0, 1.0, 0.0)) * 0.6 + sky_ambient(vec3<f32>(0.0, 1.0, 0.0)) * INV_PI * 0.4;
        col = mix(col, pre_expose(lit), spray);
    }
    if (sand > 0.0) {
        // Lit by the sky as the air's dust is, and sand-colored.
        let lit = sample_env(vec3<f32>(0.0, 1.0, 0.0)) * 0.5 + sky_ambient(vec3<f32>(0.0, 1.0, 0.0)) * INV_PI * 0.5;
        col = mix(col, pre_expose(lit * SAND_COLOR), sand);
    }
    return vec4<f32>(min(col, vec3(60000.0)), 1.0);
}
