// Flames and embers. Each flame is an upright sprite turned to the camera that plays the flame
// flipbook (a little fire simulation recorded once, see flipbook.rs) at its own pace, colored
// by blackbody temperature, with soot at its tips. Before the flames, a heat-haze pass shimmers
// the scene behind and above them. Premultiplied output; soft where sprites meet the ground
// (scene depth copy). Requires lib_types + lib_frame.

struct FlameInstance {
    pos_height: vec4<f32>, // camera-relative base (flames) or center (embers), height (m)
    shape: vec4<f32>,      // half-width (m), intensity 0..1, seed, kind (0 flame, 1 ember, 2 a flame a flame volume shows: only its heat haze is drawn, 3 a tile of flame rolling under a ceiling: see `sheet_vertex`)
    extra: vec4<f32>,      // flames: lean x, lean z (m per m of height), heat, root fade (negative: a steady lamp flame, -sprite/flame width); embers: velocity xyz, heat
    hidden: vec4<f32>,     // x: how much smoke lies between the camera and it (0 clear .. 1 hidden)
};

@group(1) @binding(0) var<storage, read> instances: array<FlameInstance>;
@group(1) @binding(1) var scene_depth: texture_depth_2d;
@group(1) @binding(2) var flipbook: texture_3d<f32>;
@group(1) @binding(3) var scene_color: texture_2d<f32>;

// Flipbook frames, and how many play per second for a flame 1 m tall (taller flames flicker
// slower, as the square root of their height). Keep in step with flipbook.rs.
const BOOK_FRAMES: f32 = 96.0;
const BOOK_FPS: f32 = 60.0;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) params: vec4<f32>, // intensity, seed, kind, heat (embers) or root fade (flames)
    @location(2) size: vec2<f32>,                      // half-width, height (m)
    @location(3) rel: vec3<f32>,
    @location(4) @interpolate(flat) pixels_per_m: f32, // screen pixels per meter at the flame
    @location(5) @interpolate(flat) base: vec3<f32>,   // flames: camera-relative base
    @location(6) @interpolate(flat) lean: vec2<f32>,   // flames: lean x, z (m per m of height)
    @location(7) @interpolate(flat) seen: f32,         // how much of it shows through the smoke in front
};

// Linear sRGB color of a blackbody at `kelvin`, normalized to luminance 1.
fn blackbody(kelvin: f32) -> vec3<f32> {
    let t = clamp(kelvin, 800.0, 6500.0) / 100.0;
    let r = 1.0;
    let g = clamp(0.39008157876 * log(t) - 0.63184144378, 0.0, 1.0);
    var b = 0.0;
    if (t > 19.0) { b = clamp(0.54320678911 * log(t - 10.0) - 1.19625408914, 0.0, 1.0); }
    // Those fits are display-encoded; convert to linear.
    let c = pow(vec3<f32>(r, g, b), vec3<f32>(2.2));
    return c / max(luminance(c), 1e-4);
}

fn corner(i: u32) -> vec2<f32> {
    var c = array<vec2<f32>, 6>(
        vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
        vec2(-1.0, 0.0), vec2(1.0, 1.0), vec2(-1.0, 1.0),
    );
    return c[i];
}

// A flame is a strip of FLAME_SEGMENTS quads up its height (6 vertices each), so it can bend.
const FLAME_SEGMENTS: u32 = 4u;

// Corner of vertex `i` of a flame strip: x in [-1, 1], y in [0, 1] up the flame.
fn strip_corner(i: u32) -> vec2<f32> {
    let c = corner(i % 6u);
    return vec2<f32>(c.x, (f32(i / 6u) + c.y) / f32(FLAME_SEGMENTS));
}

// How far downwind a flame's axis has drifted at height `y` (of its height), per unit of lean:
// the root stands up out of the fuel and the flame bends over above it (straight past y = 1).
fn bend(y: f32) -> f32 {
    return select(2.0 * y - 1.0, y * y, y < 1.0);
}

// Pulse of a flame's height: each one stretches and shrinks a little on its own rhythm.
fn pulse(seed: f32, t: f32) -> f32 {
    return 0.9 + 0.07 * sin(t * (3.0 + fract(seed) * 2.0) + seed)
        + 0.05 * sin(t * (7.0 + fract(seed * 7.3) * 4.0) + seed * 3.1);
}

