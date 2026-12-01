// Flames as burning gas: a march through a flame volume's cells (flame_sim.wgsl), seeing the
// soot in them glow by its temperature and block the glow behind it. Hot soot is the flame's
// yellow body; where the gas burns clean it is the blue at a flame's foot; soot that has
// cooled is the dark smoke at its tips. Premultiplied output over the scene, stopped at the
// scene's depth. Requires lib_types + lib_frame.
//
// The march integrates emission and absorption exactly over each step (as Hillaire's
// "Physically Based and Unified Volumetric Rendering in Frostbite", SIGGRAPH 2015) and leaps
// empty bricks; the soot's colour and brightness come from a table of black-body colours
// (spectrum.rs).
//
// The grid's cells are centimeters wide and a flame's skin is finer, so each place of the
// march looks a little aside into the volume, by rising noise of several sizes (the folds),
// and burns hotter along the noise's creases and not at all in the gaps between them. That
// is what parts a fire into tongues and frays their edges; the grid gives where the fire is,
// how tall, and which way it leans and sways.

struct FlameVolume {
    min_rel: vec4<f32>,  // the box's least corner relative to the camera (m), cell size (m)
    size: vec4<f32>,     // the box's size (m), how much of it shows (0 fading in .. 1)
    look: vec4<f32>,     // most steps, brightness (stops over the picture's white), fine detail (0..1), seed
    more: vec4<f32>,     // the air's temperature (K), time (s), soot's darkness, unused
};

@group(1) @binding(0) var<uniform> vol: FlameVolume;
@group(1) @binding(1) var state_tex: texture_3d<f32>;
@group(1) @binding(2) var occupancy: texture_3d<f32>;
@group(1) @binding(3) var glow_table: texture_2d<f32>;
@group(1) @binding(4) var scene_depth: texture_depth_2d;

// Cells on a side of an occupancy brick (flame_sim.wgsl BRICK).
const BRICK: f32 = 4.0;
// The glow table's range (spectrum.rs).
const TABLE_MIN_K: f32 = 500.0;
const TABLE_MAX_K: f32 = 3000.0;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
};

fn box_corner(i: u32) -> vec3<f32> {
    var quad = array<vec2<f32>, 6>(
        vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
        vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0),
    );
    let face = i / 6u;
    let c = quad[i % 6u];
    let side = f32(face % 2u);
    let axis = face / 2u;
    if (axis == 0u) { return vec3(side, c.x, c.y); }
    if (axis == 1u) { return vec3(c.x, side, c.y); }
    return vec3(c.x, c.y, side);
}

@vertex
fn vs_volume(@builtin(vertex_index) i: u32) -> VsOut {
    let rel = vol.min_rel.xyz + box_corner(i) * vol.size.xyz;
    var out: VsOut;
    out.clip = frame.view_proj * vec4<f32>(rel, 1.0);
    out.rel = rel;
    return out;
}

// Colour (brightest channel 1) and strength (1 at 1500 K) of soot glowing at `kelvin`.
fn soot_glow(kelvin: f32) -> vec4<f32> {
    let u = saturate((kelvin - TABLE_MIN_K) / (TABLE_MAX_K - TABLE_MIN_K));
    return textureSampleLevel(glow_table, linear_clamp, vec2<f32>(u, 0.5), 0.0);
}

// Radiance (pre-exposed) of thick soot at 1500 K. A wood flame is about 9000 cd/m²: washed
// out by the midday sun and blinding at night. A picture holds neither, so by day the flame
// is lifted to stay readable and by night held `stops` over the picture's white, where it
// blooms and keeps its colour.
fn flame_white(stops_over: f32) -> f32 {
    let stops = log2(max(9000.0 * frame.exposure.x, 1e-6));
    let lo = -0.4;
    let raised = lo + log2(1.0 + exp2(stops - lo));
    let capped = stops_over - log2(1.0 + exp2(stops_over - raised));
    return exp2(capped);
}

