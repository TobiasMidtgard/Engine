// Flames as burning gas: a march through a flame volume's cells (flame_sim.wgsl), drawing the
// gas that is hot enough to glow as what a flame is to the eye: thin bright sheets, folded and
// drawn out upward, with the dark showing between them. Premultiplied output over the scene,
// stopped at the scene's depth. Requires lib_types + lib_frame.
//
// The grid's cells are centimeters wide; a flame's skin is finer, and so are its folds. So
// the grid gives where the fire is, how tall, and which way it leans and sways, and the
// picture is made of it in three steps:
//
// - Each place of the march looks a little aside into the volume, by two sizes of noise that
//   are far taller than wide and rise with the gas (the folds): the flames' edges wander and
//   whip, more the higher up, and not at all at the wood a flame stands on: its foot stays
//   where its wood is. The noise rises as hot gas does, slowly at the foot and ever faster
//   above it, and is drawn out as it goes (`drawn_up`).
// - Gas hotter than a threshold is flame, and gas under it is not: a hard edge, found exactly
//   between two steps of the march, so a flame's outline is crisp at any step. The threshold
//   climbs with height, unevenly, so a fire ends in separate tongues with gaps between them.
// - Inside a flame the glow is thin, but for sheets where two finer noises cross their
//   middles (the curtains), which glow strongly: seen face on a sheet is a faint red veil, and
//   seen along itself a bright streak.
//
// A flame's colour is its thickness: where the march has passed through little glowing soot
// the flame is red, through more orange, then yellow, and white in a fire's heart (the colours
// of soot glowing ever hotter, spectrum.rs, as a camera shows a brighter and brighter flame).

struct FlameVolume {
    min_rel: vec4<f32>,  // the box's least corner relative to the camera (m), cell size (m)
    size: vec4<f32>,     // the box's size (m), how much of it shows (0 fading in .. 1)
    look: vec4<f32>,     // most steps, brightness (stops over the picture's white), how far the folds go (0..1), seed
    more: vec4<f32>,     // the air's temperature (K), time (s), soot's darkness, unused
};

@group(1) @binding(0) var<uniform> vol: FlameVolume;
@group(1) @binding(1) var state_tex: texture_3d<f32>;
@group(1) @binding(2) var reach_tex: texture_3d<f32>;
@group(1) @binding(3) var glow_table: texture_2d<f32>;
@group(1) @binding(4) var scene_depth: texture_depth_2d;
@group(1) @binding(5) var noise_tex: texture_3d<f32>;
@group(1) @binding(6) var span_tex: texture_2d<f32>;
// The wood in the box (volume.rs `Slot::wood`): z how far the nearest is (0 at it .. 1 free).
@group(1) @binding(7) var wood_tex: texture_3d<f32>;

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

// Four smooth noises at once, each -1..1, a bump to a unit of `p` (volume.rs fold_noise).
fn noise4(p: vec3<f32>) -> vec4<f32> {
    return textureSampleLevel(noise_tex, linear_repeat, p * 0.125, 0.0) * 2.0 - 1.0;
}

// A turn about the upright, so no two layers of noise line up.
/// The gas a little way off a flame's edge and inside it, read smoothly up and down (a
/// quadratic spline over three layers of cells, in two lookups; across, the sampler's own
/// blend). Blending two layers alone dims a thin leaning sheet halfway between them, where
/// it is the mean of two sheets that stand a little apart: level stripes a cell apart on
/// every thin flame.
fn state_smooth(uvw: vec3<f32>) -> vec4<f32> {
    let ny = f32(textureDimensions(state_tex).y);
    let y = uvw.y * ny - 0.5;
    let j = floor(y + 0.5);
    let t = y - j;
    let below = 0.5 * (0.5 - t) * (0.5 - t);
    let over = 0.5 * (0.5 + t) * (0.5 + t);
    let half_mid = 0.5 * (0.75 - t * t);
    let wa = below + half_mid;
    let wb = over + half_mid;
    let ya = (j - 0.5 + half_mid / wa) / ny;
    let yb = (j + 0.5 + over / wb) / ny;
    return wa * textureSampleLevel(state_tex, linear_clamp, vec3<f32>(uvw.x, ya, uvw.z), 0.0)
        + wb * textureSampleLevel(state_tex, linear_clamp, vec3<f32>(uvw.x, yb, uvw.z), 0.0);
}