// A flame sprite's corner `c` (x -1..1, y 0..1, `grow` stretches it upward).
fn flame_vertex(inst: FlameInstance, c: vec2<f32>, grow: f32, widen: f32) -> VsOut {
    let base = inst.pos_height.xyz;
    let h = inst.pos_height.w * pulse(inst.shape.z, frame.time.x);
    let w = inst.shape.x * widen;
    let cam_right = vec3<f32>(frame.view[0].x, frame.view[1].x, frame.view[2].x);
    // An upright billboard turned to the camera. In wind the flame bends: its root stands up
    // and it leans over above (see `bend`), instead of shearing as a whole. Its sides stay
    // level, so its root lies along the fuel rather than tilting with the lean.
    let lean = vec3<f32>(inst.extra.x, 0.0, inst.extra.y);
    let a = normalize(vec3<f32>(0.0, 1.0, 0.0) + lean);
    let to_cam = normalize(-base - a * h * 0.5);
    var r = cross(vec3<f32>(0.0, 1.0, 0.0), to_cam);
    let rl = length(r);
    r = select(cam_right, r / max(rl, 1e-4), rl > 0.25);
    // Flames seen from above get a little depth instead of collapsing to a line.
    let lift = (1.0 - min(rl / 0.6, 1.0)) * h * 0.4;
    let y = c.y * grow;
    let up = vec3<f32>(0.0, y * h, 0.0) + lean * (bend(y) * h);
    let p = base + r * (c.x * w) + up + cross(r, a) * (y * lift);
    var out: VsOut;
    out.clip = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = vec2<f32>(c.x, y);
    out.params = vec4<f32>(inst.shape.y, inst.shape.z, inst.shape.w, inst.extra.w);
    out.size = vec2<f32>(w, h);
    out.rel = p;
    let d = max(view_depth(base + a * h * 0.5), 0.05);
    out.pixels_per_m = frame.proj[1].y * 0.5 * frame.viewport.y / d;
    out.base = base;
    out.lean = lean.xz;
    out.seen = 1.0 - inst.hidden.x;
    return out;
}

// Flame rolling under a ceiling (rollover, then the whole layer burning at flashover): the
// underside of a room's hot layer drawn as a sheet of tiles, one quad each, lying level in the
// room's frame. Its instance:
//   pos_height: camera-relative grid point, half-spacing of the grid along the room's z (m)
//   shape:      half-spacing along x (m), intensity, seed, 3
//   extra:      the point in the room's frame (x, z), the room's turn about y (rad), how far
//               the flames have run out from where the fire's plume hits the ceiling (m)
//   hidden:     smoke in front, sides cut off at the room's edge (bits -x +x -z +z), the
//               plume's point in the room's frame (x, z)
// Each quad reaches to the next grid points and weighs its light by a tent falling to 0
// there: the tents of a grid add up to 1, so its per-tile values (smoke in front, the seen
// light) blend smoothly and no tile shows. The flames are noise in the room's frame, so they
// run on across tiles.
fn sheet_vertex(inst: FlameInstance, c: vec2<f32>) -> VsOut {
    let base = inst.pos_height.xyz;
    let sx = inst.shape.x;
    let sz = inst.pos_height.w;
    let cut = u32(inst.hidden.y + 0.5);
    var u = c.x;
    var v = c.y * 2.0 - 1.0;
    if (u < 0.0 && (cut & 1u) != 0u) { u = 0.0; }
    if (u > 0.0 && (cut & 2u) != 0u) { u = 0.0; }
    if (v < 0.0 && (cut & 4u) != 0u) { v = 0.0; }
    if (v > 0.0 && (cut & 8u) != 0u) { v = 0.0; }
    let yaw = inst.extra.z;
    let ax = vec3<f32>(cos(yaw), 0.0, -sin(yaw));
    let az = vec3<f32>(sin(yaw), 0.0, cos(yaw));
    let p = base + ax * (u * sx) + az * (v * sz);
    var out: VsOut;
    out.clip = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = vec2<f32>(u, v);
    out.params = vec4<f32>(inst.shape.y, inst.shape.z, inst.shape.w, inst.extra.w);
    // In the room's frame: where this corner is, and the plume's point.
    out.size = inst.extra.xy + vec2<f32>(u * sx, v * sz);
    out.base = vec3<f32>(inst.hidden.z, inst.hidden.w, yaw);
    out.rel = p;
    out.pixels_per_m = frame.proj[1].y * 0.5 * frame.viewport.y / max(view_depth(base), 0.05);
    out.lean = vec2<f32>(0.0);
    out.seen = 1.0 - inst.hidden.x;
    return out;
}