// Interleaved gradient noise: a per-pixel offset that hides the step pattern (the frame's
// anti-aliasing averages it away).
fn step_jitter(px: vec2<f32>, frame_index: f32) -> f32 {
    let p = px + 5.588238 * (frame_index % 64.0);
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

// Three noises at once, each -1..1: smooth between the corners of a unit grid.
fn noise_dice(i: vec3<i32>) -> vec3<f32> {
    let p = vec3<f32>(i);
    return vec3<f32>(hash13(p), hash13(p + vec3<f32>(37.2, 11.9, 71.3)), hash13(p + vec3<f32>(-19.4, 53.1, 7.7)));
}

fn noise3x(p: vec3<f32>) -> vec3<f32> {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(noise_dice(i), noise_dice(i + vec3<i32>(1, 0, 0)), u.x),
                mix(noise_dice(i + vec3<i32>(0, 1, 0)), noise_dice(i + vec3<i32>(1, 1, 0)), u.x), u.y);
    let b = mix(mix(noise_dice(i + vec3<i32>(0, 0, 1)), noise_dice(i + vec3<i32>(1, 0, 1)), u.x),
                mix(noise_dice(i + vec3<i32>(0, 1, 1)), noise_dice(i + vec3<i32>(1, 1, 1)), u.x), u.y);
    return 2.0 * mix(a, b, u.z) - 1.0;
}

// Ridged noise: creases where the plain noise crosses its middle.
fn ridge3(p: vec3<f32>) -> f32 {
    return 1.0 - abs(2.0 * value_noise3(p) - 1.0);
}

// A turn about a tilted axis, so no two layers of noise line up.
fn turned(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(0.8 * p.x + 0.6 * p.z, p.y + 0.15 * p.x, 0.8 * p.z - 0.6 * p.x);
}