fn turned(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(0.8 * p.x + 0.6 * p.z, p.y, 0.8 * p.z - 0.6 * p.x);
}

// A step of the march, in cells.
const STEP: f32 = 0.5;
// How far aside a place may look, in cells: the bricks around the gas that are marched reach
// that far (flame_sim.wgsl cs_reach).
const REACH: f32 = 7.0;
// The folds: bumps across the box's width, and how many times taller than wide they are.
const SWAY_ACROSS: f32 = 3.2;
const SWAY_TALL: f32 = 2.6;
const LICK_ACROSS: f32 = 6.0;
const LICK_TALL: f32 = 3.0;
// How far the sways and licks carry a flame aside at its foot, in box widths (`WHIP` times
// more for the sways at its tip).
const SWAY_FAR: f32 = 0.018;
const LICK_FAR: f32 = 0.017;
const WHIP: f32 = 6.5;
// How fast the folds and curtains rise at a flame's tip (m/s, in a fire 1.6 m tall), and the
// share of the flame's height below its foot that the rise is counted from: they start out
// at a quarter of that speed.
const RISE: f32 = 2.2;
const RISE_FOOT: f32 = 0.06;
// The curtains: bumps across the box's width, how much taller than wide, half the width of a
// sheet (in the noise's own range), and how strongly a sheet glows (per meter, in a box 3 m
// wide).
const CURTAIN_ACROSS: vec2<f32> = vec2<f32>(15.0, 34.0);
const CURTAIN_TALL: vec2<f32> = vec2<f32>(4.5, 5.5);
const SHEET_HALF: vec2<f32> = vec2<f32>(0.07, 0.09);
const SHEET_GLOW: vec2<f32> = vec2<f32>(45.0, 32.0);
// How strongly the gas between the sheets glows.
const FILL_GLOW: f32 = 4.5;
// Gas glows from this heat up (thousands of kelvin above the air; unburnt fuel counts for
// half its share, so a flame stands on its wood).
const GLOWS_FROM: f32 = 0.6;
// Gas within this much of glowing is read with `state_smooth`.
const NEAR_GLOW: f32 = 0.15;
// How much the threshold climbs by a flame's tip: everywhere, and where the gaps are.
const TIP_EVEN: f32 = 0.2;
const TIP_GAPS: f32 = 3.2;
// How much it climbs between two tongues, away from the wood they stand on.
const BODY_GAPS: f32 = 0.45;
// How much of what is behind a flame it hides (a flame is mostly light, and one sees the
// logs through it).
const HIDES: f32 = 0.4;
// How hard a thin veil of flame and a fire's heart are exposed (see `hue` below).
const EXPOSED: vec2<f32> = vec2<f32>(0.7, 4.5);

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
    // A step is half a cell, and no finer than the pixels are there.
    let pixel_per_m = 2.0 / (frame.proj[1][1] * frame.viewport.y);
    let fine = max(cell * STEP, pixel_per_m * max(t0, 0.5));
    let len = t1 - t0;
    let steps = i32(clamp(ceil(len / fine), 2.0, vol.look.x));
    let ds = len / f32(steps);

    let time = vol.more.y;
    let white = flame_white(vol.look.y);
    // A flame's glow by its depth in flame widths, not in meters: a bonfire isn't a solid
    // wall of light for being ten times a campfire's size.
    let per_m = 3.0 / vol.size.x;
    // Light that falls on cooled soot: the sky all round, and the sun without its shadows.
    let sky = 0.5 * (sky_ambient(vec3<f32>(0.0, 1.0, 0.0)) + sky_ambient(vec3<f32>(0.0, -1.0, 0.0)));
    let sun = frame.sun_camera.rgb * (0.25 * INV_PI);
    let soot_light = pre_expose((sky + sun) * 0.22);
    let width = vol.size.x;
    // The folds rise with the gas (in box widths): faster in a taller fire.
    let rise = time * RISE * sqrt(max(vol.size.y, 0.3) / 1.6) / width;
    // Sheets thinner than a pixel only shimmer: far off, the finer curtains glow evenly instead.
    let px = pixel_per_m * max(t0, 0.3) * CURTAIN_ACROSS / width;
    let near = clamp(2.0 - 8.0 * px, vec2<f32>(0.0), vec2<f32>(1.0));

    var transmittance = 1.0;
    var glow = 0.0;
    var smoke = 0.0;
    var depth_hot = 0.0;
    var t_weighted = 0.0;
    var t = t0 + ds * step_jitter(in.clip.xy, frame.time.w);
    let bricks = vec3<i32>(textureDimensions(reach_tex));
    let brick_m = cell * BRICK;
    var i = 0;
    // The step before: whether there was one next to this, and what it found.
    var have = false;
    var have_g = false;
    var was_heat = 0.0;
    var was_g = vec2<f32>(0.0);
    loop {
        if (i >= steps || t > t1) { break; }
        let p = dir * t;
        let b = vec3<i32>(floor((p - bmin) / brick_m));
        if (all(b >= vec3<i32>(0)) && all(b < bricks) && textureLoad(reach_tex, b, 0).r == 0.0) {
            // Out of this empty brick in whole steps.
            let lo = bmin + vec3<f32>(b) * brick_m;
            let exits = (select(lo, lo + brick_m, safe > vec3<f32>(0.0)) - p) / safe;
            let n = max(ceil(max(min(min(exits.x, exits.y), exits.z), 0.0) / ds), 1.0);
            t += n * ds;
            i += i32(n);
            have = false;
            have_g = false;
            continue;
        }
        let uvw = (p - bmin) / vol.size.xyz;
        // How far up its flame this place is: 0 at the wood, 1 where the flame should end.
        let span = textureSampleLevel(span_tex, linear_clamp, uvw.xz, 0.0);
        let up = clamp((uvw.y * vol.size.y / cell - span.x) / max(span.y, 4.0), 0.0, 1.5);
        // How free of its wood the flame is here: 0 at its foot, 1 a hand and more away.
        let free = smoothstep(0.04, 0.55, textureSampleLevel(wood_tex, linear_clamp, uvw, 0.0).z);
        // Hot gas speeds up as it rises (as the root of its height): the noise is read at a
        // height that grows as that root, so its bumps start small and slow at the foot and
        // are drawn out and quickened toward the tip.
        let tall_m = max(span.y, 4.0) * cell;
        let above = clamp(uvw.y * vol.size.y - span.x * cell, 0.0, 2.0 * tall_m);
        let drawn_up = 2.0 * sqrt(tall_m * (above + RISE_FOOT * tall_m)) - above;
        // The folds: wide slow sways and narrower quick licks.
        let q = (tiling_pos(p) + vec3<f32>(vol.look.w * 3.7, drawn_up, vol.look.w)) / width;
        let sway = noise4(q * vec3<f32>(SWAY_ACROSS, SWAY_ACROSS / SWAY_TALL, SWAY_ACROSS)
            - vec3<f32>(0.0, rise * SWAY_ACROSS / SWAY_TALL, time * 0.13));
        let lick = noise4(turned(q * vec3<f32>(LICK_ACROSS, LICK_ACROSS / LICK_TALL, LICK_ACROSS))
            - vec3<f32>(time * 0.21, rise * LICK_ACROSS / LICK_TALL, 0.0));
        // (A flame is held at its foot and whips about at its tip.)
        var fold = (vec3<f32>(sway.x, 0.3 * sway.y, sway.z) * (SWAY_FAR * (1.0 + (WHIP - 1.0) * up))
            + vec3<f32>(lick.x, 0.3 * lick.y, lick.z) * (LICK_FAR * (1.0 + 2.0 * up)))
            * (vol.look.z * width * free);
        fold *= min(1.0, REACH * cell / max(length(fold), 1e-5));
        let s = textureSampleLevel(state_tex, linear_clamp, uvw + fold / vol.size.xyz, 0.0);
        // Hot enough to glow, less so toward the tips, and less again where a gap opens.
        let gap = sway.w * 0.6 + lick.w * 0.4;
        // (And away from the wood the dark shows between one tongue and the next, all the
        // way down: each stands on its own wood.)
        let needs = GLOWS_FROM + up * (TIP_EVEN + TIP_GAPS * up * smoothstep(-0.45, 0.45, gap))
            + free * (0.03 * gap + BODY_GAPS * smoothstep(-0.1, 0.5, lick.w * 0.6 - sway.w * 0.4)) + 0.03;
        var heat = s.x + 0.5 * s.y - needs;
        if (heat > -NEAR_GLOW) {
            let fine = state_smooth(uvw + fold / vol.size.xyz);
            heat = fine.x + 0.5 * fine.y - needs;
        }
        let fade = smoothstep(0.0, 0.05, min(min(uvw.x, 1.0 - uvw.x), min(uvw.z, 1.0 - uvw.z)))
            * smoothstep(0.0, 0.06, 1.0 - uvw.y);
        var sigma_hot = 0.0;
        if (heat > 0.0 || (have && was_heat > 0.0)) {
            // How much of this step lies inside the flame: its edge is where the heat
            // crosses the threshold between the last place and this.
            var inside = step(0.0, heat);
            var deep = max(heat, 0.0);
            if (have) {
                let hi = max(heat, was_heat);
                let lo = min(heat, was_heat);
                if (lo < 0.0) { inside = hi / (hi - lo); }
                deep = 0.5 * (deep + max(was_heat, 0.0));
            }
            // The curtains, carried along by the folds, and how much of the step lies inside
            // each sheet.
            let c0 = noise4(turned(turned(q * vec3<f32>(CURTAIN_ACROSS.x, CURTAIN_ACROSS.x / CURTAIN_TALL.x, CURTAIN_ACROSS.x)))
                + fold * (6.0 / width) - vec3<f32>(0.0, rise * CURTAIN_ACROSS.x / CURTAIN_TALL.x, time * 0.3));
            let c1 = noise4(turned(q * vec3<f32>(CURTAIN_ACROSS.y, CURTAIN_ACROSS.y / CURTAIN_TALL.y, CURTAIN_ACROSS.y))
                + fold * (6.0 / width) - vec3<f32>(time * 0.4, rise * CURTAIN_ACROSS.y / CURTAIN_TALL.y, 0.0));
            let g = vec2<f32>(c0.x + 0.35 * c1.y, c1.x + 0.3 * c0.z);
            var sheet = step(abs(g), SHEET_HALF);
            if (have_g) {
                let lo = min(g, was_g);
                let hi = max(g, was_g);
                sheet = max(min(hi, SHEET_HALF) - max(lo, -SHEET_HALF), vec2<f32>(0.0)) / max(hi - lo, 2.0 * SHEET_HALF);
            }
            have_g = true;
            was_g = g;
            // (Far off a curtain glows as much as its sheets do together: about a sixth of
            // the gas lies in them.)
            sheet = mix(vec2<f32>(0.16), sheet, near);
            let body = saturate(deep / 0.5);
            sigma_hot = inside * (FILL_GLOW * (0.25 + 0.75 * body) + dot(sheet, SHEET_GLOW) * (0.2 + 0.8 * body))
                * per_m * fade;
        } else {
            have_g = false;
        }
        have = true;
        was_heat = heat;
        // Soot that has cooled glows no more: it is smoke, dark against the flames below.
        let cooled = 1.0 - smoothstep(0.45, 0.95, s.x);
        let sigma_cool = 0.6 * vol.more.z * s.w * cooled * per_m * fade;
        let sigma = sigma_hot + sigma_cool;
        if (sigma > 1e-5) {
            let through = exp(-sigma * ds);
            let part = transmittance * (1.0 - through) / sigma;
            glow += part * sigma_hot;
            smoke += part * sigma_cool;
            depth_hot += sigma_hot * ds;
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
    // The thicker the flame along this line of sight, the hotter the colour it shows, and
    // the brighter.
    let thick = min(depth_hot, 4.6);
    let soot = soot_glow(1100.0 + 1200.0 * (1.0 - exp(-thick / 2.0))).rgb;
    // (As film takes it: each colour saturates on its own, so an orange glow exposed ever
    // harder turns yellow and then white, and stays a full colour on the way.)
    let hue = 1.0 - exp(-soot * (EXPOSED.x + EXPOSED.y * smoothstep(0.1, 2.8, thick)));
    let bright = white * 0.5;
    let color = (hue * (glow * bright) + soot_light * smoke) * show;
    let alpha = (1.0 - transmittance) * show * mix(1.0, HIDES, glow / max(glow + smoke, 1e-4));
    if (alpha < 0.001 && max(color.r, max(color.g, color.b)) < 1e-4) { discard; }
    // Fog between the camera and the flames veils them like anything else.
    let rel_mid = dir * select(0.5 * (t0 + t1), t_weighted / max(1.0 - transmittance, 1e-4), transmittance < 0.999);
    let veil = surface_fog(rel_mid);
    let lit = color * veil.transmittance + veil.inscatter * alpha;
    return vec4<f32>(max(lit, vec3<f32>(0.0)), alpha);
}