@vertex
fn vs_flame(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    let inst = instances[ii];
    if (inst.shape.w < 0.5) {
        return flame_vertex(inst, strip_corner(vi), 1.0, 1.0);
    }
    if (inst.shape.w > 2.5) {
        if (vi >= 6u) {
            var none: VsOut;
            none.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
            return none;
        }
        return sheet_vertex(inst, corner(vi));
    }
    // Embers are one quad: the rest of the strip is degenerate. So is a flame that a flame
    // volume shows.
    let c = corner(vi % 6u);
    if (vi >= 6u || inst.shape.w > 1.5) {
        var none: VsOut;
        none.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        return none;
    }
    // Ember: a short streak along its screen-space velocity (motion blur).
    let base = inst.pos_height.xyz;
    // Its glowing core, meters across, drawn at least ~1.5 pixels wide (thinner, it would
    // flicker in and out between pixels) and dimmed to match.
    let core = inst.shape.x;
    let pixels_per_m = frame.proj[1].y * 0.5 * frame.viewport.y / max(view_depth(base), 0.05);
    let w = max(core, 1.5 / pixels_per_m);
    let cam_up = vec3<f32>(frame.view[0].y, frame.view[1].y, frame.view[2].y);
    let vel = inst.extra.xyz;
    let speed = length(vel);
    var dir = cam_up;
    if (speed > 0.05) {
        let v = vel / speed;
        let vs = v - dot(v, normalize(-base)) * normalize(-base);
        if (length(vs) > 1e-3) { dir = normalize(vs); }
    }
    let side = normalize(cross(dir, normalize(-base)));
    // How far it flies while the shutter is open.
    let flown = speed * 0.025;
    let len = w + flown;
    let p = base + side * (c.x * w) + dir * ((c.y - 0.5) * 2.0 * len);
    var out: VsOut;
    out.clip = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = c;
    // Its light spread over the streak: each point of it is lit only while the ember passes
    // (core / (core + flown) of the exposure), and a widened ember fills only part of it.
    let spread = core / w * core / (core + flown);
    out.params = vec4<f32>(spread, inst.shape.z, inst.shape.w, inst.extra.w);
    out.size = vec2<f32>(w, len);
    out.rel = p;
    out.pixels_per_m = 0.0;
    out.seen = 1.0 - inst.hidden.x;
    return out;
}

// Fade where the sprite meets opaque geometry (no hard cut lines on the ground).
fn soft_fade(frag: vec4<f32>, rel: vec3<f32>, distance: f32) -> f32 {
    let depth = textureLoad(scene_depth, vec2<i32>(frag.xy), 0);
    if (depth <= 0.0) { return 1.0; }
    // Reverse-Z infinite projection: view depth = near / depth.
    let scene = frame.exposure.z / depth;
    let mine = view_depth(rel);
    return saturate((scene - mine) / distance);
}

// The flipbook under a flame sprite: (flame, soot), animated. `uv` is the sprite's (x -1..1,
// y 0..1 at the flame's top).
fn flame_sample(uv: vec2<f32>, size: vec2<f32>, seed: f32, t: f32) -> vec2<f32> {
    // Every flame plays from its own point in the loop, a little faster or slower, some
    // mirrored, with a slow wobble so neighbors never line up.
    let rate = BOOK_FPS * inverseSqrt(max(size.y, 0.15)) * (0.85 + 0.3 * fract(seed * 1.73));
    let frame_w = fract(t * rate / BOOK_FRAMES + fract(seed * 0.618));
    let flip = select(1.0, -1.0, fract(seed * 0.37) > 0.5);
    let wob = value_noise3(vec3<f32>(uv.x * 1.3 + seed, uv.y * 1.7 - t * 0.9, t * 0.35 + seed)) - 0.5;
    let x = (uv.x * flip + wob * 0.18 * uv.y) * 0.5 + 0.5;
    // The flipbook's flames reach about 0.65 of its height, licking higher now and then (wisps
    // above): the sprite's top is at 0.7.
    let y = uv.y * 0.7;
    let dims = vec2<f32>(textureDimensions(flipbook).xy);
    let half_texel = 0.5 / dims;
    let p = vec3<f32>(clamp(vec2(x, y), half_texel, 1.0 - half_texel), frame_w);
    return textureSampleLevel(flipbook, linear_repeat, p, 0.0).xy;
}