@fragment
fn fs_volume(in: VsOut) -> @location(0) vec4<f32> {
    let face_dist = length(in.rel);
    let dir = in.rel / max(face_dist, 1e-4);
    let bmin = vol.min_rel.xyz;
    let bmax = bmin + vol.size.xyz;
    let safe = select(dir, vec3(1e-6), abs(dir) < vec3(1e-6));
    let ta = bmin / safe;
    let tb = bmax / safe;
    let tn = min(ta, tb);
    let tf = max(ta, tb);
    let t_near = max(max(tn.x, tn.y), max(tn.z, 0.0));
    let t_far = min(min(tf.x, tf.y), tf.z);
    // Only the far side of the box draws, so each pixel marches once (also from inside).
    if (face_dist < t_far * 0.999 - 0.01) { discard; }

    let t0 = t_near;
    var t1 = t_far;
    let d = textureLoad(scene_depth, vec2<i32>(in.clip.xy), 0);
    if (d > 0.0) {
        let forward = -(frame.view * vec4<f32>(dir, 0.0)).z;
        t1 = min(t1, frame.exposure.z / d / max(forward, 1e-4));
    }
    if (t1 <= t0) { discard; }

    let cell = vol.min_rel.w;
    // A step is under half a cell (the flame's detail is finer than its grid), and no finer
    // than the pixels are there.
    let pixel_per_m = 2.0 / (frame.proj[1][1] * frame.viewport.y);
    let fine = max(cell * 0.4, pixel_per_m * max(t0, 0.5));
    let len = t1 - t0;
    let steps = i32(clamp(ceil(len / fine), 2.0, vol.look.x));
    let ds = len / f32(steps);

    let amb = vol.more.x;
    let time = vol.more.y;
    let white = flame_white(vol.look.y);
    // Soot dims what is behind it by its depth in flame widths, not in meters: a bonfire
    // isn't a solid wall of light for being ten times a campfire's size.
    let per_m = 3.0 / vol.size.x;
    // Light that falls on cooled soot: the sky all round, and the sun without its shadows.
    let sky = 0.5 * (sky_ambient(vec3<f32>(0.0, 1.0, 0.0)) + sky_ambient(vec3<f32>(0.0, -1.0, 0.0)));
    let sun = frame.sun_camera.rgb * (0.25 * INV_PI);
    let soot_light = pre_expose((sky + sun) * 0.22);
    // The flames' folds rise with the gas (in widths of the box): faster in a taller fire.
    let rise = time * 1.4 * sqrt(max(vol.size.y, 0.3) / 1.6) / vol.size.x;
    let width = vol.size.x;
    // The finer a layer of the flame's detail, the nearer it has to be to show.
    let px_m = pixel_per_m * max(t0, 0.3);
    let near2 = saturate(2.0 - px_m / (width * 0.012));
    let near3 = saturate(2.0 - px_m / (width * 0.006));
    let near4 = saturate(2.0 - px_m / (width * 0.0028));

    var transmittance = 1.0;
    var color = vec3<f32>(0.0);
    var t_weighted = 0.0;
    var t = t0 + ds * step_jitter(in.clip.xy, frame.time.w);
    let bricks = vec3<i32>(textureDimensions(occupancy));
    let brick_m = cell * BRICK;
    var i = 0;
    loop {
        if (i >= steps || t > t1) { break; }
        let p = dir * t;
        let b = vec3<i32>(floor((p - bmin) / brick_m));
        if (all(b >= vec3<i32>(0)) && all(b < bricks) && textureLoad(occupancy, b, 0).r == 0.0) {
            // Out of this empty brick in whole steps.
            let lo = bmin + vec3<f32>(b) * brick_m;
            let exits = (select(lo, lo + brick_m, safe > vec3<f32>(0.0)) - p) / safe;
            let n = max(ceil(max(min(min(exits.x, exits.y), exits.z), 0.0) / ds), 1.0);
            t += n * ds;
            i += i32(n);
            continue;
        }
        let uvw0 = (p - bmin) / vol.size.xyz;
        var uvw = uvw0;
        var s = textureSampleLevel(state_tex, linear_clamp, uvw0, 0.0);
        if (s.x > 0.06 || s.w > 0.002) {
            // Finer than a pixel the detail only shimmers: it fades out with distance.
            let detail = vol.look.z * saturate(2.0 - pixel_per_m * t / (cell * 0.5));
            var crease = 0.0;
            var depth = 0.0;
            if (detail > 0.0) {
                // The grid carries a flame's body; its skin is finer than a cell. Burning gas
                // is a sheet folded over and over by eddies of every size, so the picture
                // folds the grid's gas the same way: each place looks a little aside into the
                // volume, by eddies a hand wide and a finger wide that rise with the gas.
                let q = (tiling_pos(p) + vec3<f32>(vol.look.w * 3.7, 0.0, vol.look.w)) / width;
                let n0 = noise3x(q * vec3<f32>(5.0, 2.3, 5.0) - vec3<f32>(0.0, rise * 2.3, 0.0));
                let n1 = noise3x(turned(q * vec3<f32>(12.0, 7.5, 12.0)) - vec3<f32>(0.0, rise * 7.0, 0.0));
                let n2 = noise3x(turned(turned(q * vec3<f32>(26.0, 20.0, 26.0))) - vec3<f32>(0.0, rise * 17.0, 0.0));
                let n3 = noise3x(turned(q * vec3<f32>(60.0, 48.0, 60.0)) - vec3<f32>(3.1, rise * 36.0, 7.7));
                // (More the higher up: a flame is held at its foot and whips about at its tip.)
                let whip = 0.5 + 2.2 * uvw0.y;
                let fold = (n0 * (0.035 * whip) + n1 * 0.03 + n2 * (0.016 * near2) + n3 * (0.006 * near3))
                    * (detail * width);
                uvw = uvw0 + fold / vol.size.xyz;
                s = textureSampleLevel(state_tex, linear_clamp, uvw, 0.0);
                // And along the folds' creases the gas burns, with air between them: the
                // widest folds part a fire into tongues with the night showing between, the
                // next give a tongue its licks, and the fine ones fray its edges into threads.
                let r0 = 1.0 - abs(n0.x);
                let r1 = 1.0 - abs(n1.x);
                let r2 = 1.0 - abs(n2.x);
                let r3 = 1.0 - abs(n3.x);
                let r4 = ridge3(turned(turned(q * vec3<f32>(140.0, 105.0, 140.0))) - vec3<f32>(9.3, rise * 65.0, 1.7));
                crease = 2.0 * (pow((r0 + 0.7 * r1) / 1.7, 1.42) - 0.5)
                    + 0.65 * near2 * (r2 - 0.5) + 0.5 * near3 * (r3 - 0.5) + 0.35 * near4 * (r4 - 0.5);
                depth = detail;
            }
            // (All through the flame, its hot heart too: a wood fire is sheets of flame with
            // air between them, not one solid beam.)
            var heat = s.x;
            var soot = s.w;
            // (A crease is not much hotter than the gas is; a gap is much cooler.)
            heat = clamp(heat * (1.0 + crease * depth * select(0.3, 1.0, crease < 0.0)), 0.0, 1.9);
            soot *= clamp(1.0 + crease * depth, 0.05, 2.0);
            let kelvin = amb + heat * 1000.0;
            let fade = smoothstep(0.0, 0.05, min(min(uvw0.x, 1.0 - uvw0.x), min(uvw0.z, 1.0 - uvw0.z)))
                * smoothstep(0.0, 0.06, 1.0 - uvw0.y);

            // Hot soot glows as a black body does and, as anything that glows, is as opaque
            // as it is bright (Kirchhoff's law): a thick flame is no brighter than its soot's
            // own glow, and the tongue in front hides the one behind.
            let glows = smoothstep(960.0, 1080.0, kelvin);
            let thick = soot / (1.0 + 0.5 * soot);
            let sigma_hot = 64.0 * thick * glows * per_m * fade;
            // (The gas burns hotter than the soot in a wood flame glows: it sheds its heat
            // as that light.)
            let g = soot_glow(amb + 350.0 + heat * 540.0);
            let source = g.rgb * (g.a * white);
            // Where gas burns with all the air it needs it makes no soot, only the faint blue
            // of the burning itself: the foot of a flame, and the skin of a clean one.
            let air = 1.0 - s.z;
            let burning = s.y * air * smoothstep(590.0, 900.0, kelvin);
            let blue = vec3<f32>(0.10, 0.28, 1.0) * (burning * white * 0.5 * per_m * fade / (1.0 + soot * 9.5));
            // Soot that has cooled glows no more: it is smoke, dark against the flames below.
            let cooled = 1.0 - smoothstep(750.0, 1250.0, kelvin);
            let sigma_cool = 1.5 * vol.more.z * soot * cooled * per_m * fade;
            let sigma = sigma_hot + sigma_cool;
            let rad = sigma_hot * source + blue + sigma_cool * soot_light;
            let through = exp(-sigma * ds);
            var part = rad * ds;
            if (sigma > 1e-4) { part = rad * ((1.0 - through) / sigma); }
            color += transmittance * part;
            t_weighted += transmittance * (1.0 - through) * t;
            transmittance *= through;
            if (transmittance < 0.01) {
                transmittance = 0.0;
                break;
            }
        }
        t += ds;
        i += 1;
    }
    let show = vol.size.w;
    let alpha = (1.0 - transmittance) * show;
    color *= show;
    if (alpha < 0.001 && max(color.r, max(color.g, color.b)) < 1e-4) { discard; }
    // Fog between the camera and the flames veils them like anything else.
    let rel_mid = dir * select(0.5 * (t0 + t1), t_weighted / max(1.0 - transmittance, 1e-4), transmittance < 0.999);
    let veil = surface_fog(rel_mid);
    let lit = color * veil.transmittance + veil.inscatter * alpha;
    return vec4<f32>(max(lit, vec3<f32>(0.0)), alpha);
}