// Turbulence round a flame, in units of its width (Fuller et al. 2007: the noise domain is
// scaled by the flame's size so it never stretches): three octaves rising with the gas.
fn flame_turb(q: vec3<f32>, rise: f32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var f = 1.0;
    for (var i = 0; i < 3; i++) {
        sum += amp * (value_noise3((q - vec3<f32>(0.0, rise, 0.0)) * f) - 0.5);
        f *= 2.03;
        amp *= 0.5;
    }
    return sum;
}

// Steps through a flame's volume, from up close.
const VOLUME_STEPS: i32 = 7; // odd, so one step lies on the axis plane
// Half-width on screen, pixels, from which a flame starts turning into a volume.
const VOLUME_FROM_PX: f32 = 24.0;

// A flame seen from close by, as a volume rather than a sheet (after Fuller et al. 2007,
// "Real-time procedural volumetric fire"): the flipbook is turned about the flame's axis into a
// solid of revolution and sampled at several depths along the view ray through it, its
// coordinates bent by turbulence rising in 3D, so its tongues have depth, shift as the camera
// moves round them and never repeat. Returns (heat, soot) as the sheet's `flame_sample` would.
fn flame_volume(in: VsOut, seed: f32, t: f32) -> vec2<f32> {
    let w = in.size.x;
    let h = in.size.y;
    let dir = normalize(in.rel);
    let to_cam = normalize(-in.base);
    var right = cross(vec3<f32>(0.0, 1.0, 0.0), to_cam);
    right = right / max(length(right), 1e-4);
    // The chord through the flame's round body under this pixel.
    let half = w * sqrt(max(1.0 - in.uv.x * in.uv.x, 0.0)) + 0.02;
    // Hot gas rises about as fast as sqrt(g h) (flame-length scaling).
    let rise = t * 1.4 * sqrt(max(h, 0.1)) / w;
    var out = vec2<f32>(0.0);
    for (var i = 0; i < VOLUME_STEPS; i++) {
        let s = ((f32(i) + 0.5) / f32(VOLUME_STEPS) * 2.0 - 1.0) * half;
        let p = in.rel + dir * s - in.base;
        let y = p.y / h;
        let axis = vec2<f32>(in.lean.x, in.lean.y) * (bend(clamp(y, 0.0, 1.5)) * h);
        let d = p.xz - axis;
        let r = length(d) / w;
        let side = select(-1.0, 1.0, dot(d, right.xz) >= 0.0);
        // Turbulence in the flame's own frame, so it stays put as the camera moves.
        let q = vec3<f32>(d.x, p.y, d.y) / w * 1.2 + vec3<f32>(seed * 7.1, 0.0, seed * 3.3);
        let n = flame_turb(q, rise);
        let n2 = flame_turb(q.zyx + vec3<f32>(17.3, 0.0, 5.9), rise);
        // Tongues: displacement grows up the flame (as sqrt of height, as in the paper).
        let up = sqrt(saturate(y));
        let u = clamp(side * r + n * 0.35 * up, -1.2, 1.2);
        let v = y + n2 * 0.18 * up;
        var fs = flame_sample(vec2<f32>(u, v), in.size, seed, t)
            * (1.0 - smoothstep(0.7, 1.0, abs(u)));
        // Fine eddies, rising faster, tear the gas into ragged tongues and wisps up the flame
        // (the flipbook's own detail is too coarse to hold up from a meter or two).
        let fine = value_noise3((q - vec3<f32>(0.0, rise * 1.8, 0.0)) * 4.7);
        fs.x *= mix(1.0, 0.45 + 1.1 * fine, 0.35 + 0.5 * up);
        out = max(out, fs);
    }
    // The hottest gas along the ray shows (flames are bright emitters that hide what's behind
    // their cores): through the axis that is the sheet's own flame, so the flame keeps its size,
    // while the tongues in front of and behind it, each bent its own way, give it depth.
    return out;
}

// Brightness of a flame's hottest gas, in exposed units: physically about 10 000 cd/m², but
// kept between a little over the scene's white (so flames show by day) and a few stops above
// it (so at night they're yellow-white at the core and orange through the body, not a white
// smear). `seen` is the share of its light that gets through the smoke in front of it, taken
// off before that cap: a flame is so much brighter than the smoke around it that it still
// shows through smoke that hides everything else in the room, dimmed, and fades
// out only deep in it.
fn flame_peak(intensity: f32, seen: f32) -> f32 {
    let through = log2(max(seen, 1e-6));
    let stops = log2(max(9000.0 * frame.exposure.x, 1e-6)) + through;
    let lo = -0.6 + through;
    let hi = 1.0;
    // Smooth max with lo, then smooth min with hi.
    let raised = lo + log2(1.0 + exp2(stops - lo));
    let capped = hi - log2(1.0 + exp2(hi - raised));
    return exp2(capped) * (0.35 + 0.65 * saturate(intensity));
}

// A lamp's or candle's flame: still air and a steady wick give one smooth teardrop, not the
// flipbook's torn tongues. Its sprite is wider and taller than the flame (room for the soft
// glow round it): the flame stands from STEADY_BELOW of the sprite's height up, and `ratio`
// is the sprite's half-width over the flame's.
const STEADY_TALL: f32 = 1.6;
const STEADY_BELOW: f32 = 0.25;
fn steady_flame(in: VsOut, ratio: f32, intensity: f32, seed: f32, t: f32) -> vec4<f32> {
    // Up the flame (0 at the wick, 1 at its tip) and across it (1 at its widest).
    let y = in.uv.y * STEADY_TALL - STEADY_BELOW;
    // The tip sways a little on its own; the root stays on the wick.
    let sway = 0.06 * sin(t * 7.3 + seed) + 0.04 * sin(t * 12.1 + seed * 2.3);
    let x = in.uv.x * ratio + sway * max(y, 0.0) * max(y, 0.0) * 3.0;
    // Round at the bottom round the wick, widest a third of the way up, drawn to a point.
    let half = select(sqrt(max(y, 0.0) / 0.32), pow(max(1.0 - y, 0.0) / 0.68, 0.8), y > 0.32);
    let d = abs(x) / max(half, 1e-3);
    let inside = (1.0 - smoothstep(0.62, 1.0, d)) * step(0.0, y) * (1.0 - smoothstep(0.92, 1.0, y));
    // Blue at the root, where the wax vapor burns clean; a darker cone just above the wick
    // (vapor not yet burning); soot glowing yellow-white through the rest, hottest low down.
    let blue = inside * (1.0 - smoothstep(0.04, 0.2, y));
    let cone = (1.0 - smoothstep(0.1, 0.42, y)) * (1.0 - smoothstep(0.0, 0.5, d));
    let heat = inside * smoothstep(0.06, 0.24, y) * (1.0 - 0.45 * cone) * mix(1.0, 0.7, y * y);
    let peak = flame_peak(intensity, in.seen);
    var col = blackbody(mix(1500.0, 2300.0, heat)) * peak * pow(heat, 1.3);
    col += vec3<f32>(0.25, 0.45, 1.0) * peak * 0.06 * blue;
    // The glow round it: the bright flame scattered in the air and the eye.
    let r = length(vec2<f32>(x / ratio * in.size.x / max(in.size.y / STEADY_TALL, 1e-4), y - 0.4));
    col += blackbody(1700.0) * peak * 0.035 * exp(-r * 6.0) * intensity;
    let fade = soft_fade(in.clip, in.rel, 0.02) * smoothstep(0.0, 0.03, intensity);
    let fog = surface_fog(in.rel);
    let cover = saturate(heat * 1.2) * 0.8;
    return vec4<f32>((col * fog.transmittance + fog.inscatter * cover) * in.seen * fade, cover * in.seen * fade);
}

// Turbulent gas under the ceiling at `q` (room frame, m). `dir` is the way it runs out from
// the plume: the coarse warp pushes the gas along it, so the tongues draw out in the flow
// (without singling out the plume's point, as polar coordinates would).
fn sheet_noise(q: vec2<f32>, dir: vec2<f32>, t: f32, seed: f32) -> f32 {
    var x = vec3<f32>(q * 1.5, t * 0.45 + seed);
    let w = value_noise3(x * 0.4 + vec3<f32>(5.2, 1.3, 0.0)) - 0.5;
    let w2 = value_noise3(x * 0.55 + vec3<f32>(-3.1, 8.4, 2.0)) - 0.5;
    x += vec3<f32>(dir * (w * 1.3) + vec2<f32>(-dir.y, dir.x) * (w2 * 0.6), 0.0);
    var sum = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 5; i++) {
        sum += amp * value_noise3(x);
        x = x * 2.07 + vec3<f32>(1.7, 9.2, t * 0.6);
        amp *= 0.52;
    }
    return sum / 0.98;
}

// Steps up through the burning layer under each pixel of a ceiling sheet.
const SHEET_STEPS: i32 = 5;

// A ceiling sheet's pixel (see `sheet_vertex`). Gas from the plume runs out under the
// ceiling as a ceiling jet, a meter or two a second (Alpert), and burns in it as rolling
// tongues: before flashover they reach `front` meters from the plume, ragged fingers at their
// edge; once the room has flashed over the whole layer burns. The sheet is the layer's
// underside: the tongues hang from it, so each pixel looks up through a slab of the layer (a
// few steps along the view ray) and sees the tongues reaching down into it, with depth that
// shifts as the camera moves.
fn ceiling_sheet(in: VsOut) -> vec4<f32> {
    let intensity = in.params.x;
    let seed = in.params.y;
    let front = in.params.w;
    let t = frame.time.x;
    let tent = (1.0 - abs(in.uv.x)) * (1.0 - abs(in.uv.y));
    if (tent < 0.002) { discard; }
    let src = in.base.xy;
    let yaw = in.base.z;
    // The view ray in the room's frame, climbing (from below the sheet).
    let ray = normalize(in.rel);
    let rx = ray.x * cos(yaw) - ray.z * sin(yaw);
    let rz = ray.x * sin(yaw) + ray.z * cos(yaw);
    // At grazing angles the ray crosses meters of the slab: cap its drift across it, or the
    // steps' copies of the tongues would smear into streaks.
    var slope = vec2<f32>(rx, rz) / max(ray.y, 0.05);
    slope = slope * min(1.0, 1.5 / max(length(slope), 1e-4));
    // Tongues hang down to about 0.4 m below the layer's body.
    let thick = 0.4;
    // Flow-map advection: two phases of the noise carried outward, each restarting while the
    // other shows, cross-faded and restored to full contrast.
    let period = 2.4;
    let speed = 1.4;
    let ph0 = fract(t / period);
    let ph1 = fract(t / period + 0.5);
    let w0 = 1.0 - abs(2.0 * ph0 - 1.0);
    let norm = inverseSqrt(w0 * w0 + (1.0 - w0) * (1.0 - w0));
    var heat = 0.0;
    for (var i = 0; i < SHEET_STEPS; i++) {
        let h = (f32(i) + 0.5) / f32(SHEET_STEPS);
        let p = in.size + slope * (h * thick);
        let d = p - src;
        let r = length(d);
        // Over the plume the gas wells up and spreads: it runs outward only from a meter or so.
        let dir = d / max(r, 1e-3) * smoothstep(0.2, 1.6, r);
        let n0 = sheet_noise(p - dir * (speed * period * ph0), dir, t, seed);
        let n1 = sheet_noise(p - dir * (speed * period * ph1) + vec2<f32>(13.7, 7.1), dir, t, seed + 3.0);
        let n = 0.5 + (mix(n1, n0, w0) - 0.5) * norm;
        // Out to the front the flames thin into fingers; past it, none. The lower in the slab,
        // the hotter the gas must be to burn there (tongues hang from the layer).
        let edge = smoothstep(0.55, 1.05, r / max(front, 0.05));
        let need = 0.56 - 0.1 * intensity + 0.3 * edge + 0.2 * (1.0 - h);
        // Fullest right where the plume strikes the ceiling.
        let strike = exp(-r * r * 0.8) * 0.25;
        // Each tongue hottest in its core, cooling to deep red at its edge.
        let m = n + strike - need;
        // Fine eddies tear the tongues into brighter and dimmer streaks.
        let fine = value_noise3(vec3<f32>(p * 4.5, t * 1.8 + seed));
        heat = max(heat, smoothstep(0.0, 0.05, m) * (0.4 + 0.6 * smoothstep(0.0, 0.25, m))
            * (0.55 + 0.7 * fine));
    }
    if (heat < 0.03) { discard; }
    let body = smoothstep(0.15, 0.4, heat);
    let kelvin = mix(1150.0, 1950.0, pow(heat, 1.3));
    let glow = flame_peak(intensity, in.seen) * pow(heat, 2.2) * body;
    let c = blackbody(kelvin) * glow;
    let cover = saturate(body * 0.8 * smoothstep(0.3, 0.75, heat));
    let fade = soft_fade(in.clip, in.rel, 0.15) * smoothstep(0.0, 0.03, intensity) * tent;
    let fog = surface_fog(in.rel);
    return vec4<f32>((c * fog.transmittance + fog.inscatter * cover * in.seen) * fade, cover * in.seen * fade);
}

@fragment
fn fs_flame(in: VsOut) -> @location(0) vec4<f32> {
    let intensity = in.params.x;
    let seed = in.params.y;
    let kind = in.params.z;
    let t = frame.time.x;

    if (kind > 2.5) {
        return ceiling_sheet(in);
    }
    if (kind > 0.5) {
        // Ember streak.
        let x = in.uv.x;
        let y = in.uv.y * 2.0 - 1.0;
        let d = x * x + y * y * 0.6;
        let core = exp(-d * 6.0);
        if (core < 0.01) { discard; }
        let heat = in.params.w;
        let flick = 0.75 + 0.25 * sin(t * 23.0 + seed * 40.0);
        // Glowing coal (cd/m²) spread over its streak: bright against the night, faint
        // against a daylit sky.
        let v = 40000.0 * heat * flick * core * intensity * frame.exposure.x * in.seen;
        // One right by the lens would be a blur out of focus: it fades out within a meter or so
        // instead of glaring across the frame.
        let near = smoothstep(0.4, 1.6, view_depth(in.rel));
        let col = blackbody(1100.0 + 700.0 * heat) * 0.8 * (1.0 - exp(-v / 0.8)) * near;
        return vec4<f32>(col, 0.0);
    }

    if (in.params.w < 0.0) {
        return steady_flame(in, -in.params.w, intensity, seed, t);
    }

    // Faded toward the sprite's sides too, so soot spreading wide never ends in a straight
    // edge (from close by, a flame's sprite can fill the view).
    // From close by, where a sheet would look like one, the flame is drawn as a volume; the
    // two blend over a short range of sizes on screen so nothing pops.
    let sheet = flame_sample(in.uv, in.size, seed, t) * (1.0 - smoothstep(0.7, 1.0, abs(in.uv.x)));
    let near = smoothstep(VOLUME_FROM_PX, VOLUME_FROM_PX * 1.6, in.pixels_per_m * in.size.x);
    var s = sheet;
    if (near > 0.0) {
        s = mix(sheet, flame_volume(in, seed, t), near);
    }
    // The root of the sprite fades in (the base of a flame is thin, bluish and dim; a flame
    // rising out of a bigger fire has no base of its own), raggedly so it never shows a
    // straight edge; wisps fade out at its top, and the whole flame dims as it dies down.
    let root = in.params.w;
    let ragged = value_noise3(vec3<f32>(in.uv.x * 2.5 + seed, t * 0.8, seed * 0.37));
    let base = smoothstep(0.0, root * (0.6 + 0.8 * ragged), in.uv.y)
        * (1.0 - smoothstep(0.82, 1.0, in.uv.y));
    let fade = soft_fade(in.clip, in.rel, 0.3) * smoothstep(0.0, 0.03, intensity);
    let heat = s.x * base;
    let soot = s.y * (1.0 - smoothstep(0.05, 0.3, heat));
    if (heat < 0.04 && soot < 0.02) { discard; }

    // Crisp tongues: the simulated field is soft, the edge of a flame isn't.
    // (The flipbook stores temperature compressed, so tongues and core both have precision.)
    let body = smoothstep(0.2, 0.42, heat);
    // Deep red where the gas is cooling, through orange to yellow in the hottest gas.
    let kelvin = mix(1150.0, 2150.0, pow(heat, 1.4));
    let glow = flame_peak(intensity, in.seen) * pow(heat, 2.6) * body;
    let c = blackbody(kelvin) * glow;

    // Soot over the tips: dark smoke lit only by the sky and the fire under it.
    let soot_a = saturate(soot * 1.4) * 0.45 * saturate(intensity * 2.0);
    let soot_c = pre_expose(sky_ambient(vec3<f32>(0.0, 1.0, 0.0))) * 0.04
        + blackbody(1300.0) * flame_peak(intensity, in.seen) * 0.015;
    // A flame is mostly emission, but bright enough to hide part of what's behind it, other
    // flames included (so dozens of overlapping sprites in a fire front don't add up to a
    // washed-out cream). Only the hot core: thin edges stay see-through (no dark rims by day).
    let cover = saturate(body * 0.7 * smoothstep(0.35, 0.8, heat) + soot_a);
    // Fog dims the light and lays its own glow over only what the flame covers: the clear
    // gas round its tongues adds no second helping of fog (pale halos at night).
    let fog = surface_fog(in.rel);
    // Drawn after the smoke: the smoke in front of it dims it (its light already, in
    // `flame_peak`; its soot and what it covers here), the smoke behind it is covered like
    // anything else.
    let col = (c * fog.transmittance + (soot_c * soot_a * fog.transmittance + fog.inscatter * cover) * in.seen) * fade;
    return vec4<f32>(col, cover * in.seen * fade);
}

// ---------------------------------------------------------------- heat haze

@vertex
fn vs_haze(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    let inst = instances[ii];
    var out = flame_vertex(inst, strip_corner(vi), 2.2, 1.5);
    // Embers and ceiling sheets make no haze: a degenerate quad.
    if ((inst.shape.w > 0.5 && inst.shape.w < 1.5) || inst.shape.w > 2.5) { out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0); }
    return out;
}

// The scene behind and above a flame, bent by the rising hot air.
@fragment
fn fs_haze(in: VsOut) -> @location(0) vec4<f32> {
    let intensity = in.params.x;
    let seed = in.params.y;
    let t = frame.time.x;
    // In the hot column: strongest just above the flame, fading out sideways and higher up.
    let y = in.uv.y;
    let across = 1.0 - smoothstep(0.35, 1.0, abs(in.uv.x));
    let along = smoothstep(0.15, 0.7, y) * (1.0 - smoothstep(1.3, 2.2, y));
    let fade = soft_fade(in.clip, in.rel, 0.5);
    let strength = across * along * fade * saturate(intensity * 1.5);
    if (strength < 0.01 || in.pixels_per_m <= 0.0) { discard; }
    // Small eddies rising fast, in meters (so they're the same size near and far).
    let q = vec3<f32>(in.uv.x * in.size.x * 9.0, y * in.size.y * 6.0 - t * 5.0, t * 1.3 + seed);
    let n = vec2<f32>(value_noise3(q), value_noise3(q + vec3(31.7, 11.3, 5.1))) - 0.5;
    // Bend by up to ~1.5 cm, but never more than a few pixels.
    let shift = n * 0.03 * in.size.y * strength * in.pixels_per_m;
    let px = in.clip.xy + clamp(shift, vec2(-6.0), vec2(6.0));
    // Only pull in what's behind the flame, never something in front of it.
    let at = clamp(vec2<i32>(px), vec2<i32>(0), vec2<i32>(frame.viewport.xy) - 1);
    let d = textureLoad(scene_depth, at, 0);
    let behind = d <= 0.0 || frame.exposure.z / d > view_depth(in.rel);
    if (!behind) { discard; }
    let bent = textureSampleLevel(scene_color, linear_clamp, px * frame.viewport.zw, 0.0).rgb;
    let m = saturate(strength);
    return vec4<f32>(bent * m, m);
}
